//! 游戏业务事件同步（`events.read`）与状态查询接口。

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Row};

use ops_protocol::{capability, GameEventRecord};

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::games::ManifestCache;
use crate::gm::GmClient;
use crate::routes::build_gm_path_with_query;
use crate::sync::load_manifest;

/// 业务事件同步流名称。
pub const STREAM_EVENTS: &str = "events";
/// 每次向游戏 GM 拉取业务事件的最大条数。
pub const DEFAULT_EVENTS_BATCH_LIMIT: usize = 1000;
const MAX_SYNC_PAGES: usize = 1000;

/// 单次业务事件同步统计。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventsSyncStats {
    pub fetched: usize,
    pub inserted: usize,
    pub skipped_duplicate: usize,
    pub pages: usize,
    pub gap_warnings: usize,
    pub last_cursor: Option<i64>,
}

/// `GET /api/games/{g}/events/status` 响应体。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EventsStatusResponse {
    pub cursor: i64,
    pub last_synced_at: Option<i64>,
    pub count: i64,
}

/// 为单个游戏拉取全部新业务事件并写入 `game_events`（默认单页上限 1000）。
pub async fn sync_events_for_game(
    pool: &PgPool,
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    game_id: &str,
) -> Result<EventsSyncStats, String> {
    sync_events_for_game_with_limit(
        pool,
        gm,
        manifest_cache,
        game_id,
        DEFAULT_EVENTS_BATCH_LIMIT,
    )
    .await
}

/// 可指定单页拉取上限的业务事件同步实现，便于测试与批处理控制。
pub async fn sync_events_for_game_with_limit(
    pool: &PgPool,
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    game_id: &str,
    limit: usize,
) -> Result<EventsSyncStats, String> {
    let batch_limit = limit.clamp(1, DEFAULT_EVENTS_BATCH_LIMIT);
    let manifest = load_manifest(gm, manifest_cache, game_id).await?;
    if !manifest
        .capabilities
        .iter()
        .any(|c| c == capability::EVENTS_READ)
    {
        return Ok(EventsSyncStats::default());
    }

    let raw_cursor: Option<String> =
        sqlx::query_scalar("SELECT cursor FROM sync_cursors WHERE game = $1 AND stream = $2")
            .bind(game_id)
            .bind(STREAM_EVENTS)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("读取 sync_cursors 失败: {e}"))?;

    let mut cursor: i64 = raw_cursor
        .as_deref()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);

    let mut stats = EventsSyncStats::default();

    for _ in 0..MAX_SYNC_PAGES {
        let gm_path = build_gm_path_with_query(
            "/gm/v1/events",
            &[
                ("after", cursor.to_string()),
                ("limit", batch_limit.to_string()),
            ],
        );
        let batch = gm
            .gm_get::<Vec<GameEventRecord>>(game_id, "system", &gm_path)
            .await
            .map_err(|e| format!("拉取业务事件失败: {e}"))?;

        if batch.is_empty() {
            // 无新事件时仍刷新最近同步时间，便于前端观测游标是否存活
            sqlx::query(
                "INSERT INTO sync_cursors (game, stream, cursor, updated_at) \
                 VALUES ($1, $2, $3, now()) \
                 ON CONFLICT (game, stream) \
                 DO UPDATE SET cursor = EXCLUDED.cursor, updated_at = now()",
            )
            .bind(game_id)
            .bind(STREAM_EVENTS)
            .bind(cursor.to_string())
            .execute(pool)
            .await
            .map_err(|e| format!("刷新 events 同步时间失败: {e}"))?;
            stats.last_cursor = Some(cursor);
            break;
        }

        let min_id = batch.iter().map(|e| e.id).min().unwrap_or(cursor);
        if min_id > cursor.saturating_add(1) {
            tracing::warn!(
                game = %game_id,
                cursor,
                first_event_id = min_id,
                missed = min_id - cursor - 1,
                "业务事件游标落后于游戏最早保留事件，可能存在已清理数据，继续同步"
            );
            stats.gap_warnings += 1;
        }

        let mut source_ids = Vec::with_capacity(batch.len());
        let mut player_ids = Vec::with_capacity(batch.len());
        let mut kinds = Vec::with_capacity(batch.len());
        let mut data_raws = Vec::with_capacity(batch.len());
        let mut at_ms_list = Vec::with_capacity(batch.len());

        for ev in &batch {
            source_ids.push(ev.id);
            player_ids.push(ev.player_id);
            kinds.push(ev.kind.clone());
            let data_raw = serde_json::to_string(&ev.data)
                .map_err(|e| format!("序列化业务事件 #{} 数据失败: {e}", ev.id))?;
            data_raws.push(data_raw);
            at_ms_list.push(ev.at);
        }

        let max_id = batch.iter().map(|e| e.id).fold(cursor, i64::max);

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("开启业务事件同步事务失败: {e}"))?;

        let insert_res = sqlx::query(
            "INSERT INTO game_events (game, source_id, player_id, kind, data, at) \
             SELECT $1, u.source_id, u.player_id, u.kind, u.data_raw::jsonb, \
                    to_timestamp(u.at_ms::double precision / 1000.0) \
             FROM UNNEST($2::bigint[], $3::bigint[], $4::text[], $5::text[], $6::bigint[]) \
                 AS u(source_id, player_id, kind, data_raw, at_ms) \
             ON CONFLICT (game, source_id) DO NOTHING",
        )
        .bind(game_id)
        .bind(&source_ids)
        .bind(&player_ids)
        .bind(&kinds)
        .bind(&data_raws)
        .bind(&at_ms_list)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("批量写入 game_events 失败: {e}"))?;

        sqlx::query(
            "INSERT INTO sync_cursors (game, stream, cursor, updated_at) \
             VALUES ($1, $2, $3, now()) \
             ON CONFLICT (game, stream) \
             DO UPDATE SET cursor = EXCLUDED.cursor, updated_at = now()",
        )
        .bind(game_id)
        .bind(STREAM_EVENTS)
        .bind(max_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("更新 events 游标失败: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("提交业务事件同步事务失败: {e}"))?;

        let inserted = insert_res.rows_affected() as usize;
        stats.fetched += batch.len();
        stats.inserted += inserted;
        stats.skipped_duplicate += batch.len().saturating_sub(inserted);
        stats.pages += 1;
        stats.last_cursor = Some(max_id);

        if batch.len() < batch_limit || max_id <= cursor {
            break;
        }
        cursor = max_id;
    }

    Ok(stats)
}

/// `GET /api/games/{game_id}/events/status`：返回事件同步游标、最近同步时间与已入库总数。
pub async fn get_events_status(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("未注册的游戏: {game_id}") })),
        )
            .into_response();
    }

    let cursor_row = match sqlx::query(
        "SELECT cursor, round(extract(epoch from updated_at) * 1000)::bigint AS last_synced_at \
         FROM sync_cursors WHERE game = $1 AND stream = $2",
    )
    .bind(&game_id)
    .bind(STREAM_EVENTS)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(row) => row,
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "查询 events 同步游标失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询事件同步状态失败" })),
            )
                .into_response();
        }
    };

    let (cursor, last_synced_at) = match cursor_row {
        Some(row) => {
            let raw_cursor: String = match row.try_get("cursor") {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(game = %game_id, error = %err, "读取 events cursor 列失败");
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": "查询事件同步状态失败" })),
                    )
                        .into_response();
                }
            };
            let synced_at: Option<i64> = match row.try_get("last_synced_at") {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(game = %game_id, error = %err, "读取 events updated_at 列失败");
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": "查询事件同步状态失败" })),
                    )
                        .into_response();
                }
            };
            let parsed_cursor = raw_cursor.trim().parse::<i64>().unwrap_or(0);
            (parsed_cursor, synced_at)
        }
        None => (0, None),
    };

    let count: i64 =
        match sqlx::query_scalar("SELECT count(*)::bigint FROM game_events WHERE game = $1")
            .bind(&game_id)
            .fetch_one(&state.pool)
            .await
        {
            Ok(c) => c,
            Err(err) => {
                tracing::error!(game = %game_id, error = %err, "统计 game_events 数量失败");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "统计业务事件数量失败" })),
                )
                    .into_response();
            }
        };

    (
        StatusCode::OK,
        Json(EventsStatusResponse {
            cursor,
            last_synced_at,
            count,
        }),
    )
        .into_response()
}

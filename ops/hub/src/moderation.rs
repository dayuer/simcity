//! 公司名审核队列同步（`moderation.names`）与人工审核处理接口。

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder, Row};

use ops_protocol::{capability, NameChange, NameChangeSource, NameVerdict};

use crate::app::AppState;
use crate::audit::{self, LocalAuditParams};
use crate::auth::AuthAdmin;
use crate::games::ManifestCache;
use crate::gm::GmClient;
use crate::routes::build_gm_path_with_query;
use crate::sync::load_manifest;

/// 改名记录同步流名称。
pub const STREAM_MODERATION_NAMES: &str = "moderation.names";

const VALID_STATUSES: [&str; 5] = ["pending", "approved", "renamed", "banned", "logged"];
const VALID_VERDICTS: [&str; 3] = ["pass", "risky", "unchecked"];
const DEFAULT_LIST_LIMIT: i64 = 200;
const MAX_LIST_LIMIT: i64 = 500;
const MAX_SYNC_PAGES: usize = 20;

const SELECT_MODERATION_COLS: &str = "\
id, game, source_id, player_id, old_name, new_name, source, verdict, status, audit_id, \
round(extract(epoch from created_at) * 1000)::bigint AS created_at";

/// 单次公司名审核同步统计。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModerationSyncStats {
    pub fetched: usize,
    pub inserted: usize,
    pub skipped_duplicate: usize,
    pub last_cursor: Option<String>,
}

/// 审核队列条目响应体。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModerationItem {
    pub id: i64,
    pub game: String,
    pub source_id: i64,
    pub player_id: i64,
    pub old_name: Option<String>,
    pub new_name: String,
    pub source: String,
    pub verdict: String,
    pub status: String,
    pub audit_id: Option<i64>,
    pub created_at: i64,
}

impl<'r> FromRow<'r, PgRow> for ModerationItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            game: row.try_get("game")?,
            source_id: row.try_get("source_id")?,
            player_id: row.try_get("player_id")?,
            old_name: row.try_get("old_name")?,
            new_name: row.try_get("new_name")?,
            source: row.try_get("source")?,
            verdict: row.try_get("verdict")?,
            status: row.try_get("status")?,
            audit_id: row.try_get("audit_id")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct ModerationFilterQuery {
    pub status: Option<String>,
    pub verdict: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveModerationBody {
    pub status: String,
    pub audit_id: i64,
}

/// 根据改名来源和机审判定确定入库初始状态：
/// 仅玩家发起且未机审（`unchecked`）进入待审队列 `pending`；`risky`、`pass` 与 `gm` 仅留痕为 `logged`。
pub fn initial_moderation_status(source: NameChangeSource, verdict: NameVerdict) -> &'static str {
    match (source, verdict) {
        (NameChangeSource::Player, NameVerdict::Unchecked) => "pending",
        _ => "logged",
    }
}

fn source_to_str(source: NameChangeSource) -> &'static str {
    match source {
        NameChangeSource::Player => "player",
        NameChangeSource::Gm => "gm",
    }
}

fn verdict_to_str(verdict: NameVerdict) -> &'static str {
    match verdict {
        NameVerdict::Pass => "pass",
        NameVerdict::Risky => "risky",
        NameVerdict::Unchecked => "unchecked",
    }
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    let text = msg.into();
    (
        status,
        Json(json!({
            "error": text,
            "message": text,
        })),
    )
        .into_response()
}

/// 为单个游戏同步一次公司名变更记录到 `moderation_items`。
pub async fn sync_moderation_names_for_game(
    pool: &PgPool,
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    game_id: &str,
) -> Result<ModerationSyncStats, String> {
    let manifest = load_manifest(gm, manifest_cache, game_id).await?;
    if !manifest
        .capabilities
        .iter()
        .any(|c| c == capability::MODERATION_NAMES)
    {
        return Ok(ModerationSyncStats::default());
    }

    let mut cursor: String =
        sqlx::query_scalar("SELECT cursor FROM sync_cursors WHERE game = $1 AND stream = $2")
            .bind(game_id)
            .bind(STREAM_MODERATION_NAMES)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("读取 sync_cursors 失败: {e}"))?
            .unwrap_or_else(|| "0".to_string());

    let mut stats = ModerationSyncStats::default();

    for _ in 0..MAX_SYNC_PAGES {
        let gm_path = build_gm_path_with_query(
            "/gm/v1/moderation/names",
            &[("after", cursor.clone()), ("limit", "100".to_string())],
        );
        let batch = gm
            .gm_get::<Vec<NameChange>>(game_id, "system", &gm_path)
            .await
            .map_err(|e| format!("拉取公司名变更记录失败: {e}"))?;

        if batch.is_empty() {
            break;
        }

        let batch_len = batch.len();
        stats.fetched += batch_len;

        let prev_id: i64 = cursor.trim().parse().unwrap_or(0);
        let mut max_id = prev_id;

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("开启公司名审核同步事务失败: {e}"))?;

        for change in &batch {
            let source_str = source_to_str(change.source);
            let verdict_str = verdict_to_str(change.verdict);
            let status_str = initial_moderation_status(change.source, change.verdict);

            let res = sqlx::query(
                "INSERT INTO moderation_items \
                 (game, source_id, player_id, old_name, new_name, source, verdict, status, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, \
                         CASE WHEN $9::bigint > 0 THEN to_timestamp($9::double precision / 1000.0) ELSE now() END) \
                 ON CONFLICT (game, source_id) DO NOTHING",
            )
            .bind(game_id)
            .bind(change.id)
            .bind(change.player_id)
            .bind(&change.old_name)
            .bind(&change.new_name)
            .bind(source_str)
            .bind(verdict_str)
            .bind(status_str)
            .bind(change.created_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("写入 moderation_items 失败: {e}"))?;

            if res.rows_affected() > 0 {
                stats.inserted += 1;
            } else {
                stats.skipped_duplicate += 1;
            }

            if change.id > max_id {
                max_id = change.id;
            }
        }

        let next_cursor = max_id.to_string();
        if max_id > prev_id {
            sqlx::query(
                "INSERT INTO sync_cursors (game, stream, cursor) VALUES ($1, $2, $3) \
                 ON CONFLICT (game, stream) DO UPDATE SET cursor = EXCLUDED.cursor",
            )
            .bind(game_id)
            .bind(STREAM_MODERATION_NAMES)
            .bind(&next_cursor)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("更新 moderation.names 游标失败: {e}"))?;
        }

        tx.commit()
            .await
            .map_err(|e| format!("提交公司名审核同步事务失败: {e}"))?;

        stats.last_cursor = Some(next_cursor.clone());

        if batch_len < 100 || next_cursor == cursor {
            break;
        }
        cursor = next_cursor;
    }

    Ok(stats)
}

/// `GET /api/games/{game_id}/moderation?status=&verdict=&limit=`：查询公司名审核队列。
pub async fn list_moderation(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game): Path<String>,
    Query(q): Query<ModerationFilterQuery>,
) -> Response {
    if !state.config.games.contains_key(&game) {
        return err_resp(StatusCode::NOT_FOUND, format!("未注册的游戏: {game}"));
    }

    let status_filter = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(st) = status_filter {
        if !VALID_STATUSES.contains(&st) {
            return err_resp(StatusCode::BAD_REQUEST, format!("非法的审核状态筛选: {st}"));
        }
    }

    let verdict_filter = q
        .verdict
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(vd) = verdict_filter {
        if !VALID_VERDICTS.contains(&vd) {
            return err_resp(StatusCode::BAD_REQUEST, format!("非法的机审结果筛选: {vd}"));
        }
    }

    let limit = q
        .limit
        .unwrap_or(DEFAULT_LIST_LIMIT)
        .clamp(1, MAX_LIST_LIMIT);

    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(format!(
        "SELECT {SELECT_MODERATION_COLS} FROM moderation_items WHERE game = "
    ));
    qb.push_bind(&game);

    if let Some(st) = status_filter {
        qb.push(" AND status = ");
        qb.push_bind(st);
    }
    if let Some(vd) = verdict_filter {
        qb.push(" AND verdict = ");
        qb.push_bind(vd);
    }

    qb.push(" ORDER BY created_at DESC, id DESC LIMIT ");
    qb.push_bind(limit);

    match qb
        .build_query_as::<ModerationItem>()
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(game = %game, error = %err, "查询公司名审核队列失败");
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, "查询公司名审核队列失败")
        }
    }
}

/// `POST /api/games/{game_id}/moderation/{id}/approve`：人工审核通过（仅记中台本地审计，不调 GM）。
pub async fn approve_moderation(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game, id)): Path<(String, i64)>,
) -> Response {
    if !state.config.games.contains_key(&game) {
        return err_resp(StatusCode::NOT_FOUND, format!("未注册的游戏: {game}"));
    }

    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, id, "开启审核通过事务失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "数据库事务启动失败");
        }
    };

    let row = match sqlx::query(
        "SELECT player_id, old_name, new_name, status FROM moderation_items \
         WHERE id = $1 AND game = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&game)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return err_resp(StatusCode::NOT_FOUND, format!("未找到审核记录 #{id}"));
        }
        Err(err) => {
            tracing::error!(error = %err, id, "查询审核记录失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "查询审核记录失败");
        }
    };

    let cur_status: String = row.try_get("status").unwrap_or_default();
    if cur_status != "pending" {
        return err_resp(StatusCode::CONFLICT, "仅待审状态的记录可执行通过操作");
    }

    let player_id: i64 = row.try_get("player_id").unwrap_or_default();
    let old_name: Option<String> = row.try_get("old_name").ok().flatten();
    let new_name: String = row.try_get("new_name").unwrap_or_default();

    let req_json = json!({
        "moderationId": id,
        "playerId": player_id,
        "oldName": old_name,
        "newName": new_name,
    });
    let before_json = json!({ "status": cur_status });
    let after_json = json!({ "status": "approved" });
    let target = format!("moderation:{id}");
    let api_path = format!("/api/games/{game}/moderation/{id}/approve");

    let audit_entry = match audit::record_local_audit_tx(
        &mut tx,
        LocalAuditParams {
            operator: &admin.username,
            game: &game,
            action: "moderation.approve",
            target: &target,
            path: &api_path,
            request: &req_json,
            before: Some(&before_json),
            after: Some(&after_json),
        },
    )
    .await
    {
        Ok(entry) => entry,
        Err(err) => {
            tracing::error!(error = %err, id, "写入审核通过审计失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "写入审计日志失败");
        }
    };

    let update_sql = format!(
        "UPDATE moderation_items SET status = 'approved', audit_id = $1 \
         WHERE id = $2 AND game = $3 RETURNING {SELECT_MODERATION_COLS}"
    );
    let updated = match sqlx::query_as::<_, ModerationItem>(&update_sql)
        .bind(audit_entry.id)
        .bind(id)
        .bind(&game)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(item) => item,
        Err(err) => {
            tracing::error!(error = %err, id, "更新审核记录状态失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "更新审核记录失败");
        }
    };

    if let Err(err) = tx.commit().await {
        tracing::error!(error = %err, id, "提交审核通过事务失败");
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "提交数据库事务失败");
    }

    Json(updated).into_response()
}

/// `POST /api/games/{game_id}/moderation/{id}/resolve`：将已执行的改名或封号审计关联到审核条目并移出待审队列。
pub async fn resolve_moderation(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path((game, id)): Path<(String, i64)>,
    Json(body): Json<ResolveModerationBody>,
) -> Response {
    if !state.config.games.contains_key(&game) {
        return err_resp(StatusCode::NOT_FOUND, format!("未注册的游戏: {game}"));
    }

    let next_status = body.status.trim();
    let expected_action = match next_status {
        "renamed" => "player.rename",
        "banned" => "player.ban",
        _ => {
            return err_resp(StatusCode::BAD_REQUEST, "status 仅支持 renamed 或 banned");
        }
    };

    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, id, "开启审核处理关联事务失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "数据库事务启动失败");
        }
    };

    let row = match sqlx::query(
        "SELECT player_id, status FROM moderation_items WHERE id = $1 AND game = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&game)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return err_resp(StatusCode::NOT_FOUND, format!("未找到审核记录 #{id}"));
        }
        Err(err) => {
            tracing::error!(error = %err, id, "查询审核记录失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "查询审核记录失败");
        }
    };

    let cur_status: String = row.try_get("status").unwrap_or_default();
    if cur_status != "pending" {
        return err_resp(StatusCode::CONFLICT, "仅待审状态的记录可关联处理结果");
    }
    let player_id: i64 = row.try_get("player_id").unwrap_or_default();

    let audit_row =
        match sqlx::query("SELECT game, action, target, status FROM audit_log WHERE id = $1")
            .bind(body.audit_id)
            .fetch_optional(&mut *tx)
            .await
        {
            Ok(Some(r)) => r,
            Ok(None) => {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    format!("关联的审计记录 #{} 不存在", body.audit_id),
                );
            }
            Err(err) => {
                tracing::error!(error = %err, audit_id = body.audit_id, "校验审计记录失败");
                return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "校验审计记录失败");
            }
        };

    let audit_game: String = audit_row.try_get("game").unwrap_or_default();
    let audit_action: String = audit_row.try_get("action").unwrap_or_default();
    let audit_target: String = audit_row.try_get("target").unwrap_or_default();
    let audit_status: String = audit_row.try_get("status").unwrap_or_default();
    let expected_target = format!("player:{player_id}");

    if audit_game != game
        || audit_action != expected_action
        || audit_target != expected_target
        || audit_status != "ok"
    {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "审计记录与当前玩家或处理动作不匹配，或尚未成功执行",
        );
    }

    let update_sql = format!(
        "UPDATE moderation_items SET status = $1, audit_id = $2 \
         WHERE id = $3 AND game = $4 RETURNING {SELECT_MODERATION_COLS}"
    );
    let updated = match sqlx::query_as::<_, ModerationItem>(&update_sql)
        .bind(next_status)
        .bind(body.audit_id)
        .bind(id)
        .bind(&game)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(item) => item,
        Err(err) => {
            tracing::error!(error = %err, id, "更新审核处理状态失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "更新审核记录失败");
        }
    };

    if let Err(err) = tx.commit().await {
        tracing::error!(error = %err, id, "提交审核关联事务失败");
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "提交数据库事务失败");
    }

    Json(updated).into_response()
}

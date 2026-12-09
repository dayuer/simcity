//! 哈希不一致夜晚自动同步：按游标拉取 GM 异常夜晚并建 locate 回放任务或未归档排查项。

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::json;
use sqlx::{PgPool, Row};

use ops_protocol::{capability, Manifest, NightRecord};

use crate::config::GameRuntimeConfig;
use crate::games::ManifestCache;
use crate::gm::GmClient;

const STREAM_HASH_MISMATCH: &str = "hash_mismatch";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NightIdStub {
    id: i64,
}

/// 单次同步统计。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub fetched: usize,
    pub jobs_created: usize,
    pub unreplayable_created: usize,
    pub skipped_existing: usize,
    pub last_cursor: Option<String>,
}

pub(crate) async fn load_manifest(
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    game_id: &str,
) -> Result<Manifest, String> {
    if let Some(m) = manifest_cache.get(game_id).await {
        return Ok(m);
    }
    let m = gm
        .gm_get::<Manifest>(game_id, "system", "/gm/v1/manifest")
        .await
        .map_err(|e| format!("拉取游戏 {game_id} 清单失败: {e}"))?;
    manifest_cache.insert(game_id.to_string(), m.clone()).await;
    Ok(m)
}

fn percent_encode_query_val(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// 为单个游戏拉取一次哈希不一致夜晚并创建 locate 任务 / 排查队列条目。
pub async fn sync_hash_mismatches_for_game(
    pool: &PgPool,
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    game_id: &str,
) -> Result<SyncStats, String> {
    let manifest = load_manifest(gm, manifest_cache, game_id).await?;
    if !manifest
        .capabilities
        .iter()
        .any(|c| c == capability::NIGHT_READ)
    {
        return Ok(SyncStats::default());
    }

    let cursor: String =
        sqlx::query_scalar("SELECT cursor FROM sync_cursors WHERE game = $1 AND stream = $2")
            .bind(game_id)
            .bind(STREAM_HASH_MISMATCH)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("读取 sync_cursors 失败: {e}"))?
            .unwrap_or_else(|| "0".to_string());

    let list_path = format!(
        "/gm/v1/nights?hashMismatch=true&after={}&limit=100",
        percent_encode_query_val(&cursor)
    );
    let stubs = gm
        .gm_get::<Vec<NightIdStub>>(game_id, "system", &list_path)
        .await
        .map_err(|e| format!("拉取哈希不一致夜晚列表失败: {e}"))?;

    let mut stats = SyncStats {
        fetched: stubs.len(),
        ..Default::default()
    };

    for stub in stubs {
        let night_path = format!("/gm/v1/nights/{}", stub.id);
        let night = gm
            .gm_get::<NightRecord>(game_id, "system", &night_path)
            .await
            .map_err(|e| format!("拉取夜晚 #{} 详情失败: {e}", stub.id))?;

        let new_cursor = stub.id.to_string();

        let existing: Option<i64> =
            sqlx::query_scalar("SELECT id FROM investigations WHERE game = $1 AND night_id = $2")
                .bind(game_id)
                .bind(night.id)
                .fetch_optional(pool)
                .await
                .map_err(|e| format!("检查重复排查记录失败: {e}"))?;

        if existing.is_some() {
            sqlx::query(
                "INSERT INTO sync_cursors (game, stream, cursor) VALUES ($1, $2, $3) \
                 ON CONFLICT (game, stream) DO UPDATE SET cursor = EXCLUDED.cursor",
            )
            .bind(game_id)
            .bind(STREAM_HASH_MISMATCH)
            .bind(&new_cursor)
            .execute(pool)
            .await
            .map_err(|e| format!("推进 sync_cursors 失败: {e}"))?;
            stats.skipped_existing += 1;
            stats.last_cursor = Some(new_cursor);
            continue;
        }

        let sim_version_i32 = i32::try_from(night.sim_version).map_err(|_| {
            format!(
                "夜晚 #{} simVersion 超出范围: {}",
                night.id, night.sim_version
            )
        })?;

        // 同版本取最早归档（当时线上实际跑的版本）
        let artifact_row = sqlx::query(
            "SELECT build_sha, config_hash FROM artifacts \
             WHERE game = $1 AND sim_version = $2 \
             ORDER BY created_at ASC, build_sha ASC LIMIT 1",
        )
        .bind(game_id)
        .bind(sim_version_i32)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("查询版本 {} 归档失败: {e}", night.sim_version))?;

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("开启排查同步事务失败: {e}"))?;

        if let Some(art) = artifact_row {
            let build_sha: String = art.try_get("build_sha").map_err(|e| e.to_string())?;
            let artifact_cfg_hash: String =
                art.try_get("config_hash").map_err(|e| e.to_string())?;

            let req_cfg = night.config_hash.trim();
            let has_exact_cfg = if req_cfg.is_empty() {
                false
            } else if req_cfg == "embedded" {
                true
            } else {
                sqlx::query_scalar::<_, i32>(
                    "SELECT 1 FROM configs WHERE game = $1 AND config_hash = $2",
                )
                .bind(game_id)
                .bind(req_cfg)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| format!("查询 configs 表失败: {e}"))?
                .is_some()
            };

            let (chosen_cfg_hash, config_inferred) = if has_exact_cfg {
                (req_cfg.to_string(), false)
            } else {
                (artifact_cfg_hash, true)
            };

            let params = json!({
                "buildSha": build_sha,
                "configHash": chosen_cfg_hash,
                "configInferred": config_inferred,
                "night": night,
            });

            let job_id: i64 = sqlx::query_scalar(
                "INSERT INTO replay_jobs (game, kind, params, status) \
                 VALUES ($1, 'locate', $2, 'queued') RETURNING id",
            )
            .bind(game_id)
            .bind(&params)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("创建 locate 回放任务失败: {e}"))?;

            sqlx::query(
                "INSERT INTO investigations \
                 (game, night_id, player_id, sim_version, job_id, conclusion) \
                 VALUES ($1, $2, $3, $4, $5, 'open') \
                 ON CONFLICT (game, night_id) DO NOTHING",
            )
            .bind(game_id)
            .bind(night.id)
            .bind(night.player_id)
            .bind(sim_version_i32)
            .bind(job_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("写入 investigations 失败: {e}"))?;

            stats.jobs_created += 1;
        } else {
            let reason = format!("无法精确回放：缺少版本 {} 的归档", night.sim_version);
            let div = json!({
                "unreplayable": true,
                "reason": reason,
            });
            sqlx::query(
                "INSERT INTO investigations \
                 (game, night_id, player_id, sim_version, job_id, divergence, conclusion, note) \
                 VALUES ($1, $2, $3, $4, NULL, $5, 'open', $6) \
                 ON CONFLICT (game, night_id) DO NOTHING",
            )
            .bind(game_id)
            .bind(night.id)
            .bind(night.player_id)
            .bind(sim_version_i32)
            .bind(&div)
            .bind(&reason)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("写入缺归档排查记录失败: {e}"))?;

            stats.unreplayable_created += 1;
        }

        sqlx::query(
            "INSERT INTO sync_cursors (game, stream, cursor) VALUES ($1, $2, $3) \
             ON CONFLICT (game, stream) DO UPDATE SET cursor = EXCLUDED.cursor",
        )
        .bind(game_id)
        .bind(STREAM_HASH_MISMATCH)
        .bind(&new_cursor)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("更新 sync_cursors 失败: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("提交排查同步事务失败: {e}"))?;

        stats.last_cursor = Some(new_cursor);
    }

    Ok(stats)
}

/// 轮询所有已配置游戏的哈希不一致夜晚与公司名变更记录。
pub async fn sync_all_games(
    pool: &PgPool,
    gm: &GmClient,
    manifest_cache: &ManifestCache,
    games: &BTreeMap<String, GameRuntimeConfig>,
) {
    for game_id in games.keys() {
        match sync_hash_mismatches_for_game(pool, gm, manifest_cache, game_id).await {
            Ok(stats) => {
                if stats.jobs_created > 0 || stats.unreplayable_created > 0 {
                    tracing::info!(
                        game = %game_id,
                        fetched = stats.fetched,
                        jobs_created = stats.jobs_created,
                        unreplayable_created = stats.unreplayable_created,
                        "哈希不一致夜晚同步完成"
                    );
                }
            }
            Err(err) => {
                tracing::warn!(game = %game_id, error = %err, "同步哈希不一致夜晚失败");
            }
        }

        match crate::moderation::sync_moderation_names_for_game(pool, gm, manifest_cache, game_id)
            .await
        {
            Ok(stats) => {
                if stats.inserted > 0 {
                    tracing::info!(
                        game = %game_id,
                        fetched = stats.fetched,
                        inserted = stats.inserted,
                        skipped_duplicate = stats.skipped_duplicate,
                        "公司名审核队列同步完成"
                    );
                }
            }
            Err(err) => {
                tracing::warn!(game = %game_id, error = %err, "同步公司名审核队列失败");
            }
        }

        match crate::events::sync_events_for_game(pool, gm, manifest_cache, game_id).await {
            Ok(stats) => {
                if stats.inserted > 0 {
                    tracing::info!(
                        game = %game_id,
                        fetched = stats.fetched,
                        inserted = stats.inserted,
                        skipped_duplicate = stats.skipped_duplicate,
                        pages = stats.pages,
                        last_cursor = ?stats.last_cursor,
                        "业务事件同步完成"
                    );
                }
            }
            Err(err) => {
                tracing::warn!(game = %game_id, error = %err, "同步业务事件失败");
            }
        }
    }
}

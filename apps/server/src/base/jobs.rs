//! 通用定时任务（规格 4.4）：剪枝命令历史和业务事件、把超过时限还没结算的局按
//! 「没有任何手动操作」结算、统计进行中的局数。周期循环由剧本启动（见
//! 剧本的 jobs 模块，它还会做通知类推送和赛季推进）。

use std::sync::Arc;

use serde_json::json;
use sqlx::PgPool;

use crate::base::error::ApiError;
use crate::base::game_server::GameServer;
use crate::base::runs::{replay, settle_one, RunRow};
use crate::base::save::lock_save;

/// 超过这个时长还在跑的局会被自动结算。
pub const STALE_AFTER_MS: i64 = 2 * 3600 * 1000;

/// 每次清理命令历史的最大行数，避免长事务。
const CMD_PRUNE_BATCH: i64 = 5_000;
/// 每次清理业务事件的最大行数，避免长事务。
const EVENTS_PRUNE_BATCH: i64 = 5_000;

/// 分批删除早于保留期（`retention_days` 天）的白天命令历史。返回本次删除的总行数。
pub async fn prune_cmd_log(pool: &PgPool, retention_days: i64, now: i64) -> Result<u64, ApiError> {
    let cutoff = now - retention_days * 86_400_000;
    let mut total = 0_u64;
    loop {
        let res = sqlx::query(
            "WITH doomed AS ( \
                 SELECT ctid FROM cmd_log \
                 WHERE created_at < to_timestamp(($1)::float8 / 1000.0) \
                 LIMIT $2 \
             ) \
             DELETE FROM cmd_log WHERE ctid IN (SELECT ctid FROM doomed)",
        )
        .bind(cutoff)
        .bind(CMD_PRUNE_BATCH)
        .execute(pool)
        .await?;
        let deleted = res.rows_affected();
        total += deleted;
        if deleted < CMD_PRUNE_BATCH as u64 {
            break;
        }
    }
    Ok(total)
}

/// 分批删除早于保留期（`retention_days` 天）的业务事件。返回本次删除的总行数。
pub async fn prune_game_events(
    pool: &PgPool,
    retention_days: i64,
    now: i64,
) -> Result<u64, ApiError> {
    let cutoff = now - retention_days * 86_400_000;
    let mut total = 0_u64;
    loop {
        let res = sqlx::query(
            "WITH doomed AS ( \
                 SELECT id FROM game_events \
                 WHERE at < to_timestamp(($1)::float8 / 1000.0) \
                 LIMIT $2 \
             ) \
             DELETE FROM game_events WHERE id IN (SELECT id FROM doomed)",
        )
        .bind(cutoff)
        .bind(EVENTS_PRUNE_BATCH)
        .execute(pool)
        .await?;
        let deleted = res.rows_affected();
        total += deleted;
        if deleted < EVENTS_PRUNE_BATCH as u64 {
            break;
        }
    }
    Ok(total)
}

/// 结算所有过期的局。返回结算了几局。
pub async fn expire_stale_nights(
    pool: &PgPool,
    srv: &Arc<dyn GameServer>,
    now: i64,
) -> Result<u64, ApiError> {
    let settled_players = expire_stale_nights_players(pool, srv, now).await?;
    Ok(settled_players.len() as u64)
}

/// 结算所有过期的局，返回被结算的玩家 id（调用方可以做通知类副作用）。
pub async fn expire_stale_nights_players(
    pool: &PgPool,
    srv: &Arc<dyn GameServer>,
    now: i64,
) -> Result<Vec<i64>, ApiError> {
    let cutoff = now - STALE_AFTER_MS;
    let game = srv.engine().id();
    let stale: Vec<(i64, i64)> = match sqlx::query_as(
        "SELECT id, player_id FROM runs \
         WHERE game = $2 AND status = 'running' AND started_at < to_timestamp(($1)::float8 / 1000.0)",
    )
    .bind(cutoff)
    .bind(game)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            crate::base::metrics::record_settle_failure(crate::base::metrics::SETTLE_PATH_EXPIRED);
            return Err(e.into());
        }
    };

    let mut settled_players = Vec::new();
    for (night_id, player_id) in stale {
        // 每一局单独处理：一局出错只记日志并跳过，不影响其他玩家（DS-30 审查）。
        match settle_stale_one(pool, srv, night_id, player_id, cutoff).await {
            Ok(true) => settled_players.push(player_id),
            Ok(false) => {}
            Err(e) => {
                if e.code == crate::base::error::Code::Internal {
                    crate::base::metrics::record_settle_failure(
                        crate::base::metrics::SETTLE_PATH_EXPIRED,
                    );
                }
                tracing::error!(night_id, player_id, code = ?e.code, "过期的局结算失败，已跳过");
            }
        }
    }
    Ok(settled_players)
}

/// 统计当前进行中的局数并写入 `nights_running` 指标。
pub async fn refresh_nights_running(pool: &PgPool) -> Result<i64, ApiError> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE status = 'running'")
        .fetch_one(pool)
        .await?;
    crate::base::metrics::set_nights_running(count);
    Ok(count)
}

/// 结算一局（过期）。返回 false 表示它在我们看见之后已被别的路径结算。
async fn settle_stale_one(
    pool: &PgPool,
    srv: &Arc<dyn GameServer>,
    night_id: i64,
    player_id: i64,
    cutoff: i64,
) -> Result<bool, ApiError> {
    // 和手动结算一样：先在事务外重跑（快照和种子开局后不再改），再加锁确认还没被结算、写入。
    let row: Option<(i64, serde_json::Value)> = sqlx::query_as(
        "SELECT seed, start_snapshot FROM runs WHERE id = $1 AND status = 'running'",
    )
    .bind(night_id)
    .fetch_optional(pool)
    .await?;
    let Some((seed, snapshot)) = row else {
        return Ok(false);
    };
    let run_row = RunRow {
        id: night_id,
        player_id,
        game: srv.engine().id().to_string(),
        seed,
        snapshot,
    };
    let input = json!({});
    let run = replay(Arc::clone(srv), &run_row, &input).await?;

    let mut tx = pool.begin().await?;
    // 同样先存档再那一局，与手动结算的加锁顺序一致。
    let mut save = lock_save(&mut tx, player_id, srv.engine().id()).await?;
    let still: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM runs \
         WHERE id = $1 AND status = 'running' \
           AND started_at < to_timestamp(($2)::float8 / 1000.0) FOR UPDATE",
    )
    .bind(night_id)
    .bind(cutoff)
    .fetch_optional(&mut *tx)
    .await?;
    if still.is_none() {
        tx.rollback().await?;
        return Ok(false);
    }
    settle_one(
        &mut tx,
        &mut save,
        &run_row,
        srv.as_ref(),
        run,
        &input,
        None,
        None,
        "expired",
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

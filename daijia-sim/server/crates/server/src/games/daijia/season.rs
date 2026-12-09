//! 按周运行的赛季调度（规格 3.4、DS-55）：
//! - 周日 22:00 CST 进入休赛期：冻结挑战、结算占领分钟、发前 3 名称号与 7 天车费 +5%、前 10 名 2 张出车令、合并/调整片区；
//! - 周一 00:00 CST 清空所有地盘并开启新赛季；
//! - 所有步骤通过 `seasons` 表的 `settled_at` / `merged_at` / `cleared_at` 持久化，进程重启后自动补做错过的步骤。

use std::collections::BTreeMap;

use sqlx::PgPool;

use crate::games::daijia::district::assign::rebalance_between_seasons;
use crate::games::daijia::district::challenge::ensure_current_season;
use crate::base::error::ApiError;
use crate::games::daijia::GAME_ID;

const SEVEN_DAYS_MS: i64 = 7 * 86_400 * 1000;

struct SeasonRow {
    id: i64,
    starts_at_ms: i64,
    offseason_at_ms: i64,
    ends_at_ms: i64,
    status: String,
    settled_at_set: bool,
    merged_at_set: bool,
    cleared_at_set: bool,
}

/// 推进赛季状态机（时钟由调用方注入，便于测试和重启补做）。
pub async fn advance_season(pool: &PgPool, now_ms: i64) -> Result<(), ApiError> {
    // 保证至少有一个当前周的赛季行。
    {
        let mut tx = pool.begin().await?;
        ensure_current_season(&mut tx, now_ms).await?;
        tx.commit().await?;
    }

    type SeasonTuple = (i64, i64, i64, i64, String, bool, bool, bool);
    let rows: Vec<SeasonTuple> = sqlx::query_as(
        "SELECT id,
                (extract(epoch from starts_at) * 1000)::bigint,
                (extract(epoch from offseason_at) * 1000)::bigint,
                (extract(epoch from ends_at) * 1000)::bigint,
                status,
                settled_at IS NOT NULL,
                merged_at IS NOT NULL,
                cleared_at IS NOT NULL
         FROM seasons
         WHERE status <> 'finished'
         ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    for row in rows {
        let s = SeasonRow {
            id: row.0,
            starts_at_ms: row.1,
            offseason_at_ms: row.2,
            ends_at_ms: row.3,
            status: row.4,
            settled_at_set: row.5,
            merged_at_set: row.6,
            cleared_at_set: row.7,
        };

        if now_ms >= s.offseason_at_ms && s.status == "active" {
            sqlx::query("UPDATE seasons SET status = 'offseason' WHERE id = $1 AND status = 'active'")
                .bind(s.id)
                .execute(pool)
                .await?;
        }

        if now_ms >= s.offseason_at_ms && !s.settled_at_set {
            settle_and_reward(pool, s.id, s.offseason_at_ms, now_ms).await?;
        }

        if now_ms >= s.offseason_at_ms && !s.merged_at_set {
            let mut tx = pool.begin().await?;
            let already: bool = sqlx::query_scalar(
                "SELECT merged_at IS NOT NULL FROM seasons WHERE id = $1 FOR UPDATE",
            )
            .bind(s.id)
            .fetch_one(&mut *tx)
            .await?;
            if !already {
                rebalance_between_seasons(&mut tx, s.starts_at_ms, s.offseason_at_ms).await?;
                sqlx::query(
                    "UPDATE seasons SET merged_at = to_timestamp(($2)::float8 / 1000.0) WHERE id = $1",
                )
                .bind(s.id)
                .bind(now_ms)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
        }

        if now_ms >= s.ends_at_ms && !s.cleared_at_set {
            let mut tx = pool.begin().await?;
            let already: bool = sqlx::query_scalar(
                "SELECT cleared_at IS NOT NULL FROM seasons WHERE id = $1 FOR UPDATE",
            )
            .bind(s.id)
            .fetch_one(&mut *tx)
            .await?;
            if !already {
                sqlx::query("UPDATE turfs SET owner_id = NULL, claimed_at = NULL, shield_until = NULL")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "UPDATE seasons
                     SET cleared_at = to_timestamp(($2)::float8 / 1000.0), status = 'finished'
                     WHERE id = $1",
                )
                .bind(s.id)
                .bind(now_ms)
                .execute(&mut *tx)
                .await?;
                ensure_current_season(&mut tx, now_ms).await?;
            }
            tx.commit().await?;
        }
    }

    Ok(())
}

async fn settle_and_reward(
    pool: &PgPool,
    season_id: i64,
    offseason_at_ms: i64,
    now_ms: i64,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let already: bool =
        sqlx::query_scalar("SELECT settled_at IS NOT NULL FROM seasons WHERE id = $1 FOR UPDATE")
            .bind(season_id)
            .fetch_one(&mut *tx)
            .await?;
    if already {
        tx.commit().await?;
        return Ok(());
    }

    // 1. 结算当前所有仍在占领中的商圈分钟数（截止到休赛期开始时刻）。
    let active_turfs: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT district_id, owner_id, (extract(epoch from claimed_at) * 1000)::bigint
         FROM turfs
         WHERE owner_id IS NOT NULL AND claimed_at IS NOT NULL",
    )
    .fetch_all(&mut *tx)
    .await?;

    for (district_id, owner_id, claimed_at_ms) in active_turfs {
        let mins = ((offseason_at_ms - claimed_at_ms).max(0)) / 60_000;
        if mins > 0 {
            sqlx::query(
                "INSERT INTO season_scores (season_id, district_id, player_id, minutes)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (season_id, player_id)
                 DO UPDATE SET minutes = season_scores.minutes + EXCLUDED.minutes,
                               district_id = EXCLUDED.district_id",
            )
            .bind(season_id)
            .bind(district_id)
            .bind(owner_id)
            .bind(mins)
            .execute(&mut *tx)
            .await?;
        }
    }

    // 2. 按片区排名发放奖励：前 3 名称号 + 7 天 +5%，前 10 名 2 张出车令（可超上限）。
    let scores: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT district_id, player_id, minutes
         FROM season_scores
         WHERE season_id = $1 AND minutes > 0
         ORDER BY district_id ASC, minutes DESC, player_id ASC",
    )
    .bind(season_id)
    .fetch_all(&mut *tx)
    .await?;

    let mut by_district: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (did, pid, _) in scores {
        by_district.entry(did).or_default().push(pid);
    }

    let boost_until_ms = offseason_at_ms + SEVEN_DAYS_MS;
    for (_did, ranked) in by_district {
        for (idx, pid) in ranked.into_iter().enumerate() {
            if idx < 3 {
                let title = match idx {
                    0 => "赛季冠军",
                    1 => "赛季亚军",
                    _ => "赛季季军",
                };
                sqlx::query(
                    "UPDATE players
                     SET season_title = $2,
                         season_boost_until = to_timestamp(($3)::float8 / 1000.0)
                     WHERE id = $1",
                )
                .bind(pid)
                .bind(title)
                .bind(boost_until_ms)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO ledger (player_id, game, amount, kind) VALUES ($1, $2, 0, 'season_reward')",
                )
                .bind(pid)
                .bind(GAME_ID)
                .execute(&mut *tx)
                .await?;
            }
            if idx < 10 {
                sqlx::query("UPDATE saves SET tokens = tokens + 2 WHERE player_id = $1 AND game = $2")
                    .bind(pid)
                    .bind(GAME_ID)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }

    sqlx::query("UPDATE seasons SET settled_at = to_timestamp(($2)::float8 / 1000.0) WHERE id = $1")
        .bind(season_id)
        .bind(now_ms)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

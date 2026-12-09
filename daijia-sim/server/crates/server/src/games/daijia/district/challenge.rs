//! 商圈挑战核心逻辑（规格 3.2、3.3、DS-51、DS-113）。
//!
//! 战力与胜负判定统一调用 `daijia::power::{state_power, challenge_wins}`，服务器只生成随机种子并写入 `challenges.seed`。
//! 加锁顺序固定为：`turfs (district_id, slot) FOR UPDATE` -> `saves (attacker_id) FOR UPDATE`，
//! 保证并发挑战同一商圈时严格串行且不会产生死锁。

use rand::RngCore;
use serde::Serialize;
use serde_json::{json, Value};
use daijia::power::{challenge_wins, state_power};
use daijia::State;
use simcore::Rng;
use sqlx::{PgConnection, PgPool};

use crate::games::daijia::district::model::{turf_name, MAX_TURFS_PER_PLAYER, TURF_COUNT};
use crate::games::daijia::GAME_ID;
use crate::base::error::{ApiError, Code};
use crate::games::daijia::refill::{refill, token_rule};
use crate::games::daijia::save_ext::{lock_full, save_back_full};
use crate::base::ws::WsHub;

/// 易主后的保护期：2 小时（毫秒）。
pub const SHIELD_MS: i64 = 2 * 3_600_000;
/// 挑战失败后的冷却期：1 小时（毫秒）。
pub const COOLDOWN_MS: i64 = 3_600_000;

/// 判断给定 Unix 毫秒时间戳是否处于北京时间周日 22:00–24:00 休赛期（规格 3.4）。
pub fn is_offseason_beijing(now_ms: i64) -> bool {
    let bj_sec = now_ms.div_euclid(1000) + 8 * 3600;
    let day = bj_sec.div_euclid(86_400);
    // 1970-01-01 是星期四（索引 3，0=周一 .. 6=周日）。
    let dow = (day + 3).rem_euclid(7);
    let sec_of_day = bj_sec.rem_euclid(86_400);
    dow == 6 && sec_of_day >= 22 * 3600
}

/// 计算当前周（北京时间周一 00:00 起）的 `(week_key, starts_at_ms, offseason_at_ms, ends_at_ms)`。
pub fn current_week_bounds(now_ms: i64) -> (String, i64, i64, i64) {
    let bj_sec = now_ms.div_euclid(1000) + 8 * 3600;
    let day = bj_sec.div_euclid(86_400);
    let dow = (day + 3).rem_euclid(7);
    let monday_bj_day = day - dow;
    let monday_utc_sec = monday_bj_day * 86_400 - 8 * 3600;
    let starts_at_ms = monday_utc_sec * 1000;
    let offseason_at_ms = starts_at_ms + (6 * 86_400 + 22 * 3600) * 1000;
    let ends_at_ms = starts_at_ms + 7 * 86_400 * 1000;
    let week_key = format!("W{}", monday_bj_day / 7);
    (week_key, starts_at_ms, offseason_at_ms, ends_at_ms)
}

/// 确保当前周对应的 `seasons` 记录存在，返回 `(season_id, status)`。
pub async fn ensure_current_season(
    conn: &mut PgConnection,
    now_ms: i64,
) -> Result<(i64, String), ApiError> {
    let (week_key, starts_ms, off_ms, ends_ms) = current_week_bounds(now_ms);
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, status FROM seasons WHERE week_key = $1")
            .bind(&week_key)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(found) = row {
        return Ok(found);
    }

    let (id, status): (i64, String) = sqlx::query_as(
        "INSERT INTO seasons (week_key, starts_at, offseason_at, ends_at)
         VALUES (
             $1,
             to_timestamp(($2)::float8 / 1000.0),
             to_timestamp(($3)::float8 / 1000.0),
             to_timestamp(($4)::float8 / 1000.0)
         )
         ON CONFLICT (week_key) DO UPDATE SET week_key = EXCLUDED.week_key
         RETURNING id, status",
    )
    .bind(&week_key)
    .bind(starts_ms)
    .bind(off_ms)
    .bind(ends_ms)
    .fetch_one(&mut *conn)
    .await?;
    Ok((id, status))
}

fn parse_save_state(data: &Value) -> Result<State, ApiError> {
    let mut st = serde_json::from_value::<State>(data.clone())
        .map_err(|e| ApiError::internal(format!("存档反序列化失败：{e}")))?;
    st.migrate_legacy();
    Ok(st)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChallengeOutcome {
    pub won: bool,
    pub slot: i16,
    pub slot_name: &'static str,
    pub tokens: i32,
    pub shield_until: Option<i64>,
    pub attacker_power: u64,
    pub defender_power: u64,
    pub seed: u32,
}

/// 执行一次商圈挑战；测试可注入 `now_ms` 和随机种子 `seed_override`。
pub async fn execute_challenge(
    pool: &PgPool,
    ws: &WsHub,
    attacker_id: i64,
    slot: i16,
    now_ms: i64,
    seed_override: Option<u32>,
) -> Result<ChallengeOutcome, ApiError> {
    if !(0..TURF_COUNT as i16).contains(&slot) {
        return Err(ApiError::new(Code::BadBody));
    }

    if is_offseason_beijing(now_ms) {
        return Err(ApiError::new(Code::Offseason));
    }

    let mut tx = pool.begin().await?;

    let (season_id, season_status) = ensure_current_season(&mut tx, now_ms).await?;
    if season_status != "active" {
        return Err(ApiError::new(Code::Offseason));
    }

    let (district_id, attacker_name): (Option<i64>, Option<String>) =
        sqlx::query_as("SELECT district_id, company_name FROM players WHERE id = $1")
            .bind(attacker_id)
            .fetch_one(&mut *tx)
            .await?;
    let district_id = district_id.ok_or_else(|| ApiError::new(Code::NotFound))?;
    let attacker_display = attacker_name.unwrap_or_else(|| "无名车队".to_string());

    // 先锁商圈行：并发挑战同一商圈时严格串行，保护期内直接拒绝且不扣出车令。
    let turf: (Option<i64>, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT owner_id,
                (extract(epoch from claimed_at) * 1000)::bigint,
                (extract(epoch from shield_until) * 1000)::bigint
         FROM turfs
         WHERE district_id = $1 AND slot = $2
         FOR UPDATE",
    )
    .bind(district_id)
    .bind(slot)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::new(Code::NotFound))?;

    let (defender_id, claimed_at_ms, shield_until_ms) = turf;
    if let Some(until) = shield_until_ms {
        if until > now_ms {
            return Err(ApiError::new(Code::Shielded).with("shieldUntil", until));
        }
    }
    if defender_id == Some(attacker_id) {
        return Err(ApiError::new(Code::BadBody));
    }

    // 校验每人最多占领 3 个商圈。
    let owned_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM turfs WHERE district_id = $1 AND owner_id = $2",
    )
    .bind(district_id)
    .bind(attacker_id)
    .fetch_one(&mut *tx)
    .await?;
    if owned_count >= MAX_TURFS_PER_PLAYER {
        return Err(ApiError::new(Code::MaxTurfs));
    }

    // 校验失败冷却（1 小时内不能再挑战同一个商圈）。
    let cooldown_cutoff = now_ms - COOLDOWN_MS;
    let in_cooldown: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM challenges
         WHERE attacker_id = $1 AND district_id = $2 AND slot = $3
           AND NOT won
           AND created_at > to_timestamp(($4)::float8 / 1000.0)
         LIMIT 1",
    )
    .bind(attacker_id)
    .bind(district_id)
    .bind(slot)
    .bind(cooldown_cutoff)
    .fetch_optional(&mut *tx)
    .await?;
    if in_cooldown.is_some() {
        return Err(ApiError::new(Code::Cooldown));
    }

    // 锁攻击方存档：补充并消耗 1 张出车令。
    let mut attacker_save = lock_full(&mut tx, attacker_id).await?;
    let (token_interval, token_cap) = token_rule();
    let (tokens, tokens_at) = refill(
        attacker_save.ext.tokens,
        attacker_save.ext.tokens_at_ms,
        now_ms,
        token_interval,
        token_cap,
    );
    if tokens < 1 {
        return Err(ApiError::new(Code::NoTokens));
    }
    attacker_save.ext.tokens = tokens - 1;
    attacker_save.ext.tokens_at_ms = tokens_at;
    save_back_full(&mut tx, &attacker_save, false).await?;

    let attacker_state = parse_save_state(&attacker_save.data)?;
    let attacker_power = state_power(&attacker_state);
    let seed = seed_override.unwrap_or_else(|| rand::thread_rng().next_u32());

    let (defender_power, defender_name, won) = if let Some(def_id) = defender_id {
        let (def_data, def_name): (Value, Option<String>) = sqlx::query_as(
            "SELECT s.data, p.company_name
             FROM saves s
             JOIN players p ON p.id = s.player_id
             WHERE s.player_id = $1 AND s.game = $2",
        )
        .bind(def_id)
        .bind(GAME_ID)
        .fetch_one(&mut *tx)
        .await?;
        let def_state = parse_save_state(&def_data)?;
        let def_power = state_power(&def_state);
        let mut rng = Rng::new(seed);
        (def_power, def_name, challenge_wins(attacker_power, def_power, &mut rng))
    } else {
        (0, None, true)
    };

    let new_shield_ms = if won {
        // 易主时结算前任地盘主的占领分钟数。
        if let (Some(def_id), Some(claimed_ms)) = (defender_id, claimed_at_ms) {
            let mins = ((now_ms - claimed_ms).max(0)) / 60_000;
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
                .bind(def_id)
                .bind(mins)
                .execute(&mut *tx)
                .await?;
            }
        }

        let until = now_ms + SHIELD_MS;
        sqlx::query(
            "UPDATE turfs
             SET owner_id = $3,
                 claimed_at = to_timestamp(($4)::float8 / 1000.0),
                 shield_until = to_timestamp(($5)::float8 / 1000.0)
             WHERE district_id = $1 AND slot = $2",
        )
        .bind(district_id)
        .bind(slot)
        .bind(attacker_id)
        .bind(now_ms)
        .bind(until)
        .execute(&mut *tx)
        .await?;
        Some(until)
    } else {
        shield_until_ms
    };

    sqlx::query(
        "INSERT INTO challenges
            (district_id, slot, attacker_id, defender_id, attacker_power, defender_power, won, seed, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, to_timestamp(($9)::float8 / 1000.0))",
    )
    .bind(district_id)
    .bind(slot)
    .bind(attacker_id)
    .bind(defender_id)
    .bind(i64::try_from(attacker_power).unwrap_or(i64::MAX))
    .bind(i64::try_from(defender_power).unwrap_or(i64::MAX))
    .bind(won)
    .bind(i64::from(seed))
    .bind(now_ms)
    .execute(&mut *tx)
    .await?;

    if let Some(def_id) = defender_id {
        sqlx::query(
            "INSERT INTO reports
                (player_id, district_id, slot, attacker_id, attacker_name, won, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, to_timestamp(($7)::float8 / 1000.0))",
        )
        .bind(def_id)
        .bind(district_id)
        .bind(slot)
        .bind(attacker_id)
        .bind(&attacker_display)
        .bind(won)
        .bind(now_ms)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    // 事务提交后再推送 WS 事件，避免客户端看到未提交或已回滚的状态。
    if won {
        ws.broadcast_group(
            district_id,
            &json!({
                "t": "turf.changed",
                "slot": slot,
                "owner": attacker_display,
                "ownerId": attacker_id,
                "prevOwner": defender_name,
                "prevOwnerId": defender_id,
                "shieldUntil": new_shield_ms,
            }),
        );
    }
    if let Some(def_id) = defender_id {
        ws.send_to_player(
            def_id,
            &json!({
                "t": "turf.attacked",
                "slot": slot,
                "attacker": attacker_display,
                "attackerId": attacker_id,
                "won": won,
            }),
        );
    }

    Ok(ChallengeOutcome {
        won,
        slot,
        slot_name: turf_name(slot),
        tokens: attacker_save.ext.tokens,
        shield_until: new_shield_ms,
        attacker_power,
        defender_power,
        seed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offseason_window_is_sunday_22_to_24_beijing() {
        // 1970-01-05 00:00:00 CST = 1970-01-04 16:00:00 UTC = 316800s
        let monday_cst_ms = 316_800 * 1000;
        assert!(!is_offseason_beijing(monday_cst_ms));
        let sun_2159_ms = monday_cst_ms + (6 * 86_400 + 21 * 3600 + 59 * 60) * 1000;
        let sun_2200_ms = monday_cst_ms + (6 * 86_400 + 22 * 3600) * 1000;
        let next_mon_0000_ms = monday_cst_ms + 7 * 86_400 * 1000;
        assert!(!is_offseason_beijing(sun_2159_ms));
        assert!(is_offseason_beijing(sun_2200_ms));
        assert!(!is_offseason_beijing(next_mon_0000_ms));
    }
}

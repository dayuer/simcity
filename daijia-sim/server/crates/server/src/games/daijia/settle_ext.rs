//! 代驾专有的结算尾巴（原 settle.rs 的剧本部分）：累计净赚进存档、
//! 给非本人的地盘主写入 2% 地盘费流水（系统出钱，不扣跑夜玩家收入）。

use serde_json::Value;
use sqlx::PgConnection;

use crate::base::error::ApiError;
use crate::base::runs::RunRow;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::save_ext::{load_ext, write_ext, SaveExt};
use simcore::RunOutcome;

/// 结算的净赚（负数不计入）加进累计净赚（身家榜），写回代驾专有的列。
pub async fn add_cumulative_earned(
    conn: &mut PgConnection,
    player_id: i64,
    outcome: &RunOutcome,
) -> Result<(), ApiError> {
    let net = outcome.result["net"].as_i64().unwrap_or(0);
    if net <= 0 {
        return Ok(());
    }
    let mut ext: SaveExt = load_ext(conn, player_id).await?;
    ext.cumulative_earned += net;
    write_ext(conn, player_id, &ext).await?;
    Ok(())
}

/// 按快照里冻结的商圈归属，给非本人的地盘主写入 2% 地盘费流水（系统出钱，不扣跑夜玩家收入）。
pub async fn settle_turf_owner_fees(
    conn: &mut PgConnection,
    run: &RunRow,
    result: &Value,
) -> Result<(), ApiError> {
    let Some(owners) = run.snapshot.get("turfOwners").and_then(Value::as_array) else {
        return Ok(());
    };
    let Some(fares) = result.get("slotFares").and_then(Value::as_array) else {
        return Ok(());
    };
    let mut by_owner = std::collections::BTreeMap::<i64, i64>::new();
    for (slot, fare_val) in fares.iter().enumerate() {
        let fare = fare_val.as_i64().unwrap_or(0);
        if fare <= 0 {
            continue;
        }
        let Some(owner_id) = owners.get(slot).and_then(Value::as_i64) else {
            continue;
        };
        if owner_id == run.player_id {
            continue;
        }
        let fee = fare * 2 / 100;
        if fee > 0 {
            *by_owner.entry(owner_id).or_insert(0) += fee;
        }
    }
    for (owner_id, amount) in by_owner {
        sqlx::query(
            "INSERT INTO ledger (player_id, game, amount, kind, run_id) \
             SELECT $1, $2, $3, 'turf_fee', $4 WHERE EXISTS (SELECT 1 FROM players WHERE id = $1)",
        )
        .bind(owner_id)
        .bind(GAME_ID)
        .bind(amount)
        .bind(run.id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

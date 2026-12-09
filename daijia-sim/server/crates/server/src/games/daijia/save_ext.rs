//! 代驾专有的存档列：夜晚储备、出车令、累计净赚（规格 §5.3：留在 `saves` 表，不拆列）。
//! 底座的 [`crate::base::save`] 只读写 `data` 和 `version`；这三组列由这里用 SQL 读写
//! （同一个事务、同一把行锁）。

use serde_json::Value;
use sqlx::PgConnection;

use crate::base::error::ApiError;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::refill::{
    next_refill_at, refill, refill_charges, token_rule, ChargeRule, Charges,
};

/// 存档行里代驾专有的列。
#[derive(Debug, Clone, Default)]
pub struct SaveExt {
    pub cumulative_earned: i64,
    pub charges: i32,
    pub charges_at_ms: i64,
    /// 当天自动补充计数属于北京时间哪一天。
    pub charges_day: i32,
    /// 那一天已经自动补了几晚（每日上限见 `refill.charge_daily_max`）。
    pub charges_refilled: i32,
    pub tokens: i32,
    pub tokens_at_ms: i64,
}

/// 只读代驾专有的列（存档行已被 [`crate::base::save::lock_save`] 锁住时用）。
pub async fn load_ext(conn: &mut PgConnection, player_id: i64) -> Result<SaveExt, ApiError> {
    let row: (i64, i32, i64, i32, i64, i32, i32) = sqlx::query_as(
        "SELECT cumulative_earned, charges, \
                (extract(epoch from charges_at) * 1000)::bigint, \
                tokens, (extract(epoch from tokens_at) * 1000)::bigint, \
                charges_day, charges_refilled \
         FROM saves WHERE player_id = $1 AND game = $2",
    )
    .bind(player_id)
    .bind(GAME_ID)
    .fetch_one(&mut *conn)
    .await?;
    Ok(SaveExt {
        cumulative_earned: row.0,
        charges: row.1,
        charges_at_ms: row.2,
        charges_day: row.5,
        charges_refilled: row.6,
        tokens: row.3,
        tokens_at_ms: row.4,
    })
}

/// 完整存档行：底座的三列加代驾专有的列。代驾侧的流程用这个。
#[derive(Debug, Clone)]
pub struct FullSave {
    pub base: crate::base::save::SaveRow,
    pub ext: SaveExt,
}

impl std::ops::Deref for FullSave {
    type Target = crate::base::save::SaveRow;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl std::ops::DerefMut for FullSave {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

/// 读取并锁住完整存档行（SELECT ... FOR UPDATE）。调用方必须在事务里。
pub async fn lock_full(conn: &mut PgConnection, player_id: i64) -> Result<FullSave, ApiError> {
    let row: (Value, i64, i64, i32, i64, i32, i64, i32, i32) = sqlx::query_as(
        "SELECT data, version, cumulative_earned, charges, \
                (extract(epoch from charges_at) * 1000)::bigint, \
                tokens, (extract(epoch from tokens_at) * 1000)::bigint, \
                charges_day, charges_refilled \
         FROM saves WHERE player_id = $1 AND game = $2 FOR UPDATE",
    )
    .bind(player_id)
    .bind(GAME_ID)
    .fetch_one(&mut *conn)
    .await?;
    Ok(FullSave {
        base: crate::base::save::SaveRow {
            player_id,
            game: GAME_ID.to_string(),
            data: row.0,
            version: row.1,
        },
        ext: SaveExt {
            cumulative_earned: row.2,
            charges: row.3,
            charges_at_ms: row.4,
            charges_day: row.7,
            charges_refilled: row.8,
            tokens: row.5,
            tokens_at_ms: row.6,
        },
    })
}

/// 写回完整存档。`data_changed` 为真时版本号加一（存档内容变了，客户端要据此刷新）。
/// 只补充储备和出车令时不加版本号，避免每小时让客户端的命令 409。
pub async fn save_back_full(
    conn: &mut PgConnection,
    row: &FullSave,
    data_changed: bool,
) -> Result<i64, ApiError> {
    let new_version = if data_changed {
        row.version + 1
    } else {
        row.version
    };
    let affected = sqlx::query(
        "UPDATE saves SET data = $2, version = $3, cumulative_earned = $4, \
             charges = $5, charges_at = to_timestamp(($6)::float8 / 1000.0), \
             tokens = $7, tokens_at = to_timestamp(($8)::float8 / 1000.0), \
             charges_day = $11, charges_refilled = $12, updated_at = now() \
         WHERE player_id = $1 AND game = $10 AND version = $9",
    )
    .bind(row.player_id)
    .bind(&row.data)
    .bind(new_version)
    .bind(row.ext.cumulative_earned)
    .bind(row.ext.charges)
    .bind(row.ext.charges_at_ms)
    .bind(row.ext.tokens)
    .bind(row.ext.tokens_at_ms)
    .bind(row.version)
    .bind(&row.game)
    .bind(row.ext.charges_day)
    .bind(row.ext.charges_refilled)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if affected != 1 {
        // 行锁下不应发生；发生就是内部错误，不向客户端暴露细节。
        crate::base::metrics::record_save_conflict();
        return Err(ApiError::internal("存档版本在行锁下不一致"));
    }
    Ok(new_version)
}

/// 只写回代驾专有的列（不动 data 和版本号）。底座写回 [`crate::base::save::save_back`]
/// 之后，剧本在同一个事务里调用它。
pub async fn write_ext(conn: &mut PgConnection, player_id: i64, ext: &SaveExt) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE saves SET cumulative_earned = $2, \
             charges = $3, charges_at = to_timestamp(($4)::float8 / 1000.0), \
             tokens = $5, tokens_at = to_timestamp(($6)::float8 / 1000.0), \
             charges_day = $8, charges_refilled = $9 \
         WHERE player_id = $1 AND game = $7",
    )
    .bind(player_id)
    .bind(ext.cumulative_earned)
    .bind(ext.charges)
    .bind(ext.charges_at_ms)
    .bind(ext.tokens)
    .bind(ext.tokens_at_ms)
    .bind(GAME_ID)
    .bind(ext.charges_day)
    .bind(ext.charges_refilled)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// 把流水账里待入账的钱并入存档（规格 2.3：夜与夜之间入账）。返回是否改动了存档内容。
/// 调用方要先确认没有夜晚在跑。`state` 就地修改（钱进现金）。
/// `migrate_center`（调度中心退款，rw-spec 2026-11-20 §10）只进现金、不进累计净赚，
/// 不抬身家榜和公司等级。
pub async fn apply_pending_ledger(
    conn: &mut PgConnection,
    player_id: i64,
    ext: &mut SaveExt,
    state: &mut Value,
    now_ms: i64,
) -> Result<bool, ApiError> {
    let rows: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT id, amount, kind FROM ledger WHERE player_id = $1 AND applied_at IS NULL \
         ORDER BY id FOR UPDATE",
    )
    .bind(player_id)
    .fetch_all(&mut *conn)
    .await?;
    if rows.is_empty() {
        return Ok(false);
    }
    let mut total: i64 = 0;
    let mut earned: i64 = 0;
    for (_, amount, kind) in &rows {
        total += *amount;
        if kind != "migrate_center" {
            earned += *amount;
        }
    }
    let ids: Vec<i64> = rows.iter().map(|(id, _, _)| *id).collect();
    sqlx::query(
        "UPDATE ledger SET applied_at = to_timestamp(($2)::float8 / 1000.0) WHERE id = ANY($1)",
    )
    .bind(&ids)
    .bind(now_ms)
    .execute(&mut *conn)
    .await?;

    if !state.is_object() {
        *state = Value::Object(serde_json::Map::new());
    }
    let has_state = state.get("day").is_some();
    if has_state {
        if let Ok(mut st) = serde_json::from_value::<daijia::types::State>(state.clone()) {
            st.record_day_cash(daijia::ledger::CashCat::TurfReward, total);
            if let Ok(val) = serde_json::to_value(&st) {
                *state = val;
            }
        } else {
            let obj = state.as_object_mut().expect("上面已确保是对象");
            let cash = obj.get("cash").and_then(Value::as_i64).unwrap_or(0);
            obj.insert("cash".to_string(), Value::from(cash + total));
        }
    } else {
        // 极简局部 JSON 测试夹具兜底
        let obj = state.as_object_mut().expect("上面已确保是对象");
        let cash = obj.get("cash").and_then(Value::as_i64).unwrap_or(0);
        obj.insert("cash".to_string(), Value::from(cash + total));
    }
    if earned > 0 {
        ext.cumulative_earned += earned;
    }
    Ok(true)
}

impl SaveExt {
    fn charges_clock(&self) -> Charges {
        Charges {
            value: self.charges,
            at_ms: self.charges_at_ms,
            day: self.charges_day,
            refilled: self.charges_refilled,
        }
    }

    /// 下一次自动补一晚储备的时刻；已满为 None，当天额度用完时是第二天 0 点后一个间隔。
    pub fn next_charge_at(&self) -> Option<i64> {
        crate::games::daijia::refill::next_charge_at(self.charges_clock(), ChargeRule::current())
    }

    /// 下一次补一张出车令的时刻；已满为 None。
    pub fn next_token_at(&self) -> Option<i64> {
        let (interval_ms, cap) = token_rule();
        next_refill_at(self.tokens, self.tokens_at_ms, cap, interval_ms)
    }
}

/// 按时间补充储备和出车令（纯内存，调用方负责写回）。储备有每日上限，见 [`refill_charges`]。
pub fn refill_save(ext: &mut SaveExt, now_ms: i64) {
    let c = refill_charges(ext.charges_clock(), now_ms, ChargeRule::current());
    ext.charges = c.value;
    ext.charges_at_ms = c.at_ms;
    ext.charges_day = c.day;
    ext.charges_refilled = c.refilled;
    let (interval_ms, cap) = token_rule();
    let (tokens, tokens_at) = refill(ext.tokens, ext.tokens_at_ms, now_ms, interval_ms, cap);
    ext.tokens = tokens;
    ext.tokens_at_ms = tokens_at;
}

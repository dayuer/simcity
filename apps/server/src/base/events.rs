//! 业务事件表（`game_events`）写入：在产生事件的同一数据库事务内插入，保证原子性。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;

use crate::base::error::ApiError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
/// 事件里的 `ch` 一律是从 1 数的章号（见 [`state_day_ch`]）：开局、这一晚所在的章、刚过完的章。
pub enum GameEvent {
    #[serde(rename_all = "camelCase")]
    RunStarted { day: u32, ch: u32 },
    #[serde(rename_all = "camelCase")]
    NightSettled {
        night_id: i64,
        status: String,
        day: u32,
        ch: u32,
        net: i64,
        bankrupt: bool,
    },
    #[serde(rename_all = "camelCase")]
    ChapterCompleted { ch: u32, day: u32 },
    #[serde(rename_all = "camelCase")]
    RunReset { day: u32, ch: u32 },
    AdClaimed,
}

/// 从存档 JSON 中读取 `(day, 章号)`。章号从 1 数（存档 `ch` 从 0 数，这里 +1），
/// 和 GM 清单 `chapters[].n`、中台关卡漏斗用的是同一套；通关后自由经营是「章数 + 1」。
/// 精简测试夹具缺少字段时 day 回落为 0、章号回落为 1。
pub fn state_day_ch(state: &Value) -> (u32, u32) {
    let day = state.get("day").and_then(Value::as_u64).unwrap_or(0) as u32;
    let ch = state.get("ch").and_then(Value::as_u64).unwrap_or(0) as u32 + 1;
    (day, ch)
}

/// 在调用方当前数据库事务内记录一条业务事件。
pub async fn record(
    conn: &mut PgConnection,
    player_id: i64,
    event: &GameEvent,
) -> Result<(), ApiError> {
    let mut val = serde_json::to_value(event).map_err(ApiError::internal)?;
    let obj = val
        .as_object_mut()
        .ok_or_else(|| ApiError::internal("事件序列化结果必须是对象"))?;
    let kind = obj
        .remove("kind")
        .and_then(|v| v.as_str().map(str::to_string))
        .ok_or_else(|| ApiError::internal("事件缺少 kind 字段"))?;
    sqlx::query("INSERT INTO game_events (player_id, kind, data) VALUES ($1, $2, $3)")
        .bind(player_id)
        .bind(&kind)
        .bind(&val)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

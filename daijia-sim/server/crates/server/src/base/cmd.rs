//! `/api/{game}/cmd`：白天的经营命令（roadmap §2.1、规格 2.6、4.4）。
//!
//! 幂等：同一 cmdId 在 24 小时内重发，返回第一次的响应，不再执行（包括被拒绝的命令）。
//! 版本：baseVersion 与存档不符返回 409 并附最新存档。夜里（有夜晚在跑）返回 409。
//! 流程在存档行锁内完成，所以并发的同一玩家命令是串行的。

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::AppState;
use crate::base::error::{json_rejection, ApiError, Code};
use crate::base::save::{lock_save, save_back};
use crate::base::session::Session;

/// 命令响应。`state` 由剧本解释（底座只透传）；给前端的强类型声明在
/// 给前端的强类型声明在剧本侧的 wire 模块（导出文件名不变，仍是 CmdResp.ts）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdResp {
    pub version: i64,
    pub state: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdBody {
    pub cmd_id: String,
    pub base_version: i64,
    pub cmd: Value,
}

/// cmdId 的最大长度（客户端生成的 UUID 足够）。
const MAX_CMD_ID: usize = 64;

pub async fn cmd(
    State(state): State<AppState>,
    Path(game): Path<String>,
    session: Session,
    body: Result<Json<CmdBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    if body.cmd_id.is_empty() || body.cmd_id.len() > MAX_CMD_ID {
        return Err(ApiError::new(Code::BadBody));
    }

    let srv = state.games.get(&game)?;
    let game = srv.engine().id();
    let mut tx = state.pool.begin().await?;

    // 先锁存档，再查幂等记录，保证并发的同一命令只执行一次。
    let mut save = lock_save(&mut tx, session.player_id, game).await?;

    let stored: Option<Value> = sqlx::query_scalar(
        "SELECT response FROM cmd_log \
         WHERE player_id = $1 AND game = $2 AND cmd_id = $3 AND created_at > now() - interval '24 hours'",
    )
    .bind(session.player_id)
    .bind(game)
    .bind(&body.cmd_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(stored) = stored {
        tx.commit().await?;
        return Ok(replay(&stored));
    }

    let running: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM runs WHERE player_id = $1 AND game = $2 AND status = 'running')",
    )
    .bind(session.player_id)
    .bind(game)
    .fetch_one(&mut *tx)
    .await?;
    if running {
        return Err(ApiError::new(Code::NightRunning));
    }

    if body.base_version != save.version {
        return Err(ApiError::new(Code::VersionConflict)
            .with("version", save.version)
            .with("state", save.data.clone()));
    }

    // Invalid 是存档读不出来（500）；Rejected 是规则拒绝（400，reason 原样给客户端）。
    let (status, response) = match srv.engine().apply_command(&save.data, &body.cmd) {
        Ok(new_state) => {
            let (_, old_ch) = crate::base::events::state_day_ch(&save.data);
            save.data = new_state;
            let version = save_back(&mut tx, &save, true).await?;
            let (new_day, new_ch) = crate::base::events::state_day_ch(&save.data);
            if new_ch > old_ch {
                crate::base::events::record(
                    &mut tx,
                    session.player_id,
                    &crate::base::events::GameEvent::ChapterCompleted {
                        ch: old_ch,
                        day: new_day,
                    },
                )
                .await?;
            }
            (
                StatusCode::OK,
                json!({ "version": version, "state": save.data.clone() }),
            )
        }
        Err(simcore::CmdError::Rejected(reason)) => (
            StatusCode::BAD_REQUEST,
            json!({ "error": "cmd_rejected", "reason": reason }),
        ),
        Err(simcore::CmdError::Invalid(e)) => return Err(ApiError::internal(e)),
    };

    // 无论成败都记入幂等表（规则拒绝也记，见规格 2.6），同时保存命令本体和 baseVersion 供排查复现。
    let record = json!({ "status": status.as_u16(), "body": response });
    sqlx::query(
        "INSERT INTO cmd_log (player_id, game, cmd_id, response, cmd, base_version) \
         VALUES ($1, $2, $3, $4::jsonb, $5::jsonb, $6)",
    )
    .bind(session.player_id)
    .bind(game)
    .bind(&body.cmd_id)
    .bind(record.to_string())
    .bind(body.cmd.to_string())
    .bind(body.base_version)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((status, Json(response)).into_response())
}

/// 把幂等表里记下的响应原样返回。
fn replay(stored: &Value) -> Response {
    let status = stored
        .get("status")
        .and_then(Value::as_u64)
        .and_then(|s| StatusCode::from_u16(s as u16).ok())
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = stored.get("body").cloned().unwrap_or(Value::Null);
    (status, Json(body)).into_response()
}

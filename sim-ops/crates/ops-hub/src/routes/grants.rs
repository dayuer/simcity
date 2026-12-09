//! 批量补偿上限校验与受审计发放路由。

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use ops_protocol::{GrantOutcome, GrantRequest};

use crate::app::AppState;
use crate::audit::{execute_audited_write, AuditedWriteParams};
use crate::auth::AuthAdmin;
use crate::gm::GmCallError;
use crate::routes::{audited_write_error_response, gm_error_response};

fn bad_request(code: &str, message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "code": code,
            "message": message,
        })),
    )
        .into_response()
}

/// `GET /api/grant-caps`：返回当前配置的各类补偿单人单次上限。
pub async fn get_grant_caps(State(state): State<AppState>, _admin: AuthAdmin) -> Response {
    Json(&state.config.grant_caps).into_response()
}

/// `POST /api/games/{game_id}/grants`：校验单号与 `[grant_caps]` 上限后调 GM 批量发放并记录审计。
pub async fn create_grants(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
    Json(req): Json<GrantRequest>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return gm_error_response(GmCallError::UnknownGame(game_id));
    }

    let key = req.key.trim();
    if key.is_empty() {
        return bad_request("INVALID_GRANT_KEY", "补偿单号不能为空");
    }
    if req.items.is_empty() {
        return bad_request("EMPTY_GRANT_ITEMS", "补偿明细不能为空");
    }

    // 任一条违法（未配置上限、非正数、单条超限、同玩家同种类累计超限）均在调用 GM 前整单拒绝
    let mut totals: BTreeMap<(i64, &str), i64> = BTreeMap::new();
    for (idx, item) in req.items.iter().enumerate() {
        let row_no = idx + 1;
        if item.player_id <= 0 {
            return bad_request(
                "INVALID_PLAYER_ID",
                &format!("第 {row_no} 条的玩家编号 {} 非法", item.player_id),
            );
        }
        if item.amount <= 0 {
            return bad_request(
                "INVALID_GRANT_AMOUNT",
                &format!(
                    "第 {row_no} 条（玩家 {}）的补偿数量必须大于 0",
                    item.player_id
                ),
            );
        }
        let Some(&cap) = state.config.grant_caps.get(&item.kind) else {
            return bad_request(
                "GRANT_CAP_NOT_CONFIGURED",
                &format!(
                    "第 {row_no} 条（玩家 {}）的补偿种类 \"{}\" 未配置发放上限，已拒绝整单",
                    item.player_id, item.kind
                ),
            );
        };
        if cap <= 0 || item.amount > cap {
            return bad_request(
                "GRANT_CAP_EXCEEDED",
                &format!(
                    "第 {row_no} 条（玩家 {}，种类 {}）数量 {} 超过单人上限 {cap}",
                    item.player_id, item.kind, item.amount
                ),
            );
        }
        let prev = totals
            .get(&(item.player_id, item.kind.as_str()))
            .copied()
            .unwrap_or(0);
        let Some(next_total) = prev.checked_add(item.amount) else {
            return bad_request(
                "GRANT_CAP_EXCEEDED",
                &format!(
                    "第 {row_no} 条导致玩家 {} 的种类 {} 累计数量溢出上限 {cap}",
                    item.player_id, item.kind
                ),
            );
        };
        if next_total > cap {
            return bad_request(
                "GRANT_CAP_EXCEEDED",
                &format!(
                    "第 {row_no} 条导致玩家 {} 的种类 {} 累计数量 {next_total} 超过单人上限 {cap}",
                    item.player_id, item.kind
                ),
            );
        }
        totals.insert((item.player_id, item.kind.as_str()), next_total);
    }

    let trimmed = GrantRequest {
        items: req.items,
        key: key.to_string(),
        note: req.note.trim().to_string(),
    };
    let target = format!("grant:{key}");

    match execute_audited_write::<GrantRequest, Vec<GrantOutcome>, _, _>(
        &state.pool,
        &state.gm,
        AuditedWriteParams {
            operator: &admin.username,
            game: &game_id,
            action: "player.grant",
            target: &target,
            method: "POST",
            path: "/gm/v1/grants",
            body: &trimmed,
        },
        || async { Ok(None) },
    )
    .await
    {
        Ok((_entry, outcomes)) => Json(outcomes).into_response(),
        Err(err) => audited_write_error_response(err),
    }
}

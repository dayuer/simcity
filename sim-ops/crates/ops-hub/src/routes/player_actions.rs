//! 玩家封号、解封与强制改名写操作路由（全部走受审计写封装）。

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};

use ops_protocol::{ActionResult, BanRequest, PlayerDetail, RenameRequest, UnbanRequest};

use crate::app::AppState;
use crate::audit::{execute_audited_write_with_after, AuditedWriteParams};
use crate::auth::AuthAdmin;
use crate::gm::GmCallError;
use crate::routes::{audited_write_error_response, gm_error_response};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditedActionResponse {
    #[serde(flatten)]
    result: ActionResult,
    audit_id: i64,
}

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

fn player_snapshot(detail: &PlayerDetail) -> Value {
    json!({
        "banned": detail.banned,
        "summary": detail.summary,
    })
}

async fn run_player_action<Req: Serialize>(
    state: &AppState,
    admin: &AuthAdmin,
    game_id: &str,
    player_id: i64,
    action: &str,
    gm_subpath: &str,
    req: &Req,
) -> Response {
    if !state.config.games.contains_key(game_id) {
        return gm_error_response(GmCallError::UnknownGame(game_id.to_string()));
    }

    let detail_path = format!("/gm/v1/players/{player_id}");
    let before_detail = match state
        .gm
        .gm_get::<PlayerDetail>(game_id, &admin.username, &detail_path)
        .await
    {
        Ok(d) => d,
        Err(err) => return gm_error_response(err),
    };
    let before_val = player_snapshot(&before_detail);
    let target = format!("player:{player_id}");
    let write_path = format!("/gm/v1/players/{player_id}/{gm_subpath}");

    let gm = state.gm.clone();
    let game_owned = game_id.to_string();
    let operator_owned = admin.username.clone();
    let detail_path_owned = detail_path.clone();

    match execute_audited_write_with_after::<Req, ActionResult, _, _, _, _>(
        &state.pool,
        &state.gm,
        AuditedWriteParams {
            operator: &admin.username,
            game: game_id,
            action,
            target: &target,
            method: "POST",
            path: &write_path,
            body: req,
        },
        || async move { Ok(Some(before_val)) },
        |fallback| async move {
            match gm
                .gm_get::<PlayerDetail>(&game_owned, &operator_owned, &detail_path_owned)
                .await
            {
                Ok(after_detail) => player_snapshot(&after_detail),
                Err(_) => fallback,
            }
        },
    )
    .await
    {
        Ok((entry, res)) => Json(AuditedActionResponse {
            result: res,
            audit_id: entry.id,
        })
        .into_response(),
        Err(err) => audited_write_error_response(err),
    }
}

/// `POST /api/games/{game_id}/players/{player_id}/ban`
pub async fn ban_player(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
    Json(req): Json<BanRequest>,
) -> Response {
    let reason = req.reason.trim();
    if reason.is_empty() {
        return bad_request("INVALID_REASON", "封号原因不能为空");
    }
    let trimmed = BanRequest {
        reason: reason.to_string(),
    };
    run_player_action(
        &state,
        &admin,
        &game_id,
        player_id,
        "player.ban",
        "ban",
        &trimmed,
    )
    .await
}

/// `POST /api/games/{game_id}/players/{player_id}/unban`
pub async fn unban_player(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
    Json(req): Json<UnbanRequest>,
) -> Response {
    let reason = req.reason.trim();
    if reason.is_empty() {
        return bad_request("INVALID_REASON", "解封原因不能为空");
    }
    let trimmed = UnbanRequest {
        reason: reason.to_string(),
    };
    run_player_action(
        &state,
        &admin,
        &game_id,
        player_id,
        "player.unban",
        "unban",
        &trimmed,
    )
    .await
}

/// `POST /api/games/{game_id}/players/{player_id}/rename`
pub async fn rename_player(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
    Json(req): Json<RenameRequest>,
) -> Response {
    let name = req.name.trim();
    if name.is_empty() {
        return bad_request("INVALID_NAME", "新名称不能为空");
    }
    let reason = req.reason.trim();
    if reason.is_empty() {
        return bad_request("INVALID_REASON", "改名原因不能为空");
    }
    let trimmed = RenameRequest {
        name: name.to_string(),
        reason: reason.to_string(),
    };
    run_player_action(
        &state,
        &admin,
        &game_id,
        player_id,
        "player.rename",
        "rename",
        &trimmed,
    )
    .await
}

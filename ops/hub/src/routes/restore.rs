//! 玩家回档预览与受审计执行接口。

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use ops_protocol::{GmError, RestorePreview, RestoreRequest, RestoreResult};

use crate::app::AppState;
use crate::audit::{self, AuditedWriteError, AuditedWriteParams};
use crate::auth::AuthAdmin;
use crate::gm::GmCallError;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreActionBody {
    pub night_id: i64,
}

fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    let m = msg.into();
    (status, Json(json!({ "error": m, "message": m }))).into_response()
}

fn gm_http_error_response(status_u16: u16, body: &str, audit_id: Option<i64>) -> Response {
    let status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::BAD_GATEWAY);
    if let Ok(gm_err) = serde_json::from_str::<GmError>(body) {
        let mut obj = json!({
            "code": gm_err.code,
            "message": gm_err.message,
            "error": gm_err.message,
        });
        if let Some(aid) = audit_id {
            obj["auditId"] = json!(aid);
        }
        return (status, Json(obj)).into_response();
    }
    let fallback = format!("GM 返回 HTTP {status_u16}: {body}");
    let mut obj = json!({
        "error": fallback,
        "message": fallback,
    });
    if let Some(aid) = audit_id {
        obj["auditId"] = json!(aid);
    }
    (status, Json(obj)).into_response()
}

fn map_gm_call_error(err: GmCallError) -> Response {
    match err {
        GmCallError::HttpStatus { status, body } => gm_http_error_response(status, &body, None),
        GmCallError::UnknownGame(g) => {
            err_json(StatusCode::NOT_FOUND, format!("未注册的游戏: {g}"))
        }
        other => err_json(StatusCode::BAD_GATEWAY, other.to_string()),
    }
}

fn map_audited_write_error(err: AuditedWriteError) -> Response {
    match err {
        AuditedWriteError::Precondition(msg) => err_json(StatusCode::BAD_GATEWAY, msg),
        AuditedWriteError::Pending {
            audit_id,
            request_id,
            message,
        } => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({
                "error": message,
                "message": message,
                "auditId": audit_id,
                "requestId": request_id,
            })),
        )
            .into_response(),
        AuditedWriteError::Failed {
            audit_id,
            http_status,
            gm_body,
            message,
        } => {
            if let Some(status_u16) = http_status {
                if let Some(body) = gm_body.as_deref() {
                    return gm_http_error_response(status_u16, body, Some(audit_id));
                }
                let status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::BAD_GATEWAY);
                return (
                    status,
                    Json(json!({
                        "code": format!("GM_HTTP_{status_u16}"),
                        "error": message,
                        "message": message,
                        "auditId": audit_id,
                    })),
                )
                    .into_response();
            }
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": message,
                    "message": message,
                    "auditId": audit_id,
                })),
            )
                .into_response()
        }
    }
}

/// `POST /api/games/{game_id}/players/{player_id}/restore/preview`：只读回档预演（`dryRun: true`，不写审计）。
pub async fn preview_restore(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game, player_id)): Path<(String, i64)>,
    Json(body): Json<RestoreActionBody>,
) -> Response {
    if !state.config.games.contains_key(&game) {
        return err_json(StatusCode::NOT_FOUND, format!("未注册的游戏: {game}"));
    }

    let req = RestoreRequest {
        night_id: body.night_id,
        dry_run: true,
    };
    let path = format!("/players/{player_id}/restore");
    match state
        .gm
        .gm_write::<RestorePreview, RestoreRequest>(
            &game,
            &admin.username,
            Uuid::new_v4(),
            "POST",
            &path,
            &req,
        )
        .await
    {
        Ok(preview) => Json(preview).into_response(),
        Err(err) => map_gm_call_error(err),
    }
}

/// `POST /api/games/{game_id}/players/{player_id}/restore`：执行玩家回档（走受审计写操作封装）。
pub async fn execute_restore(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game, player_id)): Path<(String, i64)>,
    Json(body): Json<RestoreActionBody>,
) -> Response {
    if !state.config.games.contains_key(&game) {
        return err_json(StatusCode::NOT_FOUND, format!("未注册的游戏: {game}"));
    }

    let req = RestoreRequest {
        night_id: body.night_id,
        dry_run: false,
    };
    let gm_path = format!("/players/{player_id}/restore");
    let before_path = format!("/players/{player_id}");
    let target = format!("player:{player_id}");

    match audit::execute_audited_write::<RestoreRequest, RestoreResult, _, _>(
        &state.pool,
        &state.gm,
        AuditedWriteParams {
            operator: &admin.username,
            game: &game,
            action: "player.restoreSnapshot",
            target: &target,
            method: "POST",
            path: &gm_path,
            body: &req,
        },
        || async {
            state
                .gm
                .gm_get::<Value>(&game, &admin.username, &before_path)
                .await
                .map(Some)
                .map_err(|e| e.to_string())
        },
    )
    .await
    {
        Ok((_entry, result)) => Json(result).into_response(),
        Err(err) => map_audited_write_error(err),
    }
}

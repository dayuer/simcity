//! HTTP 业务代理与管理操作路由。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use ops_protocol::GmError;

use crate::audit::AuditedWriteError;
use crate::gm::{normalize_gm_path, GmCallError};

pub mod chapters;
pub mod grants;
pub mod online;
pub mod ops_config;
pub mod player_actions;
pub mod players;
pub mod restore;

/// 构造带 URL 编码查询参数的 GM 路径（确保中文等字符与 `GmClient` 验签一致）。
pub fn build_gm_path_with_query(base_path: &str, pairs: &[(&str, String)]) -> String {
    let norm = normalize_gm_path(base_path);
    let mut url =
        reqwest::Url::parse(&format!("http://localhost{norm}")).expect("构造 GM 查询路径不应失败");
    if !pairs.is_empty() {
        let mut qp = url.query_pairs_mut();
        for (k, v) in pairs {
            qp.append_pair(k, v);
        }
    }
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_string(),
    }
}

/// 将 GM 调用错误映射为标准 HTTP 响应；游戏返回的 `{code, message}` 原样透传。
pub fn gm_error_response(err: GmCallError) -> Response {
    match err {
        GmCallError::UnknownGame(id) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "code": "UNKNOWN_GAME",
                "message": format!("未注册的游戏: {id}"),
            })),
        )
            .into_response(),
        GmCallError::HttpStatus { status, body } => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            if let Ok(gm_err) = serde_json::from_str::<GmError>(&body) {
                (code, Json(gm_err)).into_response()
            } else {
                (
                    code,
                    Json(json!({
                        "code": format!("GM_HTTP_{status}"),
                        "message": body,
                    })),
                )
                    .into_response()
            }
        }
        GmCallError::Transport(msg) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "code": "GM_UNAVAILABLE",
                "message": format!("连接游戏 GM 失败: {msg}"),
            })),
        )
            .into_response(),
        GmCallError::InvalidResponse(msg) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "code": "GM_INVALID_RESPONSE",
                "message": format!("游戏 GM 响应格式错误: {msg}"),
            })),
        )
            .into_response(),
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "code": "INTERNAL_ERROR",
                "message": other.to_string(),
            })),
        )
            .into_response(),
    }
}

/// 将受审计写操作错误映射为标准 HTTP 响应（透传 GM 返回的 HTTP 状态码和 `{code, message}`）。
pub fn audited_write_error_response(err: AuditedWriteError) -> Response {
    match err {
        AuditedWriteError::Precondition(msg) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "code": "PRECONDITION_FAILED",
                "message": msg,
            })),
        )
            .into_response(),
        AuditedWriteError::Pending {
            audit_id,
            request_id,
            message,
        } => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({
                "code": "GM_PENDING",
                "message": format!("游戏响应超时，审计记录 #{audit_id} 已保留为 pending，可在审计页重试"),
                "auditId": audit_id,
                "requestId": request_id,
                "detail": message,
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
                let status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::BAD_GATEWAY);
                if let Some(body) = gm_body.as_deref() {
                    if let Ok(gm_err) = serde_json::from_str::<GmError>(body) {
                        return (
                            status,
                            Json(json!({
                                "code": gm_err.code,
                                "message": gm_err.message,
                                "auditId": audit_id,
                            })),
                        )
                            .into_response();
                    }
                }
                return (
                    status,
                    Json(json!({
                        "code": format!("GM_HTTP_{status_u16}"),
                        "message": gm_body.unwrap_or(message),
                        "auditId": audit_id,
                    })),
                )
                    .into_response();
            }
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "code": "GM_FAILED",
                    "message": message,
                    "auditId": audit_id,
                })),
            )
                .into_response()
        }
    }
}

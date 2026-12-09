//! 运营动态配置读写路由及敏感键确认词查询。

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use ops_protocol::{OpsConfigMap, PutOpsConfigRequest, PutOpsConfigResponse};

use crate::app::AppState;
use crate::audit::{execute_audited_write_with_after, AuditedWriteParams};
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

fn gm_ops_config_key_path(key: &str) -> String {
    let mut url =
        reqwest::Url::parse("http://localhost/gm/v1/ops-config").expect("基础路径不应失败");
    url.path_segments_mut().expect("路径可修改").push(key);
    url.path().to_string()
}

/// `GET /api/confirm-words`：返回配置中声明的敏感配置键确认词映射。
pub async fn get_confirm_words(State(state): State<AppState>, _admin: AuthAdmin) -> Response {
    Json(&state.config.confirm_words).into_response()
}

/// `GET /api/games/{game_id}/ops-config` → `GET /gm/v1/ops-config`
pub async fn get_ops_config(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    match state
        .gm
        .gm_get::<OpsConfigMap>(&game_id, &admin.username, "/gm/v1/ops-config")
        .await
    {
        Ok(map) => Json(map).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `PUT /api/games/{game_id}/ops-config/{key}`：带版本号写入运营配置并记录审计。
pub async fn put_ops_config(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, key)): Path<(String, String)>,
    Json(req): Json<PutOpsConfigRequest>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return gm_error_response(GmCallError::UnknownGame(game_id));
    }
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() || trimmed_key.contains('/') {
        return bad_request("INVALID_OPS_CONFIG_KEY", "配置键名非法");
    }

    let current_map = match state
        .gm
        .gm_get::<OpsConfigMap>(&game_id, &admin.username, "/gm/v1/ops-config")
        .await
    {
        Ok(map) => map,
        Err(err) => return gm_error_response(err),
    };

    let before_val = current_map.get(trimmed_key).map(|entry| {
        json!({
            "value": entry.value,
            "version": entry.version,
        })
    });
    let target = format!("opsConfig:{trimmed_key}");
    let gm_path = gm_ops_config_key_path(trimmed_key);
    let new_value = req.value.clone();

    match execute_audited_write_with_after::<PutOpsConfigRequest, PutOpsConfigResponse, _, _, _, _>(
        &state.pool,
        &state.gm,
        AuditedWriteParams {
            operator: &admin.username,
            game: &game_id,
            action: "opsConfig.set",
            target: &target,
            method: "PUT",
            path: &gm_path,
            body: &req,
        },
        || async move { Ok(before_val) },
        |resp_json| async move {
            json!({
                "value": new_value,
                "version": resp_json["version"],
            })
        },
    )
    .await
    {
        Ok((_entry, resp)) => Json(resp).into_response(),
        Err(err) => audited_write_error_response(err),
    }
}

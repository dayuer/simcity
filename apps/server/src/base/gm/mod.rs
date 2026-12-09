//! GM 内网接口（GM 协议 v1）：签名校验中间件、幂等执行、路由表。

pub mod ban;
pub mod events;
pub mod moderation;
pub mod ops_config;

use axum::body::{to_bytes, Body};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::future::BoxFuture;
use ops_protocol::{
    GmError, HEADER_GAME, HEADER_OPERATOR, HEADER_REQUEST_ID, HEADER_SIGNATURE, HEADER_TIMESTAMP,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::app::AppState;

/// 常规 GM 请求体上限：256 KB。
const GM_BODY_LIMIT: usize = 256 * 1024;
/// 玩法数值配置校验请求体上限：1 MB（校验路由在剧本侧，自己挂更大的上限）。
const GAMEPLAY_VALIDATE_BODY_LIMIT: usize = 1024 * 1024;

/// 签名校验通过后注入请求扩展的 GM 上下文。
#[derive(Debug, Clone)]
pub struct GmAuth {
    pub game: String,
    pub operator: String,
    pub request_id: Uuid,
}

/// 统一的 GM 错误响应（序列化为 `ops_protocol::GmError`）。
#[derive(Debug)]
pub struct GmErrorResp {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl GmErrorResp {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "unauthorized")
    }

    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    pub fn internal(err: impl std::fmt::Display) -> Self {
        tracing::error!(error = %err, "gm internal error");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL",
            "internal server error",
        )
    }

    pub fn not_implemented() -> Self {
        Self::new(
            StatusCode::NOT_IMPLEMENTED,
            "NOT_IMPLEMENTED",
            "not implemented",
        )
    }
}

impl IntoResponse for GmErrorResp {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(GmError {
                code: self.code.to_string(),
                message: self.message,
            }),
        )
            .into_response()
    }
}

impl From<sqlx::Error> for GmErrorResp {
    fn from(err: sqlx::Error) -> Self {
        Self::internal(err)
    }
}

/// 构造 GM 独立监听的路由表（不挂玩家侧 origin_guard / ip_limit / cookie_slot / maintenance_guard）。
/// 剧本专有的 GM 路由由调用方 merge 进来（各剧本的 gm 模块提供）。
pub fn router_with(state: AppState, extra: Router<AppState>) -> Router {
    let normal = extra
        .merge(Router::new()
        .route("/gm/v1/events", get(events::list))
        .route("/gm/v1/moderation/names", get(moderation::names))
        .route("/gm/v1/ops-config", get(ops_config::get_all))
        .route("/gm/v1/ops-config/{key}", axum::routing::put(ops_config::put))
        .route("/gm/v1/players/{id}/ban", post(ban::ban))
        .route("/gm/v1/players/{id}/unban", post(ban::unban))
        .route("/gm/v1/players/{id}/rename", post(ban::rename))
        )
        .layer(DefaultBodyLimit::max(GM_BODY_LIMIT));

    normal
        .layer(middleware::from_fn_with_state(
            state.clone(),
            verify_signature,
        ))
        .with_state(state)
}

/// 只挂底座路由的 GM 路由表（测试用）。
pub fn router(state: AppState) -> Router {
    router_with(state, Router::new())
}

/// HMAC-SHA256 签名校验中间件：读完请求体后验签，失败一律 401 且不说明具体原因。
async fn verify_signature(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, GmErrorResp> {
    let secret = state
        .config
        .gm_secret
        .as_ref()
        .ok_or_else(GmErrorResp::unauthorized)?;

    let (mut parts, body) = req.into_parts();

    let header_str = |name: &str| -> Option<String> {
        parts
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    };

    let game = header_str(HEADER_GAME).ok_or_else(GmErrorResp::unauthorized)?;
    let operator = header_str(HEADER_OPERATOR).ok_or_else(GmErrorResp::unauthorized)?;
    let request_id_str = header_str(HEADER_REQUEST_ID).ok_or_else(GmErrorResp::unauthorized)?;
    let request_id = Uuid::parse_str(&request_id_str).map_err(|_| GmErrorResp::unauthorized())?;
    let ts_str = header_str(HEADER_TIMESTAMP).ok_or_else(GmErrorResp::unauthorized)?;
    let ts: i64 = ts_str.parse().map_err(|_| GmErrorResp::unauthorized())?;
    let signature = header_str(HEADER_SIGNATURE).ok_or_else(GmErrorResp::unauthorized)?;

    let bytes = to_bytes(body, GAMEPLAY_VALIDATE_BODY_LIMIT + 1024)
        .await
        .map_err(|_| GmErrorResp::unauthorized())?;

    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or_else(|| parts.uri.path());

    let now_ms = (state.clock)();
    ops_protocol::verify(
        secret.expose(),
        parts.method.as_str(),
        path_and_query,
        ts,
        &request_id_str,
        &bytes,
        &signature,
        now_ms,
    )
    .map_err(|_| GmErrorResp::unauthorized())?;

    parts.extensions.insert(GmAuth {
        game,
        operator,
        request_id,
    });

    Ok(next.run(Request::from_parts(parts, Body::from(bytes))).await)
}

/// 幂等执行写操作：在同一事务里占位 `gm_actions(request_id)`，并发重发时后到者等待先到者提交后直接返回已存响应。
pub async fn with_idempotency<T, F>(
    pool: &PgPool,
    request_id: Uuid,
    operator: &str,
    action: &str,
    target: &str,
    f: F,
) -> Result<T, GmErrorResp>
where
    T: Serialize + DeserializeOwned,
    F: for<'a> FnOnce(&'a mut PgConnection) -> BoxFuture<'a, Result<T, GmErrorResp>>,
{
    let req_id_str = request_id.to_string();
    let mut tx = pool.begin().await?;

    // 先尝试占坑：并发相同 request_id 会在唯一索引上等待先到事务提交或回滚。
    let claimed: Option<String> = sqlx::query_scalar(
        "INSERT INTO gm_actions (request_id, operator, action, target, response) \
         VALUES ($1::uuid, $2, $3, $4, 'null'::jsonb) \
         ON CONFLICT (request_id) DO NOTHING \
         RETURNING request_id::text",
    )
    .bind(&req_id_str)
    .bind(operator)
    .bind(action)
    .bind(target)
    .fetch_optional(&mut *tx)
    .await?;

    if claimed.is_none() {
        let existing: Value =
            sqlx::query_scalar("SELECT response FROM gm_actions WHERE request_id = $1::uuid")
                .bind(&req_id_str)
                .fetch_one(&mut *tx)
                .await?;
        tx.rollback().await?;
        return serde_json::from_value(existing).map_err(GmErrorResp::internal);
    }

    let result = f(&mut tx).await?;
    let response_json = serde_json::to_value(&result).map_err(GmErrorResp::internal)?;

    sqlx::query("UPDATE gm_actions SET response = $2 WHERE request_id = $1::uuid")
        .bind(&req_id_str)
        .bind(&response_json)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    crate::base::metrics::record_gm_action(action);
    Ok(result)
}

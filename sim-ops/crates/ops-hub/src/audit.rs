//! 不可变审计日志、统一写操作包装器、分页查询与幂等重试接口。

use std::fmt;
use std::future::Future;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder, Row};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::gm::{normalize_gm_path, GmCallError, GmClient};

const DEFAULT_AUDIT_LIMIT: i64 = 50;
const MAX_AUDIT_LIMIT: i64 = 200;

/// 审计日志查询返回条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: i64,
    pub at: i64,
    pub operator: String,
    pub game: String,
    pub action: String,
    pub target: String,
    pub request_id: Uuid,
    pub request: Value,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub status: String,
    pub error: Option<String>,
}

impl<'r> FromRow<'r, PgRow> for AuditEntry {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            at: row.try_get("at")?,
            operator: row.try_get("operator")?,
            game: row.try_get("game")?,
            action: row.try_get("action")?,
            target: row.try_get("target")?,
            request_id: row.try_get("request_id")?,
            request: row.try_get("request")?,
            before: row.try_get("before")?,
            after: row.try_get("after")?,
            status: row.try_get("status")?,
            error: row.try_get("error")?,
        })
    }
}

/// 内部行结构（包含供重试使用的 `gm_method` 与 `gm_path`）。
#[derive(Debug, Clone)]
struct AuditRecordRow {
    operator: String,
    game: String,
    request_id: Uuid,
    gm_method: String,
    gm_path: String,
    request: Value,
    status: String,
}

impl<'r> FromRow<'r, PgRow> for AuditRecordRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            operator: row.try_get("operator")?,
            game: row.try_get("game")?,
            request_id: row.try_get("request_id")?,
            gm_method: row.try_get("gm_method")?,
            gm_path: row.try_get("gm_path")?,
            request: row.try_get("request")?,
            status: row.try_get("status")?,
        })
    }
}

/// 受审计写操作的入参描述。
pub struct AuditedWriteParams<'a, Req: Serialize> {
    pub operator: &'a str,
    pub game: &'a str,
    pub action: &'a str,
    pub target: &'a str,
    pub method: &'a str,
    pub path: &'a str,
    pub body: &'a Req,
}

/// 受审计写操作错误。
#[derive(Debug)]
pub enum AuditedWriteError {
    /// 获取操作前状态或序列化/持久化 pending 记录失败，未发往游戏。
    Precondition(String),
    /// 传输层超时或断开，审计记录保持 `pending`，可用同一 `request_id` 重试。
    Pending {
        audit_id: i64,
        request_id: Uuid,
        message: String,
    },
    /// 游戏明确返回非 2xx 错误或无法解析响应，审计记录已转为 `failed`。
    Failed {
        audit_id: i64,
        http_status: Option<u16>,
        gm_body: Option<String>,
        message: String,
    },
}

impl fmt::Display for AuditedWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Precondition(msg) => write!(f, "写操作前置处理失败: {msg}"),
            Self::Pending {
                audit_id,
                request_id,
                message,
            } => write!(
                f,
                "GM 请求超时或断开（审计 #{audit_id} 保持 pending，request_id={request_id}）: {message}"
            ),
            Self::Failed {
                audit_id, message, ..
            } => {
                write!(f, "GM 写操作失败（审计 #{audit_id} 已记为 failed）: {message}")
            }
        }
    }
}

impl std::error::Error for AuditedWriteError {}

const SELECT_AUDIT_ENTRY_COLS: &str = "id, (extract(epoch from at) * 1000)::bigint AS at, \
     operator, game, action, target, request_id, request, before, after, status, error";

/// 仅记中台本地审计、不调用游戏 GM 的写操作入参。
pub struct LocalAuditParams<'a> {
    pub operator: &'a str,
    pub game: &'a str,
    pub action: &'a str,
    pub target: &'a str,
    pub path: &'a str,
    pub request: &'a Value,
    pub before: Option<&'a Value>,
    pub after: Option<&'a Value>,
}

/// 在现有事务内写入一条本地操作审计记录（`gm_method = 'LOCAL'`，`status = 'ok'`）。
pub async fn record_local_audit_tx(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    params: LocalAuditParams<'_>,
) -> Result<AuditEntry, sqlx::Error> {
    let request_id = Uuid::new_v4();
    let sql = format!(
        "INSERT INTO audit_log \
         (operator, game, action, target, request_id, gm_method, gm_path, request, before, after, status) \
         VALUES ($1, $2, $3, $4, $5, 'LOCAL', $6, $7, $8, $9, 'ok') \
         RETURNING {SELECT_AUDIT_ENTRY_COLS}"
    );
    sqlx::query_as::<_, AuditEntry>(&sql)
        .bind(params.operator)
        .bind(params.game)
        .bind(params.action)
        .bind(params.target)
        .bind(request_id)
        .bind(params.path)
        .bind(params.request)
        .bind(params.before)
        .bind(params.after)
        .fetch_one(&mut **tx)
        .await
}

/// 统一受审计写操作流程（默认以响应体序列化结果作为 `after`）：
/// 1. 生成幂等 `request_id`；
/// 2. 调用 `fetch_before` 取操作前快照并插入 `pending` 审计；
/// 3. 通过签名 `GmClient` 调游戏写接口；
/// 4. 成功写 `ok` + `after`，游戏明确报错写 `failed` + `error`，传输超时/断开保持 `pending`。
pub async fn execute_audited_write<Req, Resp, F, Fut>(
    pool: &PgPool,
    gm: &GmClient,
    params: AuditedWriteParams<'_, Req>,
    fetch_before: F,
) -> Result<(AuditEntry, Resp), AuditedWriteError>
where
    Req: Serialize,
    Resp: serde::de::DeserializeOwned + Serialize,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<Option<Value>, String>>,
{
    execute_audited_write_with_after(pool, gm, params, fetch_before, |resp_json| async move {
        resp_json
    })
    .await
}

/// 统一受审计写操作流程（支持自定义 `after` 快照构造，例如在写成功后回读最新状态）。
pub async fn execute_audited_write_with_after<Req, Resp, F, Fut, A, AFut>(
    pool: &PgPool,
    gm: &GmClient,
    params: AuditedWriteParams<'_, Req>,
    fetch_before: F,
    build_after: A,
) -> Result<(AuditEntry, Resp), AuditedWriteError>
where
    Req: Serialize,
    Resp: serde::de::DeserializeOwned + Serialize,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<Option<Value>, String>>,
    A: FnOnce(Value) -> AFut,
    AFut: Future<Output = Value>,
{
    let request_id = Uuid::new_v4();
    let req_json = serde_json::to_value(params.body)
        .map_err(|e| AuditedWriteError::Precondition(format!("请求体序列化失败: {e}")))?;
    let before = fetch_before()
        .await
        .map_err(|e| AuditedWriteError::Precondition(format!("获取操作前状态失败: {e}")))?;
    let gm_path = normalize_gm_path(params.path);

    let audit_id: i64 = sqlx::query_scalar(
        "INSERT INTO audit_log \
         (operator, game, action, target, request_id, gm_method, gm_path, request, before, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending') \
         RETURNING id",
    )
    .bind(params.operator)
    .bind(params.game)
    .bind(params.action)
    .bind(params.target)
    .bind(request_id)
    .bind(params.method)
    .bind(&gm_path)
    .bind(&req_json)
    .bind(&before)
    .fetch_one(pool)
    .await
    .map_err(|e| AuditedWriteError::Precondition(format!("写入 pending 审计失败: {e}")))?;

    match gm
        .gm_write::<Resp, Req>(
            params.game,
            params.operator,
            request_id,
            params.method,
            &gm_path,
            params.body,
        )
        .await
    {
        Ok(resp) => {
            let resp_json = serde_json::to_value(&resp)
                .map_err(|e| AuditedWriteError::Precondition(format!("响应体序列化失败: {e}")))?;
            let after_json = build_after(resp_json).await;
            let sql = format!(
                "UPDATE audit_log SET status = 'ok', after = $1, error = NULL \
                 WHERE id = $2 RETURNING {SELECT_AUDIT_ENTRY_COLS}"
            );
            let entry = sqlx::query_as::<_, AuditEntry>(&sql)
                .bind(&after_json)
                .bind(audit_id)
                .fetch_one(pool)
                .await
                .map_err(|e| AuditedWriteError::Precondition(format!("更新审计为 ok 失败: {e}")))?;
            Ok((entry, resp))
        }
        Err(GmCallError::Transport(msg)) => Err(AuditedWriteError::Pending {
            audit_id,
            request_id,
            message: msg,
        }),
        Err(err) => {
            let (http_status, gm_body) = match &err {
                GmCallError::HttpStatus { status, body } => (Some(*status), Some(body.clone())),
                _ => (None, None),
            };
            let msg = err.to_string();
            let _ = sqlx::query("UPDATE audit_log SET status = 'failed', error = $1 WHERE id = $2")
                .bind(&msg)
                .bind(audit_id)
                .execute(pool)
                .await;
            Err(AuditedWriteError::Failed {
                audit_id,
                http_status,
                gm_body,
                message: msg,
            })
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AuditFilterParams {
    pub game: Option<String>,
    pub target: Option<String>,
    pub action: Option<String>,
    pub before: Option<i64>,
    pub limit: Option<i64>,
}

fn non_empty(val: Option<&str>) -> Option<&str> {
    val.map(str::trim).filter(|s| !s.is_empty())
}

fn escape_like(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// `GET /api/audit?game=&target=&action=&before=&limit=`：按 id 倒序分页查询审计日志。
pub async fn list_audit(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Query(q): Query<AuditFilterParams>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(DEFAULT_AUDIT_LIMIT)
        .clamp(1, MAX_AUDIT_LIMIT);

    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(format!(
        "SELECT {SELECT_AUDIT_ENTRY_COLS} FROM audit_log WHERE TRUE"
    ));

    if let Some(game) = non_empty(q.game.as_deref()) {
        qb.push(" AND game = ");
        qb.push_bind(game);
    }
    if let Some(action) = non_empty(q.action.as_deref()) {
        qb.push(" AND action = ");
        qb.push_bind(action);
    }
    if let Some(target) = non_empty(q.target.as_deref()) {
        let pattern = format!("%{}%", escape_like(target));
        qb.push(" AND target ILIKE ");
        qb.push_bind(pattern);
        qb.push(r" ESCAPE '\'");
    }
    if let Some(before) = q.before {
        qb.push(" AND id < ");
        qb.push_bind(before);
    }

    qb.push(" ORDER BY id DESC LIMIT ");
    qb.push_bind(limit);

    match qb
        .build_query_as::<AuditEntry>()
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(error = %err, "查询审计日志失败");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询审计日志失败" })),
            )
                .into_response()
        }
    }
}

/// `POST /api/audit/{id}/retry`：对 `pending` 审计记录使用原 `request_id` 重试 GM 写请求。
pub async fn retry_audit(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(id): Path<i64>,
) -> Response {
    let row = match sqlx::query_as::<_, AuditRecordRow>(
        "SELECT operator, game, request_id, gm_method, gm_path, request, status \
         FROM audit_log WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("未找到审计记录 #{id}") })),
            )
                .into_response();
        }
        Err(err) => {
            tracing::error!(error = %err, id, "读取审计记录失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "读取审计记录失败" })),
            )
                .into_response();
        }
    };

    if row.status != "pending" {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": "仅 pending 状态的记录可重试" })),
        )
            .into_response();
    }

    match state
        .gm
        .gm_write_json(
            &row.game,
            &row.operator,
            row.request_id,
            &row.gm_method,
            &row.gm_path,
            &row.request,
        )
        .await
    {
        Ok(after_val) => {
            let sql = format!(
                "UPDATE audit_log SET status = 'ok', after = $1, error = NULL \
                 WHERE id = $2 RETURNING {SELECT_AUDIT_ENTRY_COLS}"
            );
            match sqlx::query_as::<_, AuditEntry>(&sql)
                .bind(&after_val)
                .bind(id)
                .fetch_one(&state.pool)
                .await
            {
                Ok(entry) => Json(entry).into_response(),
                Err(err) => {
                    tracing::error!(error = %err, id, "更新重试成功审计记录失败");
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
        Err(GmCallError::Transport(msg)) => {
            (StatusCode::GATEWAY_TIMEOUT, Json(json!({ "error": msg }))).into_response()
        }
        Err(err) => {
            let msg = err.to_string();
            let sql = format!(
                "UPDATE audit_log SET status = 'failed', error = $1 \
                 WHERE id = $2 RETURNING {SELECT_AUDIT_ENTRY_COLS}"
            );
            match sqlx::query_as::<_, AuditEntry>(&sql)
                .bind(&msg)
                .bind(id)
                .fetch_one(&state.pool)
                .await
            {
                Ok(entry) => Json(entry).into_response(),
                Err(db_err) => {
                    tracing::error!(error = %db_err, id, "更新重试失败审计记录失败");
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
    }
}

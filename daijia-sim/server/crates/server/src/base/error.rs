//! 统一错误格式（roadmap §2.3）：响应体是 `{"error": "<code>", ...附加字段}`。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{Map, Value};

/// 所有错误码。新增错误码必须同时补状态码和测试（tests/errors.rs）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    BadName,
    TooManyInputs,
    Bankrupt,
    BadBody,
    CmdRejected,
    Unauthorized,
    BadOrigin,
    NotFound,
    UnknownGame,
    VersionConflict,
    NightRunning,
    NoCharges,
    NoTokens,
    Shielded,
    Cooldown,
    MaxTurfs,
    Offseason,
    Reload,
    TooMany,
    Internal,
    WxLoginFailed,
    WxUnavailable,
    Maintenance,
}

impl Code {
    /// 全部错误码，测试用来逐个检查。
    pub const ALL: [Code; 23] = [
        Code::BadName,
        Code::TooManyInputs,
        Code::Bankrupt,
        Code::BadBody,
        Code::CmdRejected,
        Code::Unauthorized,
        Code::BadOrigin,
        Code::NotFound,
        Code::UnknownGame,
        Code::VersionConflict,
        Code::NightRunning,
        Code::NoCharges,
        Code::NoTokens,
        Code::Shielded,
        Code::Cooldown,
        Code::MaxTurfs,
        Code::Offseason,
        Code::Reload,
        Code::TooMany,
        Code::Internal,
        Code::WxLoginFailed,
        Code::WxUnavailable,
        Code::Maintenance,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Code::BadName => "bad_name",
            Code::TooManyInputs => "too_many_inputs",
            Code::Bankrupt => "bankrupt",
            Code::BadBody => "bad_body",
            Code::CmdRejected => "cmd_rejected",
            Code::Unauthorized => "unauthorized",
            Code::BadOrigin => "bad_origin",
            Code::NotFound => "not_found",
            Code::UnknownGame => "unknown_game",
            Code::VersionConflict => "version_conflict",
            Code::NightRunning => "night_running",
            Code::NoCharges => "no_charges",
            Code::NoTokens => "no_tokens",
            Code::Shielded => "shielded",
            Code::Cooldown => "cooldown",
            Code::MaxTurfs => "max_turfs",
            Code::Offseason => "offseason",
            Code::Reload => "reload",
            Code::TooMany => "too_many",
            Code::Internal => "internal",
            Code::WxLoginFailed => "wx_login_failed",
            Code::WxUnavailable => "wx_unavailable",
            Code::Maintenance => "maintenance",
        }
    }

    pub fn status(self) -> StatusCode {
        match self {
            Code::BadName
            | Code::TooManyInputs
            | Code::Bankrupt
            | Code::BadBody
            | Code::CmdRejected => StatusCode::BAD_REQUEST,
            Code::Unauthorized => StatusCode::UNAUTHORIZED,
            Code::BadOrigin => StatusCode::FORBIDDEN,
            Code::NotFound => StatusCode::NOT_FOUND,
            Code::UnknownGame => StatusCode::NOT_FOUND,
            Code::VersionConflict
            | Code::NightRunning
            | Code::NoCharges
            | Code::NoTokens
            | Code::Shielded
            | Code::Cooldown
            | Code::MaxTurfs
            | Code::Offseason => StatusCode::CONFLICT,
            Code::Reload => StatusCode::UPGRADE_REQUIRED,
            Code::TooMany => StatusCode::TOO_MANY_REQUESTS,
            Code::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Code::WxLoginFailed => StatusCode::UNAUTHORIZED,
            Code::WxUnavailable | Code::Maintenance => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

/// 一个 API 错误：错误码加可选的附加字段。
#[derive(Debug)]
pub struct ApiError {
    pub code: Code,
    extra: Map<String, Value>,
    status: Option<StatusCode>,
}

impl ApiError {
    pub fn new(code: Code) -> Self {
        Self {
            code,
            extra: Map::new(),
            status: None,
        }
    }

    /// 覆盖状态码（只用于请求体超限的 413）。
    pub fn with_status(mut self, status: StatusCode) -> Self {
        self.status = Some(status);
        self
    }

    /// 附加一个字段（如 `reason`、`nextChargeAt`）。字段名 `error` 被忽略，避免覆盖错误码。
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        if key != "error" {
            self.extra.insert(key.to_string(), value.into());
        }
        self
    }

    /// 服务器内部错误：细节只写日志，响应体只有错误码。
    pub fn internal(err: impl std::fmt::Display) -> Self {
        tracing::error!(error = %err, "internal error");
        Self::new(Code::Internal)
    }

    /// 响应体 JSON。
    pub fn body(&self) -> Value {
        let mut map = Map::new();
        map.insert("error".to_string(), Value::from(self.code.as_str()));
        for (k, v) in &self.extra {
            map.insert(k.clone(), v.clone());
        }
        Value::Object(map)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status.unwrap_or_else(|| self.code.status());
        (status, Json(self.body())).into_response()
    }
}

/// JSON 入参被拒绝：统一成 bad_body（400）；超过请求体上限的是 413，同样给出统一的响应体。
pub fn json_rejection(rej: axum::extract::rejection::JsonRejection) -> ApiError {
    if rej.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return ApiError::new(Code::BadBody).with_status(StatusCode::PAYLOAD_TOO_LARGE);
    }
    ApiError::new(Code::BadBody)
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        ApiError::internal(err)
    }
}

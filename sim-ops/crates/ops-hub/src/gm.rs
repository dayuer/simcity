//! 带 HMAC-SHA256 签名的游戏 GM HTTP 客户端。

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, Method};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use ops_protocol::{
    sign, GM_PREFIX, HEADER_GAME, HEADER_OPERATOR, HEADER_REQUEST_ID, HEADER_SIGNATURE,
    HEADER_TIMESTAMP,
};

use crate::config::GameRuntimeConfig;

/// 默认 GM 请求超时（10 秒）。
pub const DEFAULT_GM_TIMEOUT: Duration = Duration::from_secs(10);

/// GM 调用错误。
#[derive(Debug)]
pub enum GmCallError {
    /// 未配置的游戏编号。
    UnknownGame(String),
    /// 签名失败（密钥无效等）。
    Sign(ops_protocol::SignError),
    /// 请求体序列化失败。
    Serialize(serde_json::Error),
    /// 请求方法非法。
    InvalidMethod(String),
    /// 地址拼装失败。
    InvalidUrl(String),
    /// 传输层错误（连接失败、超时、中途断开），此时写操作审计应保持 `pending`。
    Transport(String),
    /// 游戏返回非 2xx 状态码，此时写操作审计应转为 `failed`。
    HttpStatus { status: u16, body: String },
    /// 游戏返回 2xx 但响应体不是合法 JSON。
    InvalidResponse(String),
}

impl fmt::Display for GmCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownGame(id) => write!(f, "未知游戏: {id}"),
            Self::Sign(err) => write!(f, "GM 请求签名失败: {err}"),
            Self::Serialize(err) => write!(f, "序列化 GM 请求体失败: {err}"),
            Self::InvalidMethod(m) => write!(f, "非法 HTTP 方法: {m}"),
            Self::InvalidUrl(msg) => write!(f, "非法 GM 请求地址: {msg}"),
            Self::Transport(msg) => write!(f, "GM 网络传输失败: {msg}"),
            Self::HttpStatus { status, body } => write!(f, "GM 返回 HTTP {status}: {body}"),
            Self::InvalidResponse(msg) => write!(f, "GM 响应体解析失败: {msg}"),
        }
    }
}

impl std::error::Error for GmCallError {}

/// 将相对或完整路径规范化为 `/gm/v1/...` 形式。
pub fn normalize_gm_path(path: &str) -> String {
    if path == GM_PREFIX
        || path.starts_with(&format!("{GM_PREFIX}/"))
        || path.starts_with(&format!("{GM_PREFIX}?"))
    {
        path.to_string()
    } else if path.starts_with('/') {
        format!("{GM_PREFIX}{path}")
    } else {
        format!("{GM_PREFIX}/{path}")
    }
}

/// 面向接入游戏的统一签名 HTTP 客户端。
#[derive(Clone)]
pub struct GmClient {
    http: Client,
    games: BTreeMap<String, GameRuntimeConfig>,
}

impl GmClient {
    /// 使用默认 10 秒超时创建客户端。
    pub fn new(games: BTreeMap<String, GameRuntimeConfig>) -> Self {
        Self::with_timeout(games, DEFAULT_GM_TIMEOUT)
    }

    /// 指定请求超时创建客户端（供测试使用）。
    pub fn with_timeout(games: BTreeMap<String, GameRuntimeConfig>, timeout: Duration) -> Self {
        let http = Client::builder()
            .timeout(timeout)
            .build()
            .expect("构造 reqwest HTTP 客户端不应失败");
        Self { http, games }
    }

    /// 发送签名后的 GM GET 请求。
    pub async fn gm_get<T: DeserializeOwned>(
        &self,
        game_id: &str,
        operator: &str,
        path: &str,
    ) -> Result<T, GmCallError> {
        let request_id = Uuid::new_v4();
        self.send_signed(game_id, operator, request_id, "GET", path, None)
            .await
    }

    /// 发送签名后的 GM 写请求（POST/PUT/PATCH/DELETE），使用调用方提供的幂等 `request_id`。
    pub async fn gm_write<T: DeserializeOwned, B: Serialize>(
        &self,
        game_id: &str,
        operator: &str,
        request_id: Uuid,
        method: &str,
        path: &str,
        body: &B,
    ) -> Result<T, GmCallError> {
        let body_bytes = serde_json::to_vec(body).map_err(GmCallError::Serialize)?;
        self.send_signed(
            game_id,
            operator,
            request_id,
            method,
            path,
            Some(body_bytes),
        )
        .await
    }

    /// 使用原始 JSON Value 发送写请求（供审计重试使用）。
    pub async fn gm_write_json(
        &self,
        game_id: &str,
        operator: &str,
        request_id: Uuid,
        method: &str,
        path: &str,
        body: &Value,
    ) -> Result<Value, GmCallError> {
        self.gm_write(game_id, operator, request_id, method, path, body)
            .await
    }

    async fn send_signed<T: DeserializeOwned>(
        &self,
        game_id: &str,
        operator: &str,
        request_id: Uuid,
        method_str: &str,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<T, GmCallError> {
        let game = self
            .games
            .get(game_id)
            .ok_or_else(|| GmCallError::UnknownGame(game_id.to_string()))?;

        let method = Method::from_bytes(method_str.as_bytes())
            .map_err(|_| GmCallError::InvalidMethod(method_str.to_string()))?;
        let gm_path = normalize_gm_path(path);
        let full_url = format!("{}{}", game.gm_base_url.trim_end_matches('/'), gm_path);
        let parsed =
            reqwest::Url::parse(&full_url).map_err(|e| GmCallError::InvalidUrl(e.to_string()))?;
        let path_and_query = match parsed.query() {
            Some(q) => format!("{}?{q}", parsed.path()),
            None => parsed.path().to_string(),
        };

        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis() as i64;
        let req_id_str = request_id.to_string();
        let body_bytes = body.unwrap_or_default();

        let signature = sign(
            game.secret.as_bytes(),
            method.as_str(),
            &path_and_query,
            now_ms,
            &req_id_str,
            &body_bytes,
        )
        .map_err(GmCallError::Sign)?;

        let mut req = self
            .http
            .request(method, parsed)
            .header(HEADER_GAME, game.id.as_str())
            .header(HEADER_OPERATOR, operator)
            .header(HEADER_REQUEST_ID, &req_id_str)
            .header(HEADER_TIMESTAMP, now_ms.to_string())
            .header(HEADER_SIGNATURE, signature);

        if !body_bytes.is_empty() {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body_bytes);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| GmCallError::Transport(e.to_string()))?;
        let status = resp.status();
        let resp_bytes = resp
            .bytes()
            .await
            .map_err(|e| GmCallError::Transport(e.to_string()))?;

        if !status.is_success() {
            let body_text = String::from_utf8_lossy(&resp_bytes).into_owned();
            return Err(GmCallError::HttpStatus {
                status: status.as_u16(),
                body: body_text,
            });
        }

        serde_json::from_slice(&resp_bytes)
            .map_err(|e| GmCallError::InvalidResponse(format!("{e}")))
    }
}

//! 管理员创建（Argon2id + TOTP）、会话管理、限流与安全响应头。

use std::fmt;
use std::net::IpAddr;
use std::num::NonZeroU32;

use argon2::password_hash::rand_core::OsRng as HashRng;
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::body::Body;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use totp_rs::{Algorithm, Secret, TOTP};

use crate::app::AppState;

/// 会话 Cookie 名称（强制 Host 前缀）。
pub const SESSION_COOKIE_NAME: &str = "__Host-ops-sid";
/// 会话有效期：12 小时。
pub const SESSION_TTL_SECS: i64 = 12 * 3600;
/// TOTP 发行方标识。
const TOTP_ISSUER: &str = "sim-ops";

/// 经过会话鉴权的管理员提取器。
#[derive(Debug, Clone)]
pub struct AuthAdmin {
    pub id: i64,
    pub username: String,
}

impl<S> FromRequestParts<S> for AuthAdmin
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<AuthAdmin>().cloned().ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "未登录或会话已过期" })),
            )
        })
    }
}

/// 管理员创建结果（仅返回一次 TOTP 密钥与二维码数据，不持久化明文密码）。
#[derive(Debug, Clone)]
pub struct CreateAdminResult {
    pub username: String,
    pub totp_secret_base32: String,
    pub otpauth_uri: String,
    pub qr_png: Vec<u8>,
}

/// 管理员创建错误。
#[derive(Debug)]
pub enum AdminCreateError {
    AlreadyExists,
    InvalidInput(String),
    Internal(String),
}

impl fmt::Display for AdminCreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists => f.write_str("已存在管理员账号（第一期只允许一个管理员）"),
            Self::InvalidInput(msg) => write!(f, "参数非法: {msg}"),
            Self::Internal(msg) => write!(f, "内部错误: {msg}"),
        }
    }
}

impl std::error::Error for AdminCreateError {}

/// 登录失败限流器：每个 IP 每分钟最多 10 次。
pub fn new_login_limiter() -> DefaultKeyedRateLimiter<String> {
    RateLimiter::keyed(Quota::per_minute(
        NonZeroU32::new(10).expect("限流配额必须大于 0"),
    ))
}

/// 从 `X-Real-IP` 提取客户端 IP；缺失或非法时落入统一桶 `"unknown"`。
pub fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .and_then(|s| s.parse::<IpAddr>().ok())
        .map(|ip| match ip {
            IpAddr::V6(v6) => {
                let s = v6.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
            IpAddr::V4(_) => ip.to_string(),
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// 计算 Cookie token 的 SHA-256 摘要（32 字节）。
pub fn hash_token(token: &str) -> [u8; 32] {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// 根据 Base32 密钥构造 TOTP 验证器。
pub fn build_totp(username: &str, secret_base32: &str) -> Result<TOTP, String> {
    let secret = Secret::Encoded(secret_base32.to_string())
        .to_bytes()
        .map_err(|e| format!("解码 TOTP 密钥失败: {e}"))?;
    TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        secret,
        Some(TOTP_ISSUER.to_string()),
        username.to_string(),
    )
    .map_err(|e| format!("构造 TOTP 失败: {e}"))
}

/// 查询库中是否已有管理员。
pub async fn admin_exists(pool: &PgPool) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM admins")
        .fetch_one(pool)
        .await?;
    Ok(count > 0)
}

/// 创建唯一管理员账号（Argon2id 密码哈希 + 随机 TOTP 密钥）。
pub async fn create_admin(
    pool: &PgPool,
    username: &str,
    password: &str,
) -> Result<CreateAdminResult, AdminCreateError> {
    let username = username.trim();
    if username.is_empty() {
        return Err(AdminCreateError::InvalidInput("用户名不能为空".into()));
    }
    if password.is_empty() {
        return Err(AdminCreateError::InvalidInput("密码不能为空".into()));
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| AdminCreateError::Internal(e.to_string()))?;
    // 事务级表锁，防止并发同时创建两个管理员
    sqlx::query("LOCK TABLE admins IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await
        .map_err(|e| AdminCreateError::Internal(e.to_string()))?;

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM admins")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| AdminCreateError::Internal(e.to_string()))?;
    if count > 0 {
        return Err(AdminCreateError::AlreadyExists);
    }

    let password_owned = password.to_string();
    let password_hash = tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut HashRng);
        Argon2::default()
            .hash_password(password_owned.as_bytes(), &salt)
            .map(|h| h.to_string())
    })
    .await
    .map_err(|e| AdminCreateError::Internal(e.to_string()))?
    .map_err(|e| AdminCreateError::Internal(format!("Argon2 哈希失败: {e}")))?;

    let secret = Secret::generate_secret();
    let totp_secret_base32 = secret.to_encoded().to_string();
    let totp = build_totp(username, &totp_secret_base32).map_err(AdminCreateError::Internal)?;
    let otpauth_uri = totp.get_url();
    let qr_png = totp
        .get_qr_png()
        .map_err(|e| AdminCreateError::Internal(format!("生成 TOTP 二维码失败: {e}")))?;

    sqlx::query("INSERT INTO admins (username, password_hash, totp_secret) VALUES ($1, $2, $3)")
        .bind(username)
        .bind(&password_hash)
        .bind(&totp_secret_base32)
        .execute(&mut *tx)
        .await
        .map_err(|e| AdminCreateError::Internal(e.to_string()))?;

    tx.commit()
        .await
        .map_err(|e| AdminCreateError::Internal(e.to_string()))?;

    Ok(CreateAdminResult {
        username: username.to_string(),
        totp_secret_base32,
        otpauth_uri,
        qr_png,
    })
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    pub totp: String,
}

#[derive(Serialize)]
pub struct MeResponse {
    pub username: String,
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "用户名、密码或动态验证码错误" })),
    )
        .into_response()
}

fn session_cookie_header(value: &str, max_age_secs: i64) -> HeaderValue {
    let raw = format!(
        "{SESSION_COOKIE_NAME}={value}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={max_age_secs}"
    );
    HeaderValue::from_str(&raw).expect("Cookie 头格式合法")
}

fn extract_session_cookie(headers: &HeaderMap) -> Option<&str> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((name, val)) = trimmed.split_once('=') {
            if name.trim() == SESSION_COOKIE_NAME && !val.is_empty() {
                return Some(val.trim());
            }
        }
    }
    None
}

/// `POST /api/login`：校验用户名、Argon2id 密码与 6 位 TOTP，颁发 `__Host-ops-sid` Cookie。
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Response {
    let ip = client_ip(&headers);
    if state.login_limiter.check_key(&ip).is_err() {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "登录尝试过于频繁，请稍后再试" })),
        )
            .into_response();
    }

    let row: Option<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, username, password_hash, totp_secret FROM admins WHERE username = $1",
    )
    .bind(body.username.trim())
    .fetch_optional(&state.pool)
    .await
    .unwrap_or(None);

    let Some((admin_id, username, password_hash, totp_secret)) = row else {
        return unauthorized();
    };

    let password_input = body.password;
    let pw_ok = tokio::task::spawn_blocking(move || {
        let Ok(parsed) = PasswordHash::new(&password_hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(password_input.as_bytes(), &parsed)
            .is_ok()
    })
    .await
    .unwrap_or(false);

    if !pw_ok {
        return unauthorized();
    }

    let totp_code = body.totp.trim();
    if totp_code.len() != 6 || !totp_code.bytes().all(|b| b.is_ascii_digit()) {
        return unauthorized();
    }
    let Ok(totp) = build_totp(&username, &totp_secret) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !totp.check_current(totp_code).unwrap_or(false) {
        return unauthorized();
    }

    let mut raw_bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut raw_bytes);
    let raw_token = URL_SAFE_NO_PAD.encode(raw_bytes);
    let token_hash = hash_token(&raw_token);

    let insert_res = sqlx::query(
        "INSERT INTO admin_sessions (token_hash, admin_id, expires_at) \
         VALUES ($1, $2, now() + make_interval(secs => $3))",
    )
    .bind(token_hash.as_slice())
    .bind(admin_id)
    .bind(SESSION_TTL_SECS as f64)
    .execute(&state.pool)
    .await;

    if let Err(err) = insert_res {
        tracing::error!(error = %err, "写入管理员会话失败");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let mut resp = Json(MeResponse { username }).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie_header(&raw_token, SESSION_TTL_SECS),
    );
    resp
}

/// `POST /api/logout`：吊销当前会话并清除 Cookie。
pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = extract_session_cookie(&headers) {
        let token_hash = hash_token(token);
        if let Err(err) = sqlx::query("DELETE FROM admin_sessions WHERE token_hash = $1")
            .bind(token_hash.as_slice())
            .execute(&state.pool)
            .await
        {
            tracing::warn!(error = %err, "删除会话记录失败");
        }
    }
    let mut resp = Json(json!({ "ok": true })).into_response();
    resp.headers_mut()
        .insert(header::SET_COOKIE, session_cookie_header("", 0));
    resp
}

/// `GET /api/me`：返回当前登录管理员用户名。
pub async fn me(admin: AuthAdmin) -> Json<MeResponse> {
    Json(MeResponse {
        username: admin.username,
    })
}

/// 受保护接口鉴权中间件：校验 `__Host-ops-sid` Cookie 对应的未过期会话。
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = extract_session_cookie(req.headers()) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "未登录或会话已过期" })),
        )
            .into_response();
    };
    let token_hash = hash_token(token);

    let row: Result<Option<(i64, String)>, sqlx::Error> = sqlx::query_as(
        "SELECT a.id, a.username \
         FROM admin_sessions s \
         JOIN admins a ON a.id = s.admin_id \
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(token_hash.as_slice())
    .fetch_optional(&state.pool)
    .await;

    match row {
        Ok(Some((id, username))) => {
            req.extensions_mut().insert(AuthAdmin { id, username });
            next.run(req).await
        }
        Ok(None) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "未登录或会话已过期" })),
        )
            .into_response(),
        Err(err) => {
            tracing::error!(error = %err, "查询管理员会话失败");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// 所有响应统一附加基础安全头。
pub async fn security_headers(req: Request<Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    resp
}

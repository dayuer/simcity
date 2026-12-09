//! 会话：Cookie `__Host-sid`，库里只存 Cookie 值的 SHA-256（规格 5.2）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{FromRequestParts, Request};
use axum::http::{header, request::Parts, HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::app::AppState;
use crate::base::error::{ApiError, Code};

pub const COOKIE_NAME: &str = "__Host-sid";
/// 会话有效期 7 天。
pub const SESSION_DAYS: i64 = 7;
/// 剩余不足 6 天时顺延（避免每次请求都写库）。
pub const RENEW_BELOW_DAYS: i64 = 6;
/// 进程内缓存的存活时间。
pub const CACHE_TTL: Duration = Duration::from_secs(60);

/// 生成新的会话值：32 字节随机数，URL 安全 base64。
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// 库里存的是这个哈希，不是 Cookie 值本身。
pub fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

pub fn set_cookie(token: &str) -> String {
    format!(
        "{COOKIE_NAME}={token}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age={}",
        SESSION_DAYS * 24 * 3600
    )
}

pub fn clear_cookie() -> String {
    format!("{COOKIE_NAME}=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0")
}

/// 从 `Authorization: Bearer <token>` 取出会话值（小游戏用）。没有或格式不对返回 None。
pub fn bearer_value(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_string())
}

/// 从请求头里取出会话 Cookie 的值。
pub fn cookie_value(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(s) = value.to_str() else { continue };
        for part in s.split(';') {
            if let Some((name, v)) = part.trim().split_once('=') {
                if name == COOKIE_NAME && !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// 进程内会话缓存：哈希 → (player_id, 写入时间)，60 秒后失效。
#[derive(Default)]
pub struct SessionCache {
    inner: Mutex<HashMap<[u8; 32], (i64, Instant)>>,
    /// 每次吊销/登出加一。读库和写缓存之间若发生了吊销，写入会被放弃，避免把已失效的会话写回去。
    generation: AtomicU64,
}

impl SessionCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<[u8; 32], (i64, Instant)>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, hash: &[u8; 32]) -> Option<i64> {
        let mut map = self.lock();
        match map.get(hash) {
            Some((pid, at)) if at.elapsed() < CACHE_TTL => Some(*pid),
            Some(_) => {
                map.remove(hash);
                None
            }
            None => None,
        }
    }

    /// 读库前取一次代数，写缓存时传回来。
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// 只有代数没变（期间没有吊销）才写入。
    pub fn put_if_current(&self, hash: [u8; 32], player_id: i64, generation: u64) {
        let mut map = self.lock();
        if self.generation.load(Ordering::SeqCst) == generation {
            map.insert(hash, (player_id, Instant::now()));
        }
    }

    pub fn remove(&self, hash: &[u8; 32]) {
        let mut map = self.lock();
        self.generation.fetch_add(1, Ordering::SeqCst);
        map.remove(hash);
    }

    /// 清掉某个玩家的全部缓存项（吊销时用）。
    pub fn remove_player(&self, player_id: i64) {
        let mut map = self.lock();
        self.generation.fetch_add(1, Ordering::SeqCst);
        map.retain(|_, (pid, _)| *pid != player_id);
    }
}

/// 本次请求要附加的 Set-Cookie（顺延或清除时设置），由中间件写入响应。
#[derive(Clone, Default)]
pub struct CookieSlot(Arc<Mutex<Option<String>>>);

impl CookieSlot {
    pub fn set(&self, header_value: String) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(header_value);
    }

    fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// 中间件：为每个请求放一个 CookieSlot，响应时把它的 Set-Cookie 写出去。
pub async fn cookie_slot(mut req: Request, next: Next) -> Response {
    let slot = CookieSlot::default();
    req.extensions_mut().insert(slot.clone());
    let mut resp = next.run(req).await;
    if let Some(value) = slot.take() {
        if let Ok(v) = HeaderValue::from_str(&value) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

/// 已登录的会话。作为处理函数的参数使用：没有有效会话时直接返回 401。
pub struct Session {
    pub player_id: i64,
    pub token_hash: [u8; 32],
    slot: CookieSlot,
}

impl Session {
    /// 登出：本次响应清掉 Cookie。
    pub fn clear_cookie(&self) {
        self.slot.set(clear_cookie());
    }
}

impl FromRequestParts<AppState> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let unauthorized = || ApiError::new(Code::Unauthorized);
        // 有 Bearer 就只用 Bearer（小游戏）；否则用 Cookie（H5）。两者共用同一张会话表。
        let (token, via_cookie) = match bearer_value(&parts.headers) {
            Some(t) => (t, false),
            None => (cookie_value(&parts.headers).ok_or_else(unauthorized)?, true),
        };
        let hash = hash_token(&token);
        let slot = parts
            .extensions
            .get::<CookieSlot>()
            .cloned()
            .unwrap_or_default();

        let player_id = match state.sessions.get(&hash) {
            Some(pid) => pid,
            None => {
                let generation = state.sessions.generation();
                let row: Option<(i64, bool)> = sqlx::query_as(
                    "SELECT s.player_id, s.expires_at < now() + make_interval(days => $2) \
                     FROM sessions s JOIN players p ON p.id = s.player_id \
                     WHERE s.token_hash = $1 AND s.expires_at > now() AND NOT p.banned",
                )
                .bind(&hash[..])
                .bind(RENEW_BELOW_DAYS as i32)
                .fetch_optional(&state.pool)
                .await?;
                let (pid, needs_renew) = row.ok_or_else(unauthorized)?;
                if needs_renew {
                    sqlx::query(
                        "UPDATE sessions SET expires_at = now() + make_interval(days => $2) \
                         WHERE token_hash = $1",
                    )
                    .bind(&hash[..])
                    .bind(SESSION_DAYS as i32)
                    .execute(&state.pool)
                    .await?;
                    if via_cookie {
                        slot.set(set_cookie(&token));
                    }
                }
                state.sessions.put_if_current(hash, pid, generation);
                pid
            }
        };

        state
            .limits
            .player
            .check_key(&player_id)
            .map_err(|_| ApiError::new(Code::TooMany))?;

        Ok(Session {
            player_id,
            token_hash: hash,
            slot,
        })
    }
}

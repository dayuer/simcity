//! 请求防护（规格 5.2、5.3）：Origin 检查、限流、请求体上限和安全响应头。

use std::net::IpAddr;
use std::num::NonZeroU32;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::Response;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};

use crate::app::AppState;
use crate::base::error::{ApiError, Code};

/// 请求体上限：256 KB。
pub const BODY_LIMIT: usize = 256 * 1024;

/// 限流配额（roadmap B4）。
pub struct Limits {
    /// 每个玩家每秒 10 次。
    pub player: DefaultKeyedRateLimiter<i64>,
    /// 每个 IP 每秒 30 次。
    pub ip: DefaultKeyedRateLimiter<String>,
    /// 匿名建号每个 IP 每分钟 20 次。
    pub anon: DefaultKeyedRateLimiter<String>,
    /// 恢复码登录每个 IP 每分钟 10 次（输错也计入）。
    pub recover: DefaultKeyedRateLimiter<String>,
}

/// 玩家：每秒 10 次。
pub fn player_quota() -> Quota {
    Quota::per_second(nz(10))
}

/// IP：每秒 30 次。
pub fn ip_quota() -> Quota {
    Quota::per_second(nz(30))
}

impl Limits {
    pub fn new() -> Self {
        Self {
            player: RateLimiter::keyed(player_quota()),
            ip: RateLimiter::keyed(ip_quota()),
            anon: RateLimiter::keyed(Quota::per_minute(nz(20))),
            recover: RateLimiter::keyed(Quota::per_minute(nz(10))),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::new()
    }
}

fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).expect("配额必须大于 0")
}

/// 客户端 IP：取 Nginx 设置的 X-Real-IP（Nginx 必须覆盖这个头，见 deploy/nginx.conf）。
/// 没有或不是合法 IP 时用 "unknown" 作为同一个桶。
pub fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .and_then(|s| s.parse::<IpAddr>().ok())
        .map(|ip| match ip {
            // IPv6 按 /64 计：同一个网段里换地址不能换来新的配额。
            IpAddr::V6(v6) => {
                let s = v6.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
            IpAddr::V4(_) => ip.to_string(),
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// 某个接口的 IP 限流，在处理函数里调用。
pub fn check_ip(
    limiter: &DefaultKeyedRateLimiter<String>,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    limiter
        .check_key(&client_ip(headers))
        .map_err(|_| ApiError::new(Code::TooMany))
}

/// 维护模式打开时，写接口（POST/PUT/PATCH/DELETE 的 `/api/*`，`/api/auth/logout` 除外）返回 503。
pub async fn maintenance_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let is_write = matches!(
        req.method(),
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    );
    let path = req.uri().path();
    if is_write && path.starts_with("/api/") && path != "/api/auth/logout" {
        let m = state.ops.maintenance();
        if m.on {
            return Err(ApiError::new(Code::Maintenance)
                .with("text", m.text)
                .with("until", m.until));
        }
    }
    Ok(next.run(req).await)
}

/// 写操作（POST/PUT/PATCH/DELETE）的 Origin 必须是游戏域名。
pub async fn origin_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let is_write = matches!(
        req.method(),
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    );
    // Bearer 头和 /api/auth/wx 不走 Origin 检查：浏览器跨站不能伪造 Authorization 头，
    // 而小游戏的网络请求不一定带 Origin。Cookie 请求仍然必须带游戏域名的 Origin。
    let exempt = crate::base::session::bearer_value(req.headers()).is_some()
        || req.uri().path() == "/api/auth/wx";
    if is_write && !exempt {
        let origin = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok());
        if origin != Some(state.config.origin.as_str()) {
            return Err(ApiError::new(Code::BadOrigin));
        }
    }
    Ok(next.run(req).await)
}

/// 每个 IP 每秒 30 次（所有 /api 请求）。
pub async fn ip_limit(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let ip = client_ip(req.headers());
    state
        .limits
        .ip
        .check_key(&ip)
        .map_err(|_| ApiError::new(Code::TooMany))?;
    Ok(next.run(req).await)
}

/// 所有响应都带的安全头（规格 5.3）。
pub async fn security_headers(req: Request<Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    let set = |headers: &mut HeaderMap, name: &'static str, value: &'static str| {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    };
    set(
        headers,
        "content-security-policy",
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ws: wss:; object-src 'none'; base-uri 'none'; form-action 'self'",
    );
    // HSTS 由前置 nginx（sites.d/sim.conf）统一输出，避免服务端与 nginx 重复添加两行 Strict-Transport-Security。
    set(headers, "x-content-type-options", "nosniff");
    set(headers, "referrer-policy", "no-referrer");
    resp
}

#[cfg(test)]
mod tests {
    // 这些检查在微秒内完成，远小于最快的回补间隔（玩家 100 毫秒），所以不依赖时钟。
    use super::*;

    #[test]
    fn player_quota_allows_10_in_a_burst_then_refuses_the_11th() {
        let lim: DefaultKeyedRateLimiter<i64> = RateLimiter::keyed(player_quota());
        for i in 1..=10 {
            assert!(lim.check_key(&7).is_ok(), "第 {i} 个应当通过");
        }
        assert!(lim.check_key(&7).is_err(), "第 11 个应当被拒");
        assert!(lim.check_key(&8).is_ok(), "其他玩家不受影响");
    }

    #[test]
    fn ip_quota_allows_30_in_a_burst_then_refuses_the_31st() {
        let lim: DefaultKeyedRateLimiter<String> = RateLimiter::keyed(ip_quota());
        let k = "203.0.113.1".to_string();
        for _ in 0..30 {
            assert!(lim.check_key(&k).is_ok());
        }
        assert!(lim.check_key(&k).is_err());
    }

    #[test]
    fn client_ip_uses_x_real_ip_and_ignores_garbage() {
        let mut h = HeaderMap::new();
        h.insert("x-real-ip", HeaderValue::from_static("198.51.100.9"));
        assert_eq!(client_ip(&h), "198.51.100.9");
        h.insert("x-real-ip", HeaderValue::from_static("not-an-ip"));
        assert_eq!(client_ip(&h), "unknown");
        assert_eq!(client_ip(&HeaderMap::new()), "unknown");
    }
}

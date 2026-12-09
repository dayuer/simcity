//! 请求防护的集成测试：Origin、限流、请求体上限、安全响应头（roadmap B4）。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use tower::ServiceExt;

const GOOD_ORIGIN: &str = "https://game.example";

async fn setup() -> (Router, AppState) {
    setup_inner(false).await
}

async fn setup_with_slow_limits() -> (Router, AppState) {
    setup_inner(true).await
}

async fn setup_inner(slow_limits: bool) -> (Router, AppState) {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some(GOOD_ORIGIN.to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    let mut state = AppState::new(pool, config);
    if slow_limits {
        state.limits = std::sync::Arc::new(server::base::guard::Limits {
            player: governor::RateLimiter::keyed(governor::Quota::per_hour(
                std::num::NonZeroU32::new(10).expect("10"),
            )),
            ip: governor::RateLimiter::keyed(governor::Quota::per_hour(
                std::num::NonZeroU32::new(30).expect("30"),
            )),
            ..server::base::guard::Limits::new()
        });
    }
    (router(state.clone()), state)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

fn anon_post(origin: Option<&str>, city: &str, ip: Option<&str>) -> Request<Body> {
    let mut b = Request::post("/api/auth/anon").header(header::CONTENT_TYPE, "application/json");
    if let Some(o) = origin {
        b = b.header(header::ORIGIN, o);
    }
    if let Some(ip) = ip {
        b = b.header("x-real-ip", ip);
    }
    b.body(Body::from(json!({ "city": city }).to_string()))
        .expect("请求")
}

#[tokio::test]
async fn write_with_wrong_origin_is_403_bad_origin() {
    let (app, _) = setup().await;
    let resp = send(
        &app,
        anon_post(Some("https://evil.example"), "jiangcheng", Some("198.51.100.1")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(resp).await, json!({ "error": "bad_origin" }));
}

#[tokio::test]
async fn write_without_origin_is_403_and_right_origin_passes_the_check() {
    let (app, _) = setup().await;
    let resp = send(&app, anon_post(None, "jiangcheng", Some("198.51.100.2"))).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    // 正确的 Origin 通过检查（城市不在列表里，所以是 400，而不是 403）。
    let resp = send(
        &app,
        anon_post(Some(GOOD_ORIGIN), "nowhere", Some("198.51.100.3")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reads_do_not_need_an_origin() {
    let (app, _) = setup().await;
    let resp = send(
        &app,
        Request::get("/api/health")
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn player_over_quota_gets_429_on_authenticated_routes() {
    // 用限流器直接耗尽配额（不依赖机器速度），再验证路由确实经过玩家限流。
    // 配额数值本身由 guard.rs 的单测检查（第 11 个被拒）。
    let (app, state) = setup_with_slow_limits().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&state.pool, &cookie).await;
    for _ in 0..10 {
        assert!(state.limits.player.check_key(&pid).is_ok());
    }
    let resp = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header("x-real-ip", "198.51.100.4")
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body_json(resp).await, json!({ "error": "too_many" }));
}
#[tokio::test]
async fn ip_over_quota_gets_429() {
    let (app, state) = setup_with_slow_limits().await;
    for _ in 0..30 {
        assert!(state
            .limits
            .ip
            .check_key(&"198.51.100.5".to_string())
            .is_ok());
    }
    let req = Request::get("/api/health")
        .header("x-real-ip", "198.51.100.5")
        .body(Body::empty())
        .expect("请求");
    assert_eq!(
        send(&app, req).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    // 另一个 IP 不受影响。
    let req = Request::get("/api/health")
        .header("x-real-ip", "198.51.100.50")
        .body(Body::empty())
        .expect("请求");
    assert_eq!(send(&app, req).await.status(), StatusCode::OK);
}
#[tokio::test]
async fn anon_endpoint_is_limited_per_ip() {
    let (app, state) = setup().await;
    for _ in 0..20 {
        assert!(state
            .limits
            .anon
            .check_key(&"198.51.100.6".to_string())
            .is_ok());
    }
    let resp = send(
        &app,
        anon_post(Some(GOOD_ORIGIN), "jiangcheng", Some("198.51.100.6")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    // 另一个 IP 仍可建号。
    let resp = send(
        &app,
        anon_post(Some(GOOD_ORIGIN), "jiangcheng", Some("198.51.100.7")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
}
#[tokio::test]
async fn body_over_256_kb_is_rejected() {
    let (app, _) = setup().await;
    let big = "a".repeat(300 * 1024);
    let resp = send(
        &app,
        anon_post(Some(GOOD_ORIGIN), &big, Some("198.51.100.8")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn security_headers_are_present() {
    let (app, _) = setup().await;
    let resp = send(
        &app,
        Request::get("/api/health")
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    let h = resp.headers();
    let csp = h
        .get("content-security-policy")
        .expect("CSP")
        .to_str()
        .expect("ascii");
    assert!(csp.contains("'wasm-unsafe-eval'"), "{csp}");
    assert!(csp.contains("default-src 'self'"), "{csp}");
    assert!(
        h.get("strict-transport-security").is_none(),
        "HSTS 由前置 nginx 统一添加，服务端不再重复输出"
    );
    assert_eq!(h.get("x-content-type-options").expect("nosniff"), "nosniff");
    assert_eq!(h.get("referrer-policy").expect("referrer"), "no-referrer");
}

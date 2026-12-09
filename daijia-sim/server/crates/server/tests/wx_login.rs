//! 微信小游戏登录（M3）：`POST /api/auth/wx`、Bearer 鉴权、Cookie 仍可用、WebSocket 握手带 token。
//! 微信接口用 mock 注入，测试里不访问外网。

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::wx::{WxClient, WxError, WxFuture, WxIdentity};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

/// 按 code 返回 openid 的假微信。不认识的 code 返回 InvalidCode，和真微信一样。
struct MockWx {
    openids: HashMap<&'static str, &'static str>,
}

impl WxClient for MockWx {
    fn jscode2session<'a>(&'a self, code: &'a str) -> WxFuture<'a> {
        Box::pin(async move {
            self.openids
                .get(code)
                .map(|o| WxIdentity {
                    openid: o.to_string(),
                })
                .ok_or(WxError::InvalidCode)
        })
    }
}

fn mock_state(pool: sqlx::PgPool, url: &str) -> AppState {
    let wx = MockWx {
        openids: HashMap::from([
            ("code-a1", "openid-a"),
            ("code-a2", "openid-a"),
            ("code-b1", "openid-b"),
        ]),
    };
    AppState::new(pool, common::config(url)).with_wx(Arc::new(wx))
}

async fn send(app: &axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = app.clone().oneshot(req).await.expect("响应");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, body)
}

/// 小游戏登录请求：不带 Origin（小游戏网络请求不保证带），只有 code。
fn wx_login_req(code: &str) -> Request<Body> {
    Request::post("/api/auth/wx")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "code": code }).to_string()))
        .expect("请求")
}

async fn wx_login(app: &axum::Router, code: &str) -> String {
    let (status, body) = send(app, wx_login_req(code)).await;
    assert_eq!(status, StatusCode::OK, "wx 登录 {code}");
    body["token"].as_str().expect("token 字段").to_string()
}

fn me_with_bearer(token: &str) -> Request<Body> {
    Request::get("/api/me")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("请求")
}

async fn player_by_openid(pool: &sqlx::PgPool, openid: &str) -> Option<(i64, Option<String>)> {
    sqlx::query_as("SELECT id, recovery_hash::text FROM players WHERE wx_openid = $1")
        .bind(openid)
        .fetch_optional(pool)
        .await
        .expect("查询玩家")
}

#[tokio::test]
async fn new_openid_creates_a_player_and_token_authenticates() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));

    let token = wx_login(&app, "code-a1").await;

    let (_id, recovery) = player_by_openid(&pool, "openid-a").await.expect("新建了玩家");
    assert!(recovery.is_none(), "小游戏账号没有恢复码");
    let (status, _) = send(&app, me_with_bearer(&token)).await;
    assert_eq!(status, StatusCode::OK, "Bearer 鉴权通过");
}

#[tokio::test]
async fn same_openid_reuses_the_same_player() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));

    let t1 = wx_login(&app, "code-a1").await;
    let t2 = wx_login(&app, "code-a2").await;

    assert_ne!(t1, t2, "每次登录发新会话");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM players WHERE wx_openid = 'openid-a'")
        .fetch_one(&pool)
        .await
        .expect("统计");
    assert_eq!(count, 1, "同一个 openid 只有一个玩家");
    let sessions: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT player_id) FROM sessions \
         WHERE player_id = (SELECT id FROM players WHERE wx_openid = 'openid-a')",
    )
    .fetch_one(&pool)
    .await
    .expect("统计会话");
    assert_eq!(sessions, 1, "两个 token 都指向同一个玩家");
    for t in [&t1, &t2] {
        let (status, _) = send(&app, me_with_bearer(t)).await;
        assert_eq!(status, StatusCode::OK);
    }
}

#[tokio::test]
async fn invalid_code_is_rejected_and_creates_nothing() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));

    let (status, body) = send(&app, wx_login_req("forged")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "wx_login_failed");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM players")
        .fetch_one(&pool)
        .await
        .expect("统计");
    assert_eq!(count, 0, "code 无效不建玩家");
}

#[tokio::test]
async fn empty_or_oversized_code_is_bad_body() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));

    let (status, body) = send(&app, wx_login_req("   ")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "bad_body");
    let long = "x".repeat(200);
    let (status, _) = send(&app, wx_login_req(&long)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn banned_wx_player_cannot_log_in() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));
    wx_login(&app, "code-b1").await;
    sqlx::query("UPDATE players SET banned = TRUE WHERE wx_openid = 'openid-b'")
        .execute(&pool)
        .await
        .expect("封号");

    let (status, body) = send(&app, wx_login_req("code-b1")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "unauthorized");
}

#[tokio::test]
async fn missing_token_is_rejected() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));

    let (status, _) = send(&app, Request::get("/api/me").body(Body::empty()).expect("请求")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(
        &app,
        Request::get("/api/me")
            .header(header::AUTHORIZATION, "Bearer not-a-real-token")
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "假 token 拒绝");
}

#[tokio::test]
async fn logout_with_bearer_revokes_that_token() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));
    let token = wx_login(&app, "code-a1").await;

    let (status, _) = send(
        &app,
        Request::post("/api/auth/logout")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&app, me_with_bearer(&token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "登出后 token 失效");
}

#[tokio::test]
async fn cookie_session_still_works_for_h5() {
    let (pool, url) = common::fresh_db().await;
    let app = router(mock_state(pool.clone(), &url));
    let cookie = common::anon_login(&app, "jiangcheng").await;

    let (status, _) = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "Cookie 鉴权照常");
}

#[tokio::test]
async fn unconfigured_app_secret_returns_503_without_network() {
    // common::config 不设 WX_APP_SECRET，所以用的是真实的 HttpWxClient，但它在没有 secret 时不发请求。
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));

    let (status, body) = send(&app, wx_login_req("code-a1")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], "wx_unavailable");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM players")
        .fetch_one(&pool)
        .await
        .expect("统计");
    assert_eq!(count, 0);
}

#[tokio::test]
async fn websocket_handshake_accepts_bearer_token_without_origin() {
    let (pool, url) = common::fresh_db().await;
    let state = mock_state(pool.clone(), &url);
    let app = router(state.clone());
    let token = wx_login(&app, "code-a1").await;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("监听");
    let addr = listener.local_addr().expect("地址");
    let served = router(state);
    tokio::spawn(async move {
        axum::serve(listener, served).await.expect("serve");
    });
    let ws_url = format!("ws://{addr}/ws");

    // 小游戏的 socket：只带 Authorization，不带 Origin。
    let mut req = ws_url.as_str().into_client_request().expect("请求");
    req.headers_mut()
        .insert(header::AUTHORIZATION, format!("Bearer {token}").parse().expect("头"));
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(req))
        .await
        .expect("不超时")
        .expect("Bearer 握手应当通过");
    use futures_util::StreamExt;
    let _ = stream.next().await;

    // 没有 token 也没有 Origin：握手被拒绝。
    let plain = ws_url.as_str().into_client_request().expect("请求");
    let res = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(plain))
        .await
        .expect("不超时");
    assert!(res.is_err(), "无 token 无 Origin 应当拒绝");
}

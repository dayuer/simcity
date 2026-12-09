//! 改公司名过微信内容安全接口（M5）：`POST /api/name`。微信接口用 mock 注入，测试里不访问外网。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::wx::{CheckFuture, TextVerdict, WxClient, WxError, WxFuture, WxIdentity};
use tower::ServiceExt;

/// 登录总能成功（openid 固定）；内容检查返回预设的结论，并记下被检查的 openid 和文字。
struct MockWx {
    verdict: Result<TextVerdict, WxError>,
    seen: std::sync::Mutex<Vec<(String, String)>>,
}

impl WxClient for MockWx {
    fn jscode2session<'a>(&'a self, _code: &'a str) -> WxFuture<'a> {
        Box::pin(async { Ok(WxIdentity { openid: "openid-a".to_string() }) })
    }
    fn msg_sec_check<'a>(&'a self, openid: &'a str, content: &'a str) -> CheckFuture<'a> {
        self.seen.lock().unwrap().push((openid.to_string(), content.to_string()));
        let v = self.verdict.clone();
        Box::pin(async move { v })
    }
}

async fn send(app: &axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = app.clone().oneshot(req).await.expect("响应");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn setup(verdict: Result<TextVerdict, WxError>) -> (axum::Router, Arc<MockWx>, sqlx::PgPool) {
    let (pool, url) = common::fresh_db().await;
    let wx = Arc::new(MockWx { verdict, seen: Default::default() });
    let state = AppState::new(pool.clone(), common::config(&url)).with_wx(wx.clone());
    (router(state), wx, pool)
}

async fn wx_token(app: &axum::Router) -> String {
    let (status, body) = send(
        app,
        Request::post("/api/auth/wx").header(header::CONTENT_TYPE, "application/json").body(Body::from(json!({ "code": "c" }).to_string())).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    body["token"].as_str().unwrap().to_string()
}

fn rename(token: &str, name: &str) -> Request<Body> {
    Request::post("/api/name")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "name": name }).to_string()))
        .unwrap()
}

async fn stored_name(pool: &sqlx::PgPool) -> Option<String> {
    sqlx::query_scalar("SELECT company_name FROM players").fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn wechat_player_name_passes_the_content_check() {
    let (app, wx, pool) = setup(Ok(TextVerdict::Pass)).await;
    let token = wx_token(&app).await;
    let (status, _) = send(&app, rename(&token, "夜鹰一号")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(stored_name(&pool).await.as_deref(), Some("夜鹰一号"));
    assert_eq!(*wx.seen.lock().unwrap(), vec![("openid-a".to_string(), "夜鹰一号".to_string())], "用玩家自己的 openid 检查这个名字");
}

#[tokio::test]
async fn risky_name_is_rejected_and_not_saved() {
    let (app, _wx, pool) = setup(Ok(TextVerdict::Risky)).await;
    let token = wx_token(&app).await;
    let (status, body) = send(&app, rename(&token, "夜鹰一号")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({ "error": "bad_name" }));
    assert_eq!(stored_name(&pool).await, None);
}

#[tokio::test]
async fn wechat_outage_fails_closed_with_503() {
    let (app, _wx, pool) = setup(Err(WxError::Upstream("连不上".into()))).await;
    let token = wx_token(&app).await;
    let (status, body) = send(&app, rename(&token, "夜鹰一号")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, json!({ "error": "wx_unavailable" }));
    assert_eq!(stored_name(&pool).await, None, "没查成就不保存");
}

#[tokio::test]
async fn unconfigured_server_allows_the_name_but_local_rules_still_apply() {
    let (app, _wx, pool) = setup(Err(WxError::Unconfigured)).await;
    let token = wx_token(&app).await;
    let (status, _) = send(&app, rename(&token, "官方车队")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "屏蔽词照样拒绝");
    let (status, _) = send(&app, rename(&token, "夜鹰一号")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "没配 AppSecret（开发环境）放行");
    assert_eq!(stored_name(&pool).await.as_deref(), Some("夜鹰一号"));
}

#[tokio::test]
async fn anonymous_h5_player_skips_the_wechat_check() {
    let (app, wx, pool) = setup(Ok(TextVerdict::Risky)).await; // 就算微信说违规，H5 匿名玩家也不会调它
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let (status, _) = send(
        &app,
        Request::post("/api/name")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": "夜鹰一号" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(wx.seen.lock().unwrap().is_empty());
    assert_eq!(stored_name(&pool).await.as_deref(), Some("夜鹰一号"));
}

type NameLogRow = (Option<String>, String, String, String, Option<String>);

async fn name_logs(pool: &sqlx::PgPool) -> Vec<NameLogRow> {
    sqlx::query_as(
        "SELECT old_name, new_name, source, verdict, operator FROM name_changes ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .expect("查改名记录")
}

#[tokio::test]
async fn name_changes_records_all_three_verdicts_and_skips_local_rejects() {
    // 1. 微信 Pass → pass；先改一次，再改第二次验证 old_name
    let (app, _wx, pool) = setup(Ok(TextVerdict::Pass)).await;
    let token = wx_token(&app).await;
    assert_eq!(send(&app, rename(&token, "夜鹰一号")).await.0, StatusCode::NO_CONTENT);
    // 本地校验拒绝不写记录
    assert_eq!(send(&app, rename(&token, "官方车队")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, rename(&token, "一")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(send(&app, rename(&token, "夜鹰二号")).await.0, StatusCode::NO_CONTENT);
    assert_eq!(
        name_logs(&pool).await,
        vec![
            (None, "夜鹰一号".to_string(), "player".to_string(), "pass".to_string(), None),
            (
                Some("夜鹰一号".to_string()),
                "夜鹰二号".to_string(),
                "player".to_string(),
                "pass".to_string(),
                None
            ),
        ]
    );

    // 2. 微信 Risky → risky，公司名不变
    let (app, _wx, pool) = setup(Ok(TextVerdict::Risky)).await;
    let token = wx_token(&app).await;
    assert_eq!(send(&app, rename(&token, "坏名字")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(stored_name(&pool).await, None);
    assert_eq!(
        name_logs(&pool).await,
        vec![(None, "坏名字".to_string(), "player".to_string(), "risky".to_string(), None)]
    );

    // 3. 微信 Unconfigured 与 H5 匿名 → unchecked
    let (app, _wx, pool) = setup(Err(WxError::Unconfigured)).await;
    let token = wx_token(&app).await;
    assert_eq!(send(&app, rename(&token, "开发车队")).await.0, StatusCode::NO_CONTENT);
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let (status, _) = send(
        &app,
        Request::post("/api/name")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": "网页车队" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        name_logs(&pool).await,
        vec![
            (None, "开发车队".to_string(), "player".to_string(), "unchecked".to_string(), None),
            (None, "网页车队".to_string(), "player".to_string(), "unchecked".to_string(), None),
        ]
    );
}

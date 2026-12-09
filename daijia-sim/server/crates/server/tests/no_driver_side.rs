//! DS-93：首发没有司机端。只设 DATABASE_URL、ORIGIN、RECOVERY_PEPPER 就能启动，
//! /api/auth/ticket、/api/admin/revoke、/api/admin/busy 不存在（404），匿名登录照常。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use tower::ServiceExt;

async fn app() -> Router {
    let (pool, url) = common::fresh_db().await;
    router(AppState::new(pool, common::config(&url)))
}

async fn post(app: &Router, path: &str, body: &str) -> Response<Body> {
    app.clone()
        .oneshot(
            Request::post(path)
                .header(header::ORIGIN, "https://game.example")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .expect("请求"),
        )
        .await
        .expect("响应")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn ticket_and_admin_routes_do_not_exist() {
    let app = app().await;

    for path in ["/api/auth/ticket", "/api/admin/revoke", "/api/admin/busy"] {
        let resp = post(&app, path, "{}").await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{path} 不应存在");
        assert_eq!(body_json(resp).await, json!({ "error": "not_found" }), "{path}");
    }

    // 其他接口照常：匿名登录可以建号。
    let resp = post(&app, "/api/auth/anon", r#"{"city":"jiangcheng"}"#).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
}

#[test]
fn config_needs_only_the_three_required_settings() {
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some("postgres://localhost/x".to_string()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    });
    assert!(config.is_ok());
}

//! 静态页面的集成测试。页面检查需要先构建前端（client 下 npm run build）；没有构建时跳过并说明。

mod common;

use std::path::Path;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use server::app::{router, AppState};
use server::base::config::Config;
use tower::ServiceExt;

async fn setup() -> Router {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    router(AppState::new(pool, config))
}

async fn get(app: &Router, path: &str) -> Response<Body> {
    app.clone()
        .oneshot(Request::get(path).body(Body::empty()).expect("请求"))
        .await
        .expect("请求")
}

fn built() -> bool {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/web/dist/index.html");
    if !dist.exists() {
        eprintln!("跳过：apps/web/dist 未构建（在 apps/web 下运行 npm run build）");
    }
    dist.exists()
}

#[tokio::test]
async fn index_is_served_without_cache_and_unknown_pages_get_it_too() {
    if !built() {
        return;
    }
    let app = setup().await;
    let resp = get(&app, "/").await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-cache"
    );
    assert!(resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/html"));

    let resp = get(&app, "/some/page").await;
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "单页应用：未知页面返回入口页"
    );
}

#[tokio::test]
async fn hashed_assets_are_cached_for_a_year_and_missing_ones_are_404() {
    if !built() {
        return;
    }
    let app = setup().await;
    let index = to_bytes(get(&app, "/").await.into_body(), usize::MAX)
        .await
        .expect("入口页");
    let html = String::from_utf8_lossy(&index);
    let asset = html
        .split('"')
        .find(|s| s.starts_with("/assets/") && s.ends_with(".js"))
        .expect("入口页引用了一个 assets 下的脚本")
        .to_string();

    let resp = get(&app, &asset).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp
        .headers()
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("immutable"));

    let resp = get(&app, "/assets/does-not-exist.js").await;
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "缺失的脚本不能被替换成 HTML"
    );
}

#[tokio::test]
async fn unknown_api_paths_still_return_the_json_error() {
    let app = setup().await;
    let resp = get(&app, "/api/nope").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let body = to_bytes(resp.into_body(), usize::MAX).await.expect("体");
    assert_eq!(&body[..], br#"{"error":"not_found"}"#);
}

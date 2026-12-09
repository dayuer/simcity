//! 运营配置集成测试（DS-334）：维护模式 503、/api/me 公告与维护字段、屏蔽词热刷新、乐观锁版本冲突。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::ops_config::{SetOpsConfigError, KEY_BLOCKED_WORDS, KEY_MAINTENANCE, KEY_NOTICE};
use sqlx::PgPool;
use tower::ServiceExt;

async fn setup() -> (Router, AppState, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url))
        .with_clock(Arc::new(|| 1_700_000_000_000));
    state.ops.reload(&pool).await.expect("加载运营配置");
    (router(state.clone()), state, pool)
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
    let resp = app.clone().oneshot(req).await.expect("请求");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读响应体");
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn maintenance_blocks_writes_with_503_but_allows_get_and_logout() {
    let (app, state, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;

    let v = state
        .ops
        .set(
            &pool,
            KEY_MAINTENANCE,
            json!({ "on": true, "until": 1_700_003_600_000_i64, "text": "停服维护中" }),
            1,
        )
        .await
        .expect("打开维护");
    assert_eq!(v, 2);

    // POST /api/daijia/cmd → 503 + error=maintenance + text + until，且带安全头
    let (status, headers, body) = send(
        &app,
        Request::post("/api/daijia/cmd")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "cmdId": "m-1", "baseVersion": 1, "cmd": { "type": "hire" } }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], json!("maintenance"));
    assert_eq!(body["text"], json!("停服维护中"));
    assert_eq!(body["until"], json!(1_700_003_600_000_i64));
    assert!(headers.contains_key("x-content-type-options"));

    // GET /api/me 照常，带 maintenance 字段
    let (status, _, me_body) = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        me_body["maintenance"],
        json!({ "until": 1_700_003_600_000_i64, "text": "停服维护中" })
    );

    // POST /api/auth/logout 除外
    let (status, _, _) = send(
        &app,
        Request::post("/api/auth/logout")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn me_returns_active_notice_and_hides_expired_notice() {
    let (app, state, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;

    // 有效公告（until > clock）
    state
        .ops
        .set(
            &pool,
            KEY_NOTICE,
            json!({ "id": "n-1", "text": "今晚双倍奖励", "until": 1_700_001_000_000_i64 }),
            1,
        )
        .await
        .expect("设置公告");

    let (status, _, body) = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["notice"],
        json!({ "id": "n-1", "text": "今晚双倍奖励", "until": 1_700_001_000_000_i64 })
    );
    assert_eq!(body["maintenance"], Value::Null);

    // 过期公告（until <= clock）→ null
    state
        .ops
        .set(
            &pool,
            KEY_NOTICE,
            json!({ "id": "n-2", "text": "过期公告", "until": 1_700_000_000_000_i64 }),
            2,
        )
        .await
        .expect("设置过期公告");
    let (_, _, body) = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(body["notice"], Value::Null);
}

#[tokio::test]
async fn blocked_words_reload_from_db_and_set_rejects_version_conflict() {
    let (app, state, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;

    // 版本不符返回冲突
    let err = state
        .ops
        .set(
            &pool,
            KEY_BLOCKED_WORDS,
            json!({ "words": ["测试屏蔽"] }),
            999,
        )
        .await
        .expect_err("版本不符应冲突");
    assert!(matches!(err, SetOpsConfigError::VersionConflict));

    // 直接改库后 reload，新词立即生效
    sqlx::query("UPDATE ops_config SET value = '{\"words\":[\"黑名单\"]}'::jsonb WHERE key = $1")
        .bind(KEY_BLOCKED_WORDS)
        .execute(&pool)
        .await
        .expect("改库");
    state.ops.reload(&pool).await.expect("刷新缓存");

    let (status, _, _) = send(
        &app,
        Request::post("/api/name")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": "黑名单车队" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 原来的词不在新表里时放行
    let (status, _, _) = send(
        &app,
        Request::post("/api/name")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": "官方车队" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

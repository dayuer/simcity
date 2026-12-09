//! 离线战报与已读标记集成测试（DS-56）。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use sqlx::PgPool;
use tower::ServiceExt;

/// 固定的非休赛期时钟：周一 10:00 CST。
const NON_OFFSEASON_MS: i64 = (316_800 + 10 * 3600) * 1000;

async fn setup() -> (Router, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url))
        .with_clock(Arc::new(|| NON_OFFSEASON_MS));
    (router(state), pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn get_me(app: &Router, cookie: &str) -> Value {
    let resp = send(
        app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    body_json(resp).await
}

#[tokio::test]
async fn offline_turf_attack_appears_in_next_me_and_disappears_after_mark_read() {
    let (app, pool) = setup().await;
    let cookie_a = common::anon_login(&app, "jiangcheng").await;
    let cookie_b = common::anon_login(&app, "jiangcheng").await;
    let pid_a = common::player_of(&pool, &cookie_a).await;
    let pid_b = common::player_of(&pool, &cookie_b).await;

    // A 占领 4 号商圈。
    sqlx::query(
        "UPDATE saves SET tokens = 2, tokens_at = to_timestamp(($2)::float8 / 1000.0) WHERE player_id = $1",
    )
    .bind(pid_a)
    .bind(NON_OFFSEASON_MS)
    .execute(&pool)
    .await
    .unwrap();
    let claim_resp = send(
        &app,
        Request::post("/api/turf/challenge")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_a}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"slot":4}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(claim_resp.status(), StatusCode::OK);

    // 把 4 号商圈护盾清掉，并给 B 极高战力确保进攻必胜（验证离线被抢产生战报）。
    sqlx::query("UPDATE turfs SET shield_until = NULL WHERE slot = 4")
        .execute(&pool)
        .await
        .unwrap();
    let mut big_state = daijia::new_state();
    for _ in 0..8 {
        big_state.drivers.push(big_state.drivers[0].clone());
    }
    big_state.drivers.iter_mut().for_each(|d| {
        d.skill = 10.0;
        d.morale = 100;
    });
    sqlx::query(
        "UPDATE saves SET data = $2, tokens = 2, tokens_at = to_timestamp(($3)::float8 / 1000.0) WHERE player_id = $1",
    )
    .bind(pid_b)
    .bind(serde_json::to_value(&big_state).unwrap())
    .bind(NON_OFFSEASON_MS)
    .execute(&pool)
    .await
    .unwrap();

    // B 发起挑战（A 未连 WS）。
    let atk_resp = send(
        &app,
        Request::post("/api/turf/challenge")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_b}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"slot":4}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(atk_resp.status(), StatusCode::OK);
    let atk_json = body_json(atk_resp).await;
    assert_eq!(atk_json["won"], true, "高战力应抢占成功: {atk_json}");

    // A 下次调用 /api/me 应带回这条未读战报。
    let me_a = get_me(&app, &cookie_a).await;
    assert!(me_a["districtId"].is_i64());
    let reports = me_a["reports"].as_array().expect("reports 数组");
    assert_eq!(reports.len(), 1, "应带回 1 条未读战报: {me_a}");
    let r = &reports[0];
    assert_eq!(r["slot"], 4);
    assert_eq!(r["attackerId"], pid_b);
    assert_eq!(r["won"], true);
    let report_id = r["id"].as_i64().unwrap();

    // B 不能标记 A 的战报已读。
    let read_by_b = send(
        &app,
        Request::post("/api/reports/read")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_b}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "upTo": report_id }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(read_by_b.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get_me(&app, &cookie_a).await["reports"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // A 标记已读后，/api/me 不再返回该战报。
    let read_by_a = send(
        &app,
        Request::post("/api/reports/read")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_a}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "upTo": report_id }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(read_by_a.status(), StatusCode::NO_CONTENT);

    let me_a_after = get_me(&app, &cookie_a).await;
    assert_eq!(me_a_after["reports"], json!([]));
}

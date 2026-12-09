//! 商圈归属快照与地盘费结算集成测试（DS-53）。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use sqlx::PgPool;
use tower::ServiceExt;

/// 固定的非休赛期时钟：周一 10:00 CST，避免周日 22:00-24:00 偶发 409 offseason。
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

async fn claim_slot(app: &Router, cookie: &str, slot: i16) {
    let resp = send(
        app,
        Request::post("/api/turf/challenge")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(r#"{{"slot":{slot}}}"#)))
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let v = body_json(resp).await;
    assert_eq!(v["won"], true, "空位挑战应直接占领: {v}");
}

#[tokio::test]
async fn owner_gets_owned_slots_in_ctx_and_two_percent_turf_fee_from_other_player_night() {
    let (app, pool) = setup().await;
    let cookie_a = common::anon_login(&app, "jiangcheng").await;
    let cookie_b = common::anon_login(&app, "jiangcheng").await;
    let pid_a = common::player_of(&pool, &cookie_a).await;
    let pid_b = common::player_of(&pool, &cookie_b).await;

    // A 占领 0、1、2 号商圈（最多 3 个）。
    sqlx::query(
        "UPDATE saves SET tokens = 3, tokens_at = to_timestamp(($2)::float8 / 1000.0) WHERE player_id = $1",
    )
    .bind(pid_a)
    .bind(NON_OFFSEASON_MS)
    .execute(&pool)
    .await
    .unwrap();
    claim_slot(&app, &cookie_a, 0).await;
    claim_slot(&app, &cookie_a, 1).await;
    claim_slot(&app, &cookie_a, 2).await;

    // A 开一晚确认 ctx.ownedSlots 带上 [0, 1, 2]，然后直接结束这一晚以便后续 /api/me 入账。
    let start_a = send(
        &app,
        Request::post("/api/daijia/run/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_a}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(start_a.status(), StatusCode::OK);
    let start_a_json = body_json(start_a).await;
    assert_eq!(start_a_json["ctx"]["ownedSlots"], json!([0, 1, 2]));
    let night_a = start_a_json["nightId"].as_i64().unwrap();
    let finish_a = send(
        &app,
        Request::post("/api/daijia/run/finish")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_a}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "nightId": night_a, "inputLog": [], "checkpoints": [] }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(finish_a.status(), StatusCode::OK);

    let cash_a_before = get_me(&app, &cookie_a).await["state"]["cash"].as_i64().unwrap();

    // 自动派单常开后无需再开 up.auto，B 直接空操作日志结算。
    let start_b = send(
        &app,
        Request::post("/api/daijia/run/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_b}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(start_b.status(), StatusCode::OK);
    let start_b_json = body_json(start_b).await;
    assert_eq!(start_b_json["ctx"]["ownedSlots"], json!([]));
    let night_b = start_b_json["nightId"].as_i64().unwrap();

    let finish_b = send(
        &app,
        Request::post("/api/daijia/run/finish")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_b}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "nightId": night_b, "inputLog": [], "checkpoints": [] }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(finish_b.status(), StatusCode::OK);
    let finish_b_json = body_json(finish_b).await;

    let slot_fares = finish_b_json["result"]["slotFares"]
        .as_array()
        .expect("slotFares 数组");
    assert_eq!(slot_fares.len(), server::games::daijia::district::model::TURF_COUNT);
    let expected_fee: i64 = [0_usize, 1, 2]
        .into_iter()
        .map(|s| slot_fares[s].as_i64().unwrap() * 2 / 100)
        .sum();
    assert!(expected_fee > 0, "B 必须在 A 的商圈完成订单并产生地盘费: {slot_fares:?}");

    // 确认系统出钱：B 本人不产生负地盘费流水。
    let b_fee_cnt: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger WHERE player_id = $1 AND kind = 'turf_fee'",
    )
    .bind(pid_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(b_fee_cnt, 0);

    // A 下一次 /api/me 现金增加且等于 B 在 A 商圈车费的 2%。
    let cash_a_after = get_me(&app, &cookie_a).await["state"]["cash"].as_i64().unwrap();
    assert_eq!(cash_a_after - cash_a_before, expected_fee);
}

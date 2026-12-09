//! DS-342：GM 批量补偿（现金流水、储备/出车令直加、单号去重、request_id 幂等）集成测试。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use ops_protocol::{GrantOutcome, GrantStatus};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn gm_post(
    app: &axum::Router,
    path: &str,
    body: Value,
    request_id: &str,
    now_ms: i64,
) -> (StatusCode, Vec<u8>) {
    let resp = app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            path,
            serde_json::to_vec(&body).unwrap(),
            request_id,
            now_ms,
        ))
        .await
        .unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec();
    (status, bytes)
}

#[tokio::test]
async fn grants_dedup_by_key_idempotent_by_request_id_and_exceeds_cap() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let c1 = common::anon_login(&player_app, "jiangcheng").await;
    let p1 = common::player_of(&pool, &c1).await;

    // 模拟玩家有一晚正在进行中，验证 charges/tokens 仍可发放
    sqlx::query(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot) \
         VALUES ($1, 'daijia', 'running', 58, 1, '{}'::jsonb)",
    )
    .bind(p1)
    .execute(&pool)
    .await
    .unwrap();

    let (before_charges, before_tokens): (i32, i32) =
        sqlx::query_as("SELECT charges, tokens FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();

    let body = json!({
        "key": "comp-2026-01",
        "note": "停服补偿",
        "items": [
            { "playerId": p1, "kind": "cash", "amount": 1500 },
            { "playerId": p1, "kind": "charges", "amount": 20 },
            { "playerId": p1, "kind": "tokens", "amount": 15 },
            { "playerId": 999999, "kind": "cash", "amount": 100 },
            { "playerId": p1, "kind": "cash", "amount": 0 },
            { "playerId": p1, "kind": "gold", "amount": 10 }
        ]
    });

    // 第一次提交
    let req1 = "550e8400-e29b-41d4-a716-446655440401";
    let (st, bytes1) = gm_post(&gm_app, "/gm/v1/grants", body.clone(), req1, now_ms).await;
    assert_eq!(st, StatusCode::OK);
    let out1: Vec<GrantOutcome> = serde_json::from_slice(&bytes1).unwrap();
    assert_eq!(out1.len(), 6);
    assert_eq!(out1[0].status, GrantStatus::Granted);
    assert_eq!(out1[1].status, GrantStatus::Granted);
    assert_eq!(out1[2].status, GrantStatus::Granted);
    assert_eq!(out1[3].status, GrantStatus::Refused);
    assert_eq!(out1[4].status, GrantStatus::Refused);
    assert_eq!(out1[5].status, GrantStatus::Refused);

    // 同一 request_id 重发返回第一次的完整结果（仍然是 Granted）
    let (st, bytes1_retry) = gm_post(&gm_app, "/gm/v1/grants", body.clone(), req1, now_ms).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bytes1, bytes1_retry);

    // 同一 key 用不同 request_id 再提交一次：已发过的变为 AlreadyGranted
    let req2 = "550e8400-e29b-41d4-a716-446655440402";
    let (st, bytes2) = gm_post(&gm_app, "/gm/v1/grants", body, req2, now_ms).await;
    assert_eq!(st, StatusCode::OK);
    let out2: Vec<GrantOutcome> = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(out2[0].status, GrantStatus::AlreadyGranted);
    assert_eq!(out2[1].status, GrantStatus::AlreadyGranted);
    assert_eq!(out2[2].status, GrantStatus::AlreadyGranted);

    // 储备与出车令均超过上限且只加了一次
    let (after_charges, after_tokens): (i32, i32) =
        sqlx::query_as("SELECT charges, tokens FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(after_charges, before_charges + 20);
    assert_eq!(after_tokens, before_tokens + 15);

    // 流水表有 3 条记录（cash / charges / tokens）
    let ledger_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger WHERE player_id = $1")
        .bind(p1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(ledger_count, 3);

    // 结束运行中的夜后，调 /api/me 现金到账 1500 且只到账一次
    sqlx::query("UPDATE runs SET status = 'finished', settled_at = now() WHERE player_id = $1")
        .bind(p1)
        .execute(&pool)
        .await
        .unwrap();
    let cash_before: i64 =
        sqlx::query_scalar("SELECT (data->>'cash')::BIGINT FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    let me_resp = player_app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);
    let cash_after: i64 =
        sqlx::query_scalar("SELECT (data->>'cash')::BIGINT FROM saves WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cash_after, cash_before + 1500);
}

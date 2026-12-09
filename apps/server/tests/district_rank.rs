//! `/api/district` 与排行榜节流推送集成测试（DS-54）。

mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::games::daijia::district::rank::RankCache;
use server::base::jobs::STALE_AFTER_MS;
use server::games::daijia::jobs::expire_stale_nights_notify;
use server::base::engine::GameEngine;
use simcore::RunOutcome;
use server::base::clock::now_ms;
use server::games::daijia::routes::me::SIM_VERSION;
use tower::ServiceExt;

fn fixed_night_engine(net: i64) -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        move |start, _ctx, _seed, _inputs| {
            let mut next = start.clone();
            let cash = next["cash"].as_i64().unwrap_or(0) + net;
            next["cash"] = json!(cash);
            Ok(RunOutcome {
                state: next,
                result: json!({ "net": net, "bankrupt": false }),
                hash: "fixed_hash".to_string(),
                checkpoints: Vec::new(),
                checkpoint_ticks: daijia::config::cfg().night.checkpoint_ticks,
                ledger: Vec::new(),
            })
        },
    )))
}

async fn recv_rank_changed(
    rx: &mut tokio::sync::broadcast::Receiver<String>,
) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let msg = rx.recv().await.unwrap();
            let v: Value = serde_json::from_str(&msg).unwrap();
            if v["t"] == "rank.changed" {
                return v;
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn api_district_returns_12_turfs_two_leaderboards_and_online_players() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    let app = router(state.clone());

    let c1 = common::anon_login(&app, "jiangcheng").await;
    let c2 = common::anon_login(&app, "jiangcheng").await;
    let (p1, did): (i64, i64) = sqlx::query_as(
        "SELECT id, district_id FROM players ORDER BY id ASC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE players SET company_name = '飞驰车队' WHERE id = $1")
        .bind(p1)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE saves SET cumulative_earned = 9500 WHERE player_id = $1")
        .bind(p1)
        .execute(&pool)
        .await
        .unwrap();

    // 模拟 p1 在线连接。
    let _handle = state.ws.register(p1, did, [1u8; 32]);

    let req = Request::builder()
        .uri("/api/district")
        .header(header::COOKIE, format!("__Host-sid={c2}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), 1024 * 128)
        .await
        .unwrap();
    let val: Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(val["turfs"].as_array().unwrap().len(), 12);
    assert_eq!(val["earnedRank"].as_array().unwrap().len(), 2);
    assert_eq!(val["earnedRank"][0]["companyName"], "飞驰车队");
    assert_eq!(val["earnedRank"][0]["score"], 9500);
    assert!(val["seasonRank"].is_array());
    assert_eq!(val["online"].as_array().unwrap().len(), 1);
    assert_eq!(val["online"][0]["playerId"], p1);
    let _ = c1;
}

#[tokio::test]
async fn multiple_rank_changes_within_window_push_once() {
    let (pool, url) = common::fresh_db().await;
    // 用 300ms 窗口验证节流合并行为，既快速又确定。
    let ranks = Arc::new(RankCache::new(
        Duration::from_millis(300),
        Duration::from_secs(10),
    ));
    let state = AppState::new(pool.clone(), common::config(&url)).with_ranks(ranks.clone());
    let app = router(state.clone());

    let _c1 = common::anon_login(&app, "jiangcheng").await;
    let (p1, did): (i64, i64) =
        sqlx::query_as("SELECT id, district_id FROM players LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();

    let mut handle = state.ws.register(p1, did, [2u8; 32]);

    // 首次变化立即推一次（t=0）；随后在窗口内连续触发 5 次变化，窗口结束时只再推 1 次。
    ranks.notify_rank_changed(pool.clone(), state.ws.clone(), did);
    tokio::time::sleep(Duration::from_millis(50)).await;
    for _ in 0..5 {
        ranks.notify_rank_changed(pool.clone(), state.ws.clone(), did);
    }

    tokio::time::sleep(Duration::from_millis(450)).await;

    let mut received = 0;
    while let Ok(msg) = handle.group_rx.try_recv() {
        let v: Value = serde_json::from_str(&msg).unwrap();
        if v["t"] == "rank.changed" {
            received += 1;
        }
    }
    assert_eq!(received, 2, "首次立即 1 次 + 窗口内 5 次合并为 1 次 = 共 2 次");
}

#[tokio::test]
async fn night_finish_refreshes_earned_rank_and_pushes_rank_changed() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::with_engine(pool.clone(), common::config(&url), fixed_night_engine(500));
    let app = router(state.clone());

    let c1 = common::anon_login(&app, "jiangcheng").await;
    let (p1, did): (i64, i64) =
        sqlx::query_as("SELECT id, district_id FROM players LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut handle = state.ws.register(p1, did, [3u8; 32]);

    // 先读一次 /api/district 预热缓存（此时身家为 0）。
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/district")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let before: Value =
        serde_json::from_slice(&axum::body::to_bytes(resp.into_body(), 1024 * 64).await.unwrap())
            .unwrap();
    assert_eq!(before["earnedRank"][0]["score"], 0);

    // 开夜并结算。
    let start_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/daijia/run/start")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://game.example")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::from(format!(r#"{{"simVersion":{SIM_VERSION}}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::OK);
    let start_body: Value = serde_json::from_slice(
        &axum::body::to_bytes(start_resp.into_body(), 1024 * 64)
            .await
            .unwrap(),
    )
    .unwrap();
    let night_id = start_body["nightId"].as_i64().unwrap();

    let finish_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/daijia/run/finish")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://game.example")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::from(format!(
                    r#"{{"nightId":{night_id},"inputLog":[],"checkpoints":[]}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finish_resp.status(), StatusCode::OK);

    let pushed = recv_rank_changed(&mut handle.group_rx).await;
    assert_eq!(pushed["earned"][0]["score"], 500);

    let after_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/district")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let after: Value = serde_json::from_slice(
        &axum::body::to_bytes(after_resp.into_body(), 1024 * 64)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(after["earnedRank"][0]["score"], 500);
}

#[tokio::test]
async fn batch_refreshes_earned_rank_and_pushes_rank_changed() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::with_engine(pool.clone(), common::config(&url), fixed_night_engine(500));
    let app = router(state.clone());

    let c1 = common::anon_login(&app, "jiangcheng").await;
    let (p1, did): (i64, i64) =
        sqlx::query_as("SELECT id, district_id FROM players LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "UPDATE saves SET charges = 2 WHERE player_id = $1",
    )
    .bind(p1)
    .execute(&pool)
    .await
    .unwrap();

    let mut handle = state.ws.register(p1, did, [4u8; 32]);
    // 预热缓存。
    let _ = state.ranks.get_or_load(&pool, did).await.unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/night/batch")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://game.example")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::from(format!(r#"{{"simVersion":{SIM_VERSION}}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let pushed = recv_rank_changed(&mut handle.group_rx).await;
    assert_eq!(pushed["earned"][0]["score"], 1000);

    let board = state.ranks.get_or_load(&pool, did).await.unwrap();
    assert_eq!(board.earned[0].score, 1000);
}

#[tokio::test]
async fn expired_night_job_refreshes_earned_rank_and_pushes_rank_changed() {
    let (pool, url) = common::fresh_db().await;
    let engine: Arc<dyn GameEngine> = fixed_night_engine(500);
    let srv: Arc<dyn server::base::game_server::GameServer> =
        Arc::new(server::games::daijia::DaijiaServer::new(engine.clone()));
    let state = AppState::with_engine(pool.clone(), common::config(&url), engine.clone());
    let app = router(state.clone());

    let c1 = common::anon_login(&app, "jiangcheng").await;
    let (p1, did): (i64, i64) =
        sqlx::query_as("SELECT id, district_id FROM players LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut handle = state.ws.register(p1, did, [5u8; 32]);
    let _ = state.ranks.get_or_load(&pool, did).await.unwrap();

    let start_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/daijia/run/start")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://game.example")
                .header(header::COOKIE, format!("__Host-sid={c1}"))
                .body(Body::from(format!(r#"{{"simVersion":{SIM_VERSION}}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::OK);

    // 模拟已超过 2 小时未结算，触发后台过期结算任务。
    let settled = expire_stale_nights_notify(
        &pool,
        &srv,
        &state.ws,
        &state.ranks,
        now_ms() + STALE_AFTER_MS + 60_000,
    )
    .await
    .unwrap();
    assert_eq!(settled, 1);

    let pushed = recv_rank_changed(&mut handle.group_rx).await;
    assert_eq!(pushed["earned"][0]["score"], 500);

    let board = state.ranks.get_or_load(&pool, did).await.unwrap();
    assert_eq!(board.earned[0].score, 500);
}

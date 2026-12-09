//! DS-356：GET /gm/v1/events 游标分页、limit 上限、未签名 401、清单含 events.read。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use ops_protocol::{GameEventRecord, Manifest};
use tower::ServiceExt;

async fn get(app: &axum::Router, path: &str, now_ms: i64) -> (StatusCode, Vec<u8>) {
    let resp = app
        .clone()
        .oneshot(common::signed_gm_request("GET", path, vec![], "00000000-0000-4000-8000-0000000000e1", now_ms))
        .await
        .unwrap();
    let status = resp.status();
    (status, to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec())
}

#[tokio::test]
async fn gm_events_pagination_and_auth() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;
    sqlx::query("DELETE FROM game_events").execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO game_events (player_id, kind, data) \
         SELECT $1, 'ad_claimed', '{}'::jsonb FROM generate_series(1, 1005)",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();

    // 清单含 events.read
    let (st, b) = get(&gm_app, "/gm/v1/manifest", now_ms).await;
    assert_eq!(st, StatusCode::OK);
    let m: Manifest = serde_json::from_slice(&b).unwrap();
    assert!(m.capabilities.iter().any(|c| c == "events.read"));

    // 默认 limit 500，升序
    let (st, b) = get(&gm_app, "/gm/v1/events", now_ms).await;
    assert_eq!(st, StatusCode::OK);
    let page1: Vec<GameEventRecord> = serde_json::from_slice(&b).unwrap();
    assert_eq!(page1.len(), 500);
    assert!(page1.windows(2).all(|w| w[0].id < w[1].id));
    assert_eq!(page1[0].kind, "ad_claimed");
    assert_eq!(page1[0].player_id, pid);

    // 游标：after=最后一条 id，limit=3
    let last = page1.last().unwrap().id;
    let (_, b) = get(&gm_app, &format!("/gm/v1/events?after={last}&limit=3"), now_ms).await;
    let page2: Vec<GameEventRecord> = serde_json::from_slice(&b).unwrap();
    assert_eq!(page2.len(), 3);
    assert!(page2[0].id > last);

    // limit 超 1000 按 1000
    let (st, b) = get(&gm_app, "/gm/v1/events?limit=5000", now_ms).await;
    assert_eq!(st, StatusCode::OK);
    let big: Vec<GameEventRecord> = serde_json::from_slice(&b).unwrap();
    assert_eq!(big.len(), 1000);

    // 翻到末尾
    let last = big.last().unwrap().id;
    let (_, b) = get(&gm_app, &format!("/gm/v1/events?after={last}&limit=1000"), now_ms).await;
    let tail: Vec<GameEventRecord> = serde_json::from_slice(&b).unwrap();
    assert_eq!(tail.len(), 5);

    // 未签名 401
    let resp = gm_app
        .clone()
        .oneshot(Request::builder().uri("/gm/v1/events").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

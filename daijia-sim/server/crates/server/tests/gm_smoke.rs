//! DS-339：GM 路由签名校验、manifest、501 占位与 with_idempotency 并发幂等测试。

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use ops_protocol::{Manifest, PROTOCOL_VERSION};
use serde_json::{json, Value};
use tower::ServiceExt;

#[tokio::test]
async fn gm_manifest_and_auth_checks() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool, common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    // 1. 正确签名拿到 manifest
    let req_id = "550e8400-e29b-41d4-a716-446655440001";
    let resp = app
        .clone()
        .oneshot(common::signed_gm_request(
            "GET",
            "/gm/v1/manifest",
            vec![],
            req_id,
            now_ms,
        ))
        .await
        .expect("response");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let manifest: Manifest = serde_json::from_slice(&bytes).expect("反序列化为 Manifest");
    assert_eq!(manifest.protocol, PROTOCOL_VERSION);
    assert_eq!(manifest.game.id, "daijia");
    assert_eq!(manifest.game.name, "超级代驾");
    assert_eq!(manifest.capabilities.len(), 10);
    assert_eq!(manifest.chapters.len(), 5);
    let gp = manifest
        .gameplay_config
        .expect("gameplayConfig 应当已配置");
    assert_eq!(gp.repo, "dayuer/sim-daijia");
    assert_eq!(gp.path, "config/games/daijia.jsonc");
    assert!(gp.schema.get("properties").is_some());
    assert!(manifest.ops_config.contains_key("maintenance"));
    assert!(manifest.ops_config.contains_key("notice"));
    assert!(manifest.ops_config.contains_key("blockedWords"));

    // 2. 不签 -> 401
    let resp = app
        .clone()
        .oneshot(
            Request::get("/gm/v1/manifest")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 3. 签错 -> 401
    let mut bad_req = common::signed_gm_request(
        "GET",
        "/gm/v1/manifest",
        vec![],
        req_id,
        now_ms,
    );
    bad_req.headers_mut().insert(
        ops_protocol::HEADER_SIGNATURE,
        "0".repeat(64).parse().unwrap(),
    );
    let resp = app.clone().oneshot(bad_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 4. 过期（超过 60 秒）-> 401
    let expired_req = common::signed_gm_request(
        "GET",
        "/gm/v1/manifest",
        vec![],
        req_id,
        now_ms - 60_001,
    );
    let resp = app.clone().oneshot(expired_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 5. 过期（未来超过 60 秒）-> 401
    let future_req = common::signed_gm_request(
        "GET",
        "/gm/v1/manifest",
        vec![],
        "550e8400-e29b-41d4-a716-446655440002",
        now_ms + 60_001,
    );
    let resp = app.clone().oneshot(future_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn with_idempotency_runs_once_under_concurrency() {
    let (pool, _url) = common::fresh_db().await;
    let request_id = uuid::Uuid::from_u128(0x550e8400_e29b_41d4_a716_446655440099);
    let exec_count = Arc::new(AtomicUsize::new(0));

    let mut handles = Vec::new();
    for i in 0..6 {
        let pool = pool.clone();
        let exec_count = exec_count.clone();
        handles.push(tokio::spawn(async move {
            server::base::gm::with_idempotency(
                &pool,
                request_id,
                "ops-admin",
                "test.action",
                "player:1",
                |conn| {
                    let exec_count = exec_count.clone();
                    Box::pin(async move {
                        let seq = exec_count.fetch_add(1, Ordering::SeqCst) + 1;
                        // 模拟事务内写入，确保并发者都在等待提交后返回同一结果
                        sqlx::query("SELECT 1")
                            .execute(conn)
                            .await
                            .map_err(server::base::gm::GmErrorResp::from)?;
                        Ok(json!({ "ok": true, "seq": seq, "caller": i }))
                    })
                },
            )
            .await
            .expect("with_idempotency")
        }));
    }

    let results: Vec<Value> = futures_util::future::join_all(handles)
        .await
        .into_iter()
        .map(|r| r.expect("join"))
        .collect();

    assert_eq!(exec_count.load(Ordering::SeqCst), 1, "并发重发只能执行一次");
    for r in &results {
        assert_eq!(r, &results[0], "所有并发调用必须返回完全相同的响应");
    }
}

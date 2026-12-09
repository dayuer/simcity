//! DS-343：GM 回档预览、执行、前提检查（running/超出 N 晚返回 409）与幂等测试。

mod common;

use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::StatusCode;
use ops_protocol::{RestorePreview, RestoreResult};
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
async fn restore_prechecks_dry_run_execute_and_idempotency() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let mut cfg = common::gm_config(&url);
    cfg.gm_restore_max_nights = 2; // 限制只能回档最近 2 晚
    let state = server::app::AppState::new(pool.clone(), cfg)
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    // 准备 3 晚已结算的夜晚（n1 超出最近 2 晚；n2 和 n3 在范围内）
    let n1: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, started_at, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 1, \
                 '{\"state\":{\"day\":1,\"ch\":1,\"cash\":1000},\"cumulativeEarned\":100}'::jsonb, \
                 now() - interval '3 hours', now() - interval '2 hours 50 minutes') \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let n2: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, started_at, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 2, \
                 '{\"state\":{\"day\":2,\"ch\":1,\"cash\":2500},\"cumulativeEarned\":1600}'::jsonb, \
                 now() - interval '2 hours', now() - interval '1 hour 50 minutes') \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let n3: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, started_at, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 3, \
                 '{\"state\":{\"day\":3,\"ch\":1,\"cash\":3200},\"cumulativeEarned\":2300}'::jsonb, \
                 now() - interval '1 hour', now() - interval '50 minutes') \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    // 更新当前存档为第 4 天
    sqlx::query(
        "UPDATE saves SET data = '{\"day\":4,\"ch\":2,\"cash\":5000}'::jsonb, cumulative_earned = 4100 WHERE player_id = $1",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();

    // 插入两笔流水：一笔在 n2 之后已入账（gm_grant），一笔未入账
    sqlx::query(
        "INSERT INTO ledger (player_id, game, amount, kind, dedup_key, created_at, applied_at) \
         VALUES ($1, 'daijia', 500, 'gm_grant', 'g1:1:cash', now() - interval '30 minutes', now() - interval '20 minutes')",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ledger (player_id, game, amount, kind) VALUES ($1, 'daijia', 300, 'turf_fee')")
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();

    // 1. n1 超出最近 2 晚 -> 409
    let (st, _) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/restore"),
        json!({ "nightId": n1, "dryRun": true }),
        "550e8400-e29b-41d4-a716-446655440601",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // 2. 插入一晚 running，预览和执行都返回 409
    let n_run: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot) \
         VALUES ($1, 'daijia', 'running', 58, 4, '{}'::jsonb) RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (st, _) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/restore"),
        json!({ "nightId": n2, "dryRun": true }),
        "550e8400-e29b-41d4-a716-446655440602",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    sqlx::query("DELETE FROM runs WHERE id = $1")
        .bind(n_run)
        .execute(&pool)
        .await
        .unwrap();

    // 3. dryRun 预览 n2：不改任何数据
    let (version_before,): (i64,) =
        sqlx::query_as("SELECT version FROM saves WHERE player_id = $1")
            .bind(pid)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (st, bytes) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/restore"),
        json!({ "nightId": n2, "dryRun": true }),
        "550e8400-e29b-41d4-a716-446655440603",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let preview: RestorePreview = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(preview.save_summary_before["cash"], 5000);
    assert_eq!(preview.save_summary_after["cash"], 2500);
    assert_eq!(preview.save_summary_after["day"], 2);
    assert_eq!(preview.voided_nights, 2); // n2 和 n3
    assert_eq!(preview.ledger_affected, 1);
    assert_eq!(preview.gm_grants_affected, 1);
    assert!(!preview.not_rolled_back.is_empty());

    let (version_after_dry,): (i64,) =
        sqlx::query_as("SELECT version FROM saves WHERE player_id = $1")
            .bind(pid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(version_after_dry, version_before);

    // 4. 执行回档到 n2 + 同一 request_id 重发幂等
    let req_exec = "550e8400-e29b-41d4-a716-446655440604";
    let (st, bytes1) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/restore"),
        json!({ "nightId": n2, "dryRun": false }),
        req_exec,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let res: RestoreResult = serde_json::from_slice(&bytes1).unwrap();
    assert!(res.applied);
    assert_eq!(res.save_version, version_before + 1);
    assert_eq!(res.voided_nights, 2);

    // 同一 request_id 重发
    let (st, bytes2) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/restore"),
        json!({ "nightId": n2, "dryRun": false }),
        req_exec,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bytes1, bytes2);

    // 验证数据库状态：saves 等于快照、n2/n3 为 voided、已入账流水标 voided_by_restore=true、未入账流水不动
    let (data, earned, ver): (Value, i64, i64) =
        sqlx::query_as("SELECT data, cumulative_earned, version FROM saves WHERE player_id = $1")
            .bind(pid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(data, json!({ "day": 2, "ch": 1, "cash": 2500 }));
    assert_eq!(earned, 1600);
    assert_eq!(ver, version_before + 1);

    let (s2, s3): (String, String) = (
        sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
            .bind(n2)
            .fetch_one(&pool)
            .await
            .unwrap(),
        sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
            .bind(n3)
            .fetch_one(&pool)
            .await
            .unwrap(),
    );
    assert_eq!(s2, "voided");
    assert_eq!(s3, "voided");

    let voided_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger WHERE player_id = $1 AND voided_by_restore = true",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(voided_cnt, 1);

    let pending_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger WHERE player_id = $1 AND applied_at IS NULL AND voided_by_restore = false",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending_cnt, 1);
}

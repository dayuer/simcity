//! DS-340：GM 只读接口（players、nights、commands、moderation/names）与运营配置读写测试。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use ops_protocol::{
    CommandEntry, NameChange, NameChangeSource, NameVerdict, NightBrief, NightRecord, OpsConfigMap,
    PlayerBrief, PlayerDetail, PutOpsConfigResponse,
};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn gm_call(
    app: &axum::Router,
    method: &str,
    path_and_query: &str,
    body: Value,
    request_id: &str,
    now_ms: i64,
) -> (StatusCode, Vec<u8>) {
    let body_bytes = if body.is_null() {
        vec![]
    } else {
        serde_json::to_vec(&body).unwrap()
    };
    let resp = app
        .clone()
        .oneshot(common::signed_gm_request(
            method,
            path_and_query,
            body_bytes,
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
async fn gm_read_endpoints_and_pagination() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    // 创建一个玩家并改名，插入 wx_openid、ledger、nights、cmd_log、name_changes
    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    sqlx::query("UPDATE players SET company_name = $2, wx_openid = $3 WHERE id = $1")
        .bind(pid)
        .bind("夜鹰测试公司")
        .bind("wx_openid_123")
        .execute(&pool)
        .await
        .unwrap();

    // 插入两笔流水（一笔未入账，一笔已入账）
    sqlx::query("INSERT INTO ledger (player_id, game, amount, kind) VALUES ($1, 'daijia', 500, 'turf_fee')")
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ledger (player_id, game, amount, kind, applied_at) VALUES ($1, 'daijia', 200, 'season_reward', now())",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();

    // 插入 3 晚记录，其中 2 晚 hash_match = false
    let n1: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, config_hash, \
                            client_checkpoints, server_checkpoints, checkpoint_ticks, hash_match, result, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 101, '{\"save\":{\"cash\":1000}}'::jsonb, 'h_cfg', \
                 '[\"cp1\"]'::jsonb, '[\"cp2\"]'::jsonb, 600, false, '{\"net\": 300}'::jsonb, now()) \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let n2: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, config_hash, \
                            hash_match, result, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 102, '{}'::jsonb, 'h_cfg', true, '{\"net\": 400}'::jsonb, now()) \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let n3: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot, config_hash, \
                            hash_match, result, settled_at) \
         VALUES ($1, 'daijia', 'finished', 58, 103, '{}'::jsonb, 'h_cfg', false, '{\"net\": 500}'::jsonb, now()) \
         RETURNING id",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();

    // 插入白天命令历史和改名记录
    sqlx::query(
        "INSERT INTO cmd_log (player_id, game, cmd_id, cmd, base_version, response) \
         VALUES ($1, 'daijia', 'cmd-1', '{\"type\":\"hire\"}'::jsonb, 1, '{\"ok\":true}'::jsonb)",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO name_changes (player_id, old_name, new_name, source, verdict, operator) \
         VALUES ($1, '旧公司', '夜鹰测试公司', 'player', 'pass', NULL)",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .unwrap();

    // 1. GET /players?q= (id / openid / companyName)
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/players?q={pid}"),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440101",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let by_id: Vec<PlayerBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(by_id.len(), 1);
    assert_eq!(by_id[0].id, pid);

    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/players?q=wx_openid_123",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440102",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let by_openid: Vec<PlayerBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(by_openid.len(), 1);

    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/players?q=%E6%B5%8B%E8%AF%95",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440103",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let by_name: Vec<PlayerBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(by_name.len(), 1);

    // 2. GET /players/{id} + 404
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/players/{pid}"),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440104",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let detail: PlayerDetail = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(detail.id, pid);
    assert_eq!(detail.summary.get("companyName").unwrap(), "夜鹰测试公司");
    assert!(detail.summary.contains_key("day"));
    assert_eq!(detail.summary.get("chapter").unwrap(), 1, "新开局是第 1 章（GM 章号从 1 数）");
    assert!(detail.summary.contains_key("cash"));
    assert!(detail.summary.contains_key("district"));
    assert_eq!(detail.pending_ledger.len(), 1);
    assert_eq!(detail.recent_ledger.len(), 2);

    let (st, _) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/players/999999",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440105",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // 3. GET /players/{id}/nights?before=&limit=
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/players/{pid}/nights?before={n3}&limit=2"),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440106",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pn: Vec<NightBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(pn.len(), 2);
    assert_eq!(pn[0].id, n2);
    assert_eq!(pn[0].net, Some(400));
    assert_eq!(pn[1].id, n1);

    // 4. GET /nights/{id}
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/nights/{n1}"),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440107",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let nr: NightRecord = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(nr.id, n1);
    assert_eq!(nr.config_hash, "h_cfg");
    assert_eq!(nr.client_checkpoints, Some(vec!["cp1".to_string()]));
    assert_eq!(nr.server_checkpoints, Some(vec!["cp2".to_string()]));
    assert_eq!(nr.checkpoint_ticks, Some(vec![600]));
    assert_eq!(nr.hash_match, Some(false));

    // 5. GET /nights?hashMismatch=true&after=&limit= 游标分页
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/nights?hashMismatch=true&after=0&limit=1",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440108",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let page1: Vec<NightBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(page1.len(), 1);
    assert_eq!(page1[0].id, n1);

    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/nights?hashMismatch=true&after={}&limit=1", page1[0].id),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440109",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let page2: Vec<NightBrief> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].id, n3);

    // 6. GET /players/{id}/commands
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        &format!("/gm/v1/players/{pid}/commands?after=0&limit=10"),
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440110",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let cmds: Vec<CommandEntry> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].cmd_id, "cmd-1");
    assert_eq!(cmds[0].base_version, 1);

    // 7. GET /moderation/names
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/moderation/names?after=0&limit=10",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440111",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ncs: Vec<NameChange> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(ncs.len(), 1);
    assert_eq!(ncs[0].new_name, "夜鹰测试公司");
    assert_eq!(ncs[0].source, NameChangeSource::Player);
    assert_eq!(ncs[0].verdict, NameVerdict::Pass);
}

#[tokio::test]
async fn gm_ops_config_get_put_errors_idempotency_and_maintenance() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let cookie = common::anon_login(&player_app, "jiangcheng").await;

    // 1. GET /ops-config
    let (st, bytes) = gm_call(
        &gm_app,
        "GET",
        "/gm/v1/ops-config",
        Value::Null,
        "550e8400-e29b-41d4-a716-446655440201",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let map: OpsConfigMap = serde_json::from_slice(&bytes).unwrap();
    assert!(map.contains_key("maintenance"));
    assert!(map.contains_key("notice"));
    assert!(map.contains_key("blockedWords"));
    let maint_ver = map["maintenance"].version;

    // 2. PUT unknown key -> 404
    let (st, _) = gm_call(
        &gm_app,
        "PUT",
        "/gm/v1/ops-config/unknownKey",
        json!({ "value": {}, "expectVersion": 1 }),
        "550e8400-e29b-41d4-a716-446655440202",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // 3. PUT invalid value -> 400
    let (st, _) = gm_call(
        &gm_app,
        "PUT",
        "/gm/v1/ops-config/maintenance",
        json!({ "value": { "wrong": true }, "expectVersion": maint_ver }),
        "550e8400-e29b-41d4-a716-446655440203",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 4. PUT version conflict -> 409
    let (st, _) = gm_call(
        &gm_app,
        "PUT",
        "/gm/v1/ops-config/maintenance",
        json!({ "value": { "on": true, "until": null, "text": "维护" }, "expectVersion": maint_ver + 99 }),
        "550e8400-e29b-41d4-a716-446655440204",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // 5. PUT valid + idempotency + maintenance immediately active
    let req_id = "550e8400-e29b-41d4-a716-446655440205";
    let body = json!({ "value": { "on": true, "until": null, "text": "停服维护中" }, "expectVersion": maint_ver });
    let (st, bytes1) = gm_call(
        &gm_app,
        "PUT",
        "/gm/v1/ops-config/maintenance",
        body.clone(),
        req_id,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let r1: PutOpsConfigResponse = serde_json::from_slice(&bytes1).unwrap();
    assert_eq!(r1.version, maint_ver + 1);

    // 重放同一个 request_id，返回同样版本且不再冲突
    let (st, bytes2) = gm_call(
        &gm_app,
        "PUT",
        "/gm/v1/ops-config/maintenance",
        body,
        req_id,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let r2: PutOpsConfigResponse = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(r2.version, maint_ver + 1);

    // 玩家端写请求立即返回 503
    let resp = player_app
        .clone()
        .oneshot(
            Request::post("/api/daijia/run/start")
                .header(header::ORIGIN, "https://game.example")
                .header(header::COOKIE, format!("__Host-sid={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

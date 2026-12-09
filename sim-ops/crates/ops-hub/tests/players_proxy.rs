//! 玩家搜索与详情只读代理集成测试（使用 wiremock 假 GM 验证五个代理接口）。

mod common;

use std::collections::BTreeMap;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{
    CommandEntry, GmError, LedgerEntry, NightBrief, NightRecord, PlayerBrief, PlayerDetail,
};

use common::{get_with_cookie, json_body, setup_app, verify_wire_request};

#[tokio::test]
async fn five_player_proxy_endpoints_and_error_passthrough() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("players", &mock.uri(), BTreeMap::new()).await else {
        return;
    };

    // 1. 搜索玩家（含中文查询词，校验签名与 query 透传）
    Mock::given(method("GET"))
        .and(path("/gm/v1/players"))
        .and(query_param("q", "夜鹰"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("搜索玩家验签失败");
            ResponseTemplate::new(200).set_body_json(vec![PlayerBrief {
                id: 7,
                company_name: Some("夜鹰代驾".into()),
                banned: false,
                created_at: 1_700_000_000_000,
            }])
        })
        .mount(&mock)
        .await;

    // 2. 玩家详情
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("玩家详情验签失败");
            ResponseTemplate::new(200).set_body_json(PlayerDetail {
                id: 7,
                summary: BTreeMap::from([
                    ("cash".into(), json!(123456)),
                    ("companyName".into(), json!("夜鹰代驾")),
                    ("dayCount".into(), json!(42)),
                ]),
                banned: false,
                created_at: 1_700_000_000_000,
                district: Some("江汉区".into()),
                charges: 5,
                tokens: 2,
                save_version: 11,
                save: json!({"cash": 123456, "drivers": [{"name": "老李"}]}),
                pending_ledger: vec![LedgerEntry {
                    id: 1,
                    amount: 500,
                    kind: "gm_grant".into(),
                    night_id: None,
                    dedup_key: Some("k-pending".into()),
                    created_at: 100,
                    applied_at: None,
                    voided_by_restore: false,
                }],
                recent_ledger: vec![LedgerEntry {
                    id: 2,
                    amount: 800,
                    kind: "night_settle".into(),
                    night_id: Some(9),
                    dedup_key: None,
                    created_at: 200,
                    applied_at: Some(201),
                    voided_by_restore: false,
                }],
            })
        })
        .mount(&mock)
        .await;

    // 3. 玩家夜晚列表（before & limit）
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7/nights"))
        .and(query_param("before", "100"))
        .and(query_param("limit", "20"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("夜晚列表验签失败");
            ResponseTemplate::new(200).set_body_json(vec![NightBrief {
                id: 99,
                status: "finished".into(),
                started_at: 1000,
                settled_at: Some(2000),
                sim_version: 3,
                config_hash: "cfg-abc".into(),
                hash_match: Some(false),
                net: Some(-200),
            }])
        })
        .mount(&mock)
        .await;

    // 4. 整晚详情
    Mock::given(method("GET"))
        .and(path("/gm/v1/nights/99"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("夜晚详情验签失败");
            ResponseTemplate::new(200).set_body_json(NightRecord {
                id: 99,
                player_id: 7,
                status: "finished".into(),
                sim_version: 3,
                config_hash: "cfg-abc".into(),
                seed: 42,
                start_snapshot: json!({"cash": 1000}),
                input_log: Some(json!([{"tick": 1}])),
                client_checkpoints: Some(vec!["c1".into()]),
                server_checkpoints: Some(vec!["s1".into()]),
                checkpoint_ticks: Some(vec![10]),
                client_hash: Some("c1".into()),
                server_hash: Some("s1".into()),
                hash_match: Some(false),
                result: Some(json!({"net": -200})),
                started_at: 1000,
                settled_at: Some(2000),
            })
        })
        .mount(&mock)
        .await;

    // 5. 白天命令列表（after & limit）
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7/commands"))
        .and(query_param("after", "500"))
        .and(query_param("limit", "50"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("白天命令验签失败");
            ResponseTemplate::new(200).set_body_json(vec![CommandEntry {
                cmd_id: "cmd-1".into(),
                cmd: json!({"type": "hire", "driverId": 3}),
                base_version: 10,
                response: json!({"ok": true}),
                created_at: 600,
            }])
        })
        .mount(&mock)
        .await;

    // 错误透传：{code, message} 原样返回
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/999"))
        .respond_with(ResponseTemplate::new(404).set_body_json(GmError {
            code: "PLAYER_NOT_FOUND".into(),
            message: "玩家 999 不存在".into(),
        }))
        .mount(&mock)
        .await;

    // 未登录拒绝 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/games/daijia/players?q=7")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 校验 1: 搜索玩家
    let resp1 = get_with_cookie(
        &app,
        &cookie,
        "/api/games/daijia/players?q=%E5%A4%9C%E9%B9%B0",
    )
    .await;
    assert_eq!(resp1.status(), StatusCode::OK);
    let body1 = json_body(resp1).await;
    assert_eq!(body1[0]["id"], 7);
    assert_eq!(body1[0]["companyName"], "夜鹰代驾");

    // 校验 2: 玩家详情
    let resp2 = get_with_cookie(&app, &cookie, "/api/games/daijia/players/7").await;
    assert_eq!(resp2.status(), StatusCode::OK);
    let body2 = json_body(resp2).await;
    assert_eq!(body2["saveVersion"], 11);
    assert_eq!(body2["summary"]["cash"], 123456);
    assert_eq!(body2["pendingLedger"][0]["id"], 1);
    assert_eq!(body2["recentLedger"][0]["id"], 2);

    // 校验 3: 夜晚列表
    let resp3 = get_with_cookie(
        &app,
        &cookie,
        "/api/games/daijia/players/7/nights?before=100&limit=20",
    )
    .await;
    assert_eq!(resp3.status(), StatusCode::OK);
    let body3 = json_body(resp3).await;
    assert_eq!(body3[0]["id"], 99);
    assert_eq!(body3[0]["hashMatch"], false);

    // 校验 4: 整晚详情
    let resp4 = get_with_cookie(&app, &cookie, "/api/games/daijia/nights/99").await;
    assert_eq!(resp4.status(), StatusCode::OK);
    let body4 = json_body(resp4).await;
    assert_eq!(body4["id"], 99);
    assert_eq!(body4["seed"], 42);
    assert_eq!(body4["hashMatch"], false);

    // 校验 5: 白天命令
    let resp5 = get_with_cookie(
        &app,
        &cookie,
        "/api/games/daijia/players/7/commands?after=500&limit=50",
    )
    .await;
    assert_eq!(resp5.status(), StatusCode::OK);
    let body5 = json_body(resp5).await;
    assert_eq!(body5[0]["cmdId"], "cmd-1");
    assert_eq!(body5[0]["baseVersion"], 10);

    // 校验错误原样透传
    let err_resp = get_with_cookie(&app, &cookie, "/api/games/daijia/players/999").await;
    assert_eq!(err_resp.status(), StatusCode::NOT_FOUND);
    let err_body = json_body(err_resp).await;
    assert_eq!(err_body["code"], "PLAYER_NOT_FOUND");
    assert_eq!(err_body["message"], "玩家 999 不存在");

    // 校验未写任何审计日志
    let audit_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_log")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(audit_count, 0);

    tdb.teardown().await;
}

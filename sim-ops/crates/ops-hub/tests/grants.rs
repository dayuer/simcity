//! 批量补偿上限拦截、幂等去重与审计集成测试。

mod common;

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{GrantOutcome, GrantRequest, GrantStatus};

use common::{
    fetch_audit_rows, get_with_cookie, json_body, send_json_with_cookie, setup_app,
    verify_wire_request,
};

#[tokio::test]
async fn grant_cap_rejection_skips_gm_and_duplicate_key_records_two_audits() {
    let mock = MockServer::start().await;
    let caps = BTreeMap::from([("cash".to_string(), 50_000), ("charges".to_string(), 8)]);
    let Some((tdb, app, cookie)) = setup_app("grants", &mock.uri(), caps).await else {
        return;
    };

    let granted_keys: Arc<Mutex<HashSet<(String, i64)>>> = Arc::new(Mutex::new(HashSet::new()));
    let gm_calls: Arc<Mutex<usize>> = Arc::new(Mutex::new(0));

    let gk_clone = granted_keys.clone();
    let calls_clone = gm_calls.clone();
    Mock::given(method("POST"))
        .and(path("/gm/v1/grants"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("grants 验签失败");
            *calls_clone.lock().unwrap() += 1;
            let body: GrantRequest = serde_json::from_slice(&req.body).unwrap();
            let mut seen = gk_clone.lock().unwrap();
            let outcomes: Vec<GrantOutcome> = body
                .items
                .iter()
                .map(|item| {
                    let inserted = seen.insert((body.key.clone(), item.player_id));
                    GrantOutcome {
                        player_id: item.player_id,
                        status: if inserted {
                            GrantStatus::Granted
                        } else {
                            GrantStatus::AlreadyGranted
                        },
                        reason: if inserted {
                            None
                        } else {
                            Some("重复单号".into())
                        },
                    }
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(outcomes)
        })
        .mount(&mock)
        .await;

    // 读取配置上限
    let caps_resp = get_with_cookie(&app, &cookie, "/api/grant-caps").await;
    assert_eq!(caps_resp.status(), StatusCode::OK);
    let caps_body = json_body(caps_resp).await;
    assert_eq!(caps_body["cash"], 50_000);
    assert_eq!(caps_body["charges"], 8);

    // 1. 超过上限（第二条 cash=50001）整单拒绝且不调用 GM
    let over_cap = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/grants",
        &json!({
            "key": "incident-20261129-over",
            "note": "超限测试",
            "items": [
                { "playerId": 7, "kind": "cash", "amount": 1000 },
                { "playerId": 8, "kind": "cash", "amount": 50001 }
            ]
        }),
    )
    .await;
    assert_eq!(over_cap.status(), StatusCode::BAD_REQUEST);
    let over_body = json_body(over_cap).await;
    assert_eq!(over_body["code"], "GRANT_CAP_EXCEEDED");
    assert!(over_body["message"].as_str().unwrap().contains("第 2 条"));

    // 2. 未在 [grant_caps] 配置上限的 kind 一律拒绝，不调用 GM
    let unconfigured = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/grants",
        &json!({
            "key": "incident-20261129-missing-cap",
            "note": "未配置种类",
            "items": [
                { "playerId": 7, "kind": "gems", "amount": 1 }
            ]
        }),
    )
    .await;
    assert_eq!(unconfigured.status(), StatusCode::BAD_REQUEST);
    let uncfg_body = json_body(unconfigured).await;
    assert_eq!(uncfg_body["code"], "GRANT_CAP_NOT_CONFIGURED");
    assert!(uncfg_body["message"].as_str().unwrap().contains("gems"));

    // 3. 同玩家同种类拆条累计超过上限，也整单拒绝
    let split_overflow = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/grants",
        &json!({
            "key": "incident-20261129-split",
            "note": "拆条累计超限",
            "items": [
                { "playerId": 7, "kind": "cash", "amount": 30000 },
                { "playerId": 7, "kind": "cash", "amount": 25000 }
            ]
        }),
    )
    .await;
    assert_eq!(split_overflow.status(), StatusCode::BAD_REQUEST);

    assert_eq!(
        *gm_calls.lock().unwrap(),
        0,
        "任何非法或超限请求都不能打到 GM"
    );
    assert!(fetch_audit_rows(&tdb.pool).await.is_empty());

    // 4. 合法批量补偿提交两次同一 key：第一次 granted，第二次全部 alreadyGranted，审计两条
    let valid_payload = json!({
        "key": "incident-20261129-outage",
        "note": "停服补偿",
        "items": [
            { "playerId": 7, "kind": "cash", "amount": 2000 },
            { "playerId": 8, "kind": "cash", "amount": 2000 }
        ]
    });

    let first = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/grants",
        &valid_payload,
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    let first_body = json_body(first).await;
    assert_eq!(first_body[0]["status"], "granted");
    assert_eq!(first_body[1]["status"], "granted");

    let second = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/grants",
        &valid_payload,
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = json_body(second).await;
    assert_eq!(second_body[0]["status"], "alreadyGranted");
    assert_eq!(second_body[1]["status"], "alreadyGranted");

    assert_eq!(*gm_calls.lock().unwrap(), 2);

    let audits = fetch_audit_rows(&tdb.pool).await;
    assert_eq!(audits.len(), 2);
    for (idx, row) in audits.iter().enumerate() {
        assert_eq!(row.action, "player.grant");
        assert_eq!(row.target, "grant:incident-20261129-outage");
        assert_eq!(row.status, "ok");
        assert!(row.before.is_none());
        let after = row.after.as_ref().unwrap();
        let expected_status = if idx == 0 {
            "granted"
        } else {
            "alreadyGranted"
        };
        assert_eq!(after[0]["status"], expected_status);
        assert_eq!(after[1]["status"], expected_status);
    }

    tdb.teardown().await;
}

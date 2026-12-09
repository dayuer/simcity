//! 玩家封号、解封与强制改名写操作及审计集成测试。

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{ActionResult, GmError, PlayerDetail};

use common::{fetch_audit_rows, json_body, send_json_with_cookie, setup_app, verify_wire_request};

#[derive(Clone)]
struct FakePlayerState {
    banned: bool,
    company_name: String,
}

#[tokio::test]
async fn ban_unban_rename_audit_lifecycle_and_gm_error() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("actions", &mock.uri(), BTreeMap::new()).await else {
        return;
    };

    let state = Arc::new(Mutex::new(FakePlayerState {
        banned: false,
        company_name: "夜鹰代驾".into(),
    }));

    // GET /gm/v1/players/7 返回当前玩家状态（供 before/after 快照）
    let st_get = state.clone();
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("GET 玩家详情验签失败");
            let s = st_get.lock().unwrap().clone();
            ResponseTemplate::new(200).set_body_json(PlayerDetail {
                id: 7,
                summary: BTreeMap::from([
                    ("companyName".into(), json!(s.company_name)),
                    ("cash".into(), json!(1000)),
                ]),
                banned: s.banned,
                created_at: 1_700_000_000_000,
                district: None,
                charges: 3,
                tokens: 1,
                save_version: 5,
                save: json!({}),
                pending_ledger: vec![],
                recent_ledger: vec![],
            })
        })
        .mount(&mock)
        .await;

    // POST /gm/v1/players/7/ban
    let st_ban = state.clone();
    Mock::given(method("POST"))
        .and(path("/gm/v1/players/7/ban"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("ban 验签失败");
            st_ban.lock().unwrap().banned = true;
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已封禁".into()),
            })
        })
        .mount(&mock)
        .await;

    // POST /gm/v1/players/7/unban
    let st_unban = state.clone();
    Mock::given(method("POST"))
        .and(path("/gm/v1/players/7/unban"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("unban 验签失败");
            st_unban.lock().unwrap().banned = false;
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已解封".into()),
            })
        })
        .mount(&mock)
        .await;

    // POST /gm/v1/players/7/rename（包含违禁词时返回 400）
    let st_rename = state.clone();
    Mock::given(method("POST"))
        .and(path("/gm/v1/players/7/rename"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("rename 验签失败");
            let body: Value = serde_json::from_slice(&req.body).unwrap();
            let new_name = body["name"].as_str().unwrap_or_default();
            if new_name == "违禁公司" {
                return ResponseTemplate::new(400).set_body_json(GmError {
                    code: "FORBIDDEN_NAME".into(),
                    message: "公司名含违禁词".into(),
                });
            }
            st_rename.lock().unwrap().company_name = new_name.to_string();
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已改名".into()),
            })
        })
        .mount(&mock)
        .await;

    // 空原因被直接拒绝，不写审计也不打 GM
    let invalid_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/7/ban",
        &json!({ "reason": "   " }),
    )
    .await;
    assert_eq!(invalid_resp.status(), StatusCode::BAD_REQUEST);

    // 1. 封号
    let ban_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/7/ban",
        &json!({ "reason": "刷单封禁" }),
    )
    .await;
    assert_eq!(ban_resp.status(), StatusCode::OK);
    let ban_body = json_body(ban_resp).await;
    assert_eq!(ban_body["ok"], true);

    // 2. 解封
    let unban_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/7/unban",
        &json!({ "reason": "申诉通过" }),
    )
    .await;
    assert_eq!(unban_resp.status(), StatusCode::OK);

    // 3. 强制改名成功
    let rename_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/7/rename",
        &json!({ "name": "合规代驾", "reason": "合规整改" }),
    )
    .await;
    assert_eq!(rename_resp.status(), StatusCode::OK);

    // 4. 改名返回 GM 错误时审计记为 failed 且原样返回 message
    let err_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/7/rename",
        &json!({ "name": "违禁公司", "reason": "测试失败" }),
    )
    .await;
    assert_eq!(err_resp.status(), StatusCode::BAD_REQUEST);
    let err_body = json_body(err_resp).await;
    assert_eq!(err_body["code"], "FORBIDDEN_NAME");
    assert_eq!(err_body["message"], "公司名含违禁词");

    // 检查 4 条审计记录（按 id 正序）
    let rows = fetch_audit_rows(&tdb.pool).await;
    assert_eq!(rows.len(), 4);

    assert_eq!(rows[0].action, "player.ban");
    assert_eq!(rows[0].target, "player:7");
    assert_eq!(rows[0].status, "ok");
    assert_eq!(rows[0].before.as_ref().unwrap()["banned"], false);
    assert_eq!(rows[0].after.as_ref().unwrap()["banned"], true);

    assert_eq!(rows[1].action, "player.unban");
    assert_eq!(rows[1].target, "player:7");
    assert_eq!(rows[1].status, "ok");
    assert_eq!(rows[1].before.as_ref().unwrap()["banned"], true);
    assert_eq!(rows[1].after.as_ref().unwrap()["banned"], false);

    assert_eq!(rows[2].action, "player.rename");
    assert_eq!(rows[2].target, "player:7");
    assert_eq!(rows[2].status, "ok");
    assert_eq!(
        rows[2].before.as_ref().unwrap()["summary"]["companyName"],
        "夜鹰代驾"
    );
    assert_eq!(
        rows[2].after.as_ref().unwrap()["summary"]["companyName"],
        "合规代驾"
    );

    assert_eq!(rows[3].action, "player.rename");
    assert_eq!(rows[3].target, "player:7");
    assert_eq!(rows[3].status, "failed");
    assert!(rows[3].error.as_deref().unwrap().contains("公司名含违禁词"));

    tdb.teardown().await;
}

//! 运营配置读写、敏感确认词查询与版本冲突审计集成测试。

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{
    GmError, OpsConfigEntry, OpsConfigMap, PutOpsConfigRequest, PutOpsConfigResponse,
};

use common::{
    fetch_audit_rows, get_with_cookie, json_body, send_json_with_cookie, setup_app_with,
    verify_wire_request,
};

#[tokio::test]
async fn ops_config_read_write_version_conflict_and_confirm_words() {
    let mock = MockServer::start().await;
    let confirm_words = BTreeMap::from([("maintenance".to_string(), "维护".to_string())]);
    let Some((tdb, app, cookie)) =
        setup_app_with("ops_cfg", &mock.uri(), BTreeMap::new(), confirm_words).await
    else {
        return;
    };

    let store: Arc<Mutex<OpsConfigMap>> = Arc::new(Mutex::new(BTreeMap::from([(
        "maintenance".into(),
        OpsConfigEntry {
            value: json!({ "on": false, "until": "", "text": "" }),
            version: 1,
            updated_at: 1_700_000_000_000,
        },
    )])));

    // GET /gm/v1/ops-config
    let st_get = store.clone();
    Mock::given(method("GET"))
        .and(path("/gm/v1/ops-config"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("GET ops-config 验签失败");
            let map = st_get.lock().unwrap().clone();
            ResponseTemplate::new(200).set_body_json(map)
        })
        .mount(&mock)
        .await;

    // PUT /gm/v1/ops-config/maintenance（带乐观锁版本号校验）
    let st_put = store.clone();
    Mock::given(method("PUT"))
        .and(path("/gm/v1/ops-config/maintenance"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("PUT ops-config 验签失败");
            let body: PutOpsConfigRequest = serde_json::from_slice(&req.body).unwrap();
            let mut guard = st_put.lock().unwrap();
            let current = guard.get("maintenance").unwrap();
            if body.expect_version != current.version {
                return ResponseTemplate::new(409).set_body_json(GmError {
                    code: "VERSION_CONFLICT".into(),
                    message: "已被改过，刷新后重试".into(),
                });
            }
            let next_ver = current.version + 1;
            guard.insert(
                "maintenance".into(),
                OpsConfigEntry {
                    value: body.value,
                    version: next_ver,
                    updated_at: 1_700_000_100_000,
                },
            );
            ResponseTemplate::new(200).set_body_json(PutOpsConfigResponse { version: next_ver })
        })
        .mount(&mock)
        .await;

    // 1. 查询确认词映射
    let cw_resp = get_with_cookie(&app, &cookie, "/api/confirm-words").await;
    assert_eq!(cw_resp.status(), StatusCode::OK);
    let cw_body = json_body(cw_resp).await;
    assert_eq!(cw_body["maintenance"], "维护");

    // 2. 查询当前运营配置
    let get_resp = get_with_cookie(&app, &cookie, "/api/games/daijia/ops-config").await;
    assert_eq!(get_resp.status(), StatusCode::OK);
    let get_body = json_body(get_resp).await;
    assert_eq!(get_body["maintenance"]["version"], 1);
    assert_eq!(get_body["maintenance"]["value"]["on"], false);

    // 3. 带正确 expectVersion 保存成功，写 ok 审计（before/after）
    let ok_resp = send_json_with_cookie(
        &app,
        &cookie,
        "PUT",
        "/api/games/daijia/ops-config/maintenance",
        &json!({
            "value": { "on": true, "until": "2026-11-30 06:00", "text": "例行维护" },
            "expectVersion": 1
        }),
    )
    .await;
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let ok_body = json_body(ok_resp).await;
    assert_eq!(ok_body["version"], 2);

    // 4. 用过期 expectVersion 再次保存，GM 返回 409，审计记录为 failed
    let conflict_resp = send_json_with_cookie(
        &app,
        &cookie,
        "PUT",
        "/api/games/daijia/ops-config/maintenance",
        &json!({
            "value": { "on": false, "until": "", "text": "" },
            "expectVersion": 1
        }),
    )
    .await;
    assert_eq!(conflict_resp.status(), StatusCode::CONFLICT);
    let conflict_body = json_body(conflict_resp).await;
    assert_eq!(conflict_body["code"], "VERSION_CONFLICT");
    assert_eq!(conflict_body["message"], "已被改过，刷新后重试");

    let audits = fetch_audit_rows(&tdb.pool).await;
    assert_eq!(audits.len(), 2);

    assert_eq!(audits[0].action, "opsConfig.set");
    assert_eq!(audits[0].target, "opsConfig:maintenance");
    assert_eq!(audits[0].status, "ok");
    assert_eq!(audits[0].before.as_ref().unwrap()["version"], 1);
    assert_eq!(audits[0].before.as_ref().unwrap()["value"]["on"], false);
    assert_eq!(audits[0].after.as_ref().unwrap()["version"], 2);
    assert_eq!(audits[0].after.as_ref().unwrap()["value"]["on"], true);

    assert_eq!(audits[1].action, "opsConfig.set");
    assert_eq!(audits[1].target, "opsConfig:maintenance");
    assert_eq!(audits[1].status, "failed");
    assert!(audits[1].error.as_deref().unwrap().contains("409"));

    tdb.teardown().await;
}

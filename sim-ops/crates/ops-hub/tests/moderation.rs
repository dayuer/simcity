//! 公司名审核队列同步与人工处理（通过/改名/封号）集成测试。

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::Row;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{
    capability, ActionResult, GameInfo, Manifest, NameChange, NameChangeSource, NameVerdict,
    PlayerDetail, PROTOCOL_VERSION,
};

use ops_hub::games::ManifestCache;
use ops_hub::gm::GmClient;
use ops_hub::moderation::sync_moderation_names_for_game;

use common::{
    fetch_audit_rows, game_config, get_with_cookie, json_body, send_json_with_cookie, setup_app,
    verify_wire_request,
};

fn moderation_manifest() -> Manifest {
    Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "abc123".into(),
            sim_version: 10,
            config_hash: "cfg-1".into(),
        },
        capabilities: vec![
            capability::MODERATION_NAMES.into(),
            capability::PLAYER_RENAME.into(),
            capability::PLAYER_BAN.into(),
        ],
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: None,
        chapters: vec![],
    }
}

#[tokio::test]
async fn sync_maps_verdicts_and_is_idempotent() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("mod_sync", &mock.uri(), BTreeMap::new()).await else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(moderation_manifest())
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/moderation/names"))
        .and(query_param("after", "0"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("moderation/names 验签失败");
            ResponseTemplate::new(200).set_body_json(vec![
                NameChange {
                    id: 1,
                    player_id: 101,
                    old_name: Some("旧公司1".into()),
                    new_name: "匿名测试名".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Unchecked,
                    operator: None,
                    created_at: 1_700_000_001_000,
                },
                NameChange {
                    id: 2,
                    player_id: 102,
                    old_name: Some("旧公司2".into()),
                    new_name: "试探违规名".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Risky,
                    operator: None,
                    created_at: 1_700_000_002_000,
                },
                NameChange {
                    id: 3,
                    player_id: 103,
                    old_name: Some("旧公司3".into()),
                    new_name: "正常新公司".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Pass,
                    operator: None,
                    created_at: 1_700_000_003_000,
                },
                NameChange {
                    id: 4,
                    player_id: 104,
                    old_name: Some("旧公司4".into()),
                    new_name: "GM合规名".into(),
                    source: NameChangeSource::Gm,
                    verdict: NameVerdict::Unchecked,
                    operator: Some("admin".into()),
                    created_at: 1_700_000_004_000,
                },
            ])
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/moderation/names"))
        .and(query_param("after", "4"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("moderation/names after=4 验签失败");
            ResponseTemplate::new(200).set_body_json(Vec::<NameChange>::new())
        })
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();

    let stats1 = sync_moderation_names_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("首次同步应成功");
    assert_eq!(stats1.fetched, 4);
    assert_eq!(stats1.inserted, 4);
    assert_eq!(stats1.skipped_duplicate, 0);
    assert_eq!(stats1.last_cursor.as_deref(), Some("4"));

    // 游标应已推进到 4
    let cursor: String = sqlx::query_scalar(
        "SELECT cursor FROM sync_cursors WHERE game = 'daijia' AND stream = 'moderation.names'",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(cursor, "4");

    // 待审仅包含 player + unchecked
    let pending_resp =
        get_with_cookie(&app, &cookie, "/api/games/daijia/moderation?status=pending").await;
    assert_eq!(pending_resp.status(), StatusCode::OK);
    let pending_items: Vec<Value> = serde_json::from_value(json_body(pending_resp).await).unwrap();
    assert_eq!(pending_items.len(), 1);
    assert_eq!(pending_items[0]["sourceId"], 1);
    assert_eq!(pending_items[0]["status"], "pending");

    // 被拒记录仅包含 verdict=risky
    let risky_resp =
        get_with_cookie(&app, &cookie, "/api/games/daijia/moderation?verdict=risky").await;
    assert_eq!(risky_resp.status(), StatusCode::OK);
    let risky_items: Vec<Value> = serde_json::from_value(json_body(risky_resp).await).unwrap();
    assert_eq!(risky_items.len(), 1);
    assert_eq!(risky_items[0]["sourceId"], 2);
    assert_eq!(risky_items[0]["status"], "logged");

    // 全部记录应有 4 条，pass 与 gm 都是 logged
    let all_resp = get_with_cookie(&app, &cookie, "/api/games/daijia/moderation").await;
    assert_eq!(all_resp.status(), StatusCode::OK);
    let all_items: Vec<Value> = serde_json::from_value(json_body(all_resp).await).unwrap();
    assert_eq!(all_items.len(), 4);
    for item in &all_items {
        if item["sourceId"] == 3 || item["sourceId"] == 4 {
            assert_eq!(item["status"], "logged");
        }
    }

    // 再次同步（游标在 4，返回空）不增加记录
    let stats2 = sync_moderation_names_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("二次同步应成功");
    assert_eq!(stats2.fetched, 0);
    assert_eq!(stats2.inserted, 0);

    // 人为把游标重置为 0 后再次重放同一页，UNIQUE(game, source_id) 保证不产生重复条目
    sqlx::query(
        "UPDATE sync_cursors SET cursor = '0' WHERE game = 'daijia' AND stream = 'moderation.names'",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();
    let stats3 = sync_moderation_names_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("重放同页同步应幂等成功");
    assert_eq!(stats3.fetched, 4);
    assert_eq!(stats3.inserted, 0);
    assert_eq!(stats3.skipped_duplicate, 4);

    let total_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM moderation_items WHERE game = 'daijia'")
            .fetch_one(&tdb.pool)
            .await
            .unwrap();
    assert_eq!(total_count, 4);

    tdb.teardown().await;
}

#[tokio::test]
async fn approve_rename_ban_leave_pending_and_link_audit() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("mod_actions", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(moderation_manifest())
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/moderation/names"))
        .and(query_param("after", "0"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("moderation/names 验签失败");
            ResponseTemplate::new(200).set_body_json(vec![
                NameChange {
                    id: 10,
                    player_id: 10,
                    old_name: Some("旧10".into()),
                    new_name: "待审通过公司".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Unchecked,
                    operator: None,
                    created_at: 1_700_000_010_000,
                },
                NameChange {
                    id: 11,
                    player_id: 11,
                    old_name: Some("旧11".into()),
                    new_name: "待改名公司".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Unchecked,
                    operator: None,
                    created_at: 1_700_000_011_000,
                },
                NameChange {
                    id: 12,
                    player_id: 12,
                    old_name: Some("旧12".into()),
                    new_name: "待封号公司".into(),
                    source: NameChangeSource::Player,
                    verdict: NameVerdict::Unchecked,
                    operator: None,
                    created_at: 1_700_000_012_000,
                },
            ])
        })
        .mount(&mock)
        .await;

    for pid in [11_i64, 12_i64] {
        Mock::given(method("GET"))
            .and(path(format!("/gm/v1/players/{pid}")))
            .respond_with(move |req: &WireRequest| {
                verify_wire_request(req, "daijia").expect("player detail 验签失败");
                ResponseTemplate::new(200).set_body_json(PlayerDetail {
                    id: pid,
                    summary: BTreeMap::from([("companyName".into(), json!("旧名"))]),
                    banned: false,
                    created_at: 1_700_000_000_000,
                    district: None,
                    charges: 1,
                    tokens: 0,
                    save_version: 1,
                    save: json!({}),
                    pending_ledger: vec![],
                    recent_ledger: vec![],
                })
            })
            .mount(&mock)
            .await;
    }

    Mock::given(method("POST"))
        .and(path("/gm/v1/players/11/rename"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("rename 验签失败");
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已改名".into()),
            })
        })
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/gm/v1/players/12/ban"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("ban 验签失败");
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已封号".into()),
            })
        })
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();
    let stats = sync_moderation_names_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .unwrap();
    assert_eq!(stats.inserted, 3);

    // 查出每条记录的数据库 id
    let rows = sqlx::query(
        "SELECT id, player_id FROM moderation_items WHERE game = 'daijia' ORDER BY source_id ASC",
    )
    .fetch_all(&tdb.pool)
    .await
    .unwrap();
    let id_10: i64 = rows[0].try_get("id").unwrap();
    let id_11: i64 = rows[1].try_get("id").unwrap();
    let id_12: i64 = rows[2].try_get("id").unwrap();

    // 1. 人工通过
    let approve_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        &format!("/api/games/daijia/moderation/{id_10}/approve"),
        &json!({}),
    )
    .await;
    assert_eq!(approve_resp.status(), StatusCode::OK);
    let approved_body = json_body(approve_resp).await;
    assert_eq!(approved_body["status"], "approved");
    let approve_audit_id = approved_body["auditId"].as_i64().unwrap();

    // 重复通过返回 409
    let reapprove_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        &format!("/api/games/daijia/moderation/{id_10}/approve"),
        &json!({}),
    )
    .await;
    assert_eq!(reapprove_resp.status(), StatusCode::CONFLICT);

    // 2. 强制改名并关联审计
    let rename_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/11/rename",
        &json!({ "name": "合规名称", "reason": "涉违规" }),
    )
    .await;
    assert_eq!(rename_resp.status(), StatusCode::OK);
    let rename_body = json_body(rename_resp).await;
    let rename_audit_id = rename_body["auditId"].as_i64().unwrap();

    // 错误关联（把 rename 的审计关联到 12 号玩家或状态写 banned）应返回 400
    let bad_resolve = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        &format!("/api/games/daijia/moderation/{id_11}/resolve"),
        &json!({ "status": "banned", "auditId": rename_audit_id }),
    )
    .await;
    assert_eq!(bad_resolve.status(), StatusCode::BAD_REQUEST);

    let resolve_rename = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        &format!("/api/games/daijia/moderation/{id_11}/resolve"),
        &json!({ "status": "renamed", "auditId": rename_audit_id }),
    )
    .await;
    assert_eq!(resolve_rename.status(), StatusCode::OK);
    let resolved_rename_body = json_body(resolve_rename).await;
    assert_eq!(resolved_rename_body["status"], "renamed");
    assert_eq!(resolved_rename_body["auditId"], rename_audit_id);

    // 3. 封号并关联审计
    let ban_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/players/12/ban",
        &json!({ "reason": "恶意昵称" }),
    )
    .await;
    assert_eq!(ban_resp.status(), StatusCode::OK);
    let ban_body = json_body(ban_resp).await;
    let ban_audit_id = ban_body["auditId"].as_i64().unwrap();

    let resolve_ban = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        &format!("/api/games/daijia/moderation/{id_12}/resolve"),
        &json!({ "status": "banned", "auditId": ban_audit_id }),
    )
    .await;
    assert_eq!(resolve_ban.status(), StatusCode::OK);
    let resolved_ban_body = json_body(resolve_ban).await;
    assert_eq!(resolved_ban_body["status"], "banned");
    assert_eq!(resolved_ban_body["auditId"], ban_audit_id);

    // 待审队列应已清空
    let pending_resp =
        get_with_cookie(&app, &cookie, "/api/games/daijia/moderation?status=pending").await;
    assert_eq!(pending_resp.status(), StatusCode::OK);
    let pending_list: Vec<Value> = serde_json::from_value(json_body(pending_resp).await).unwrap();
    assert!(pending_list.is_empty());

    // 验证三条审计记录
    let audits = fetch_audit_rows(&tdb.pool).await;
    assert_eq!(audits.len(), 3);
    assert_eq!(audits[0].id, approve_audit_id);
    assert_eq!(audits[0].action, "moderation.approve");
    assert_eq!(audits[0].status, "ok");

    assert_eq!(audits[1].id, rename_audit_id);
    assert_eq!(audits[1].action, "player.rename");
    assert_eq!(audits[1].status, "ok");

    assert_eq!(audits[2].id, ban_audit_id);
    assert_eq!(audits[2].action, "player.ban");
    assert_eq!(audits[2].status, "ok");

    tdb.teardown().await;
}

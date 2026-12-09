//! 玩法数值配置读取、校验、影响预估采样与 GitHub 自动开 PR 集成测试。

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Value};
use sqlx::Row;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_hub::app::{build_router, AppState};
use ops_hub::games::sync_games;
use ops_protocol::{
    capability, GameInfo, GameplayConfigSpec, Manifest, NightBrief, NightRecord, PlayerBrief,
    ValidateGameplayConfigResponse, PROTOCOL_VERSION,
};

use common::{
    fetch_audit_rows, game_config, get_with_cookie, json_body, login_cookie, send_json_with_cookie,
    verify_wire_request, TestDb,
};

const SAMPLE_JSONC: &str = r#"// 玩法配置头部注释
{
  "economy": {
    // 招一个司机的价格
    "hire_cost": 600,
    // 救济阈值
    "cash_runway_warn_nights": 7.0
  }
}
"#;

const EDITED_JSONC: &str = r#"// 玩法配置头部注释
{
  "economy": {
    // 招一个司机的价格
    "hire_cost": 650,
    // 救济阈值
    "cash_runway_warn_nights": 7.0
  }
}
"#;

fn gameplay_manifest() -> Manifest {
    Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "abc123".into(),
            sim_version: 10,
            config_hash: "cfg-main".into(),
        },
        capabilities: vec![capability::GAMEPLAY_CONFIG_VALIDATE.into()],
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: Some(GameplayConfigSpec {
            repo: "dayuer/sim-daijia".into(),
            path: "config/gameplay.jsonc".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "economy": {
                        "type": "object",
                        "title": "经济参数",
                        "properties": {
                            "hire_cost": { "type": "integer", "title": "招聘费用" }
                        }
                    }
                }
            }),
        }),
        chapters: vec![],
    }
}

async fn setup_with_github(
    prefix: &str,
    gm_uri: &str,
    gh_uri: &str,
) -> Option<(TestDb, axum::Router, String)> {
    let tdb = TestDb::setup(prefix).await?;
    let cfg = game_config(gm_uri, BTreeMap::new());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();
    let state = AppState::new(tdb.pool.clone(), cfg)
        .with_github_token("ghp_test_token_123")
        .with_github_api_base(gh_uri);
    let app = build_router(state);
    let cookie = login_cookie(&app, &tdb.pool).await;
    Some((tdb, app, cookie))
}

#[tokio::test]
async fn propose_returns_400_when_validate_fails_and_skips_github() {
    let gm_mock = MockServer::start().await;
    let gh_mock = MockServer::start().await;
    let Some((tdb, app, cookie)) =
        setup_with_github("gp_bad", &gm_mock.uri(), &gh_mock.uri()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(gameplay_manifest())
        })
        .mount(&gm_mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/gm/v1/gameplay-config/validate"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("validate 验签失败");
            ResponseTemplate::new(200).set_body_json(ValidateGameplayConfigResponse {
                ok: false,
                hash: None,
                errors: vec!["economy.hire_cost 必须大于 0".into()],
            })
        })
        .mount(&gm_mock)
        .await;

    // 校验不通过时绝不能向 GitHub 发任何请求
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&gh_mock)
        .await;

    let resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/gameplay-config/proposals",
        &json!({
            "baseSha": "main-sha-001",
            "fileSha": "blob-sha-001",
            "text": "{\"economy\":{\"hire_cost\":-1}}",
            "title": "调整招聘费用",
            "changes": [{ "path": "economy.hire_cost", "oldValue": 600, "newValue": -1 }]
        }),
    )
    .await;

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = json_body(resp).await;
    assert_eq!(body["code"], "INVALID_GAMEPLAY_CONFIG");
    assert_eq!(body["errors"][0], "economy.hire_cost 必须大于 0");

    let proposal_count: i64 = sqlx::query_scalar("SELECT count(*) FROM config_proposals")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(proposal_count, 0);

    let audits = fetch_audit_rows(&tdb.pool).await;
    assert!(audits.is_empty());

    tdb.teardown().await;
}

#[tokio::test]
async fn full_gameplay_config_fetch_impact_and_propose_pr() {
    let gm_mock = MockServer::start().await;
    let gh_mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_with_github("gp_ok", &gm_mock.uri(), &gh_mock.uri()).await
    else {
        return;
    };

    // 写入一条支持 install_config 的最新归档
    sqlx::query(
        "INSERT INTO artifacts (game, build_sha, sim_version, config_hash, dir, has_install_config, has_state_hash_now) \
         VALUES ('daijia', 'build-latest-1', 10, 'cfg-main', '/data/artifacts/daijia/build-latest-1', true, true)",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();

    // GM mocks
    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(gameplay_manifest())
        })
        .mount(&gm_mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/players"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("players 验签失败");
            ResponseTemplate::new(200).set_body_json(vec![PlayerBrief {
                id: 7,
                company_name: Some("夜鹰".into()),
                banned: false,
                created_at: 1_700_000_000_000,
            }])
        })
        .mount(&gm_mock)
        .await;

    // 玩家 7 有 2 晚：101 已结算，102 未结算（应跳过）
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7/nights"))
        .and(query_param("limit", "100"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("player nights 验签失败");
            ResponseTemplate::new(200).set_body_json(vec![
                NightBrief {
                    id: 101,
                    status: "finished".into(),
                    started_at: 1_700_000_001_000,
                    settled_at: Some(1_700_000_002_000),
                    sim_version: 10,
                    config_hash: "cfg-main".into(),
                    hash_match: Some(true),
                    net: Some(320),
                },
                NightBrief {
                    id: 102,
                    status: "running".into(),
                    started_at: 1_700_000_003_000,
                    settled_at: None,
                    sim_version: 10,
                    config_hash: "cfg-main".into(),
                    hash_match: None,
                    net: None,
                },
            ])
        })
        .mount(&gm_mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/nights/101"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("night 101 验签失败");
            ResponseTemplate::new(200).set_body_json(NightRecord {
                id: 101,
                player_id: 7,
                status: "finished".into(),
                sim_version: 10,
                config_hash: "cfg-main".into(),
                seed: 42,
                start_snapshot: json!({ "state": {}, "ctx": {} }),
                input_log: Some(json!([])),
                client_checkpoints: None,
                server_checkpoints: None,
                checkpoint_ticks: None,
                client_hash: Some("h1".into()),
                server_hash: Some("h1".into()),
                hash_match: Some(true),
                result: Some(json!({ "net": 320 })),
                started_at: 1_700_000_001_000,
                settled_at: Some(1_700_000_002_000),
            })
        })
        .mount(&gm_mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/gm/v1/gameplay-config/validate"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("validate 验签失败");
            ResponseTemplate::new(200).set_body_json(ValidateGameplayConfigResponse {
                ok: true,
                hash: Some("cfg-new-hash-999".into()),
                errors: vec![],
            })
        })
        .mount(&gm_mock)
        .await;

    // GitHub API mocks
    Mock::given(method("GET"))
        .and(path("/repos/dayuer/sim-daijia/git/ref/heads/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "ref": "refs/heads/main",
            "node_id": "REF_node",
            "url": format!("{}/repos/dayuer/sim-daijia/git/refs/heads/main", gh_mock.uri()),
            "object": {
                "type": "commit",
                "sha": "base-main-sha-111",
                "url": format!("{}/repos/dayuer/sim-daijia/git/commits/base-main-sha-111", gh_mock.uri())
            }
        })))
        .mount(&gh_mock)
        .await;

    let encoded_orig = BASE64.encode(SAMPLE_JSONC.as_bytes());
    Mock::given(method("GET"))
        .and(path("/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "name": "gameplay.jsonc",
            "path": "config/gameplay.jsonc",
            "sha": "blob-orig-222",
            "size": SAMPLE_JSONC.len(),
            "url": format!("{}/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc", gh_mock.uri()),
            "html_url": "https://github.com/dayuer/sim-daijia/blob/main/config/gameplay.jsonc",
            "git_url": format!("{}/repos/dayuer/sim-daijia/git/blobs/blob-orig-222", gh_mock.uri()),
            "download_url": null,
            "type": "file",
            "content": encoded_orig,
            "encoding": "base64",
            "_links": {
                "self": format!("{}/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc", gh_mock.uri()),
                "git": format!("{}/repos/dayuer/sim-daijia/git/blobs/blob-orig-222", gh_mock.uri()),
                "html": "https://github.com/dayuer/sim-daijia/blob/main/config/gameplay.jsonc"
            },
            "license": null
        })))
        .mount(&gh_mock)
        .await;

    let captured_ref = Arc::new(Mutex::new(None::<Value>));
    let cap_ref_clone = captured_ref.clone();
    let gh_uri_for_ref = gh_mock.uri();
    Mock::given(method("POST"))
        .and(path("/repos/dayuer/sim-daijia/git/refs"))
        .respond_with(move |req: &WireRequest| {
            let body: Value = serde_json::from_slice(&req.body).unwrap();
            let ref_name = body["ref"].as_str().unwrap_or_default().to_string();
            let sha = body["sha"].as_str().unwrap_or_default().to_string();
            *cap_ref_clone.lock().unwrap() = Some(body);
            ResponseTemplate::new(201).set_body_json(json!({
                "ref": ref_name,
                "node_id": "REF_new",
                "url": format!("{gh_uri_for_ref}/repos/dayuer/sim-daijia/git/{ref_name}"),
                "object": {
                    "type": "commit",
                    "sha": sha,
                    "url": format!("{gh_uri_for_ref}/repos/dayuer/sim-daijia/git/commits/{sha}")
                }
            }))
        })
        .mount(&gh_mock)
        .await;

    let captured_put = Arc::new(Mutex::new(None::<Value>));
    let cap_put_clone = captured_put.clone();
    let gh_uri_for_put = gh_mock.uri();
    Mock::given(method("PUT"))
        .and(path("/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc"))
        .respond_with(move |req: &WireRequest| {
            let body: Value = serde_json::from_slice(&req.body).unwrap();
            *cap_put_clone.lock().unwrap() = Some(body);
            ResponseTemplate::new(200).set_body_json(json!({
                "content": {
                    "name": "gameplay.jsonc",
                    "path": "config/gameplay.jsonc",
                    "sha": "blob-new-333",
                    "size": EDITED_JSONC.len(),
                    "url": format!("{gh_uri_for_put}/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc"),
                    "html_url": "https://github.com/dayuer/sim-daijia/blob/branch/config/gameplay.jsonc",
                    "git_url": format!("{gh_uri_for_put}/repos/dayuer/sim-daijia/git/blobs/blob-new-333"),
                    "download_url": null,
                    "type": "file",
                    "content": null,
                    "encoding": null,
                    "_links": {
                        "self": format!("{gh_uri_for_put}/repos/dayuer/sim-daijia/contents/config/gameplay.jsonc"),
                        "git": format!("{gh_uri_for_put}/repos/dayuer/sim-daijia/git/blobs/blob-new-333"),
                        "html": "https://github.com/dayuer/sim-daijia/blob/branch/config/gameplay.jsonc"
                    },
                    "license": null
                },
                "commit": {
                    "sha": "new-commit-444"
                }
            }))
        })
        .mount(&gh_mock)
        .await;

    let captured_pr = Arc::new(Mutex::new(None::<Value>));
    let cap_pr_clone = captured_pr.clone();
    let gh_uri_for_pr = gh_mock.uri();
    Mock::given(method("POST"))
        .and(path("/repos/dayuer/sim-daijia/pulls"))
        .respond_with(move |req: &WireRequest| {
            let body: Value = serde_json::from_slice(&req.body).unwrap();
            let head_branch = body["head"].as_str().unwrap_or_default().to_string();
            let title = body["title"].as_str().unwrap_or_default().to_string();
            let pr_body_txt = body["body"].as_str().unwrap_or_default().to_string();
            *cap_pr_clone.lock().unwrap() = Some(body);
            ResponseTemplate::new(201).set_body_json(json!({
                "id": 9001,
                "number": 42,
                "url": format!("{gh_uri_for_pr}/repos/dayuer/sim-daijia/pulls/42"),
                "html_url": "https://github.com/dayuer/sim-daijia/pull/42",
                "title": title,
                "body": pr_body_txt,
                "head": {
                    "ref": head_branch,
                    "sha": "new-commit-444"
                },
                "base": {
                    "ref": "main",
                    "sha": "base-main-sha-111"
                }
            }))
        })
        .mount(&gh_mock)
        .await;

    // 1. 拉取当前 main 上的玩法配置原文与 sha
    let cfg_resp = get_with_cookie(&app, &cookie, "/api/games/daijia/gameplay-config").await;
    assert_eq!(cfg_resp.status(), StatusCode::OK);
    let cfg_body = json_body(cfg_resp).await;
    assert_eq!(cfg_body["baseSha"], "base-main-sha-111");
    assert_eq!(cfg_body["fileSha"], "blob-orig-222");
    assert_eq!(cfg_body["text"], SAMPLE_JSONC);

    // 2. 发起影响预估（只采样已结算的夜晚 #101，忽略未结算的 #102，并传入 b.configText）
    let impact_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/gameplay-config/impact",
        &json!({ "text": EDITED_JSONC }),
    )
    .await;
    assert_eq!(impact_resp.status(), StatusCode::CREATED);
    let impact_job = json_body(impact_resp).await;
    let impact_job_id = impact_job["id"].as_i64().unwrap();
    assert_eq!(impact_job["kind"], "compare");

    let params_row = sqlx::query("SELECT params FROM replay_jobs WHERE id = $1")
        .bind(impact_job_id)
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    let params: Value = params_row.try_get("params").unwrap();
    assert_eq!(params["nights"].as_array().unwrap().len(), 1);
    assert_eq!(params["nights"][0]["id"], 101);
    assert_eq!(params["b"]["configText"], EDITED_JSONC);

    // 模拟 worker 完成该 compare 任务
    sqlx::query("UPDATE replay_jobs SET status = 'done', summary = $1 WHERE id = $2")
        .bind(json!({
            "count": 100,
            "failedCount": 0,
            "hashDiffers": 12,
            "netA": { "p10": 100.0, "p50": 300.0, "p90": 600.0 },
            "netB": { "p10": 120.0, "p50": 350.0, "p90": 650.0 },
            "bankruptA": 5,
            "bankruptB": 3
        }))
        .bind(impact_job_id)
        .execute(&tdb.pool)
        .await
        .unwrap();

    // 3. 自动开 PR
    let propose_resp = send_json_with_cookie(
        &app,
        &cookie,
        "POST",
        "/api/games/daijia/gameplay-config/proposals",
        &json!({
            "baseSha": "base-main-sha-111",
            "fileSha": "blob-orig-222",
            "text": EDITED_JSONC,
            "title": "调整招聘费用 hire-cost",
            "impactJobId": impact_job_id,
            "changes": [
                { "path": "economy.hire_cost", "oldValue": 600, "newValue": 650 }
            ]
        }),
    )
    .await;
    assert_eq!(propose_resp.status(), StatusCode::CREATED);
    let proposal = json_body(propose_resp).await;
    assert_eq!(
        proposal["prUrl"],
        "https://github.com/dayuer/sim-daijia/pull/42"
    );
    assert_eq!(proposal["impactJobId"], impact_job_id);
    let branch_name = proposal["branch"].as_str().unwrap();
    assert!(branch_name.starts_with("ops/config-"));
    let audit_id = proposal["auditId"].as_i64().unwrap();

    // 验证 GitHub 创建分支、提交文件内容、PR 描述
    let ref_req = captured_ref.lock().unwrap().clone().unwrap();
    assert_eq!(ref_req["ref"], format!("refs/heads/{branch_name}"));
    assert_eq!(ref_req["sha"], "base-main-sha-111");

    let put_req = captured_put.lock().unwrap().clone().unwrap();
    assert_eq!(put_req["branch"], branch_name);
    let submitted_bytes = BASE64.decode(put_req["content"].as_str().unwrap()).unwrap();
    assert_eq!(String::from_utf8(submitted_bytes).unwrap(), EDITED_JSONC);

    let pr_req = captured_pr.lock().unwrap().clone().unwrap();
    assert_eq!(pr_req["base"], "main");
    assert_eq!(pr_req["head"], branch_name);
    let pr_body = pr_req["body"].as_str().unwrap();
    assert!(pr_body.contains("economy.hire_cost"), "PR body: {pr_body}");
    assert!(pr_body.contains("600"), "PR body: {pr_body}");
    assert!(pr_body.contains("650"), "PR body: {pr_body}");
    assert!(pr_body.contains("100.00 → 120.00"), "PR body: {pr_body}");
    assert!(pr_body.contains("300.00 → 350.00"), "PR body: {pr_body}");
    assert!(pr_body.contains("600.00 → 650.00"), "PR body: {pr_body}");
    assert!(
        pr_body.contains("5/100 (5.0%) → 3/100 (3.0%)"),
        "PR body: {pr_body}"
    );
    assert!(pr_body.contains("12 / 100"), "PR body: {pr_body}");
    assert!(
        pr_body.contains(&format!("#{audit_id}")),
        "PR body: {pr_body}"
    );
    assert!(
        pr_body.contains("只回放已有夜晚的开局，不模拟玩家在新数值下改变选择；合并前仍需在本机跑 scripts/check.sh"),
        "PR body: {pr_body}"
    );

    // 验证审计记录与提案历史列表
    let audits = fetch_audit_rows(&tdb.pool).await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].action, "gameplayConfig.propose");
    assert_eq!(audits[0].status, "ok");

    let list_resp =
        get_with_cookie(&app, &cookie, "/api/games/daijia/gameplay-config/proposals").await;
    assert_eq!(list_resp.status(), StatusCode::OK);
    let proposals: Vec<Value> = serde_json::from_value(json_body(list_resp).await).unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(
        proposals[0]["prUrl"],
        "https://github.com/dayuer/sim-daijia/pull/42"
    );

    tdb.teardown().await;
}

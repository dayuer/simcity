//! 哈希不一致夜晚同步、排查队列审计更新与回放任务/结果分页接口集成测试。
//!
//! 需要环境变量 `DATABASE_URL` 指向可用 PostgreSQL；未设置时打印原因并跳过。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool, Row};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use ops_protocol::{capability, GameInfo, Manifest, NightRecord, PROTOCOL_VERSION};

use ops_hub::app::{build_router, AppState};
use ops_hub::auth::{build_totp, create_admin, SESSION_COOKIE_NAME};
use ops_hub::config::{Config, GameRuntimeConfig, SecretBytes};
use ops_hub::db;
use ops_hub::games::{sync_games, ManifestCache};
use ops_hub::gm::GmClient;
use ops_hub::sync::sync_hash_mismatches_for_game;

const TEST_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

struct TestDb {
    pool: PgPool,
    admin_pool: PgPool,
    schema: String,
    replays_dir: PathBuf,
}

impl TestDb {
    async fn setup() -> Option<Self> {
        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("跳过 Postgres 集成测试：未设置环境变量 DATABASE_URL");
            return None;
        };
        if url.trim().is_empty() {
            eprintln!("跳过 Postgres 集成测试：DATABASE_URL 为空");
            return None;
        }

        let id = Uuid::new_v4().simple().to_string();
        let schema = format!("test_replays_{id}");
        let opts: PgConnectOptions = url.parse().expect("DATABASE_URL 解析失败");

        let admin_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(opts.clone())
            .await
            .expect("连接测试 Postgres 失败");

        admin_pool
            .execute(format!("CREATE SCHEMA {schema}").as_str())
            .await
            .expect("创建测试 schema 失败");

        let schema_clone = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |conn, _meta| {
                let s = schema_clone.clone();
                Box::pin(async move {
                    conn.execute(format!("SET search_path TO {s}").as_str())
                        .await?;
                    Ok(())
                })
            })
            .connect_with(opts)
            .await
            .expect("连接测试 schema 池失败");

        db::migrate(&pool).await.expect("执行数据库迁移失败");

        let replays_dir = std::env::temp_dir().join(format!("ops-replays-test-{id}"));
        tokio::fs::create_dir_all(&replays_dir).await.unwrap();

        Some(Self {
            pool,
            admin_pool,
            schema,
            replays_dir,
        })
    }

    async fn teardown(self) {
        self.pool.close().await;
        let _ = self
            .admin_pool
            .execute(format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema).as_str())
            .await;
        self.admin_pool.close().await;
        let _ = tokio::fs::remove_dir_all(&self.replays_dir).await;
    }
}

fn game_config(base_url: &str) -> Config {
    let mut games = BTreeMap::new();
    games.insert(
        "daijia".to_string(),
        GameRuntimeConfig {
            id: "daijia".to_string(),
            name: "超级代驾".to_string(),
            gm_base_url: base_url.to_string(),
            prometheus_job: None,
            secret: SecretBytes::new(TEST_SECRET.to_vec()),
        },
    );
    Config {
        database_url: "postgres://unused".to_string(),
        listen: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
        static_dir: None,
        prometheus_url: ops_hub::config::DEFAULT_PROMETHEUS_URL.to_string(),
        grant_caps: BTreeMap::new(),
        confirm_words: BTreeMap::new(),
        games,
    }
}

async fn login_cookie(app: &axum::Router, pool: &PgPool) -> String {
    let created = create_admin(pool, "admin", "secret-pass").await.unwrap();
    let totp = build_totp("admin", &created.totp_secret_base32).unwrap();
    let code = totp.generate_current().unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "203.0.113.20")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "secret-pass",
                        "totp": code
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    let token = set_cookie
        .strip_prefix(&format!("{SESSION_COOKIE_NAME}="))
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    format!("{SESSION_COOKIE_NAME}={token}")
}

fn sample_manifest() -> Manifest {
    Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "b58".into(),
            sim_version: 58,
            config_hash: "cfg-58".into(),
        },
        capabilities: vec![capability::NIGHT_READ.into()],
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: None,
        chapters: vec![],
    }
}

fn sample_night(id: i64, player_id: i64, sim_version: u32, config_hash: &str) -> NightRecord {
    NightRecord {
        id,
        player_id,
        status: "finished".into(),
        sim_version,
        config_hash: config_hash.into(),
        seed: 42,
        start_snapshot: json!({ "state": { "cash": 3000 }, "ctx": { "ownedSlots": [], "fareBonusPct": 0 } }),
        input_log: Some(json!([])),
        client_checkpoints: Some(vec!["h1".into(), "h2".into()]),
        server_checkpoints: Some(vec!["h1".into(), "h3".into()]),
        checkpoint_ticks: Some(vec![60]),
        client_hash: Some("ch".into()),
        server_hash: Some("sh".into()),
        hash_match: Some(false),
        result: Some(json!({ "net": 120 })),
        started_at: 1_700_000_000_000,
        settled_at: Some(1_700_000_100_000),
    }
}

#[tokio::test]
async fn sync_creates_locate_jobs_advances_cursor_and_marks_missing_artifacts() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let mock = MockServer::start().await;
    let cfg = game_config(&mock.uri());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();

    // 写入同版本（58）的两个归档，验证同步优先选最早归档 sha-58-early
    sqlx::query(
        "INSERT INTO artifacts (game, build_sha, sim_version, config_hash, dir, has_install_config, has_state_hash_now, created_at) \
         VALUES \
         ('daijia', 'sha-58-early', 58, 'cfg-58-default', '/data/artifacts/daijia/sha-58-early', true, true, now() - interval '2 hours'), \
         ('daijia', 'sha-58-later', 58, 'cfg-58-later', '/data/artifacts/daijia/sha-58-later', true, true, now() - interval '1 hour')",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO configs (game, config_hash, path) VALUES ('daijia', 'cfg-58-exact', '/data/artifacts/daijia/configs/cfg-58-exact.jsonc')",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sample_manifest()))
        .mount(&mock)
        .await;

    // 首次同步 after=0 返回两条不一致夜晚（101 命中精确配置，102 配置缺失触发推断）
    Mock::given(method("GET"))
        .and(path("/gm/v1/nights"))
        .and(query_param("hashMismatch", "true"))
        .and(query_param("after", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "id": 101 },
            { "id": 102 }
        ])))
        .mount(&mock)
        .await;

    // 第二次同步 after=102 返回一条缺版本归档的不一致夜晚 103 (sim_version = 999)
    Mock::given(method("GET"))
        .and(path("/gm/v1/nights"))
        .and(query_param("hashMismatch", "true"))
        .and(query_param("after", "102"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "id": 103 }
        ])))
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/nights/101"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sample_night(
            101,
            7,
            58,
            "cfg-58-exact",
        )))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/gm/v1/nights/102"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sample_night(
            102,
            8,
            58,
            "cfg-missing",
        )))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/gm/v1/nights/103"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(sample_night(103, 9, 999, "cfg-999")),
        )
        .mount(&mock)
        .await;

    let gm = GmClient::new(cfg.games.clone());
    let cache = ManifestCache::default();

    // 第一次同步：建出两个 locate 任务并推进 cursor 到 102
    let s1 = sync_hash_mismatches_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("第一次同步应成功");
    assert_eq!(s1.fetched, 2);
    assert_eq!(s1.jobs_created, 2);
    assert_eq!(s1.unreplayable_created, 0);
    assert_eq!(s1.last_cursor.as_deref(), Some("102"));

    let jobs = sqlx::query("SELECT id, kind, params FROM replay_jobs ORDER BY id ASC")
        .fetch_all(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(jobs.len(), 2);
    let p0: Value = jobs[0].try_get("params").unwrap();
    let p1: Value = jobs[1].try_get("params").unwrap();
    assert_eq!(p0["buildSha"], "sha-58-early");
    assert_eq!(p0["configHash"], "cfg-58-exact");
    assert_eq!(p0["configInferred"], false);
    assert_eq!(p1["buildSha"], "sha-58-early");
    assert_eq!(p1["configHash"], "cfg-58-default");
    assert_eq!(p1["configInferred"], true);

    let cursor_now: String = sqlx::query_scalar(
        "SELECT cursor FROM sync_cursors WHERE game = 'daijia' AND stream = 'hash_mismatch'",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(cursor_now, "102");

    // 第二次同步：拉取到缺版本的夜晚 103，生成「无法精确回放」的 investigation
    let s2 = sync_hash_mismatches_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("第二次同步应成功");
    assert_eq!(s2.fetched, 1);
    assert_eq!(s2.jobs_created, 0);
    assert_eq!(s2.unreplayable_created, 1);
    assert_eq!(s2.last_cursor.as_deref(), Some("103"));

    // 通过 HTTP 接口查询列表、更新结论（验证写审计）、手动建单晚/对比任务、分页读 JSONL
    let state = AppState::with_gm_client(tdb.pool.clone(), cfg, gm)
        .with_replays_dir(tdb.replays_dir.clone());
    let app = build_router(state);
    let cookie = login_cookie(&app, &tdb.pool).await;

    let inv_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/games/daijia/investigations?status=open")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(inv_resp.status(), StatusCode::OK);
    let inv_bytes = inv_resp.into_body().collect().await.unwrap().to_bytes();
    let inv_items: Vec<Value> = serde_json::from_slice(&inv_bytes).unwrap();
    assert_eq!(inv_items.len(), 3);

    let unreplayable = inv_items.iter().find(|v| v["nightId"] == 103).unwrap();
    assert!(unreplayable["jobId"].is_null());
    assert!(unreplayable["note"]
        .as_str()
        .unwrap()
        .contains("无法精确回放：缺少版本 999 的归档"));

    let inv_101_id = inv_items.iter().find(|v| v["nightId"] == 101).unwrap()["id"]
        .as_i64()
        .unwrap();

    // 修改结论留下本地审计
    let patch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/games/daijia/investigations/{inv_101_id}"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "conclusion": "code_bug",
                        "link": "https://github.com/dayuer/sim-daijia/issues/42",
                        "note": "浮点精度漂移"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patch_bytes = patch_resp.into_body().collect().await.unwrap().to_bytes();
    let patched: Value = serde_json::from_slice(&patch_bytes).unwrap();
    assert_eq!(patched["conclusion"], "code_bug");
    assert!(patched["auditId"].as_i64().is_some());

    let audit_row = sqlx::query(
        "SELECT action, target, gm_method, status, before, after FROM audit_log WHERE id = $1",
    )
    .bind(patched["auditId"].as_i64().unwrap())
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(
        audit_row.try_get::<String, _>("action").unwrap(),
        "investigation.update"
    );
    assert_eq!(
        audit_row.try_get::<String, _>("target").unwrap(),
        format!("investigation:{inv_101_id}")
    );
    assert_eq!(
        audit_row.try_get::<String, _>("gm_method").unwrap(),
        "LOCAL"
    );
    assert_eq!(audit_row.try_get::<String, _>("status").unwrap(), "ok");

    // 手动创建 single 任务与 compare 任务
    let single_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/replays")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "kind": "single", "nightId": 101 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(single_resp.status(), StatusCode::CREATED);
    let single_job: Value =
        serde_json::from_slice(&single_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    let single_id = single_job["id"].as_i64().unwrap();

    let cmp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/replays")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "kind": "compare",
                        "nightIds": [101, 102],
                        "a": { "buildSha": "sha-58-early" },
                        "b": { "buildSha": "sha-58-later", "configHash": "cfg-58-exact" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cmp_resp.status(), StatusCode::CREATED);

    // 模拟 replay-worker 写出 JSONL 与 summary，验证 GET /api/replays/{id} 与 /lines 分页
    let jsonl_path = tdb.replays_dir.join(format!("{single_id}.jsonl"));
    tokio::fs::write(
        &jsonl_path,
        "{\"tick\":0,\"inputs\":[],\"summary\":{\"cash\":3000}}\n\
         {\"tick\":1,\"inputs\":[{\"type\":\"rest\",\"tick\":1}],\"summary\":{\"cash\":3010}}\n\
         {\"tick\":2,\"inputs\":[],\"summary\":{\"cash\":3020}}\n",
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE replay_jobs SET status = 'done', result_path = $2, summary = $3 WHERE id = $1",
    )
    .bind(single_id)
    .bind(jsonl_path.to_string_lossy().as_ref())
    .bind(json!({ "hash": "abc", "matchesServer": true }))
    .execute(&tdb.pool)
    .await
    .unwrap();

    let detail_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/replays/{single_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let detail_json: Value =
        serde_json::from_slice(&detail_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(detail_json["status"], "done");
    assert_eq!(detail_json["summary"]["matchesServer"], true);

    let lines_resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/replays/{single_id}/lines?from=1&limit=2"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lines_resp.status(), StatusCode::OK);
    let lines_json: Value =
        serde_json::from_slice(&lines_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(lines_json["total"], 3);
    assert_eq!(lines_json["lines"].as_array().unwrap().len(), 2);
    assert_eq!(lines_json["lines"][0]["tick"], 1);
    assert_eq!(lines_json["lines"][1]["tick"], 2);

    tdb.teardown().await;
}

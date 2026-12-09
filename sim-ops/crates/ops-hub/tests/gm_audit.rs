//! 游戏注册同步、签名 GM 代理、审计不可变触发器、超时重试与清单缓存集成测试。
//!
//! 需要环境变量 `DATABASE_URL` 指向可用 PostgreSQL；未设置时打印原因并跳过。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, Respond, ResponseTemplate};

use ops_protocol::{
    capability, verify, ActionResult, BanRequest, GameInfo, Manifest, HEADER_GAME, HEADER_OPERATOR,
    HEADER_REQUEST_ID, HEADER_SIGNATURE, HEADER_TIMESTAMP, PROTOCOL_VERSION,
};

use ops_hub::app::{build_router, AppState};
use ops_hub::audit::{execute_audited_write, AuditedWriteError, AuditedWriteParams};
use ops_hub::auth::{build_totp, create_admin, SESSION_COOKIE_NAME};
use ops_hub::config::{Config, GameRuntimeConfig, SecretBytes};
use ops_hub::db;
use ops_hub::games::sync_games;
use ops_hub::gm::GmClient;

const TEST_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

struct TestDb {
    pool: PgPool,
    admin_pool: PgPool,
    schema: String,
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

        let schema = format!("test_gm_{}", Uuid::new_v4().simple());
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

        Some(Self {
            pool,
            admin_pool,
            schema,
        })
    }

    async fn teardown(self) {
        self.pool.close().await;
        let _ = self
            .admin_pool
            .execute(format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema).as_str())
            .await;
        self.admin_pool.close().await;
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

fn verify_wire_request(req: &WireRequest, expected_game: &str) -> Result<String, String> {
    let hdr = |name: &str| -> Result<String, String> {
        req.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| format!("缺少请求头 {name}"))
    };
    let game = hdr(HEADER_GAME)?;
    if game != expected_game {
        return Err(format!("game 头不符: {game}"));
    }
    let _operator = hdr(HEADER_OPERATOR)?;
    let req_id = hdr(HEADER_REQUEST_ID)?;
    let ts_ms: i64 = hdr(HEADER_TIMESTAMP)?
        .parse()
        .map_err(|e| format!("时间戳非法: {e}"))?;
    let sig = hdr(HEADER_SIGNATURE)?;
    let path_and_query = match req.url.query() {
        Some(q) => format!("{}?{q}", req.url.path()),
        None => req.url.path().to_string(),
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    verify(
        TEST_SECRET,
        req.method.as_str(),
        &path_and_query,
        ts_ms,
        &req_id,
        &req.body,
        &sig,
        now_ms,
    )
    .map_err(|e| format!("验签失败: {e}"))?;
    Ok(req_id)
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
                .header("x-real-ip", "203.0.113.5")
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

#[tokio::test]
async fn gm_signing_audited_write_timeout_retry_and_triggers() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let mock = MockServer::start().await;
    let cfg = game_config(&mock.uri());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();

    // 1. 假 GM 的 GET /gm/v1/players/7 用来提供 before 快照，并验证签名
    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("GET 验签必须通过");
            ResponseTemplate::new(200).set_body_json(json!({ "id": 7, "banned": false }))
        })
        .mount(&mock)
        .await;

    // 2. 假 GM 的 POST /gm/v1/players/7/ban 验签并返回成功
    Mock::given(method("POST"))
        .and(path("/gm/v1/players/7/ban"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("POST 验签必须通过");
            ResponseTemplate::new(200).set_body_json(ActionResult {
                ok: true,
                message: Some("已封禁".into()),
            })
        })
        .mount(&mock)
        .await;

    let gm = GmClient::with_timeout(cfg.games.clone(), Duration::from_millis(200));

    // 成功写操作：留下 status=ok、before 和 after 的审计
    let (entry, res): (_, ActionResult) = execute_audited_write(
        &tdb.pool,
        &gm,
        AuditedWriteParams {
            operator: "admin",
            game: "daijia",
            action: "player.ban",
            target: "7",
            method: "POST",
            path: "/players/7/ban",
            body: &BanRequest {
                reason: "脚本刷单".into(),
            },
        },
        || async {
            let v: Value = gm.gm_get("daijia", "admin", "/players/7").await.unwrap();
            Ok(Some(v))
        },
    )
    .await
    .expect("写操作应成功");

    assert!(res.ok);
    assert_eq!(entry.status, "ok");
    assert_eq!(entry.before.as_ref().unwrap()["banned"], false);
    assert_eq!(entry.after.as_ref().unwrap()["ok"], true);
    assert_eq!(entry.request["reason"], "脚本刷单");

    // 3. 触发器测试：禁止 DELETE，禁止修改终态行
    let del_err = sqlx::query("DELETE FROM audit_log WHERE id = $1")
        .bind(entry.id)
        .execute(&tdb.pool)
        .await
        .unwrap_err();
    assert!(
        del_err.to_string().contains("不允许删除"),
        "预期触发器阻止 DELETE，实际: {del_err}"
    );

    let upd_terminal = sqlx::query("UPDATE audit_log SET status = 'failed' WHERE id = $1")
        .bind(entry.id)
        .execute(&tdb.pool)
        .await
        .unwrap_err();
    assert!(
        upd_terminal.to_string().contains("终态记录不可修改"),
        "预期触发器阻止修改终态行，实际: {upd_terminal}"
    );

    // 4. 超时保持 pending，之后用同一 X-Ops-Request-Id retry 转为 ok
    let seen_req_ids: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = seen_req_ids.clone();
    struct TimeoutThenOk {
        seen: Arc<Mutex<Vec<String>>>,
        attempt: Arc<Mutex<u32>>,
    }
    impl Respond for TimeoutThenOk {
        fn respond(&self, req: &WireRequest) -> ResponseTemplate {
            let req_id = verify_wire_request(req, "daijia").expect("重试验签必须通过");
            self.seen.lock().unwrap().push(req_id);
            let mut n = self.attempt.lock().unwrap();
            *n += 1;
            if *n == 1 {
                // 超过客户端 200ms 超时
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(600))
                    .set_body_json(ActionResult {
                        ok: true,
                        message: None,
                    })
            } else {
                ResponseTemplate::new(200).set_body_json(ActionResult {
                    ok: true,
                    message: Some("幂等重放成功".into()),
                })
            }
        }
    }

    Mock::given(method("POST"))
        .and(path("/gm/v1/players/8/ban"))
        .respond_with(TimeoutThenOk {
            seen: seen_clone,
            attempt: Arc::new(Mutex::new(0)),
        })
        .mount(&mock)
        .await;

    let err = execute_audited_write::<BanRequest, ActionResult, _, _>(
        &tdb.pool,
        &gm,
        AuditedWriteParams {
            operator: "admin",
            game: "daijia",
            action: "player.ban",
            target: "8",
            method: "POST",
            path: "/players/8/ban",
            body: &BanRequest {
                reason: "超时测试".into(),
            },
        },
        || async { Ok(Some(json!({ "id": 8, "banned": false }))) },
    )
    .await
    .unwrap_err();

    let (pending_id, pending_req_id) = match err {
        AuditedWriteError::Pending {
            audit_id,
            request_id,
            ..
        } => (audit_id, request_id),
        other => panic!("预期 Pending，实际: {other:?}"),
    };

    // pending 行禁止不转态修改，也禁止转态同时篡改非 status/after/error 列
    let same_status_err = sqlx::query("UPDATE audit_log SET action = 'evil' WHERE id = $1")
        .bind(pending_id)
        .execute(&tdb.pool)
        .await
        .unwrap_err();
    assert!(
        same_status_err
            .to_string()
            .contains("只能从 pending 转为 ok 或 failed"),
        "预期触发器阻止非转态修改，实际: {same_status_err}"
    );

    let tamper_err =
        sqlx::query("UPDATE audit_log SET status = 'ok', action = 'evil' WHERE id = $1")
            .bind(pending_id)
            .execute(&tdb.pool)
            .await
            .unwrap_err();
    assert!(
        tamper_err.to_string().contains("不可修改"),
        "预期触发器阻止修改其他列，实际: {tamper_err}"
    );

    // 5. 通过 HTTP 接口登录并调用 POST /api/audit/{id}/retry
    let app = build_router(AppState::with_gm_client(
        tdb.pool.clone(),
        cfg,
        GmClient::with_timeout(game_config(&mock.uri()).games, Duration::from_secs(2)),
    ));
    let cookie = login_cookie(&app, &tdb.pool).await;

    let retry_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/audit/{pending_id}/retry"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(retry_resp.status(), StatusCode::OK);
    let retry_bytes = retry_resp.into_body().collect().await.unwrap().to_bytes();
    let retry_json: Value = serde_json::from_slice(&retry_bytes).unwrap();
    assert_eq!(retry_json["status"], "ok");
    assert_eq!(retry_json["after"]["message"], "幂等重放成功");

    {
        let recorded = seen_req_ids.lock().unwrap();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0], pending_req_id.to_string());
        assert_eq!(recorded[1], pending_req_id.to_string());
    }

    // 6. 查询审计接口支持筛选与分页
    let list_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/audit?game=daijia&target=8&action=player.ban&limit=10")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_bytes = list_resp.into_body().collect().await.unwrap().to_bytes();
    let list_json: Vec<Value> = serde_json::from_slice(&list_bytes).unwrap();
    assert_eq!(list_json.len(), 1);
    assert_eq!(list_json[0]["id"], pending_id);

    tdb.teardown().await;
}

#[tokio::test]
async fn games_sync_and_manifest_passthrough_cached() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let mock = MockServer::start().await;
    let manifest = Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "dev".into(),
            sim_version: 1,
            config_hash: "abc".into(),
        },
        capabilities: vec![
            capability::PLAYER_SEARCH.into(),
            capability::NIGHT_READ.into(),
        ],
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: None,
        chapters: vec![],
    };

    // 期望只打一次游戏端 /gm/v1/manifest，第二次命中 60 秒缓存
    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with({
            let m = manifest.clone();
            move |req: &WireRequest| {
                verify_wire_request(req, "daijia").expect("manifest 验签必须通过");
                ResponseTemplate::new(200).set_body_json(&m)
            }
        })
        .expect(1)
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();

    let app = build_router(AppState::new(tdb.pool.clone(), cfg));
    let cookie = login_cookie(&app, &tdb.pool).await;

    // 验证 /api/games
    let games_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/games")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(games_resp.status(), StatusCode::OK);
    let games_bytes = games_resp.into_body().collect().await.unwrap().to_bytes();
    let games_json: Vec<Value> = serde_json::from_slice(&games_bytes).unwrap();
    assert_eq!(
        games_json,
        vec![json!({ "id": "daijia", "name": "超级代驾" })]
    );

    // 连续请求两次 /api/games/daijia/manifest
    for _ in 0..2 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/games/daijia/manifest")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let got: Manifest = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(got, manifest);
    }

    // mock.verify() 会在 MockServer drop 时验证 expect(1)
    tdb.teardown().await;
}

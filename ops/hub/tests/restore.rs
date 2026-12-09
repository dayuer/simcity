//! 玩家回档预览（无审计）与回档执行（写审计 + 错误透传）集成测试。
//!
//! 需要环境变量 `DATABASE_URL` 指向可用 PostgreSQL；未设置时打印原因并跳过。

use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool, Row};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{GmError, RestorePreview, RestoreRequest, RestoreResult};

use ops_hub::app::{build_router, AppState};
use ops_hub::auth::{build_totp, create_admin, SESSION_COOKIE_NAME};
use ops_hub::config::{Config, GameRuntimeConfig, SecretBytes};
use ops_hub::db;
use ops_hub::games::sync_games;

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

        let schema = format!("test_restore_{}", Uuid::new_v4().simple());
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
                .header("x-real-ip", "203.0.113.30")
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
async fn restore_preview_has_no_audit_and_execute_writes_ok_audit() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let mock = MockServer::start().await;
    let cfg = game_config(&mock.uri());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();

    Mock::given(method("GET"))
        .and(path("/gm/v1/players/7"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 7,
            "summary": { "cash": 5000, "day": 12 },
            "banned": false,
            "saveVersion": 40
        })))
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/gm/v1/players/7/restore"))
        .respond_with(|req: &WireRequest| {
            let body: RestoreRequest = serde_json::from_slice(&req.body).unwrap();
            assert_eq!(body.night_id, 99);
            if body.dry_run {
                ResponseTemplate::new(200).set_body_json(RestorePreview {
                    save_summary_before: BTreeMap::from([("cash".into(), json!(5000))]),
                    save_summary_after: BTreeMap::from([("cash".into(), json!(3200))]),
                    voided_nights: 2,
                    ledger_affected: 3,
                    gm_grants_affected: 1,
                    not_rolled_back: vec!["地区排行榜分数".into(), "消耗的体力".into()],
                })
            } else {
                ResponseTemplate::new(200).set_body_json(RestoreResult {
                    applied: true,
                    save_version: 41,
                    save_summary_before: BTreeMap::from([("cash".into(), json!(5000))]),
                    save_summary_after: BTreeMap::from([("cash".into(), json!(3200))]),
                    voided_nights: 2,
                    ledger_affected: 3,
                    gm_grants_affected: 1,
                    not_rolled_back: vec!["地区排行榜分数".into(), "消耗的体力".into()],
                })
            }
        })
        .mount(&mock)
        .await;

    let app = build_router(AppState::new(tdb.pool.clone(), cfg));
    let cookie = login_cookie(&app, &tdb.pool).await;

    // 1. 预览不记审计
    let prev_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/players/7/restore/preview")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "nightId": 99 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prev_resp.status(), StatusCode::OK);
    let prev: RestorePreview =
        serde_json::from_slice(&prev_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(prev.voided_nights, 2);
    assert_eq!(prev.gm_grants_affected, 1);

    let audit_count_after_preview: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(audit_count_after_preview, 0);

    // 2. 执行回档留下 ok 审计
    let exec_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/players/7/restore")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "nightId": 99 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exec_resp.status(), StatusCode::OK);
    let exec: RestoreResult =
        serde_json::from_slice(&exec_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(exec.applied);
    assert_eq!(exec.save_version, 41);

    let row = sqlx::query(
        "SELECT action, target, status, before, after FROM audit_log ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(
        row.try_get::<String, _>("action").unwrap(),
        "player.restoreSnapshot"
    );
    assert_eq!(row.try_get::<String, _>("target").unwrap(), "player:7");
    assert_eq!(row.try_get::<String, _>("status").unwrap(), "ok");
    let before: Value = row.try_get("before").unwrap();
    let after: Value = row.try_get("after").unwrap();
    assert_eq!(before["saveVersion"], 40);
    assert_eq!(after["saveVersion"], 41);

    tdb.teardown().await;
}

#[tokio::test]
async fn restore_surfaces_gm_error_and_marks_execute_audit_failed() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let mock = MockServer::start().await;
    let cfg = game_config(&mock.uri());
    sync_games(&tdb.pool, &cfg.games).await.unwrap();

    Mock::given(method("GET"))
        .and(path("/gm/v1/players/8"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "id": 8, "saveVersion": 5 })),
        )
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/gm/v1/players/8/restore"))
        .respond_with(ResponseTemplate::new(409).set_body_json(GmError {
            code: "NIGHT_RUNNING".into(),
            message: "有进行中的夜晚，无法回档".into(),
        }))
        .mount(&mock)
        .await;

    let app = build_router(AppState::new(tdb.pool.clone(), cfg));
    let cookie = login_cookie(&app, &tdb.pool).await;

    // 预览报错透传原因，且不写审计
    let prev_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/players/8/restore/preview")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "nightId": 10 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prev_resp.status(), StatusCode::CONFLICT);
    let prev_err: Value =
        serde_json::from_slice(&prev_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(prev_err["error"], "有进行中的夜晚，无法回档");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_log")
            .fetch_one(&tdb.pool)
            .await
            .unwrap(),
        0
    );

    // 执行报错透传原因，并留下 failed 审计
    let exec_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/games/daijia/players/8/restore")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "nightId": 10 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exec_resp.status(), StatusCode::CONFLICT);
    let exec_err: Value =
        serde_json::from_slice(&exec_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(exec_err["error"], "有进行中的夜晚，无法回档");

    let row = sqlx::query("SELECT action, status, error FROM audit_log ORDER BY id DESC LIMIT 1")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(
        row.try_get::<String, _>("action").unwrap(),
        "player.restoreSnapshot"
    );
    assert_eq!(row.try_get::<String, _>("status").unwrap(), "failed");
    assert!(row
        .try_get::<Option<String>, _>("error")
        .unwrap()
        .unwrap()
        .contains("有进行中的夜晚"));

    tdb.teardown().await;
}

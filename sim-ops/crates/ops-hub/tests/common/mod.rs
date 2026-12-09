#![allow(dead_code)]
//! `ops-hub` 集成测试共享基础设施（Postgres 临时 schema、签名验证与会话登录）。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::Request as WireRequest;

use ops_hub::app::{build_router, AppState};
use ops_hub::audit::AuditEntry;
use ops_hub::auth::{build_totp, create_admin, SESSION_COOKIE_NAME};
use ops_hub::config::{Config, GameRuntimeConfig, SecretBytes, DEFAULT_PROMETHEUS_URL};
use ops_hub::db;
use ops_hub::games::sync_games;
use ops_protocol::{
    verify, HEADER_GAME, HEADER_OPERATOR, HEADER_REQUEST_ID, HEADER_SIGNATURE, HEADER_TIMESTAMP,
};

pub const TEST_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

pub struct TestDb {
    pub pool: PgPool,
    admin_pool: PgPool,
    schema: String,
}

impl TestDb {
    pub async fn setup(prefix: &str) -> Option<Self> {
        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("跳过 Postgres 集成测试：未设置环境变量 DATABASE_URL");
            return None;
        };
        if url.trim().is_empty() {
            eprintln!("跳过 Postgres 集成测试：DATABASE_URL 为空");
            return None;
        }

        let schema = format!("test_{prefix}_{}", Uuid::new_v4().simple());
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

    pub async fn teardown(self) {
        self.pool.close().await;
        let _ = self
            .admin_pool
            .execute(format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema).as_str())
            .await;
        self.admin_pool.close().await;
    }
}

pub fn game_config(base_url: &str, grant_caps: BTreeMap<String, i64>) -> Config {
    game_config_with(base_url, grant_caps, BTreeMap::new())
}

pub fn game_config_with(
    base_url: &str,
    grant_caps: BTreeMap<String, i64>,
    confirm_words: BTreeMap<String, String>,
) -> Config {
    let mut games = BTreeMap::new();
    games.insert(
        "daijia".to_string(),
        GameRuntimeConfig {
            id: "daijia".to_string(),
            name: "超级代驾".to_string(),
            gm_base_url: base_url.to_string(),
            prometheus_job: Some("sim".to_string()),
            secret: SecretBytes::new(TEST_SECRET.to_vec()),
        },
    );
    Config {
        database_url: "postgres://unused".to_string(),
        listen: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
        static_dir: None,
        prometheus_url: DEFAULT_PROMETHEUS_URL.to_string(),
        grant_caps,
        confirm_words,
        games,
    }
}

pub async fn setup_app(
    prefix: &str,
    base_url: &str,
    grant_caps: BTreeMap<String, i64>,
) -> Option<(TestDb, Router, String)> {
    setup_app_with(prefix, base_url, grant_caps, BTreeMap::new()).await
}

pub async fn setup_app_with(
    prefix: &str,
    base_url: &str,
    grant_caps: BTreeMap<String, i64>,
    confirm_words: BTreeMap<String, String>,
) -> Option<(TestDb, Router, String)> {
    let tdb = TestDb::setup(prefix).await?;
    let cfg = game_config_with(base_url, grant_caps, confirm_words);
    sync_games(&tdb.pool, &cfg.games).await.unwrap();
    let app = build_router(AppState::new(tdb.pool.clone(), cfg));
    let cookie = login_cookie(&app, &tdb.pool).await;
    Some((tdb, app, cookie))
}

pub fn verify_wire_request(req: &WireRequest, expected_game: &str) -> Result<String, String> {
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

pub async fn login_cookie(app: &Router, pool: &PgPool) -> String {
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

pub async fn get_with_cookie(app: &Router, cookie: &str, uri: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(uri)
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

pub async fn send_json_with_cookie<B: Serialize>(
    app: &Router,
    cookie: &str,
    method: &str,
    uri: &str,
    body: &B,
) -> Response {
    let raw = serde_json::to_vec(body).unwrap();
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(raw))
                .unwrap(),
        )
        .await
        .unwrap()
}

pub async fn json_body(resp: Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).expect("响应体应为合法 JSON")
}

pub async fn fetch_audit_rows(pool: &PgPool) -> Vec<AuditEntry> {
    sqlx::query_as::<_, AuditEntry>(
        "SELECT id, (extract(epoch from at) * 1000)::bigint AS at, \
         operator, game, action, target, request_id, request, before, after, status, error \
         FROM audit_log ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

//! 管理员创建、TOTP 登录、会话 Cookie、限流与安全响应头集成测试。
//!
//! 需要环境变量 `DATABASE_URL` 指向可用 PostgreSQL；未设置时打印原因并跳过。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::process::Command;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

use ops_hub::app::{build_router, AppState};
use ops_hub::auth::{build_totp, create_admin, AdminCreateError, SESSION_COOKIE_NAME};
use ops_hub::config::Config;
use ops_hub::db;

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

        let schema = format!("test_auth_{}", Uuid::new_v4().simple());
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

fn dummy_config(database_url: &str) -> Config {
    Config {
        database_url: database_url.to_string(),
        listen: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
        static_dir: None,
        prometheus_url: ops_hub::config::DEFAULT_PROMETHEUS_URL.to_string(),
        grant_caps: BTreeMap::new(),
        confirm_words: BTreeMap::new(),
        games: BTreeMap::new(),
    }
}

fn extract_sid_cookie(headers: &axum::http::HeaderMap) -> Option<String> {
    let set_cookie = headers.get(header::SET_COOKIE)?.to_str().ok()?;
    let prefix = format!("{SESSION_COOKIE_NAME}=");
    let rest = set_cookie.strip_prefix(&prefix)?;
    let val = rest.split(';').next()?.trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

#[test]
fn cli_reports_missing_database_url_and_ops_config() {
    let bin = env!("CARGO_BIN_EXE_ops-hub");

    let out_no_db = Command::new(bin)
        .arg("serve")
        .env_remove("DATABASE_URL")
        .env_remove("OPS_CONFIG")
        .output()
        .expect("运行 ops-hub 失败");
    assert!(!out_no_db.status.success());
    let stderr_db = String::from_utf8_lossy(&out_no_db.stderr);
    assert!(
        stderr_db.contains("DATABASE_URL"),
        "stderr 应包含 DATABASE_URL: {stderr_db}"
    );

    let out_no_cfg = Command::new(bin)
        .arg("serve")
        .env("DATABASE_URL", "postgres://127.0.0.1:5432/postgres")
        .env_remove("OPS_CONFIG")
        .output()
        .expect("运行 ops-hub 失败");
    assert!(!out_no_cfg.status.success());
    let stderr_cfg = String::from_utf8_lossy(&out_no_cfg.stderr);
    assert!(
        stderr_cfg.contains("OPS_CONFIG"),
        "stderr 应包含 OPS_CONFIG: {stderr_cfg}"
    );
}

#[tokio::test]
async fn admin_create_login_logout_session_hash_and_headers() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    // 1. 创建唯一管理员，第二次应被拒绝
    let created = create_admin(&tdb.pool, "admin", "correct-horse-battery")
        .await
        .expect("首次创建管理员应成功");
    assert!(created.otpauth_uri.starts_with("otpauth://totp/"));
    assert!(!created.qr_png.is_empty());

    let second = create_admin(&tdb.pool, "admin2", "another-password").await;
    assert!(
        matches!(second, Err(AdminCreateError::AlreadyExists)),
        "已有管理员时应拒绝再建"
    );

    let app = build_router(AppState::new(
        tdb.pool.clone(),
        dummy_config("postgres://unused"),
    ));

    // 2. 健康检查无需登录且带安全响应头
    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    assert_eq!(
        health_resp
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        health_resp
            .headers()
            .get("referrer-policy")
            .and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );

    // 3. 未登录访问 /api/me 与其他 /api/* 返回 401
    for uri in ["/api/me", "/api/unknown"] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{uri} 应返回 401");
    }

    // 4. 密码错误或 TOTP 错误均返回 401
    let totp = build_totp("admin", &created.totp_secret_base32).unwrap();
    let current_code = totp.generate_current().unwrap();
    let bad_code = if current_code == "000000" {
        "111111"
    } else {
        "000000"
    };

    let bad_pw = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "203.0.113.10")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "wrong-password",
                        "totp": current_code
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_pw.status(), StatusCode::UNAUTHORIZED);

    let bad_totp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "203.0.113.10")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "correct-horse-battery",
                        "totp": bad_code
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_totp.status(), StatusCode::UNAUTHORIZED);

    // 5. 正确密码 + 正确 TOTP 登录成功并拿到 __Host-ops-sid Cookie
    let login_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "203.0.113.11")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "correct-horse-battery",
                        "totp": current_code
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    let set_cookie_raw = login_resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie_raw.contains("HttpOnly"));
    assert!(set_cookie_raw.contains("Secure"));
    assert!(set_cookie_raw.contains("SameSite=Strict"));
    assert!(set_cookie_raw.contains("Path=/"));
    assert!(set_cookie_raw.contains("Max-Age=43200"));

    let raw_token = extract_sid_cookie(login_resp.headers()).expect("应返回 __Host-ops-sid");
    let login_bytes = login_resp.into_body().collect().await.unwrap().to_bytes();
    let login_json: Value = serde_json::from_slice(&login_bytes).unwrap();
    assert_eq!(login_json["username"], "admin");

    // 6. 库里只保存 token 的 SHA-256 哈希，没有明文 token
    let stored_hashes: Vec<Vec<u8>> = sqlx::query_scalar("SELECT token_hash FROM admin_sessions")
        .fetch_all(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(stored_hashes.len(), 1);
    let expected_hash = Sha256::digest(raw_token.as_bytes()).to_vec();
    assert_eq!(stored_hashes[0], expected_hash);
    assert_ne!(stored_hashes[0], raw_token.as_bytes());

    // 7. 带 Cookie 访问 /api/me 成功
    let cookie_header = format!("{SESSION_COOKIE_NAME}={raw_token}");
    let me_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/me")
                .header(header::COOKIE, &cookie_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);
    let me_bytes = me_resp.into_body().collect().await.unwrap().to_bytes();
    let me_json: Value = serde_json::from_slice(&me_bytes).unwrap();
    assert_eq!(me_json["username"], "admin");

    // 8. 登出后同一 Cookie 再访问 /api/me 返回 401
    let logout_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/logout")
                .header(header::COOKIE, &cookie_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout_resp.status(), StatusCode::OK);

    let me_after = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/me")
                .header(header::COOKIE, &cookie_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_after.status(), StatusCode::UNAUTHORIZED);

    tdb.teardown().await;
}

#[tokio::test]
async fn login_rate_limit_blocks_11th_request_per_ip() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    create_admin(&tdb.pool, "admin", "secret-pass")
        .await
        .unwrap();

    let app = build_router(AppState::new(
        tdb.pool.clone(),
        dummy_config("postgres://unused"),
    ));

    for i in 1..=10 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-real-ip", "198.51.100.77")
                    .body(Body::from(
                        json!({
                            "username": "admin",
                            "password": "bad",
                            "totp": "000000"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "第 {i} 次失败登录应为 401"
        );
    }

    let blocked = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "198.51.100.77")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "bad",
                        "totp": "000000"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    // 其他 IP 不受影响
    let other_ip = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-real-ip", "198.51.100.88")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "bad",
                        "totp": "000000"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(other_ip.status(), StatusCode::UNAUTHORIZED);

    tdb.teardown().await;
}

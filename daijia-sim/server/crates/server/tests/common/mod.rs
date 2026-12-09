//! 集成测试辅助：每个测试新建一个独立数据库并跑迁移。
//!
//! 管理连接串读取环境变量 `TEST_DATABASE_URL`，默认指向本机开发库 127.0.0.1:5440（见 roadmap B1）。

#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::postgres::PgPool;
use sqlx::Connection;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn admin_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:dev@127.0.0.1:5440/postgres".to_string())
}

/// 把管理库的 URL 换成指定库名（保留查询参数之前的部分）。
fn with_database(url: &str, db: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (url, None),
    };
    let idx = base.rfind('/').expect("连接串里要有库名");
    let mut out = format!("{}/{}", &base[..idx], db);
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    out
}

/// 新建一个独立数据库，跑完迁移，返回连接池和库的 URL。
pub async fn fresh_db() -> (PgPool, String) {
    let (pool, url) = empty_db().await;
    server::base::db::migrate(&pool).await.expect("迁移失败");
    (pool, url)
}

/// 新建一个独立的空数据库（不跑迁移），返回连接池和库的 URL。
pub async fn empty_db() -> (PgPool, String) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("系统时间")
        .as_nanos();
    let name = format!("test_{}_{}_{}", std::process::id(), nanos, n);

    let admin = admin_url();
    let mut conn = sqlx::postgres::PgConnection::connect(&admin)
        .await
        .expect("连接管理库失败（确认 docker 的 daijia-pg 在 5440 上运行）");
    sqlx::raw_sql(&format!("CREATE DATABASE \"{name}\""))
        .execute(&mut conn)
        .await
        .expect("建测试库失败");
    conn.close().await.ok();

    let url = with_database(&admin, &name);
    let pool = server::base::db::connect(&url).await.expect("连接测试库失败");
    (pool, url)
}

/// 测试用的配置（只有首发的必填项）。
pub fn config(url: &str) -> server::base::config::Config {
    server::base::config::Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.to_string()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置")
}

/// 匿名建号并登录，返回会话 Cookie 的值（DS-93 后唯一的登录方式）。
pub async fn anon_login(app: &axum::Router, city: &str) -> String {
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use tower::ServiceExt;

    let resp = app
        .clone()
        .oneshot(
            Request::post("/api/auth/anon")
                .header(header::ORIGIN, "https://game.example")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!("{{\"city\":\"{city}\"}}")))
                .expect("请求"),
        )
        .await
        .expect("响应");
    assert_eq!(resp.status(), StatusCode::CREATED, "匿名建号");
    let line = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("Set-Cookie")
        .to_str()
        .expect("ascii")
        .to_string();
    line["__Host-sid=".len()..].split(';').next().expect("值").to_string()
}

/// 会话 Cookie 对应的玩家 ID。
pub async fn player_of(pool: &PgPool, cookie: &str) -> i64 {
    sqlx::query_scalar("SELECT player_id FROM sessions WHERE token_hash = $1")
        .bind(&server::base::session::hash_token(cookie)[..])
        .fetch_one(pool)
        .await
        .expect("会话对应的玩家")
}

/// 测试用 GM 密钥（32 字节全 0xab）。
pub fn gm_secret_bytes() -> Vec<u8> {
    vec![0xab; 32]
}

/// 带 GM 监听与密钥的测试配置。
pub fn gm_config(url: &str) -> server::base::config::Config {
    let hex_secret = "ab".repeat(32);
    server::base::config::Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.to_string()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        "GM_LISTEN" => Some("127.0.0.1:0".to_string()),
        "GM_SECRET" => Some(hex_secret.clone()),
        _ => None,
    })
    .expect("GM 测试配置")
}

/// 构造带有效 HMAC 签名的 GM 请求。
pub fn signed_gm_request(
    method: &str,
    path_and_query: &str,
    body: Vec<u8>,
    request_id: &str,
    now_ms: i64,
) -> axum::http::Request<axum::body::Body> {
    let secret = gm_secret_bytes();
    let sig = ops_protocol::sign(&secret, method, path_and_query, now_ms, request_id, &body)
        .expect("sign");
    axum::http::Request::builder()
        .method(method)
        .uri(path_and_query)
        .header(ops_protocol::HEADER_GAME, "daijia")
        .header(ops_protocol::HEADER_OPERATOR, "ops-admin")
        .header(ops_protocol::HEADER_REQUEST_ID, request_id)
        .header(ops_protocol::HEADER_TIMESTAMP, now_ms.to_string())
        .header(ops_protocol::HEADER_SIGNATURE, sig)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(body))
        .expect("request")
}

/// 测试假引擎：`run` 用给定的闭包（结果里直接写 ledger），其余方法转发给真实的代驾引擎，
/// 这样同一条测试流里的 `/api/daijia/cmd`、开局检查照常工作。
pub struct FakeEngine {
    run_night: NightRunFn,
    real: server::base::engine::GameImpl<daijia::Daijia>,
}

/// 一次重跑的闭包：(start, ctx, seed, input) → 结果。
pub type NightRunFn = std::sync::Arc<
    dyn Fn(&serde_json::Value, &serde_json::Value, u64, &serde_json::Value)
        -> Result<simcore::RunOutcome, String>
    + Send
    + Sync,
>;

impl FakeEngine {
    pub fn new(run_night: NightRunFn) -> Self {
        Self {
            run_night,
            real: server::base::engine::GameImpl::new(),
        }
    }
}

impl server::base::engine::GameEngine for FakeEngine {
    fn id(&self) -> &'static str {
        self.real.id()
    }
    fn sim_version(&self) -> u32 {
        self.real.sim_version()
    }
    fn new_state(&self, seed: u64, opts: &serde_json::Value) -> serde_json::Value {
        self.real.new_state(seed, opts)
    }
    fn apply_command(
        &self,
        state: &serde_json::Value,
        cmd: &serde_json::Value,
    ) -> Result<serde_json::Value, simcore::CmdError> {
        self.real.apply_command(state, cmd)
    }
    fn start_run(
        &self,
        state: &serde_json::Value,
        seed: u64,
        env: &serde_json::Value,
    ) -> Result<serde_json::Value, simcore::CmdError> {
        self.real.start_run(state, seed, env)
    }
    fn run(
        &self,
        start: &serde_json::Value,
        ctx: &serde_json::Value,
        seed: u64,
        input: &serde_json::Value,
    ) -> Result<simcore::RunOutcome, String> {
        (self.run_night)(start, ctx, seed, input)
    }
    fn is_over(&self, state: &serde_json::Value) -> bool {
        self.real.is_over(state)
    }
}

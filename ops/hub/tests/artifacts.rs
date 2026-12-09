//! 归档 incoming 目录扫描、wasm 导出探测、去重与查询接口集成测试。
//!
//! 需要环境变量 `DATABASE_URL` 指向可用 PostgreSQL；未设置时打印原因并跳过。

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

use ops_hub::app::{build_router, AppState};
use ops_hub::artifacts::{detect_sim_exports, scan_incoming, ArtifactItem};
use ops_hub::auth::{build_totp, create_admin, SESSION_COOKIE_NAME};
use ops_hub::config::Config;
use ops_hub::db;

struct TestDb {
    pool: PgPool,
    admin_pool: PgPool,
    schema: String,
    temp_dir: PathBuf,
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
        let schema = format!("test_artifacts_{id}");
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

        let temp_dir = std::env::temp_dir().join(format!("ops-artifacts-test-{id}"));
        tokio::fs::create_dir_all(&temp_dir).await.unwrap();

        Some(Self {
            pool,
            admin_pool,
            schema,
            temp_dir,
        })
    }

    async fn teardown(self) {
        self.pool.close().await;
        let _ = self
            .admin_pool
            .execute(format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema).as_str())
            .await;
        self.admin_pool.close().await;
        let _ = tokio::fs::remove_dir_all(&self.temp_dir).await;
    }
}

fn dummy_config(artifacts_dir: &Path) -> Config {
    let _ = artifacts_dir;
    Config {
        database_url: "postgres://unused".to_string(),
        listen: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
        static_dir: None,
        prometheus_url: ops_hub::config::DEFAULT_PROMETHEUS_URL.to_string(),
        grant_caps: BTreeMap::new(),
        confirm_words: BTreeMap::new(),
        games: BTreeMap::new(),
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
                .header("x-real-ip", "203.0.113.10")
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

#[allow(clippy::too_many_arguments)]
async fn write_incoming_bundle(
    root: &Path,
    game: &str,
    sha: &str,
    sim_version: u32,
    config_hash: &str,
    sim_js: &str,
    gameplay: &str,
    with_wasm: bool,
    with_ready: bool,
) -> PathBuf {
    let dir = root.join("incoming").join(game).join(sha);
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(dir.join(format!("{game}.js")), sim_js)
        .await
        .unwrap();
    if with_wasm {
        tokio::fs::write(
            dir.join(format!("{game}_bg.wasm")),
            b"\x00asm\x01\x00\x00\x00",
        )
        .await
        .unwrap();
    }
    tokio::fs::write(dir.join("city.jsonc"), "{}")
        .await
        .unwrap();
    tokio::fs::write(dir.join(format!("{game}.jsonc")), gameplay)
        .await
        .unwrap();
    let meta = json!({
        "game": game,
        "buildSha": sha,
        "simVersion": sim_version,
        "configHash": config_hash,
        "builtAt": "2026-11-29T10:00:00Z"
    });
    tokio::fs::write(dir.join("meta.json"), meta.to_string())
        .await
        .unwrap();
    if with_ready {
        tokio::fs::write(dir.join("READY"), b"").await.unwrap();
    }
    dir
}

#[test]
fn detect_sim_exports_matches_exact_identifiers() {
    assert_eq!(detect_sim_exports(""), (false, false));
    assert_eq!(
        detect_sim_exports("exports.fake_install_config_2 = x; const state_hash_now_old = 1;"),
        (false, false)
    );
    assert_eq!(
        detect_sim_exports(
            "function install_config(j) {}\nexports.install_config = install_config;"
        ),
        (true, false)
    );
    assert_eq!(
        detect_sim_exports("exports.state_hash_now = state_hash_now;"),
        (false, true)
    );
    assert_eq!(
        detect_sim_exports("exports.install_config = a; exports.state_hash_now = b;"),
        (true, true)
    );
}

#[tokio::test]
async fn incoming_scan_registers_handles_errors_dedups_and_lists_by_sim_version() {
    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let root = &tdb.temp_dir;

    // 1. 两个不同版本的合法包（都有 READY，导出函数组合不同）
    let sim_v10_js = "exports.run_night_json = () => {};";
    let sim_v20_js = "function install_config() {}\nfunction state_hash_now() {}\nexports.install_config = install_config;\nexports.state_hash_now = state_hash_now;";

    let incoming_v10 = write_incoming_bundle(
        root, "daijia", "sha-v10", 10, "embedded", sim_v10_js, "", true, true,
    )
    .await;
    let incoming_v20 = write_incoming_bundle(
        root,
        "daijia",
        "sha-v20",
        20,
        "cfg-hash-20",
        sim_v20_js,
        "// config 20\n{\"night\":{\"checkpoint_ticks\":60}}",
        true,
        true,
    )
    .await;

    // 2. 没有 READY 的包：保持不动
    let not_ready = write_incoming_bundle(
        root,
        "daijia",
        "sha-no-ready",
        30,
        "cfg-30",
        sim_v20_js,
        "{}",
        true,
        false,
    )
    .await;

    // 3. 缺 daijia_bg.wasm 且有 READY：变成 .failed
    let missing_wasm = write_incoming_bundle(
        root,
        "daijia",
        "sha-missing-wasm",
        25,
        "cfg-25",
        sim_v20_js,
        "{}",
        false,
        true,
    )
    .await;

    // 4. meta.json 游戏名不匹配且有 READY：变成 .failed
    let bad_meta_dir = write_incoming_bundle(
        root,
        "daijia",
        "sha-bad-meta",
        26,
        "cfg-26",
        sim_v20_js,
        "{}",
        true,
        true,
    )
    .await;
    tokio::fs::write(
        bad_meta_dir.join("meta.json"),
        json!({
            "game": "other-game",
            "buildSha": "sha-bad-meta",
            "simVersion": 26,
            "configHash": "cfg-26",
            "builtAt": "2026-11-29T10:00:00Z"
        })
        .to_string(),
    )
    .await
    .unwrap();

    // 首次扫描
    let report = scan_incoming(&tdb.pool, root)
        .await
        .expect("首次扫描不应失败");
    assert_eq!(report.registered, 2);
    assert_eq!(report.duplicates, 0);
    assert_eq!(report.failed, 2);
    assert_eq!(report.skipped_not_ready, 1);

    // 合法包已移走并落盘 configs
    assert!(!tokio::fs::try_exists(&incoming_v10).await.unwrap());
    assert!(!tokio::fs::try_exists(&incoming_v20).await.unwrap());
    assert!(
        tokio::fs::try_exists(root.join("daijia/sha-v10/daijia_bg.wasm"))
            .await
            .unwrap()
    );
    assert!(tokio::fs::try_exists(root.join("daijia/sha-v20/daijia.js"))
        .await
        .unwrap());
    assert!(
        tokio::fs::try_exists(root.join("daijia/configs/cfg-hash-20.jsonc"))
            .await
            .unwrap()
    );
    assert!(
        tokio::fs::try_exists(root.join("daijia/configs/embedded.jsonc"))
            .await
            .unwrap()
    );

    // 未就绪目录原封不动
    assert!(tokio::fs::try_exists(&not_ready).await.unwrap());
    assert!(!tokio::fs::try_exists(root.join("daijia/sha-no-ready"))
        .await
        .unwrap());

    // 损坏目录被改名为 .failed
    assert!(!tokio::fs::try_exists(&missing_wasm).await.unwrap());
    assert!(
        tokio::fs::try_exists(root.join("incoming/daijia/sha-missing-wasm.failed"))
            .await
            .unwrap()
    );
    assert!(!tokio::fs::try_exists(&bad_meta_dir).await.unwrap());
    assert!(
        tokio::fs::try_exists(root.join("incoming/daijia/sha-bad-meta.failed"))
            .await
            .unwrap()
    );

    // 重复放入同一 build_sha（sha-v20）并再次扫描：不报错也不重复登记
    let dup_dir = write_incoming_bundle(
        root,
        "daijia",
        "sha-v20",
        20,
        "cfg-hash-20",
        sim_v20_js,
        "{}",
        true,
        true,
    )
    .await;
    let dup_report = scan_incoming(&tdb.pool, root)
        .await
        .expect("重复放入同一 build_sha 不应报错");
    assert_eq!(dup_report.registered, 0);
    assert_eq!(dup_report.duplicates, 1);
    assert_eq!(dup_report.failed, 0);
    assert_eq!(dup_report.skipped_not_ready, 1);
    assert!(!tokio::fs::try_exists(&dup_dir).await.unwrap());

    // 验证 HTTP 接口 GET /api/games/{g}/artifacts 按 sim_version 倒序返回且布尔标记正确
    let state =
        AppState::new(tdb.pool.clone(), dummy_config(root)).with_artifacts_dir(root.clone());
    let app = build_router(state);
    let cookie = login_cookie(&app, &tdb.pool).await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/games/daijia/artifacts")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let items: Vec<ArtifactItem> = serde_json::from_slice(&body).unwrap();
    assert_eq!(items.len(), 2);

    assert_eq!(items[0].build_sha, "sha-v20");
    assert_eq!(items[0].sim_version, 20);
    assert!(items[0].has_install_config);
    assert!(items[0].has_state_hash_now);
    assert_eq!(items[0].config_hash, "cfg-hash-20");

    assert_eq!(items[1].build_sha, "sha-v10");
    assert_eq!(items[1].sim_version, 10);
    assert!(!items[1].has_install_config);
    assert!(!items[1].has_state_hash_now);

    // 验证 GET /api/games/{g}/configs
    let cfg_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/games/daijia/configs")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cfg_resp.status(), StatusCode::OK);
    let cfg_body = cfg_resp.into_body().collect().await.unwrap().to_bytes();
    let cfg_items: Vec<Value> = serde_json::from_slice(&cfg_body).unwrap();
    assert_eq!(cfg_items.len(), 2);
    assert_eq!(cfg_items[0]["configHash"], "cfg-hash-20");
    assert_eq!(cfg_items[1]["configHash"], "embedded");

    tdb.teardown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn readonly_incoming_registers_dedups_and_isolates_errors() {
    use std::os::unix::fs::PermissionsExt;

    let Some(tdb) = TestDb::setup().await else {
        return;
    };

    let root = &tdb.temp_dir;
    let sim_js = "exports.install_config = () => {}; exports.state_hash_now = () => {};";

    // 1. 构造只读权限 incoming 目录（模拟宿主机 root:root 0555/0755 目录被 10001 用户扫描）
    let ro_dir = write_incoming_bundle(
        root,
        "daijia",
        "sha-ro-1",
        31,
        "cfg-ro-1",
        sim_js,
        "// readonly\n{}",
        true,
        true,
    )
    .await;
    let ro_game_dir = root.join("incoming").join("daijia");
    std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::set_permissions(&ro_game_dir, std::fs::Permissions::from_mode(0o555)).unwrap();

    // 2. 同时存在另一个可写游戏的正常归档
    write_incoming_bundle(
        root, "other", "sha-ok-2", 12, "cfg-ok-2", sim_js, "{}", true, true,
    )
    .await;

    // 首次扫描：只读目录复制落盘并成功入库，不因源目录删除报 EACCES 而阻塞
    let rep1 = scan_incoming(&tdb.pool, root)
        .await
        .expect("只读 incoming 目录不应阻塞扫描");
    assert_eq!(rep1.registered, 2);
    assert_eq!(rep1.failed, 0);
    assert!(
        tokio::fs::try_exists(root.join("daijia/sha-ro-1/daijia.js"))
            .await
            .unwrap()
    );
    assert!(
        tokio::fs::try_exists(root.join("daijia/configs/cfg-ro-1.jsonc"))
            .await
            .unwrap()
    );
    // 只读源目录仍留在 incoming（无权删），验证下一轮也能正常跳过
    assert!(tokio::fs::try_exists(&ro_dir).await.unwrap());

    let db_count_1: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(db_count_1, 2);

    // 3. 再次放入新归档 + 保留未删除的 sha-ro-1，验证重复扫描直接跳过 sha-ro-1 且继续登记新包
    write_incoming_bundle(
        root, "other", "sha-ok-3", 13, "cfg-ok-3", sim_js, "{}", true, true,
    )
    .await;
    let rep2 = scan_incoming(&tdb.pool, root)
        .await
        .expect("二次扫描不应被残留只读 incoming 阻塞");
    assert_eq!(rep2.duplicates, 1);
    assert_eq!(rep2.registered, 1);
    assert_eq!(rep2.failed, 0);

    // 4. 单条异常隔离：故意在目标路径放一个同名文件阻断 move_dir，但同游戏下一条仍正常登记
    tokio::fs::create_dir_all(root.join("other")).await.unwrap();
    tokio::fs::write(root.join("other/sha-blocked"), b"not-a-dir")
        .await
        .unwrap();
    write_incoming_bundle(
        root,
        "other",
        "sha-blocked",
        14,
        "cfg-blocked",
        sim_js,
        "{}",
        true,
        true,
    )
    .await;
    write_incoming_bundle(
        root, "other", "sha-ok-4", 15, "cfg-ok-4", sim_js, "{}", true, true,
    )
    .await;

    let rep3 = scan_incoming(&tdb.pool, root)
        .await
        .expect("单条失败应被隔离在循环内");
    assert_eq!(rep3.failed, 1);
    assert_eq!(rep3.registered, 1);
    assert_eq!(rep3.duplicates, 1);
    assert!(tokio::fs::try_exists(root.join("other/sha-ok-4/other.js"))
        .await
        .unwrap());

    // 恢复权限以便清理临时目录
    let _ = std::fs::set_permissions(&ro_game_dir, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));
    tdb.teardown().await;
}

//! 自动派单改版的存档迁移集成测试（DS-156，rw-spec 2026-11-20 §10）：
//! 旧版存档（up.auto / up.center / autoOn / 小周卡、一晚跑到一半）升级到新版后
//! /api/me 正常、现金和司机不丢、调度中心退款走流水且不进累计净赚；
//! 迁移在空库和旧库上都能重复跑。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::engine::GameImpl;
use server::base::jobs::{expire_stale_nights, STALE_AFTER_MS};
use sqlx::PgPool;
use tower::ServiceExt;

/// 只应用到 0006（改版前的最后一个版本），像旧版本服务那样登记迁移记录。
async fn old_db() -> (PgPool, String) {
    let (pool, url) = common::empty_db().await;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut old = sqlx::migrate::Migrator::new(dir).await.expect("读迁移目录");
    let upto: Vec<_> = old.migrations.iter().filter(|m| m.version <= 6).cloned().collect();
    assert_eq!(upto.len(), 6);
    old.migrations = std::borrow::Cow::Owned(upto);
    old.run(&pool).await.expect("应用旧迁移");
    (pool, url)
}

/// 一份旧版存档：买了 auto 和 center、派单关着、早上排着小周卡和一张池卡、第 2 章。
fn old_save() -> Value {
    json!({
        "day": 9, "cash": 3000, "earned": 5200, "rating": 47,
        "drivers": [
            { "id": 1, "name": "老张", "skill": 1.0, "morale": 70, "stars": 4.7, "nights": 8 },
            { "id": 2, "name": "小李", "skill": 1.02, "morale": 75, "stars": 4.8, "nights": 8 },
            { "id": 3, "name": "王师傅", "skill": 1.0, "morale": 68, "stars": 4.75, "nights": 7 },
            { "id": 4, "name": "刘哥", "skill": 0.98, "morale": 72, "stars": 4.7, "nights": 6 },
            { "id": 5, "name": "陈师傅", "skill": 1.05, "morale": 80, "stars": 4.85, "nights": 3 }
        ],
        "up": { "auto": true, "center": true, "ebike": false, "heat": true, "station": false, "manager": false },
        "buffs": {}, "msIdx": 1, "buffOffer": null, "buffFree": false, "ch": 1,
        "rescueDay": null, "bankrupt": false, "seasonBonusUntil": 0,
        "price": 1, "take": 2, "users": 640, "adsLeft": 0, "autoOn": false,
        "ops": {}, "fc": null, "chProg": 3, "chDone": false, "chSeen": 2,
        "opened": true, "morningQ": [ { "k": "zhou" }, { "k": "pool", "i": 0 } ],
        "prevM": null
    })
}

/// 插入一名旧版本玩家（存档 + 会话），返回 (player_id, cookie)。
async fn insert_old_player(pool: &PgPool, data: &Value) -> (i64, String) {
    let pid: i64 = sqlx::query_scalar(
        "INSERT INTO players (city, recovery_hash) VALUES ('jiangcheng', $1) RETURNING id",
    )
    .bind(vec![0x77u8; 32])
    .fetch_one(pool)
    .await
    .expect("插入玩家");
    sqlx::query("INSERT INTO saves (player_id, data, cumulative_earned) VALUES ($1, $2::jsonb, 5200)")
        .bind(pid)
        .bind(data.to_string())
        .execute(pool)
        .await
        .expect("插入存档");
    let cookie = format!("old-session-{}", pid);
    sqlx::query("INSERT INTO sessions (token_hash, player_id, expires_at) VALUES ($1, $2, now() + interval '1 day')")
        .bind(&server::base::session::hash_token(&cookie)[..])
        .bind(pid)
        .execute(pool)
        .await
        .expect("插入会话");
    (pid, cookie)
}

async fn me(app: &Router, cookie: &str) -> (StatusCode, Value) {
    let resp = app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::COOKIE, format!("__Host-sid={cookie}"))
                .body(Body::empty())
                .expect("请求"),
        )
        .await
        .expect("响应");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn app_on(pool: &PgPool, url: &str) -> Router {
    let state = AppState::new(pool.clone(), common::config(url));
    router(state)
}

#[tokio::test]
async fn upgrade_migrates_saves_running_night_and_refunds_center() {
    let (pool, url) = old_db().await;
    let save = old_save();
    let (pid, cookie) = insert_old_player(&pool, &save).await;
    // 一晚跑到一半（旧 SIM_VERSION），快照里带着小周卡和 autoOn。
    let night_id: i64 = sqlx::query_scalar(
        "INSERT INTO nights (player_id, sim_version, seed, start_snapshot) \
         VALUES ($1, 7, 42, $2::jsonb) RETURNING id",
    )
    .bind(pid)
    .bind(
        json!({
            "state": save,
            "ctx": { "ownedSlots": [], "fareBonusPct": 0 },
            "turfOwners": []
        })
        .to_string(),
    )
    .fetch_one(&pool)
    .await
    .expect("插入在跑夜晚");

    // 升级：应用全部迁移（含 0007）。
    server::base::db::migrate(&pool).await.expect("升级迁移");

    // 存档：旧字段剥掉、小周卡剥掉（池卡保留），钱和司机不动。
    let data: Value = sqlx::query_scalar("SELECT data FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(&pool)
        .await
        .expect("存档");
    assert_eq!(data["cash"], json!(3000), "退款走流水，迁移时不直接加钱");
    assert_eq!(data["drivers"].as_array().unwrap().len(), 5, "司机一个不少");
    assert_eq!(data["ch"], json!(1), "章节不变");
    assert!(data.get("autoOn").is_none(), "autoOn 已剥");
    assert!(data["up"].get("auto").is_none() && data["up"].get("center").is_none());
    assert_eq!(data["morningQ"], json!([{ "k": "pool", "i": 0 }]), "只剥小周卡");

    // 退款流水：恰好一笔 6000，不挂夜。
    let refunds: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT amount, run_id FROM ledger WHERE player_id = $1 AND kind = 'migrate_center'",
    )
    .bind(pid)
    .fetch_all(&pool)
    .await
    .expect("退款流水");
    assert_eq!(refunds, vec![(6000, None)]);

    // 在跑夜晚的快照也剥掉了小周卡。
    let snap: Value = sqlx::query_scalar("SELECT start_snapshot FROM runs WHERE id = $1")
        .bind(night_id)
        .fetch_one(&pool)
        .await
        .expect("快照");
    assert_eq!(snap["state"]["morningQ"], json!([{ "k": "pool", "i": 0 }]));

    // 升级后 /api/me 正常（夜在跑，流水还没入账）。历史线 D10：升级后的旧结构存档
    // 反序列化成新版 State 会失败（新字段没有 serde default）——这是设计好的失败，
    // 旧档的出路是 reset_daijia_saves 工具，不是悄悄续玩。
    let app = app_on(&pool, &url);
    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "升级后 /api/me 正常：{body}");
    assert!(body["state"]["cash"].is_number(), "原始存档照常下发");
    let parsed: Result<daijia::State, _> = serde_json::from_value(body["state"].clone());
    assert!(parsed.is_err(), "旧结构存档按 D10 必须被新版 State 拒绝");

    // 重复迁移不产生第二笔退款、不改动存档。
    server::base::db::migrate(&pool).await.expect("重复迁移");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger WHERE player_id = $1 AND kind = 'migrate_center'",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .expect("数退款");
    assert_eq!(n, 1);

    // 在途的夜：旧快照新代码结算不了（D10），过期结算跳过它（记日志不炸）；
    // 出路是重置工具——作废进行中的夜晚、存档换新开局、榜单和储备保留。
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let settled = expire_stale_nights(&pool, &(std::sync::Arc::new(server::games::daijia::DaijiaServer::new(std::sync::Arc::new(GameImpl::<daijia::Daijia>::new()))) as std::sync::Arc<dyn server::base::game_server::GameServer>), now + STALE_AFTER_MS + 1_000)
        .await
        .expect("过期结算跑完（旧快照被跳过）");
    assert_eq!(settled, 0, "旧快照不能被新代码结算（D10）");

    let exe = env!("CARGO_BIN_EXE_reset_daijia_saves");
    let out = std::process::Command::new(exe)
        .env("DATABASE_URL", &url)
        .arg("--yes")
        .output()
        .expect("跑重置工具");
    assert!(out.status.success(), "工具退出码 {}: {}", out.status, String::from_utf8_lossy(&out.stderr));

    let status_of_night: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(night_id)
        .fetch_one(&pool)
        .await
        .expect("夜状态");
    assert_eq!(status_of_night, "expired", "重置工具作废进行中的夜晚");

    // 重置后的存档：新开局能被新版 State 读出来；调度中心退款留在流水里（工具不动 ledger）
    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK);
    let st: daijia::State = serde_json::from_value(body["state"].clone()).expect("重置后存档能被新版 sim 解析");
    assert_eq!(st.drivers.len(), 4, "新开局的标准四人车队");
    assert_eq!(st.ch, 0);
    let refund: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount), 0)::bigint FROM ledger WHERE player_id = $1 AND kind = 'migrate_center'",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .expect("数退款");
    assert_eq!(refund, 6000, "迁移退款不因重置消失");
}

#[tokio::test]
async fn player_without_center_gets_no_refund_and_save_stays_intact() {
    let (pool, url) = old_db().await;
    let mut save = old_save();
    save["up"] = json!({ "auto": true, "ebike": false, "heat": true, "station": false, "manager": false });
    save["morningQ"] = json!([{ "k": "pool", "i": 1 }]);
    let (pid, cookie) = insert_old_player(&pool, &save).await;

    server::base::db::migrate(&pool).await.expect("升级迁移");

    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger WHERE player_id = $1")
        .bind(pid)
        .fetch_one(&pool)
        .await
        .expect("流水数");
    assert_eq!(n, 0, "没买过调度中心就不退款");
    let app = app_on(&pool, &url);
    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"]["cash"], json!(3000), "现金不变");
    assert_eq!(body["state"]["drivers"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn migration_runs_clean_on_an_empty_fresh_db() {
    // 空库（fresh_db 会跑全部迁移，包括 0007、0008）：不报错、再跑一遍也不报错。
    let (pool, _url) = common::fresh_db().await;
    server::base::db::migrate(&pool).await.expect("空库重复迁移");
    let refunds: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger WHERE kind = 'migrate_center'")
        .fetch_one(&pool)
        .await
        .expect("数退款");
    assert_eq!(refunds, 0);
}

#[tokio::test]
async fn up_ebike_true_migrates_all_existing_drivers_and_keeps_cash() {
    // 0007 版本的库上有一个买过公司电动车（up.ebike = true）的存档
    let (pool, url) = common::empty_db().await;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut old = sqlx::migrate::Migrator::new(dir).await.expect("读迁移目录");
    let upto: Vec<_> = old.migrations.iter().filter(|m| m.version <= 7).cloned().collect();
    assert_eq!(upto.len(), 7);
    old.migrations = std::borrow::Cow::Owned(upto);
    old.run(&pool).await.expect("应用到 0007");

    let mut save = old_save();
    save["up"] = json!({ "ebike": true, "heat": true, "station": false, "manager": false });
    save["morningQ"] = json!([{ "k": "pool", "i": 1 }]);
    let (_pid, cookie) = insert_old_player(&pool, &save).await;

    server::base::db::migrate(&pool).await.expect("升级到 0008");
    // 幂等再跑一次
    server::base::db::migrate(&pool).await.expect("重复跑 0008");

    let app = app_on(&pool, &url);
    let (status, body) = me(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "/api/me 应当正常返回");
    assert_eq!(body["state"]["cash"], json!(3000), "现金不丢");
    assert!(body["state"]["up"].get("ebike").is_none(), "up.ebike 已剥离");
    let drivers = body["state"]["drivers"].as_array().expect("drivers 数组");
    assert_eq!(drivers.len(), 5, "5 名司机不丢");
    assert!(
        drivers.iter().all(|d| d["ebike"] == json!(true)),
        "在册司机全部迁移为有电动车: {drivers:?}"
    );
}

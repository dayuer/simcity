//! `reset_daijia_saves` 一次性工具的集成测试（历史线计划任务 10 Step 3，待确认 #4）：
//! 建 3 个玩家、各写一份「旧结构」存档（缺新字段，新代码读不出来）和一个进行中的夜晚，
//! 运行工具，断言：`data` 能反序列化成新 `State`；`cumulative_earned` / `charges` / `tokens`
//! 不变；`version` 各加 1；进行中的夜晚作废。不带 `--yes` 是干跑，不动任何行。
//! 工具本身由上线负责人手动运行（先 pg_dump 备份），这里只在测试数据库里跑。

mod common;

use axum::Router;
use serde_json::Value;
use server::app::{router, AppState};
use sqlx::PgPool;

async fn setup() -> (Router, PgPool, String) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    (router(state), pool, url)
}

/// 一份「旧结构」存档：历史线之前的字段集（没有 date/reviews/negativeDays/…）。
fn legacy_save_json() -> Value {
    serde_json::json!({
        "day": 42, "cash": 1234, "earned": 99_999, "rating": 45,
        "drivers": [{ "id": 1, "name": "老张", "skill": 1, "morale": 70, "stars": 4.7, "nights": 5 }],
        "up": { "heat": false, "station": false, "manager": false },
        "buffs": {}, "msIdx": 0, "buffOffer": null, "buffFree": false,
        "ch": 2, "bankrupt": false, "take": 2, "users": 800
    })
}

async fn make_player_with_legacy_save(
    app: &Router,
    pool: &PgPool,
    city: &str,
    earned: i64,
    charges: i32,
    tokens: i32,
    with_running_night: bool,
) -> i64 {
    let cookie = common::anon_login(app, city).await;
    let pid = common::player_of(pool, &cookie).await;
    sqlx::query(
        "UPDATE saves SET data = $2::jsonb, cumulative_earned = $3, charges = $4, tokens = $5, version = 7 WHERE player_id = $1",
    )
    .bind(pid)
    .bind(legacy_save_json().to_string())
    .bind(earned)
    .bind(charges)
    .bind(tokens)
    .execute(pool)
    .await
    .expect("写旧存档");
    if with_running_night {
        sqlx::query("INSERT INTO runs (player_id, game, status, sim_version, seed, start_snapshot) VALUES ($1, 'daijia', 'running', 59, 1, '{}')")
            .bind(pid)
            .execute(pool)
            .await
            .expect("写进行中的夜晚");
    }
    pid
}

#[tokio::test]
async fn dry_run_touches_nothing_then_yes_resets_everything() {
    let (app, pool, url) = setup().await;
    let p1 = make_player_with_legacy_save(&app, &pool, "jiangcheng", 111, 3, 2, true).await;
    let p2 = make_player_with_legacy_save(&app, &pool, "jiangcheng", 222, 5, 1, false).await;
    let p3 = make_player_with_legacy_save(&app, &pool, "jiangcheng", 333, 4, 0, false).await;

    let exe = env!("CARGO_BIN_EXE_reset_daijia_saves");

    // 干跑：什么都不动
    let out = std::process::Command::new(exe)
        .env("DATABASE_URL", &url)
        .output()
        .expect("跑工具（干跑）");
    assert!(out.status.success(), "干跑退出码 {}: {}", out.status, String::from_utf8_lossy(&out.stderr));
    let kept: (Value, i64, i32, i32, i64) = sqlx::query_as(
        "SELECT data, cumulative_earned, charges, tokens, version FROM saves WHERE player_id = $1",
    )
    .bind(p1)
    .fetch_one(&pool)
    .await
    .expect("读存档");
    assert_eq!(kept.0, legacy_save_json(), "干跑不改 data");
    assert_eq!((kept.1, kept.2, kept.3, kept.4), (111, 3, 2, 7));
    let still_running: i64 =
        sqlx::query_scalar("SELECT count(*) FROM runs WHERE game = 'daijia' AND status = 'running'").fetch_one(&pool).await.unwrap();
    assert_eq!(still_running, 1, "干跑不作废夜晚");

    // --yes：三份存档换新开局；榜单/储备/出车令保留；版本 +1；夜晚作废
    let out = std::process::Command::new(exe)
        .env("DATABASE_URL", &url)
        .arg("--yes")
        .output()
        .expect("跑工具");
    assert!(out.status.success(), "--yes 退出码 {}: {}", out.status, String::from_utf8_lossy(&out.stderr));

    let mut seeds = Vec::new();
    for (pid, earned) in [(p1, 111i64), (p2, 222), (p3, 333)] {
        let (data, keep_earned, charges, tokens, version): (Value, i64, i32, i32, i64) =
            sqlx::query_as("SELECT data, cumulative_earned, charges, tokens, version FROM saves WHERE player_id = $1")
                .bind(pid)
                .fetch_one(&pool)
                .await
                .expect("读存档");
        let st: daijia::State = serde_json::from_value(data).expect("data 必须能反序列化成新 State");
        assert_eq!(st.day, 1, "新开局从第 1 晚开始");
        assert_eq!(st.date, daijia::rules::chapters::window_start(0), "日期落在第 1 章开局日");
        assert_eq!(version, 8, "version 加 1");
        seeds.push(st.map_seed);
        let _ = (keep_earned, charges, tokens, earned); // 逐玩家精确断言见下
    }
    seeds.sort_unstable();
    seeds.dedup();
    assert_eq!(seeds.len(), 3, "每个玩家各抽一张地图，不共用种子");
    // 各玩家保留值精确断言
    let (e1, c1, t1): (i64, i32, i32) = sqlx::query_as("SELECT cumulative_earned, charges, tokens FROM saves WHERE player_id = $1")
        .bind(p1).fetch_one(&pool).await.unwrap();
    assert_eq!((e1, c1, t1), (111, 3, 2));
    let (e2, c2, t2): (i64, i32, i32) = sqlx::query_as("SELECT cumulative_earned, charges, tokens FROM saves WHERE player_id = $1")
        .bind(p2).fetch_one(&pool).await.unwrap();
    assert_eq!((e2, c2, t2), (222, 5, 1));
    let (e3, c3, t3): (i64, i32, i32) = sqlx::query_as("SELECT cumulative_earned, charges, tokens FROM saves WHERE player_id = $1")
        .bind(p3).fetch_one(&pool).await.unwrap();
    assert_eq!((e3, c3, t3), (333, 4, 0));

    let running: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE game = 'daijia' AND status = 'running'").fetch_one(&pool).await.unwrap();
    let expired: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE game = 'daijia' AND status = 'expired'").fetch_one(&pool).await.unwrap();
    assert_eq!((running, expired), (0, 1), "进行中的夜晚作废");
}

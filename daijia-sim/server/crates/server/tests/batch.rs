//! 批量跑夜晚和过期结算的集成测试（DS-29）。默认使用真实的 sim；
//! 地盘费流水和“单晚失败只跳过它”两条服务器机制用包装的引擎注入，因为真实引擎无法按需产生这些结果。
//! 时钟通过参数注入。

mod common;

use std::sync::Arc;

use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use server::base::engine::{GameEngine, GameImpl};
use server::base::jobs::{expire_stale_nights, STALE_AFTER_MS};
use simcore::RunOutcome;
use sqlx::PgPool;
use tower::ServiceExt;

/// 存档带 `"fail": true` 时这一晚失败，其余走真实引擎。
fn fail_flagged() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |start, ctx, seed, input| {
            if start["fail"].as_bool() == Some(true) {
                return Err("boom".to_string());
            }
            GameImpl::<daijia::Daijia>::new().run(start, ctx, seed, input)
        },
    )))
}

/// 每晚地盘费 30（只走流水，不直接扣现金）；现金为负即破产。用于验证“前一晚的流水在下一晚开始前入账”。
fn fee_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |start, _ctx, _seed, _input| {
            let cash = start["cash"].as_i64().unwrap_or(0);
            let mut state = start.clone();
            state["bankrupt"] = json!(cash < 0);
            Ok(RunOutcome {
                state,
                result: json!({ "net": 0, "bankrupt": cash < 0 }),
                hash: "fee".to_string(),
                checkpoints: Vec::new(),
                checkpoint_ticks: daijia::config::cfg().night.checkpoint_ticks,
                ledger: vec![simcore::LedgerEntry {
                    kind: "turf_fee".to_string(),
                    amount: -30,
                }],
            })
        },
    )))
}

async fn setup_with(night: Option<Arc<dyn GameEngine>>) -> (Router, AppState, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    let state = match night {
        Some(engine) => AppState::with_engine(pool.clone(), config, engine),
        None => AppState::new(pool.clone(), config),
    };
    (router(state.clone()), state, pool)
}

async fn setup() -> (Router, AppState, PgPool) {
    setup_with(None).await
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn login(app: &Router) -> String {
    common::anon_login(app, "jiangcheng").await
}

/// 一份真实的 sim 存档，按需修改字段。
fn state_with(f: impl FnOnce(&mut daijia::State)) -> Value {
    let mut st = daijia::new_state();
    f(&mut st);
    serde_json::to_value(st).expect("序列化存档")
}

/// 直接设置存档和储备（charges_at 设为现在，所以测试中不会自动补充）。
async fn set_save(pool: &PgPool, cookie: &str, data: Value, charges: i32) {
    let pid = common::player_of(pool, cookie).await;
    sqlx::query("UPDATE saves SET data = $2::jsonb, charges = $3, charges_at = now() WHERE player_id = $1")
    .bind(pid)
    .bind(data.to_string())
    .bind(charges)
    .execute(pool)
    .await
    .expect("设置存档");
}

fn start_req(cookie: &str) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

fn batch_req(cookie: &str) -> Request<Body> {
    Request::post("/api/night/batch")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

async fn charges_of(pool: &PgPool, cookie: &str) -> i32 {
    let pid = common::player_of(pool, cookie).await;
    sqlx::query_scalar("SELECT charges FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(pool)
        .await
        .expect("储备")
}

#[tokio::test]
async fn batch_runs_one_night_per_charge() {
    let (app, _, pool) = setup().await;
    let cookie = login(&app).await;
    // 自动派单改版：不再要求 up.auto，任何存档都能批量跑。
    set_save(&pool, &cookie, state_with(|_| {}), 3).await;

    let resp = send(&app, batch_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["played"], json!(3));
    assert_eq!(charges_of(&pool, &cookie).await, 0);
    let nights: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE game = 'daijia' AND status = 'finished'")
        .fetch_one(&pool)
        .await
        .expect("夜晚数");
    assert_eq!(nights, 3, "每一晚都有记录");
}

#[tokio::test]
async fn bankruptcy_stops_the_batch_early_and_later_play_is_400() {
    let (app, _, pool) = setup().await;
    let cookie = login(&app).await;
    // 现金 0、第 5 天、7 天内刚救过一次：空操作的第一晚就破产（sim 的规则）。
    set_save(
        &pool,
        &cookie,
        state_with(|s| {
            s.cash = -10_000;
            s.day = 5;
            s.negative_days = daijia::config::cfg().chapters.bankrupt_days - 1; // 收工即满 bankrupt_days → 倒闭
        }),
        5,
    )
    .await;

    let body = body_json(send(&app, batch_req(&cookie)).await).await;
    assert_eq!(body["played"], json!(1), "破产后立即停");
    assert_eq!(charges_of(&pool, &cookie).await, 4, "没跑的晚不扣储备");

    // 破产的存档：批量和开新夜都返回 400 bankrupt。
    let resp = send(&app, batch_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await, json!({ "error": "bankrupt" }));
    let resp = send(&app, start_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await, json!({ "error": "bankrupt" }));
}

#[tokio::test]
async fn batch_without_any_upgrade_runs_from_the_first_night() {
    // 自动派单改版：no_auto 检查删除（反向断言）——没买任何升级的新档也能批量跑。
    let (app, _, pool) = setup().await;
    let cookie = login(&app).await;
    set_save(&pool, &cookie, state_with(|_| {}), 1).await;
    let resp = send(&app, batch_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK, "不再有 no_auto 拦截");
    let body = body_json(resp).await;
    assert_eq!(body["played"], json!(1));
}

#[tokio::test]
async fn batch_with_no_charges_is_409_with_next_time() {
    let (app, _, pool) = setup().await;
    let cookie = login(&app).await;
    set_save(&pool, &cookie, state_with(|_| {}), 0).await;
    let resp = send(&app, batch_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("no_charges"));
    assert!(body["nextChargeAt"].is_i64());
}

#[tokio::test]
async fn stale_night_is_settled_automatically_after_two_hours() {
    let (app, state, pool) = setup().await;
    let cookie = login(&app).await;
    set_save(&pool, &cookie, state_with(|_| {}), 8).await;
    // 开一晚（服务器用真实时间记录开始时刻）。
    let resp = send(&app, start_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let night_id = body_json(resp).await["nightId"].as_i64().expect("nightId");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("时间").as_millis() as i64;

    // 不到两小时：不结算。
    let early = expire_stale_nights(&pool, state.default_game().expect("引擎"), now + STALE_AFTER_MS - 60_000)
        .await
        .expect("过期结算");
    assert_eq!(early, 0);
    // 拨快两小时零一秒：结算为 expired。
    let late = expire_stale_nights(&pool, state.default_game().expect("引擎"), now + STALE_AFTER_MS + 1_000)
        .await
        .expect("过期结算");
    assert_eq!(late, 1);
    let status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(night_id)
        .fetch_one(&pool)
        .await
        .expect("状态");
    assert_eq!(status, "expired");
    // 再跑一次不再重复结算。
    let again = expire_stale_nights(&pool, state.default_game().expect("引擎"), now + STALE_AFTER_MS + 2_000)
        .await
        .expect("过期结算");
    assert_eq!(again, 0);
}

#[tokio::test]
async fn turf_fee_of_an_earlier_batch_night_counts_before_the_next_one() {
    // DS-30 审查：前一晚的地盘费要在下一晚开始前入账，「破产即停」才有效。
    // 现金 50，每晚地盘费 30：第 1 晚 50，第 2 晚 20，第 3 晚 -10 破产 → 跑 3 晚（不是 4 晚）。
    let (app, _, pool) = setup_with(Some(fee_night())).await;
    let cookie = login(&app).await;
    set_save(&pool, &cookie, state_with(|s| {
        s.cash = 50;
    }), 4)
    .await;
    let body = body_json(send(&app, batch_req(&cookie)).await).await;
    assert_eq!(body["played"], json!(3));
}

#[tokio::test]
async fn one_failing_stale_night_does_not_block_other_players() {
    // DS-30 审查：一晚结算失败只跳过它，其他玩家的过期夜晚照常结算。
    let (app, state, pool) = setup_with(Some(fail_flagged())).await;
    let a = login(&app).await;
    let b = login(&app).await;
    set_save(&pool, &a, {
        let mut v = state_with(|_| {});
        v["fail"] = json!(true);
        v
    }, 8)
    .await;
    set_save(&pool, &b, state_with(|_| {}), 8).await;
    for cookie in [&a, &b] {
        let resp = send(&app, start_req(cookie)).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("时间").as_millis() as i64;
    let settled = expire_stale_nights(&pool, state.default_game().expect("引擎"), now + STALE_AFTER_MS + 1_000)
        .await
        .expect("过期结算不应整体失败");
    assert_eq!(settled, 1, "好的那一晚被结算");
    let pa = common::player_of(&pool, &a).await;
    let pb = common::player_of(&pool, &b).await;
    let statuses: Vec<(i64, String)> =
        sqlx::query_as("SELECT player_id, status FROM runs ORDER BY player_id")
            .fetch_all(&pool)
            .await
            .expect("状态");
    let mut expected = vec![(pa, "running".to_string()), (pb, "expired".to_string())];
    expected.sort();
    assert_eq!(statuses, expected);
}

#[tokio::test]
async fn batch_records_config_hash_and_cumulative_earned() {
    let (app, _, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;
    set_save(&pool, &cookie, state_with(|_| {}), 2).await;
    sqlx::query("UPDATE saves SET cumulative_earned = 500 WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("设置累计收入");

    let resp = send(&app, batch_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let played = body_json(resp).await["played"].as_i64().expect("played");
    assert!(played >= 1);

    let rows: Vec<(Option<String>, Value)> = sqlx::query_as(
        "SELECT config_hash, start_snapshot FROM runs WHERE player_id = $1 ORDER BY id",
    )
    .bind(player)
    .fetch_all(&pool)
    .await
    .expect("查夜晚");
    assert_eq!(rows.len(), played as usize);
    assert_eq!(rows[0].0.as_deref(), Some(daijia::config::config_hash()));
    assert_eq!(rows[0].1["cumulativeEarned"], json!(500));
    for (hash, snap) in &rows[1..] {
        assert_eq!(hash.as_deref(), Some(daijia::config::config_hash()));
        assert!(snap["cumulativeEarned"].as_i64().is_some());
    }

    let cp_rows: Vec<(Option<Value>, Option<i32>)> = sqlx::query_as(
        "SELECT server_checkpoints, checkpoint_ticks FROM runs WHERE player_id = $1 ORDER BY id",
    )
    .bind(player)
    .fetch_all(&pool)
    .await
    .expect("查检查点");
    for (server_cps, cp_ticks) in cp_rows {
        let arr = server_cps.expect("server_checkpoints").as_array().cloned().expect("数组");
        assert!(!arr.is_empty());
        assert_eq!(cp_ticks, Some(daijia::config::cfg().night.checkpoint_ticks as i32));
    }
}

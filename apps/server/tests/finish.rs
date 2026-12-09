//! `/api/daijia/run/finish` 的集成测试（DS-28）：服务器重算、哈希比对、重复提交、并发只入账一次。
//! 默认使用真实的 sim（run_night / state_hash）；只有“地盘费流水”用假引擎，因为真实引擎的地盘费恒为 0。

mod common;

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use server::base::engine::GameEngine;
use simcore::RunOutcome;
use sqlx::PgPool;
use tower::ServiceExt;

/// 引擎直接 panic：用来验证一晚崩溃只让这一晚失败。
fn panic_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |_start, _ctx, _seed, _input| panic!("boom"),
    )))
}

/// 固定地盘费 30 的一晚（`fee_night` / `slow_fee_night` 共用）。
fn fee_night_run(
    start: &Value,
    _ctx: &Value,
    _seed: u64,
    _input: &Value,
) -> Result<RunOutcome, String> {
    let fee = 30;
    let cash = start["cash"].as_i64().unwrap_or(0) - fee;
    Ok(RunOutcome {
        state: json!({ "cash": cash }),
        result: json!({ "net": -fee }),
        hash: "fee".to_string(),
        checkpoints: Vec::new(),
        checkpoint_ticks: daijia::config::cfg().night.checkpoint_ticks,
        ledger: vec![simcore::LedgerEntry {
            kind: "turf_fee".to_string(),
            amount: -fee,
        }],
    })
}

/// 假引擎：只用于地盘费流水的测试。
fn fee_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(fee_night_run)))
}

/// 慢一拍的地盘费引擎：保证两次提交的重跑在事务外重叠。
fn slow_fee_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |start, ctx, seed, input| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            fee_night_run(start, ctx, seed, input)
        },
    )))
}

fn config(url: &str) -> Config {
    Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.to_string()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置")
}

async fn setup() -> (Router, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), config(&url));
    (router(state), pool)
}

async fn setup_with_fee_engine() -> (Router, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::with_engine(pool.clone(), config(&url), fee_night());
    (router(state), pool)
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

fn start_req(cookie: &str) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

fn finish_req(cookie: &str, night_id: i64, input: Value, client_hash: Option<&str>) -> Request<Body> {
    Request::post("/api/daijia/run/finish")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "nightId": night_id, "inputLog": input, "clientHash": client_hash, "checkpoints": [] }).to_string(),
        ))
        .expect("请求")
}

/// 开一晚，返回 (nightId, 开始响应)。
async fn start(app: &Router, cookie: &str) -> (i64, Value) {
    let resp = send(app, start_req(cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    (body["nightId"].as_i64().expect("nightId"), body)
}

/// 客户端会做的事：用同一个 sim 在本地跑一遍，得到哈希、净赚和现金。
struct Honest {
    hash: String,
    net: i64,
    cash: i64,
}

fn honest(start: &Value, input: &Value) -> Honest {
    let st: daijia::State = serde_json::from_value(start["start"].clone()).expect("存档");
    let cx: daijia::NightCtx = serde_json::from_value(start["ctx"].clone()).expect("ctx");
    let ins: Vec<daijia::Input> = serde_json::from_value(input.clone()).expect("输入日志");
    let seed = start["seed"].as_i64().expect("seed") as u32;
    let r = daijia::run_night(&st, &cx, seed, &ins);
    Honest { hash: format!("{:016x}", simcore::state_hash(&r.state)), net: r.net, cash: r.state.cash }
}

/// 一段真实会发生的输入：几名司机在不同时刻休息、拍板（派单由自动派单完成）。
fn busy_log() -> Value {
    let mut v = Vec::new();
    for (i, t) in (0..40u32).step_by(4).enumerate() {
        v.push(json!({ "type": "rest", "tick": t, "driver": 1 + (i % 4) }));
    }
    v.push(json!({ "type": "decide", "tick": 600, "choice": 0 }));
    json!(v)
}

async fn cash(pool: &PgPool, cookie: &str) -> i64 {
    let pid = common::player_of(pool, cookie).await;
    sqlx::query_scalar("SELECT COALESCE((data->>'cash')::bigint, 0) FROM saves WHERE player_id = $1")
    .bind(pid)
    .fetch_one(pool)
    .await
    .expect("现金")
}

#[tokio::test]
async fn client_cannot_change_the_money_and_a_wrong_hash_is_flagged() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let (night, opened) = start(&app, &cookie).await;
    let input = busy_log();
    let real = honest(&opened, &input);

    // 客户端谎报哈希；服务器按同样的输入重算，存档以服务器结果为准。
    let resp = send(&app, finish_req(&cookie, night, input, Some("0000000000000000"))).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["hashMatch"], json!(false));
    assert_eq!(body["result"]["net"], json!(real.net), "结果由服务器重算");
    assert_eq!(cash(&pool, &cookie).await, real.cash, "存档是服务器算的");

    let mismatch: Option<bool> = sqlx::query_scalar("SELECT hash_match FROM runs WHERE id = $1")
        .bind(night)
        .fetch_one(&pool)
        .await
        .expect("哈希比对");
    assert_eq!(mismatch, Some(false));
}

#[tokio::test]
async fn matching_hash_is_reported_as_match() {
    let (app, _) = setup().await;
    let cookie = login(&app).await;
    let (night, opened) = start(&app, &cookie).await;
    let input = busy_log();
    let real = honest(&opened, &input);
    let body = body_json(send(&app, finish_req(&cookie, night, input, Some(&real.hash))).await).await;
    assert_eq!(body["hashMatch"], json!(true));
}

#[tokio::test]
async fn repeat_submission_returns_the_first_result_and_pays_once() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let (night, opened) = start(&app, &cookie).await;
    let input = busy_log();
    let real = honest(&opened, &input);

    let first = body_json(send(&app, finish_req(&cookie, night, input.clone(), Some(&real.hash))).await).await;
    let second = body_json(send(&app, finish_req(&cookie, night, json!([]), Some("bogus"))).await).await;
    assert_eq!(first, second, "重复提交返回第一次的结果");
    assert_eq!(cash(&pool, &cookie).await, real.cash, "只入账一次");
}

#[tokio::test]
async fn concurrent_double_submission_pays_once() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let (night, opened) = start(&app, &cookie).await;
    let input = busy_log();
    let real = honest(&opened, &input);

    let a = send(&app, finish_req(&cookie, night, input.clone(), Some(&real.hash)));
    let b = send(&app, finish_req(&cookie, night, input, Some(&real.hash)));
    let (ra, rb) = tokio::join!(a, b);
    assert_eq!(ra.status(), StatusCode::OK);
    assert_eq!(rb.status(), StatusCode::OK);
    assert_eq!(body_json(ra).await, body_json(rb).await);
    assert_eq!(cash(&pool, &cookie).await, real.cash, "并发两次只入账一次");
}

#[tokio::test]
async fn turf_fee_is_written_to_the_ledger_as_a_negative_entry() {
    // 地盘费由引擎给出；这里用假引擎只验证“负数流水 + 关联这一晚”的记账路径。
    let (app, pool) = setup_with_fee_engine().await;
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;
    let resp = send(&app, finish_req(&cookie, night, json!([]), None)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let (amount, kind, night_id): (i64, String, Option<i64>) =
        sqlx::query_as("SELECT amount, kind, run_id FROM ledger WHERE kind = 'turf_fee'")
            .fetch_one(&pool)
            .await
            .expect("地盘费流水");
    assert_eq!((amount, kind.as_str(), night_id), (-30, "turf_fee", Some(night)));
}

/// 慢一拍的地盘费引擎：保证两次提交的重跑在事务外重叠。
#[tokio::test]
async fn overlapping_replays_settle_once_and_the_loser_returns_the_stored_result() {
    // 重跑在加锁之前做：两次提交都会重跑，但只有先拿到锁的那次写库，另一次拿锁后发现已结算，返回库里的结果。
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::with_engine(pool.clone(), config(&url), slow_fee_night()));
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;

    let a = send(&app, finish_req(&cookie, night, json!([]), None));
    let b = send(&app, finish_req(&cookie, night, json!([]), Some("bogus")));
    let (ra, rb) = tokio::join!(a, b);
    assert_eq!(ra.status(), StatusCode::OK);
    assert_eq!(rb.status(), StatusCode::OK);
    assert_eq!(body_json(ra).await, body_json(rb).await, "两次都返回同一份结果");
    let fees: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger WHERE kind = 'turf_fee' AND run_id = $1")
        .bind(night)
        .fetch_one(&pool)
        .await
        .expect("数流水");
    assert_eq!(fees, 1, "只写一条地盘费流水");
}

#[tokio::test]
async fn unknown_or_foreign_night_is_404() {
    let (app, _) = setup().await;
    let mine = login(&app).await;
    let theirs = login(&app).await;
    let (night, _) = start(&app, &theirs).await;
    let resp = send(&app, finish_req(&mine, night, json!([]), None)).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = send(&app, finish_req(&mine, 999_999, json!([]), None)).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn old_manual_dispatch_inputs_are_rejected_with_400() {
    // 自动派单改版（2026-11-20 §11）：旧客户端的 assign / setAuto 输入不再被认识，返回 400。
    let (app, _) = setup().await;
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;
    for old in [
        json!([{ "type": "assign", "tick": 10, "order": 1, "driver": 1 }]),
        json!([{ "type": "setAuto", "tick": 10, "on": true }]),
    ] {
        let resp = send(&app, finish_req(&cookie, night, old.clone(), None)).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "旧输入 {old} 应返回 400");
        assert_eq!(body_json(resp).await, json!({ "error": "bad_body" }));
    }
    // 那一晚还没被结算：拒绝后仍可正常提交新日志。
    let resp = send(&app, finish_req(&cookie, night, json!([]), None)).await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn input_log_limits_are_enforced() {
    // DS-30 审查：条数不超过 2000；tick 在整晚范围内（0..daijia::night::TICKS）且不减；形状必须是 sim 的 Input。
    let (app, _) = setup().await;
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;

    let many: Vec<Value> = (0..2001).map(|i| json!({ "type": "rest", "tick": i % daijia::night::TICKS, "driver": 1 })).collect();
    let resp = send(&app, finish_req(&cookie, night, json!(many), None)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await, json!({ "error": "too_many_inputs" }));

    let resp = send(&app, finish_req(&cookie, night, json!([{ "type": "rest", "tick": daijia::night::TICKS, "driver": 1 }]), None)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = send(
        &app,
        finish_req(
            &cookie,
            night,
            json!([{ "type": "rest", "tick": 10, "driver": 1 }, { "type": "rest", "tick": 5, "driver": 1 }]),
            None,
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "tick 不能减少");
    let resp = send(&app, finish_req(&cookie, night, json!([{ "tick": 1 }]), None)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "形状不对的输入被拒绝");

    // 合法的日志照常结算。
    let resp = send(
        &app,
        finish_req(
            &cookie,
            night,
            json!([{ "type": "rest", "tick": 1, "driver": 1 }, { "type": "rest", "tick": 2, "driver": 2 }]),
            None,
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn late_night_inputs_settle_and_tick_past_dawn_is_rejected() {
    // DS-245：夜班已是 18:00–06:00（daijia::night::TICKS = 2880 tick）。
    // 04:00–06:00（tick 2400–2879）的操作要能在线结算；2880 起越界拒绝。
    let (app, _) = setup().await;
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;

    // tick 2880 越界（整晚已结束）；拒绝后这一晚还能正常提交新日志。
    let resp = send(&app, finish_req(&cookie, night, json!([{ "type": "rest", "tick": 2880, "driver": 1 }]), None)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "tick 2880 越界要被拒");

    // 04:00 后的操作（tick 2500、2879）能结算成功。
    let resp = send(
        &app,
        finish_req(
            &cookie,
            night,
            json!([
                { "type": "rest", "tick": 2500, "driver": 1 },
                { "type": "rest", "tick": 2879, "driver": 1 }
            ]),
            None,
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK, "凌晨 04:00–06:00 的操作要能在线结算");
}

#[tokio::test]
async fn a_panicking_night_engine_fails_only_that_night() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::with_engine(pool.clone(), config(&url), panic_night());
    let app = router(state);
    let cookie = login(&app).await;
    let (night, _) = start(&app, &cookie).await;

    let resp = send(&app, finish_req(&cookie, night, json!([]), None)).await;
    assert!(resp.status().is_server_error(), "引擎崩溃应当是 5xx：{}", resp.status());
    let status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(night)
        .fetch_one(&pool)
        .await
        .expect("夜晚状态");
    assert_eq!(status, "running", "崩溃的一晚保持进行中");

    // 同一个服务器的后续请求照常。
    let resp = send(
        &app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
}

/// 玩法配置哈希：带了就必须和服务器一致，不一致返回 426 reload，且不会开出夜晚。
#[tokio::test]
async fn night_start_rejects_mismatched_config_hash() {
    let (app, _pool) = setup_with_fee_engine().await;
    let cookie = login(&app).await;
    let mk = |hash: &str| {
        Request::post("/api/daijia/run/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "simVersion": daijia::SIM_VERSION, "configHash": hash }).to_string(),
            ))
            .expect("请求")
    };
    let resp = send(&app, mk("deadbeefdeadbeef")).await;
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
    let body = body_json(resp).await;
    assert_eq!(body["error"], "reload");
    assert_eq!(body["configHash"], daijia::config::config_hash());
    // 哈希一致就正常开夜
    let resp = send(&app, mk(daijia::config::config_hash())).await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn finish_requires_checkpoints_and_stores_client_and_server_checkpoints() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let (night, opened) = start(&app, &cookie).await;

    // 1. 缺 checkpoints 字段 → 426 reload
    let missing = Request::post("/api/daijia/run/finish")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "nightId": night, "inputLog": [] }).to_string()))
        .expect("请求");
    let resp = send(&app, missing).await;
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
    assert_eq!(body_json(resp).await["error"], json!("reload"));

    // 2. 数量超上限或单条超过 128 字节 → 400
    let too_many: Vec<String> = vec!["a".to_string(); 200];
    let resp = send(
        &app,
        Request::post("/api/daijia/run/finish")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "nightId": night, "inputLog": [], "checkpoints": too_many }).to_string(),
            ))
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 3. 正常提交：server_checkpoints、client_checkpoints、checkpoint_ticks 均写入
    let st: daijia::State = serde_json::from_value(opened["start"].clone()).expect("存档");
    let cx: daijia::NightCtx = serde_json::from_value(opened["ctx"].clone()).expect("ctx");
    let seed = opened["seed"].as_i64().expect("seed") as u32;
    let (_, expected_cps) = daijia::run_night_with_checkpoints(&st, &cx, seed, &[]);

    let resp = send(
        &app,
        Request::post("/api/daijia/run/finish")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "nightId": night, "inputLog": [], "checkpoints": expected_cps }).to_string(),
            ))
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let (client_cps, server_cps, cp_ticks): (Option<Value>, Option<Value>, Option<i32>) =
        sqlx::query_as(
            "SELECT client_checkpoints, server_checkpoints, checkpoint_ticks FROM runs WHERE id = $1",
        )
        .bind(night)
        .fetch_one(&pool)
        .await
        .expect("查检查点");
    assert_eq!(client_cps, Some(json!(expected_cps)));
    assert_eq!(server_cps, Some(json!(expected_cps)));
    assert_eq!(cp_ticks, Some(daijia::config::cfg().night.checkpoint_ticks as i32));
}

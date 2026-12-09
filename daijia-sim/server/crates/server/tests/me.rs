//! `/api/me` 的集成测试：流水入账时机、按时间补充（roadmap B5）。

mod common;


use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use sqlx::PgPool;
use tower::ServiceExt;

async fn setup() -> (Router, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    let state = AppState::new(pool.clone(), config);
    (router(state), pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

/// 用一张新票登录，返回 Cookie 的值。
async fn login(app: &Router) -> String {
    common::anon_login(app, "jiangcheng").await
}

async fn me(app: &Router, cookie: &str) -> Value {
    let resp = send(
        app,
        Request::get("/api/me")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .body(Body::empty())
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    body_json(resp).await
}

#[tokio::test]
async fn ledger_waits_for_the_night_to_end_then_applies_on_next_me() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    // 夜晚进行中时入了一笔流水（地盘费）。
    sqlx::query("INSERT INTO ledger (player_id, game, amount, kind) VALUES ($1, 'daijia', 500, 'turf_fee')")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("插入流水");
    sqlx::query("INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) VALUES ($1, 'daijia', 1, 7, '{}'::jsonb)")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("开一晚");

    let during = me(&app, &cookie).await;
    assert!(
        during["runningNight"].is_object(),
        "应当看到在跑的夜晚：{during}"
    );
    assert_eq!(during["state"]["cash"], json!(3000), "夜里流水不入账（开局现金 3000）");
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger WHERE player_id = $1 AND applied_at IS NULL",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .expect("统计");
    assert_eq!(pending, 1, "流水仍应待入账");
    let version_before = during["version"].as_i64().expect("version");

    // 夜晚结束后，下一次 /api/me 入账，并且版本号加一。
    sqlx::query("UPDATE runs SET status = 'finished', settled_at = now() WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("结束夜晚");
    let after = me(&app, &cookie).await;
    assert!(after["runningNight"].is_null());
    assert_eq!(after["state"]["cash"], json!(3500), "开局 3000 + 流水 500");
    assert_eq!(after["version"].as_i64(), Some(version_before + 1));
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger WHERE player_id = $1 AND applied_at IS NULL",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .expect("统计");
    assert_eq!(pending, 0);
}

#[tokio::test]
async fn charges_refill_by_elapsed_hours_and_stop_at_cap() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    // 储备 0，三个小时前开始计时：补 3 个。
    sqlx::query("UPDATE saves SET charges = 0, charges_at = now() - interval '3 hours' WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("拨时间");
    let v = me(&app, &cookie).await;
    assert_eq!(v["nightCharges"], json!(3));
    assert!(
        v["nextChargeAt"].is_i64(),
        "未满时要给出下一次补充的时刻：{v}"
    );
    assert_eq!(v["version"], json!(1), "只补充储备不加版本号");

    // 很久以前才计时、储备 0（当天还没自动补过）：只补到上限 5，满了之后 nextChargeAt 为 null。
    sqlx::query("UPDATE saves SET charges = 0, charges_at = now() - interval '20 hours', charges_refilled = 0 WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("拨时间");
    let v = me(&app, &cookie).await;
    assert_eq!(v["nightCharges"], json!(5));
    assert!(v["nextChargeAt"].is_null(), "满了不再给下一次时刻：{v}");
}

#[tokio::test]
async fn charges_stop_auto_refilling_after_the_daily_quota() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    // 今天（北京时间）已经自动补了 5 晚、储备用完：再过多久都不补，下一次是明天 1 点。
    let now_ms = server::base::clock::now_ms();
    let today = server::games::daijia::refill::bj_day(now_ms);
    sqlx::query(
        "UPDATE saves SET charges = 0, charges_at = now(), charges_day = $2, charges_refilled = 5 WHERE player_id = $1",
    )
    .bind(pid)
    .bind(today)
    .execute(&pool)
    .await
    .expect("拨时间");
    let v = me(&app, &cookie).await;
    assert_eq!(v["nightCharges"], json!(0));
    let tomorrow_1am = (i64::from(today) + 1) * 86_400_000 - 8 * 3_600_000 + 3_600_000;
    assert_eq!(v["nextChargeAt"], json!(tomorrow_1am), "{v}");

}

#[tokio::test]
async fn tokens_refill_every_four_hours_and_rewards_may_exceed_cap() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    sqlx::query(
        "UPDATE saves SET tokens = 0, tokens_at = now() - interval '9 hours' WHERE player_id = $1",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .expect("拨时间");
    assert_eq!(me(&app, &cookie).await["tokens"], json!(2));

    // 奖励给到 7 张（超过上限 5）：不回退，也不再补。
    sqlx::query(
        "UPDATE saves SET tokens = 7, tokens_at = now() - interval '40 hours' WHERE player_id = $1",
    )
    .bind(pid)
    .execute(&pool)
    .await
    .expect("拨时间");
    let v = me(&app, &cookie).await;
    assert_eq!(v["tokens"], json!(7));
    assert!(v["nextTokenAt"].is_null());
}

#[tokio::test]
async fn company_name_rules_are_enforced_over_http() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let name_req = |name: &str| {
        Request::post("/api/name")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "name": name }).to_string()))
            .expect("请求")
    };

    for bad in ["<b>x</b>", "官方车队", "一"] {
        let resp = send(&app, name_req(bad)).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(body_json(resp).await, json!({ "error": "bad_name" }));
    }

    let resp = send(&app, name_req("夜鹰一号")).await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(me(&app, &cookie).await["companyName"], json!("夜鹰一号"));
    let stored: Option<String> =
        sqlx::query_scalar("SELECT company_name FROM players")
            .fetch_one(&pool)
            .await
            .expect("查公司名");
    assert_eq!(stored.as_deref(), Some("夜鹰一号"));
}

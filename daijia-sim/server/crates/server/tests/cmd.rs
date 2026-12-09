//! `/api/daijia/cmd` 的集成测试（DS-27）：幂等、版本、夜里 409、规则拒绝也记录。
//! 使用真实的 sim 引擎（daijia::apply_command）。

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
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn login(app: &Router) -> String {
    common::anon_login(app, "jiangcheng").await
}

fn cmd_req(cookie: &str, cmd_id: &str, base_version: i64, cmd: Value) -> Request<Body> {
    Request::post("/api/daijia/cmd")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "cmdId": cmd_id, "baseVersion": base_version, "cmd": cmd }).to_string(),
        ))
        .expect("请求")
}

/// 现金（存档里的 cash 字段）。
async fn cash_of(pool: &PgPool, pid: i64) -> i64 {
    sqlx::query_scalar("SELECT (data->>'cash')::bigint FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(pool)
        .await
        .expect("现金")
}

async fn driver_count(pool: &PgPool, pid: i64) -> i64 {
    sqlx::query_scalar("SELECT jsonb_array_length(data->'drivers')::bigint FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(pool)
        .await
        .expect("司机数")
}

#[tokio::test]
async fn same_cmd_id_sent_twice_is_charged_once_and_answered_identically() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;
    let before = cash_of(&pool, pid).await;

    let first = send(&app, cmd_req(&cookie, "cmd-1", 1, json!({ "type": "hire" }))).await;
    assert_eq!(first.status(), StatusCode::OK);
    let first_body = body_json(first).await;
    assert_eq!(first_body["version"], json!(2));
    let paid = before - first_body["state"]["cash"].as_i64().expect("现金");
    assert!(paid > 0, "雇人要花钱");

    let second = send(&app, cmd_req(&cookie, "cmd-1", 1, json!({ "type": "hire" }))).await;
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(body_json(second).await, first_body, "两次响应相同");

    assert_eq!(cash_of(&pool, pid).await, before - paid, "只扣一次钱");
    assert_eq!(driver_count(&pool, pid).await, 5, "只多一名司机");
}

#[tokio::test]
async fn stale_base_version_is_409_with_the_latest_save() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    assert_eq!(send(&app, cmd_req(&cookie, "cmd-a", 1, json!({ "type": "hire" }))).await.status(), StatusCode::OK);
    let latest_cash = cash_of(&pool, pid).await;

    let resp = send(&app, cmd_req(&cookie, "cmd-b", 1, json!({ "type": "hire" }))).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("version_conflict"));
    assert_eq!(body["version"], json!(2));
    assert_eq!(body["state"]["cash"], json!(latest_cash));
    assert_eq!(cash_of(&pool, pid).await, latest_cash, "409 不执行命令");
}

#[tokio::test]
async fn command_during_a_night_is_409() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;
    let before = cash_of(&pool, pid).await;
    sqlx::query("INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) VALUES ($1, 'daijia', 1, 3, '{}'::jsonb)")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("开一晚");

    let resp = send(&app, cmd_req(&cookie, "cmd-n", 1, json!({ "type": "hire" }))).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(resp).await, json!({ "error": "night_running" }));
    assert_eq!(cash_of(&pool, pid).await, before);
}

#[tokio::test]
async fn rejected_command_is_400_with_the_rule_reason_and_is_replayed() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;
    let before = cash_of(&pool, pid).await;

    // 没有这个升级：sim 的规则拒绝，原因是 unknown_upgrade。
    let resp = send(&app, cmd_req(&cookie, "cmd-r", 1, json!({ "type": "buyUpgrade", "key": "nope" }))).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let first = body_json(resp).await;
    assert_eq!(first, json!({ "error": "cmd_rejected", "reason": "unknown_upgrade" }));

    // 重发同一 cmdId：返回同一个 400，不再执行。
    let again = send(&app, cmd_req(&cookie, "cmd-r", 1, json!({ "type": "hire" }))).await;
    assert_eq!(again.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(again).await, first);
    assert_eq!(cash_of(&pool, pid).await, before);
}

#[tokio::test]
async fn idempotency_record_expires_after_24_hours() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    assert_eq!(send(&app, cmd_req(&cookie, "cmd-old", 1, json!({ "type": "hire" }))).await.status(), StatusCode::OK);
    sqlx::query("UPDATE cmd_log SET created_at = now() - interval '25 hours' WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("拨时间");

    // 记录过期后，同一 cmdId 按新命令处理；baseVersion 过期，所以是 409。
    let resp = send(&app, cmd_req(&cookie, "cmd-old", 1, json!({ "type": "hire" }))).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn cmd_history_stores_cmd_and_base_version_and_prunes_by_retention() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let pid = common::player_of(&pool, &cookie).await;

    let ok_cmd = json!({ "type": "hire" });
    let resp = send(&app, cmd_req(&cookie, "hist-ok", 1, ok_cmd.clone())).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let ok_body = body_json(resp).await;

    let rej_cmd = json!({ "type": "buyUpgrade", "key": "nope" });
    let rej_resp = send(&app, cmd_req(&cookie, "hist-rej", 2, rej_cmd.clone())).await;
    assert_eq!(rej_resp.status(), StatusCode::BAD_REQUEST);

    // 幂等重发仍返回第一次响应
    let replay = send(&app, cmd_req(&cookie, "hist-ok", 1, json!({ "type": "setPrice", "price": 99 }))).await;
    assert_eq!(replay.status(), StatusCode::OK);
    assert_eq!(body_json(replay).await, ok_body);

    let rows: Vec<(String, Option<Value>, Option<i64>)> = sqlx::query_as(
        "SELECT cmd_id, cmd, base_version FROM cmd_log WHERE player_id = $1 ORDER BY cmd_id",
    )
    .bind(pid)
    .fetch_all(&pool)
    .await
    .expect("查命令历史");
    assert_eq!(
        rows,
        vec![
            ("hist-ok".to_string(), Some(ok_cmd), Some(1)),
            ("hist-rej".to_string(), Some(rej_cmd), Some(2)),
        ]
    );

    // 把 hist-ok 拨回 31 天前，hist-rej 保持 10 天前；按 30 天保留期清理
    sqlx::query("UPDATE cmd_log SET created_at = now() - interval '31 days' WHERE player_id = $1 AND cmd_id = 'hist-ok'")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("拨旧时间");
    sqlx::query("UPDATE cmd_log SET created_at = now() - interval '10 days' WHERE player_id = $1 AND cmd_id = 'hist-rej'")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("拨新时间");

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("时间")
        .as_millis() as i64;
    let deleted = server::base::jobs::prune_cmd_log(&pool, 30, now_ms)
        .await
        .expect("清理");
    assert_eq!(deleted, 1);

    let left: Vec<String> = sqlx::query_scalar("SELECT cmd_id FROM cmd_log WHERE player_id = $1")
        .bind(pid)
        .fetch_all(&pool)
        .await
        .expect("查剩余");
    assert_eq!(left, vec!["hist-rej".to_string()]);
}

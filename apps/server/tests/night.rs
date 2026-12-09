//! `/api/daijia/run/start` 的集成测试（roadmap B7 的开夜部分；结算在 DS-28 的 sim 接入后补）。

mod common;

use std::time::{SystemTime, UNIX_EPOCH};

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

async fn login(app: &Router) -> String {
    common::anon_login(app, "jiangcheng").await
}

fn start_req(cookie: &str, sim_version: i32) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": sim_version }).to_string()))
        .expect("请求")
}

/// 路径里的剧本不认识：404 unknown_game（规格 §5.3，旧路径直接删）。
#[tokio::test]
async fn unknown_game_in_the_path_is_404_unknown_game() {
    let (app, _pool) = setup().await;
    let cookie = login(&app).await;

    let req = Request::post("/api/nope/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION as i32 }).to_string()))
        .expect("请求");
    let resp = send(&app, req).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(body_json(resp).await, json!({ "error": "unknown_game" }));
}

/// 旧路径已经删掉：一律 404（规格 §5.3 换表换接口，不留兼容）。
#[tokio::test]
async fn old_paths_are_gone() {
    let (app, _pool) = setup().await;
    let cookie = login(&app).await;

    for path in ["/api/cmd", "/api/night/start", "/api/night/finish"] {
        let req = Request::post(path)
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .expect("请求");
        let resp = send(&app, req).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{path} 应当已删除");
    }
}

#[tokio::test]
async fn start_returns_seed_snapshot_and_spends_one_charge() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;

    let resp = send(&app, start_req(&cookie, daijia::SIM_VERSION as i32)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert!(body["nightId"].is_i64(), "{body}");
    assert!(body["seed"].is_i64());
    assert!(body["start"].is_object());
    assert_eq!(body["ctx"]["fareBonusPct"], json!(0));

    // 新账号储备从上限 5 开始（games/daijia.jsonc 的 refill.charge_cap），开一晚扣 1 点。
    let charges: i32 = sqlx::query_scalar("SELECT charges FROM saves WHERE player_id = $1")
        .bind(player)
        .fetch_one(&pool)
        .await
        .expect("储备");
    assert_eq!(charges, 4);
}

#[tokio::test]
async fn one_running_night_at_a_time_and_it_is_returned_on_409() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;
    sqlx::query("UPDATE saves SET charges = 5, charges_at = now() WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("储备");

    let first = body_json(send(&app, start_req(&cookie, daijia::SIM_VERSION as i32)).await).await;
    let resp = send(&app, start_req(&cookie, daijia::SIM_VERSION as i32)).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("night_running"));
    assert_eq!(body["nightId"], first["nightId"], "409 带回那一晚");
    assert_eq!(body["seed"], first["seed"]);
}

#[tokio::test]
async fn old_client_version_gets_426_and_no_charge_is_spent() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;
    sqlx::query("UPDATE saves SET charges = 5, charges_at = now() WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("储备");

    let resp = send(&app, start_req(&cookie, 999)).await;
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
    assert_eq!(body_json(resp).await["error"], json!("reload"));
    let charges: i32 = sqlx::query_scalar("SELECT charges FROM saves WHERE player_id = $1")
        .bind(player)
        .fetch_one(&pool)
        .await
        .expect("储备");
    assert_eq!(charges, 5);
}

#[tokio::test]
async fn no_charges_is_409_with_next_charge_time() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;
    sqlx::query("UPDATE saves SET charges = 0, charges_at = now() WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("储备");

    let resp = send(&app, start_req(&cookie, daijia::SIM_VERSION as i32)).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("no_charges"));
    let next = body["nextChargeAt"].as_i64().expect("nextChargeAt");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("时间")
        .as_millis() as i64;
    assert!(
        next > now && next <= now + 3_600_000 + 5_000,
        "下一次补充约在一小时后：{next} vs {now}"
    );
}

#[tokio::test]
async fn start_records_config_hash_and_cumulative_earned() {
    let (app, pool) = setup().await;
    let cookie = login(&app).await;
    let player = common::player_of(&pool, &cookie).await;
    sqlx::query("UPDATE saves SET cumulative_earned = 12345 WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("设置累计收入");

    let resp = send(&app, start_req(&cookie, daijia::SIM_VERSION as i32)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let night_id = body_json(resp).await["nightId"].as_i64().expect("nightId");

    let (config_hash, snapshot): (Option<String>, Value) =
        sqlx::query_as("SELECT config_hash, start_snapshot FROM runs WHERE id = $1")
            .bind(night_id)
            .fetch_one(&pool)
            .await
            .expect("查夜晚");
    assert_eq!(config_hash.as_deref(), Some(daijia::config::config_hash()));
    assert_eq!(snapshot["cumulativeEarned"], json!(12345));
}

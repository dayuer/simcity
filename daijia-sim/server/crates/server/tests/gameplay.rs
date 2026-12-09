//! 配置拆分后的下发接口（计划 1b 任务 6）：`GET /api/daijia/config` 返回两份配置和三个哈希，
//! 旧的 `/api/gameplay-config` 直接删掉（404）。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use tower::ServiceExt;

fn setup(pool: sqlx::PgPool, url: &str) -> axum::Router {
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.to_string()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("cd".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    router(AppState::new(pool, config))
}

async fn get_json(app: &axum::Router, path: &str) -> (StatusCode, Value) {
    let resp = app
        .clone()
        .oneshot(Request::get(path).header("ORIGIN", "https://game.example").body(axum::body::Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let body = to_bytes(resp.into_body(), 1 << 22).await.unwrap();
    let v = if body.is_empty() { Value::Null } else { serde_json::from_slice(&body).unwrap_or(Value::Null) };
    (status, v)
}

#[tokio::test]
async fn daijia_config_serves_city_game_and_composite_hash() {
    let (pool, url) = common::fresh_db().await;
    let app = setup(pool, &url);
    let (status, v) = get_json(&app, "/api/daijia/config").await;
    assert_eq!(status, StatusCode::OK);
    // 三层哈希都在：城市、剧本、对外的合成哈希
    let city_hash = v["city"]["hash"].as_str().expect("city.hash");
    let game_hash = v["game"]["hash"].as_str().expect("game.hash");
    let hash = v["hash"].as_str().expect("hash");
    assert_eq!(city_hash.len(), 16);
    assert_eq!(game_hash.len(), 16);
    assert_eq!(hash.len(), 16);
    // 合成哈希 = fnv1a64(city_hash + ":" + game_hash)
    let expect = format!("{:016x}", simcore::hash::fnv1a64(format!("{city_hash}:{game_hash}").as_bytes()));
    assert_eq!(hash, expect);
    assert_eq!(hash, daijia::config::config_hash());
    assert_eq!(city_hash, city::config::config_hash());
    // 两份配置都在，且是合并默认值之后的完整配置
    assert_eq!(v["city"]["config"]["roads"]["level_cost"], json!([10, 13, 17, 25]));
    assert_eq!(v["city"]["config"]["travel"]["bike_speed"], 2.4);
    assert_eq!(v["game"]["config"]["alliance"]["alliance_fee"], 2500);
    // 城市配置里没有剧本数值，剧本配置里没有道路物理
    assert!(v["city"]["config"].get("economy").is_none(), "city 配置不该有玩法数值");
    assert!(v["game"]["config"]["roads"].get("level_cost").is_none(), "game 配置不该有道路物理");
    assert!(v["game"]["config"]["roads"]["zone_radius"].is_number(), "game 配置该有代驾的加压参数");
    // simVersion 一并下发
    assert_eq!(v["simVersion"], daijia::SIM_VERSION);
}

#[tokio::test]
async fn old_gameplay_config_route_is_gone() {
    let (pool, url) = common::fresh_db().await;
    let app = setup(pool, &url);
    let (status, _) = get_json(&app, "/api/gameplay-config").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn composite_hash_is_what_run_start_validates() {
    let (pool, url) = common::fresh_db().await;
    let app = setup(pool, &url);
    let (_, v) = get_json(&app, "/api/daijia/config").await;
    let hash = v["hash"].as_str().unwrap().to_string();

    // 开局校验用同一个哈希：带上它 start 能过，带错的被拒（426 reload）
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let mk = |config_hash: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/daijia/run/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "simVersion": daijia::SIM_VERSION, "configHash": config_hash }).to_string(),
            ))
            .unwrap()
    };
    let resp = app.clone().oneshot(mk(&hash)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "带上接口下发的哈希应当能开局");
    // 同一玩家已经有一局在跑：再来一次 start 带错哈希 → 426（版本检查在配置哈希检查之前，simVersion 是对的）
    let resp = app.oneshot(mk("0000000000000000")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED, "哈希不对要 426 拒开局");
}

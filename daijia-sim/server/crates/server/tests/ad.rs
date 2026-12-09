//! 看广告补一晚（`/api/ad/start`、`/api/ad/claim`）：服务器计时，满 30 秒才发一晚。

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

fn post(path: &str, cookie: &str) -> Request<Body> {
    Request::post(path)
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("请求")
}

async fn set_charges(pool: &PgPool, player: i64, n: i32) {
    sqlx::query("UPDATE saves SET charges = $2, charges_at = now() WHERE player_id = $1")
        .bind(player)
        .bind(n)
        .execute(pool)
        .await
        .expect("储备");
}

async fn charges(pool: &PgPool, player: i64) -> i32 {
    sqlx::query_scalar("SELECT charges FROM saves WHERE player_id = $1")
        .bind(player)
        .fetch_one(pool)
        .await
        .expect("储备")
}

#[tokio::test]
async fn claim_before_30s_is_rejected_then_grants_one_night_after() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let player = common::player_of(&pool, &cookie).await;
    set_charges(&pool, player, 0).await;

    let resp = send(&app, post("/api/ad/start", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let started = body_json(resp).await;
    assert_eq!(started["adMs"], json!(30_000));

    // 刚开始就领：409 cooldown，带回可领时间，储备不变
    let resp = send(&app, post("/api/ad/claim", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("cooldown"));
    assert_eq!(body["readyAt"], started["readyAt"]);
    assert_eq!(charges(&pool, player).await, 0);

    // 把开始时间拨到 31 秒前：领到一晚，广告记录清掉
    sqlx::query("UPDATE ad_views SET started_at = now() - interval '31 seconds' WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("拨时间");
    let resp = send(&app, post("/api/ad/claim", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_json(resp).await["nightCharges"], json!(1));
    assert_eq!(charges(&pool, player).await, 1);

    // 同一次广告不能领两回
    let resp = send(&app, post("/api/ad/claim", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn claim_without_start_is_404_and_does_not_add_when_reserve_left() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let player = common::player_of(&pool, &cookie).await;

    let resp = send(&app, post("/api/ad/claim", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // 还有 3 晚储备：看完广告也不加（只在用完时补到 1）
    set_charges(&pool, player, 3).await;
    send(&app, post("/api/ad/start", &cookie)).await;
    sqlx::query("UPDATE ad_views SET started_at = now() - interval '31 seconds' WHERE player_id = $1")
        .bind(player)
        .execute(&pool)
        .await
        .expect("拨时间");
    let resp = send(&app, post("/api/ad/claim", &cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(charges(&pool, player).await, 3);
}

#[tokio::test]
async fn ad_endpoints_need_login() {
    let (app, _pool) = setup().await;
    let req = Request::post("/api/ad/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("请求");
    assert_eq!(send(&app, req).await.status(), StatusCode::UNAUTHORIZED);
}

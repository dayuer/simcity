//! `POST /api/reset` 的集成测试：只有破产或被收购终局后才能重开；
//! 重开保留账号、公司名与夜晚储备，换一张新地图，从第 1 天开始。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use sqlx::PgPool;
use tower::ServiceExt;

async fn setup() -> (Router, PgPool) {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    (router(state), pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

fn reset_req(cookie: &str) -> Request<Body> {
    Request::post("/api/reset")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("请求")
}

fn start_req(cookie: &str) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

async fn set_save(pool: &PgPool, cookie: &str, st: daijia::State, earned: i64, charges: i32) {
    let pid = common::player_of(pool, cookie).await;
    sqlx::query(
        "UPDATE saves SET data = $2::jsonb, cumulative_earned = $3, charges = $4, charges_at = now() WHERE player_id = $1",
    )
    .bind(pid)
    .bind(serde_json::to_value(st).expect("序列化存档").to_string())
    .bind(earned)
    .bind(charges)
    .execute(pool)
    .await
    .expect("设置存档");
}

async fn saved(pool: &PgPool, cookie: &str) -> (daijia::State, i64, i32) {
    let pid = common::player_of(pool, cookie).await;
    let (data, earned, charges): (Value, i64, i32) =
        sqlx::query_as("SELECT data, cumulative_earned, charges FROM saves WHERE player_id = $1")
            .bind(pid)
            .fetch_one(pool)
            .await
            .expect("读存档");
    (serde_json::from_value(data).expect("存档结构"), earned, charges)
}

#[tokio::test]
async fn reset_is_rejected_while_the_company_is_still_running() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let before = saved(&pool, &cookie).await.0;

    let resp = send(&app, reset_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("cmd_rejected"));
    assert_eq!(body["reason"], json!("not_ended"));
    assert_eq!(saved(&pool, &cookie).await.0, before, "没结束的存档原样不动");
}

#[tokio::test]
async fn reset_after_bankruptcy_starts_a_fresh_company_on_a_new_map() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let mut st = daijia::new_state();
    st.bankrupt = true;
    st.day = 37;
    st.cash = -50_000;
    let old_seed = st.map_seed;
    set_save(&pool, &cookie, st, 123_456, 5).await;
    assert_eq!(send(&app, start_req(&cookie)).await.status(), StatusCode::BAD_REQUEST, "破产后不能开夜");

    let resp = send(&app, reset_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["state"]["day"], json!(1));
    assert_eq!(body["state"]["bankrupt"], json!(false));
    assert_eq!(body["state"]["cash"], json!(daijia::new_state().cash));
    assert_ne!(body["state"]["mapSeed"], json!(old_seed), "重开换一张新地图");
    assert_ne!(body["state"]["mapSeed"], json!(0));

    let (st, earned, charges) = saved(&pool, &cookie).await;
    assert_eq!(st.day, 1);
    assert!(!st.bankrupt);
    assert_eq!(earned, 0, "累计净赚清零");
    assert_eq!(charges, 5, "夜晚储备保留");
    assert_eq!(send(&app, start_req(&cookie)).await.status(), StatusCode::OK, "重开后能开夜");
}

#[tokio::test]
async fn reset_is_rejected_while_a_night_is_running() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;
    let mut st = daijia::new_state();
    st.bankrupt = true;
    set_save(&pool, &cookie, st, 0, 8).await;
    sqlx::query("INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) VALUES ($1, 'daijia', 1, 7, '{}'::jsonb)")
        .bind(pid)
        .execute(&pool)
        .await
        .expect("插入进行中的夜晚");

    let resp = send(&app, reset_req(&cookie)).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(resp).await["error"], json!("night_running"));
    assert!(saved(&pool, &cookie).await.0.bankrupt, "存档没被重置");
}

#[tokio::test]
async fn reset_requires_a_session() {
    let (app, _pool) = setup().await;
    let resp = send(
        &app,
        Request::post("/api/reset")
            .header(header::ORIGIN, "https://game.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .expect("请求"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

//! 历史线 M1 的服务端行为核对：倒闭存档走 `/api/daijia/cmd` 的出路命令（计划任务 10 Step 2）。
//! `cmd` 路由不挑命令，由 sim 的 apply_command 决定放行——这里证明倒闭存档
//! `restartChapter` 得 200 且 `bankrupt` 被清掉；普通白天命令仍然被拒（Bankrupt）。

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

fn cmd_req(cookie: &str, cmd_id: &str, base_version: i64, cmd: Value) -> Request<Body> {
    Request::post("/api/daijia/cmd")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "cmdId": cmd_id, "baseVersion": base_version, "cmd": cmd }).to_string()))
        .expect("请求")
}

async fn set_bankrupt_save(pool: &PgPool, cookie: &str) -> i64 {
    let pid = common::player_of(pool, cookie).await;
    let mut st: daijia::State =
        serde_json::from_str(&daijia::json::new_state_json()).expect("新开局");
    st.bankrupt = true;
    st.cash = -50_000;
    st.negative_days = 3;
    sqlx::query("UPDATE saves SET data = $2::jsonb WHERE player_id = $1")
        .bind(pid)
        .bind(serde_json::to_value(st).expect("序列化存档"))
        .execute(pool)
        .await
        .expect("写存档");
    sqlx::query_scalar::<_, i64>("SELECT version FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(pool)
        .await
        .expect("读版本")
}

#[tokio::test]
async fn bankrupt_save_restart_chapter_via_cmd_returns_200_and_clears_bankrupt() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;
    let version = set_bankrupt_save(&pool, &cookie).await;

    // 倒闭状态下的普通白天命令被拒（规则拒绝 = 400 cmd_rejected，reason 是 sim 的错误名）
    let resp = send(&app, cmd_req(&cookie, "c1", version, json!({ "type": "ads" }))).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "倒闭后 ads 被拒");
    let body = body_json(resp).await;
    assert_eq!(body["error"], json!("cmd_rejected"));
    assert_eq!(body["reason"], json!("bankrupt"));

    // 出路命令：restartChapter 得 200，state.bankrupt 清掉
    let resp = send(&app, cmd_req(&cookie, "c2", version, json!({ "type": "restartChapter" }))).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["state"]["bankrupt"], json!(false), "restartChapter 放行：{}", body);
    let saved: Value = sqlx::query_scalar("SELECT data FROM saves WHERE player_id = $1")
        .bind(pid)
        .fetch_one(&pool)
        .await
        .expect("读存档");
    assert_eq!(saved["bankrupt"], json!(false), "重来后不再倒闭");
    assert_eq!(saved["day"], json!(1), "回到本章第一天");
    assert!(saved["chapterStart"].is_object(), "快照重新装回");
}

#[tokio::test]
async fn bankrupt_save_accept_bankrupt_sets_ch_done() {
    let (app, pool) = setup().await;
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let version = set_bankrupt_save(&pool, &cookie).await;

    let resp = send(&app, cmd_req(&cookie, "a1", version, json!({ "type": "acceptBankrupt" }))).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["state"]["chDone"], json!(true));
    let saved: Value = sqlx::query_scalar("SELECT data FROM saves WHERE player_id = $1")
        .bind(common::player_of(&pool, &cookie).await)
        .fetch_one(&pool)
        .await
        .expect("读存档");
    assert_eq!(saved["chDone"], json!(true), "接受倒闭 = 本章提前结束，等复盘卡");
    assert_eq!(saved["bankrupt"], json!(true), "结转标记留给 ReviewAck 的跳年");
}

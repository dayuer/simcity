//! DS-118 联调测试：建号 → 串行发送白天命令（购买升级）→ 重新拉取 /api/me，验证升级仍存在。

mod common;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::config::Config;
use tower::ServiceExt;

async fn setup() -> (Router, sqlx::PgPool) {
    let (pool, url) = common::fresh_db().await;
    let config = Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some(url.clone()),
        "ORIGIN" => Some("https://game.example".to_string()),
        "RECOVERY_PEPPER" => Some("ef".repeat(32)),
        _ => None,
    })
    .expect("测试配置");
    (router(AppState::new(pool.clone(), config)), pool)
}

async fn send(app: &Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.expect("请求")
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn day_cmd_upgrade_persists_across_reload() {
    let (app, pool) = setup().await;

    // 1. 匿名建号
    let anon_req = Request::builder()
        .method("POST")
        .uri("/api/auth/anon")
        .header(header::ORIGIN, "https://game.example")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"city":"jiangcheng"}"#))
        .unwrap();
    let anon_resp = send(&app, anon_req).await;
    assert_eq!(anon_resp.status(), StatusCode::CREATED);
    let cookie = anon_resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. 初次拉取 /api/me
    let me1 = send(
        &app,
        Request::builder()
            .method("GET")
            .uri("/api/me")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(me1.status(), StatusCode::OK);
    let me1_json = body_json(me1).await;
    let player_id = me1_json["playerId"].as_i64().unwrap();
    let mut version = me1_json["version"].as_i64().unwrap();
    assert_eq!(me1_json["state"]["up"]["heat"], false);
    assert_eq!(me1_json["state"]["drivers"].as_array().unwrap().len(), 4);

    // 3. 串行发命令：ackChapter -> pickCard -> hire（第 1 章招司机）
    let cmds = [
        ("c-1", json!({ "type": "ackChapter" })),
        ("c-2", json!({ "type": "pickCard", "choice": 1 })),
        ("c-3", json!({ "type": "hire" })),
    ];
    for (cmd_id, cmd) in cmds {
        let req = Request::builder()
            .method("POST")
            .uri("/api/daijia/cmd")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "cmdId": cmd_id,
                    "baseVersion": version,
                    "cmd": cmd,
                })
                .to_string(),
            ))
            .unwrap();
        let resp = send(&app, req).await;
        assert_eq!(resp.status(), StatusCode::OK, "命令 {cmd_id} 应当成功");
        let out = body_json(resp).await;
        let next_ver = out["version"].as_i64().unwrap();
        assert_eq!(next_ver, version + 1);
        version = next_ver;
    }

    // 解锁到第 3 章并给足现金，再购买 heat 升级
    sqlx::query(
        "UPDATE saves SET data = jsonb_set(jsonb_set(data, '{ch}', '3'::jsonb), '{cash}', '5000'::jsonb) WHERE player_id = $1",
    )
    .bind(player_id)
    .execute(&pool)
    .await
    .unwrap();

    let buy_req = Request::builder()
        .method("POST")
        .uri("/api/daijia/cmd")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "cmdId": "c-4",
                "baseVersion": version,
                "cmd": { "type": "buyUpgrade", "key": "heat" },
            })
            .to_string(),
        ))
        .unwrap();
    let buy_resp = send(&app, buy_req).await;
    assert_eq!(buy_resp.status(), StatusCode::OK, "购买 heat 应当成功");
    version = body_json(buy_resp).await["version"].as_i64().unwrap();

    // 4. 模拟刷新页面：重新 GET /api/me，招的司机与购买的升级仍在
    let me2 = send(
        &app,
        Request::builder()
            .method("GET")
            .uri("/api/me")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(me2.status(), StatusCode::OK);
    let me2_json = body_json(me2).await;
    assert_eq!(me2_json["version"].as_i64().unwrap(), version);
    assert_eq!(me2_json["state"]["drivers"].as_array().unwrap().len(), 5);
    assert_eq!(me2_json["state"]["up"]["heat"], true);
}

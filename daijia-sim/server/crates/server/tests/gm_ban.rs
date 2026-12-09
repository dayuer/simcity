//! DS-341：GM 封号、解封、强制改名集成测试。

mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use futures_util::StreamExt;
use ops_protocol::ActionResult;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

async fn gm_post(
    app: &axum::Router,
    path: &str,
    body: Value,
    request_id: &str,
    now_ms: i64,
) -> (StatusCode, Vec<u8>) {
    let resp = app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            path,
            serde_json::to_vec(&body).unwrap(),
            request_id,
            now_ms,
        ))
        .await
        .unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec();
    (status, bytes)
}

#[tokio::test]
async fn ban_invalidates_session_cache_and_closes_ws_immediately_and_unban_restores() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    // 启动真实 TCP 监听以测试 WebSocket
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ws_app = player_app.clone();
    tokio::spawn(async move {
        axum::serve(listener, ws_app).await.unwrap();
    });

    // 玩家匿名登录并拿到恢复码，再请求 /api/me 预热 60 秒 SessionCache
    let resp = player_app
        .clone()
        .oneshot(
            Request::post("/api/auth/anon")
                .header(header::ORIGIN, "https://game.example")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"city":"jiangcheng"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()["__Host-sid=".len()..]
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let login_json: Value =
        serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).unwrap();
    let recovery_code = login_json["recoveryCode"].as_str().unwrap().to_string();
    let pid = common::player_of(&pool, &cookie).await;

    let me_resp = player_app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::COOKIE, format!("__Host-sid={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);

    // 连接 WS
    let mut ws_req = format!("ws://{addr}/ws").into_client_request().unwrap();
    ws_req
        .headers_mut()
        .insert(header::ORIGIN, "https://game.example".parse().unwrap());
    ws_req.headers_mut().insert(
        header::COOKIE,
        format!("__Host-sid={cookie}").parse().unwrap(),
    );
    let (mut ws_stream, _) = tokio_tungstenite::connect_async(ws_req).await.unwrap();

    // 封号
    let ban_req_id = "550e8400-e29b-41d4-a716-446655440301";
    let (st, bytes) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/ban"),
        json!({ "reason": "恶意刷单" }),
        ban_req_id,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let res: ActionResult = serde_json::from_slice(&bytes).unwrap();
    assert!(res.ok);

    // 同一 Cookie 的下一个请求立即 401
    let me_after = player_app
        .clone()
        .oneshot(
            Request::get("/api/me")
                .header(header::COOKIE, format!("__Host-sid={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_after.status(), StatusCode::UNAUTHORIZED);

    // WS 立即被关闭（可能先收到连接时的 presence 广播，之后紧接着关闭）
    let closed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match ws_stream.next().await {
                None | Some(Ok(Message::Close(_))) | Some(Err(_)) => return true,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .expect("WS 应在 2 秒内收到关闭");
    assert!(closed);

    // 封号状态下恢复码登录被拒绝
    let recover_banned = player_app
        .clone()
        .oneshot(
            Request::post("/api/auth/recover")
                .header(header::ORIGIN, "https://game.example")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "code": recovery_code }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(recover_banned.status(), StatusCode::UNAUTHORIZED);

    // 同一 request_id 重发封号返回同样结果
    let (st2, bytes2) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/ban"),
        json!({ "reason": "恶意刷单" }),
        ban_req_id,
        now_ms,
    )
    .await;
    assert_eq!(st2, StatusCode::OK);
    assert_eq!(bytes, bytes2);

    // 解封
    let (st, _) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/unban"),
        json!({ "reason": "申诉通过" }),
        "550e8400-e29b-41d4-a716-446655440302",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 解封后能重新登录
    let recover_ok = player_app
        .clone()
        .oneshot(
            Request::post("/api/auth/recover")
                .header(header::ORIGIN, "https://game.example")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "code": recovery_code }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(recover_ok.status(), StatusCode::NO_CONTENT);

    // 不存在的玩家返回 404
    let (st, _) = gm_post(
        &gm_app,
        "/gm/v1/players/999999/ban",
        json!({ "reason": "x" }),
        "550e8400-e29b-41d4-a716-446655440303",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rename_validates_logs_name_change_updates_rank_and_is_idempotent() {
    let (pool, url) = common::fresh_db().await;
    let now_ms = 1_700_000_000_000_i64;
    let state = server::app::AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now_ms));
    let player_app = server::app::router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    // 屏蔽词名字 -> 400
    let (st, _) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/rename"),
        json!({ "name": "官方代驾", "reason": "测试" }),
        "550e8400-e29b-41d4-a716-446655440310",
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 合法改名
    let rename_req_id = "550e8400-e29b-41d4-a716-446655440311";
    let (st, bytes1) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/rename"),
        json!({ "name": "合规夜鹰", "reason": "违规整改" }),
        rename_req_id,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let res: ActionResult = serde_json::from_slice(&bytes1).unwrap();
    assert!(res.ok);

    // 重发不重复写 name_changes
    let (st, bytes2) = gm_post(
        &gm_app,
        &format!("/gm/v1/players/{pid}/rename"),
        json!({ "name": "合规夜鹰", "reason": "违规整改" }),
        rename_req_id,
        now_ms,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bytes1, bytes2);

    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM name_changes WHERE player_id = $1 AND source = 'gm' AND verdict = 'pass'",
    )
    .bind(pid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);

    // 片区榜接口返回新名字
    let district_resp = player_app
        .clone()
        .oneshot(
            Request::get("/api/district")
                .header(header::COOKIE, format!("__Host-sid={cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(district_resp.status(), StatusCode::OK);
    let district_json: Value = serde_json::from_slice(
        &to_bytes(district_resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let ranking = district_json["earnedRank"].as_array().unwrap();
    assert!(
        ranking
            .iter()
            .any(|r| r["companyName"].as_str() == Some("合规夜鹰")),
        "片区榜应包含新名字：{ranking:?}"
    );
}

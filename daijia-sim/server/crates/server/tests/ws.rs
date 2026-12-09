//! WebSocket `/ws` 集成测试（DS-49）。

mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use futures_util::StreamExt;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::ws::WsHub;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

async fn spawn_server(state: AppState) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state);
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("ws://{addr}/ws")
}

async fn connect_ws(
    ws_url: &str,
    cookie: &str,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let mut req = ws_url.into_client_request().unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, "https://game.example".parse().unwrap());
    req.headers_mut().insert(
        header::COOKIE,
        format!("__Host-sid={cookie}").parse().unwrap(),
    );
    let (stream, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    stream
}

#[tokio::test]
async fn two_connections_in_same_district_receive_broadcast() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    let app = router(state.clone());

    let c1 = common::anon_login(&app, "jiangcheng").await;
    let c2 = common::anon_login(&app, "jiangcheng").await;
    let district_id: i64 = sqlx::query_scalar("SELECT district_id FROM players LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let ws_url = spawn_server(state.clone()).await;
    let mut s1 = connect_ws(&ws_url, &c1).await;
    let mut s2 = connect_ws(&ws_url, &c2).await;

    // 等订阅注册完成。
    tokio::time::sleep(Duration::from_millis(50)).await;

    state.ws.broadcast_group(
        district_id,
        &json!({ "t": "turf.changed", "slot": 3, "owner": "车队A" }),
    );

    async fn next_turf_changed(
        ws: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    ) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(msg)) = ws.next().await {
                if let Message::Text(txt) = msg {
                    let v: Value = serde_json::from_str(&txt).unwrap();
                    if v["t"] == "turf.changed" {
                        return v;
                    }
                }
            }
            panic!("ws closed before turf.changed");
        })
        .await
        .unwrap()
    }

    let v1 = next_turf_changed(&mut s1).await;
    let v2 = next_turf_changed(&mut s2).await;
    assert_eq!(v1["t"], "turf.changed");
    assert_eq!(v1["slot"], 3);
    assert_eq!(v2, v1);
}

#[tokio::test]
async fn slow_connection_receives_resync() {
    let (pool, url) = common::fresh_db().await;
    let hub = Arc::new(WsHub::new(2, Duration::from_secs(30)));
    let state = AppState::new(pool.clone(), common::config(&url)).with_ws(hub.clone());
    let app = router(state.clone());

    let cookie = common::anon_login(&app, "jiangcheng").await;
    let district_id: i64 = sqlx::query_scalar("SELECT district_id FROM players LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let ws_url = spawn_server(state.clone()).await;
    let mut ws = connect_ws(&ws_url, &cookie).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // 连续广播 6 条（超过容量 2），迫使慢订阅者触发 Lagged 并收到 resync。
    for i in 0..6 {
        hub.broadcast_group(district_id, &json!({ "t": "district.news", "seq": i }));
    }

    let mut saw_resync = false;
    for _ in 0..6 {
        let msg = tokio::time::timeout(Duration::from_secs(2), ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(txt) = msg {
            let v: Value = serde_json::from_str(&txt).unwrap();
            if v["t"] == "resync" {
                saw_resync = true;
                break;
            }
        }
    }
    assert!(saw_resync, "慢连接应当收到 resync");
}

#[tokio::test]
async fn logout_closes_active_ws_connection() {
    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool.clone(), common::config(&url));
    let app = router(state.clone());

    let cookie = common::anon_login(&app, "jiangcheng").await;
    let ws_url = spawn_server(state.clone()).await;
    let mut ws = connect_ws(&ws_url, &cookie).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    let req = Request::builder()
        .method("POST")
        .uri("/api/auth/logout")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let closed = tokio::time::timeout(Duration::from_secs(2), async {
        while let Some(msg) = ws.next().await {
            match msg {
                Ok(Message::Close(_)) => return true,
                Err(_) => return true,
                _ => {}
            }
        }
        true
    })
    .await
    .unwrap();
    assert!(closed, "登出后 WS 连接应当被关闭");
}

#[tokio::test]
async fn ws_rejects_bad_origin_and_missing_session() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool, common::config(&url)));

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/ws")
                .header(header::ORIGIN, "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/ws")
                .header(header::ORIGIN, "https://game.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

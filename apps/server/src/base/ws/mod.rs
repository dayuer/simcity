//! WebSocket `/ws` 握手与消息循环（规格 5.4、路线图 §2.4、DS-49）。

pub mod hub;

use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, State};
use axum::http::{header, request::Parts, HeaderMap};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::app::AppState;
use crate::base::error::{ApiError, Code};
use crate::base::session::Session;

pub use hub::WsHub;

/// 客户端单条消息最大字节数（1 KB）。
pub const MAX_CLIENT_MSG_BYTES: usize = 1024;
/// 客户端每秒最多发送条数。
pub const MAX_CLIENT_MSGS_PER_SEC: u32 = 2;

/// `GET /ws`：校验 Origin 与会话 Cookie，升级为 WebSocket 并加入所属片区频道。
pub async fn ws_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut parts: Parts,
) -> Result<Response, ApiError> {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    // 带 Bearer 头的是小游戏客户端（浏览器无法给 WebSocket 加请求头），不检查 Origin。
    let by_bearer = crate::base::session::bearer_value(&headers).is_some();
    if !by_bearer && origin != Some(state.config.origin.as_str()) {
        return Err(ApiError::new(Code::BadOrigin));
    }

    let session = Session::from_request_parts(&mut parts, &state).await?;
    let ws = WebSocketUpgrade::from_request_parts(&mut parts, &state)
        .await
        .map_err(|_| ApiError::new(Code::BadBody))?;

    let Some(group_id) = state.player_group(session.player_id).await? else {
        return Err(ApiError::new(Code::NotFound));
    };

    Ok(ws
        .max_message_size(MAX_CLIENT_MSG_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state, session, group_id)))
}

async fn handle_socket(
    socket: WebSocket,
    state: AppState,
    session: Session,
    group_id: i64,
) {
    let mut handle = state
        .ws
        .register(session.player_id, group_id, session.token_hash);
    state.on_ws_presence(session.player_id, group_id).await;
    let (mut sender, mut receiver) = socket.split();

    let timeout = state.ws.heartbeat_timeout();
    let mut last_heartbeat = Instant::now();
    let mut check_tick = tokio::time::interval(timeout.min(Duration::from_secs(5)));
    // 跳过第一次立即触发的 tick。
    check_tick.tick().await;

    let mut rate_window = Instant::now();
    let mut rate_count: u32 = 0;

    loop {
        tokio::select! {
            biased;
            res = handle.close_rx.changed() => {
                if res.is_ok() && *handle.close_rx.borrow() {
                    let _ = sender.send(Message::Close(Some(CloseFrame {
                        code: 4001,
                        reason: "session closed".into(),
                    }))).await;
                    break;
                }
            }
            msg = handle.direct_rx.recv() => {
                match msg {
                    Some(text) => {
                        if sender.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            res = handle.group_rx.recv() => {
                match res {
                    Ok(text) => {
                        if sender.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        let resync = json!({ "t": "resync" }).to_string();
                        if sender.send(Message::Text(resync.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Closed) => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if text.len() > MAX_CLIENT_MSG_BYTES {
                            let _ = sender.send(Message::Close(Some(CloseFrame {
                                code: 1009,
                                reason: "message too large".into(),
                            }))).await;
                            break;
                        }
                        if rate_window.elapsed() >= Duration::from_secs(1) {
                            rate_window = Instant::now();
                            rate_count = 0;
                        }
                        rate_count += 1;
                        if rate_count > MAX_CLIENT_MSGS_PER_SEC {
                            let _ = sender.send(Message::Close(Some(CloseFrame {
                                code: 1008,
                                reason: "rate limit exceeded".into(),
                            }))).await;
                            break;
                        }
                        // 客户端只能发心跳 `{"t":"ping"}`。
                        if is_ping(&text) {
                            last_heartbeat = Instant::now();
                        }
                    }
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {
                        last_heartbeat = Instant::now();
                    }
                    Some(Ok(Message::Binary(_))) => {
                        let _ = sender.send(Message::Close(Some(CloseFrame {
                            code: 1003,
                            reason: "binary not supported".into(),
                        }))).await;
                        break;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                }
            }
            _ = check_tick.tick() => {
                if last_heartbeat.elapsed() >= timeout {
                    let _ = sender.send(Message::Close(Some(CloseFrame {
                        code: 4000,
                        reason: "heartbeat timeout".into(),
                    }))).await;
                    break;
                }
            }
        }
    }

    state.ws.unregister(handle.conn_id);
    state.on_ws_presence(session.player_id, group_id).await;
}

fn is_ping(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("t").and_then(|t| t.as_str()).map(|s| s == "ping"))
        .unwrap_or(false)
}

//! DS-352：运维指标集成测试（指标 HTTP 端口输出 + 五个新指标行为）。

mod common;

use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::error::Code;
use server::base::jobs::{expire_stale_nights, refresh_nights_running, STALE_AFTER_MS};
use server::base::metrics as srv_metrics;
use server::base::engine::GameEngine;
use server::base::save::{lock_save, save_back};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

static METRICS_URL: OnceLock<String> = OnceLock::new();
static TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn test_lock() -> &'static Mutex<()> {
    TEST_LOCK.get_or_init(|| Mutex::new(()))
}

/// 在独立常驻运行时里启动一次指标 HTTP 监听（全进程全局 recorder 只安装一次）。
fn metrics_url() -> &'static str {
    METRICS_URL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("构建指标运行时");
            rt.block_on(async move {
                let mut bound_addr = None;
                for _ in 0..5 {
                    let probe = std::net::TcpListener::bind("127.0.0.1:0").expect("分配临时端口");
                    let addr = probe.local_addr().expect("读取端口");
                    drop(probe);
                    if srv_metrics::install(addr).is_ok() {
                        bound_addr = Some(addr);
                        break;
                    }
                }
                let addr = bound_addr.expect("安装指标监听失败");
                tx.send(format!("http://{addr}/metrics")).expect("发送指标 URL");
                std::future::pending::<()>().await;
            });
        });
        rx.recv().expect("等待指标监听就绪")
    })
}

async fn scrape() -> String {
    let url = metrics_url();
    let client = reqwest::Client::new();
    for attempt in 0..10 {
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                return resp.text().await.expect("读取指标文本");
            }
        }
        if attempt < 9 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    panic!("抓取指标端点失败：{url}");
}

fn metric_val(body: &str, selector: &str) -> Option<f64> {
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix(selector) {
            if rest.starts_with(' ') || rest.starts_with('\t') {
                return rest.trim().parse::<f64>().ok();
            }
        }
    }
    None
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = app.clone().oneshot(req).await.expect("请求");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn failing_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |_start, _ctx, _seed, _input| Err("sim exploded".to_string()),
    )))
}

fn panic_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        |_start, _ctx, _seed, _input| panic!("engine panic"),
    )))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("系统时间")
        .as_millis() as i64
}

fn start_req(cookie: &str) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

fn finish_req(cookie: &str, night_id: i64, input: Value) -> Request<Body> {
    Request::post("/api/daijia/run/finish")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "nightId": night_id,
                "inputLog": input,
                "checkpoints": []
            })
            .to_string(),
        ))
        .expect("请求")
}

#[tokio::test]
async fn ws_connections_increments_and_decrements_on_ws_lifecycle() {
    let _guard = test_lock().lock().await;
    let baseline = metric_val(&scrape().await, srv_metrics::WS_CONNECTIONS).unwrap_or(0.0);

    let (pool, url) = common::fresh_db().await;
    let state = AppState::new(pool, common::config(&url));
    let app = router(state.clone());
    let cookie = common::anon_login(&app, "jiangcheng").await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ws_app = app.clone();
    tokio::spawn(async move {
        axum::serve(listener, ws_app).await.unwrap();
    });

    let mut req = format!("ws://{addr}/ws").into_client_request().unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, "https://game.example".parse().unwrap());
    req.headers_mut().insert(
        header::COOKIE,
        format!("__Host-sid={cookie}").parse().unwrap(),
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();

    let mut seen_plus_one = false;
    for _ in 0..40 {
        let body = scrape().await;
        if metric_val(&body, srv_metrics::WS_CONNECTIONS) == Some(baseline + 1.0) {
            seen_plus_one = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(seen_plus_one, "连接 WS 后 ws_connections 应当 +1");

    // 重复或未知 conn_id 注销不应导致计数下溢。
    state.ws.unregister(999_999);
    assert_eq!(
        metric_val(&scrape().await, srv_metrics::WS_CONNECTIONS),
        Some(baseline + 1.0)
    );

    ws.close(None).await.ok();
    drop(ws);

    let mut seen_back = false;
    for _ in 0..40 {
        let body = scrape().await;
        if metric_val(&body, srv_metrics::WS_CONNECTIONS) == Some(baseline) {
            seen_back = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(seen_back, "断开 WS 后 ws_connections 应当回落到基线 {baseline}");
}

#[tokio::test]
async fn nights_running_reflects_running_nights_count() {
    let _guard = test_lock().lock().await;
    let _ = scrape().await;

    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let c1 = common::anon_login(&app, "jiangcheng").await;
    let c2 = common::anon_login(&app, "jiangcheng").await;
    let c3 = common::anon_login(&app, "jiangcheng").await;
    let p1 = common::player_of(&pool, &c1).await;
    let p2 = common::player_of(&pool, &c2).await;
    let p3 = common::player_of(&pool, &c3).await;

    let n1: i64 = sqlx::query_scalar(
        "INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) \
         VALUES ($1, 'daijia', 1, 1, '{}'::jsonb) RETURNING id",
    )
    .bind(p1)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO runs (player_id, game, sim_version, seed, start_snapshot) \
         VALUES ($1, 'daijia', 1, 2, '{}'::jsonb)",
    )
    .bind(p2)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO runs (player_id, game, status, settled_at, sim_version, seed, start_snapshot) \
         VALUES ($1, 'daijia', 'finished', now(), 1, 3, '{}'::jsonb)",
    )
    .bind(p3)
    .execute(&pool)
    .await
    .unwrap();

    let count = refresh_nights_running(&pool).await.unwrap();
    assert_eq!(count, 2);
    assert_eq!(
        metric_val(&scrape().await, srv_metrics::NIGHTS_RUNNING),
        Some(2.0)
    );

    sqlx::query("UPDATE runs SET status = 'finished', settled_at = now() WHERE id = $1")
        .bind(n1)
        .execute(&pool)
        .await
        .unwrap();

    let count2 = refresh_nights_running(&pool).await.unwrap();
    assert_eq!(count2, 1);
    assert_eq!(
        metric_val(&scrape().await, srv_metrics::NIGHTS_RUNNING),
        Some(1.0)
    );
}

#[tokio::test]
async fn settle_failures_counts_only_internal_and_sim_errors() {
    let _guard = test_lock().lock().await;
    let body0 = scrape().await;
    let finish_sel = format!(
        "{}{{{}=\"{}\"}}",
        srv_metrics::SETTLE_FAILURES,
        srv_metrics::LABEL_PATH,
        srv_metrics::SETTLE_PATH_FINISH
    );
    let batch_sel = format!(
        "{}{{{}=\"{}\"}}",
        srv_metrics::SETTLE_FAILURES,
        srv_metrics::LABEL_PATH,
        srv_metrics::SETTLE_PATH_BATCH
    );
    let expired_sel = format!(
        "{}{{{}=\"{}\"}}",
        srv_metrics::SETTLE_FAILURES,
        srv_metrics::LABEL_PATH,
        srv_metrics::SETTLE_PATH_EXPIRED
    );

    let finish0 = metric_val(&body0, &finish_sel).unwrap_or(0.0);
    let batch0 = metric_val(&body0, &batch_sel).unwrap_or(0.0);
    let expired0 = metric_val(&body0, &expired_sel).unwrap_or(0.0);

    // 1. 合法业务拒绝和重复提交不计入 settle_failures_total
    let (pool, url) = common::fresh_db().await;
    let real_app = router(AppState::new(pool.clone(), common::config(&url)));
    let cookie = common::anon_login(&real_app, "jiangcheng").await;

    // 缺 checkpoints -> 426
    let (st, _) = send(
        &real_app,
        Request::post("/api/daijia/run/finish")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "nightId": 1, "inputLog": [] }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::UPGRADE_REQUIRED);

    // 不存在的 nightId -> 404
    let (st, _) = send(&real_app, finish_req(&cookie, 999_999, json!([]))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // 非法 inputLog -> 400
    let (st, _) = send(&real_app, finish_req(&cookie, 1, json!("bad"))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 正常开夜+结算+重复提交 -> 200，不计失败
    let (st, start_body) = send(&real_app, start_req(&cookie)).await;
    assert_eq!(st, StatusCode::OK);
    let nid = start_body["nightId"].as_i64().unwrap();
    let (st, _) = send(&real_app, finish_req(&cookie, nid, json!([]))).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send(&real_app, finish_req(&cookie, nid, json!([]))).await;
    assert_eq!(st, StatusCode::OK);

    // batch 版本不对 -> 426，不计失败
    let (st, _) = send(
        &real_app,
        Request::post("/api/night/batch")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": 0 }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::UPGRADE_REQUIRED);

    let body_after_rejects = scrape().await;
    assert_eq!(metric_val(&body_after_rejects, &finish_sel), Some(finish0));
    assert_eq!(metric_val(&body_after_rejects, &batch_sel), Some(batch0));

    // 2. 注入会报错的结算引擎：finish 失败 +1
    let (pool_fail, url_fail) = common::fresh_db().await;
    let fail_app = router(
        AppState::with_engine(pool_fail.clone(), common::config(&url_fail), failing_night()),
    );
    let cookie_f = common::anon_login(&fail_app, "jiangcheng").await;
    let (st, start_f) = send(&fail_app, start_req(&cookie_f)).await;
    assert_eq!(st, StatusCode::OK);
    let nid_f = start_f["nightId"].as_i64().unwrap();
    let (st, _) = send(&fail_app, finish_req(&cookie_f, nid_f, json!([]))).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);

    let body1 = scrape().await;
    assert_eq!(metric_val(&body1, &finish_sel), Some(finish0 + 1.0));

    // 3. batch 路径报错 +1
    let cookie_b = common::anon_login(&fail_app, "jiangcheng").await;
    let (st, _) = send(
        &fail_app,
        Request::post("/api/night/batch")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie_b}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);

    let body2 = scrape().await;
    assert_eq!(metric_val(&body2, &batch_sel), Some(batch0 + 1.0));

    // 4. expired 路径报错（Err 和 panic）各 +1
    let future = now_ms() + STALE_AFTER_MS + 1_000;
    let settled = expire_stale_nights(
        &pool_fail,
        &(Arc::new(server::games::daijia::DaijiaServer::new(failing_night()))
            as Arc<dyn server::base::game_server::GameServer>),
        future,
    )
        .await
        .unwrap();
    assert_eq!(settled, 0);
    let body3 = scrape().await;
    assert_eq!(metric_val(&body3, &expired_sel), Some(expired0 + 1.0));

    let settled2 = expire_stale_nights(
        &pool_fail,
        &(Arc::new(server::games::daijia::DaijiaServer::new(panic_night()))
            as Arc<dyn server::base::game_server::GameServer>),
        future,
    )
        .await
        .unwrap();
    assert_eq!(settled2, 0);
    let body4 = scrape().await;
    assert_eq!(metric_val(&body4, &expired_sel), Some(expired0 + 2.0));
}

#[tokio::test]
async fn gm_actions_counts_real_executions_not_idempotent_replays() {
    let _guard = test_lock().lock().await;
    let body0 = scrape().await;
    let sel = format!(
        "{}{{{}=\"player.ban\"}}",
        srv_metrics::GM_ACTIONS,
        srv_metrics::LABEL_ACTION
    );
    let base = metric_val(&body0, &sel).unwrap_or(0.0);

    let (pool, url) = common::fresh_db().await;
    let now = 1_700_000_000_000_i64;
    let state = AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now));
    let player_app = router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());

    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    let req_id_1 = "550e8400-e29b-41d4-a716-446655440901";
    let body_bytes = serde_json::to_vec(&json!({ "reason": "test" })).unwrap();
    let resp1 = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            &format!("/gm/v1/players/{pid}/ban"),
            body_bytes.clone(),
            req_id_1,
            now,
        ))
        .await
        .unwrap();
    assert_eq!(resp1.status(), StatusCode::OK);
    assert_eq!(metric_val(&scrape().await, &sel), Some(base + 1.0));

    // 同 request_id 幂等重放不增加计数
    let resp_replay = gm_app
        .clone()
        .oneshot(common::signed_gm_request(
            "POST",
            &format!("/gm/v1/players/{pid}/ban"),
            body_bytes.clone(),
            req_id_1,
            now,
        ))
        .await
        .unwrap();
    assert_eq!(resp_replay.status(), StatusCode::OK);
    assert_eq!(metric_val(&scrape().await, &sel), Some(base + 1.0));

    // 目标不存在失败回滚不增加计数
    let req_id_2 = "550e8400-e29b-41d4-a716-446655440902";
    let resp_missing = gm_app
        .oneshot(common::signed_gm_request(
            "POST",
            "/gm/v1/players/999999/ban",
            body_bytes,
            req_id_2,
            now,
        ))
        .await
        .unwrap();
    assert_eq!(resp_missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(metric_val(&scrape().await, &sel), Some(base + 1.0));
}

#[tokio::test]
async fn save_conflicts_increments_on_save_back_version_mismatch() {
    let _guard = test_lock().lock().await;
    let base = metric_val(&scrape().await, srv_metrics::SAVE_CONFLICTS).unwrap_or(0.0);

    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    let mut tx = pool.begin().await.unwrap();
    let mut save = lock_save(&mut tx, pid, "daijia").await.unwrap();
    save.version = 999;
    let err = save_back(&mut tx, &save, true).await.unwrap_err();
    assert_eq!(err.code, Code::Internal);
    tx.rollback().await.unwrap();

    assert_eq!(
        metric_val(&scrape().await, srv_metrics::SAVE_CONFLICTS),
        Some(base + 1.0)
    );
}

#[tokio::test]
async fn metrics_port_text_contains_all_five_new_metrics() {
    let _guard = test_lock().lock().await;
    let _ = scrape().await;

    // 触发一次 GM 写操作以确保带动态 action 标签的 gm_actions_total 也有样本输出
    let (pool, url) = common::fresh_db().await;
    let now = 1_700_000_000_000_i64;
    let state = AppState::new(pool.clone(), common::gm_config(&url))
        .with_clock(Arc::new(move || now));
    let player_app = router(state.clone());
    let gm_app = server::base::gm::router_with(state.clone(), server::games::daijia::gm::routes());
    let cookie = common::anon_login(&player_app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;
    let resp = gm_app
        .oneshot(common::signed_gm_request(
            "POST",
            &format!("/gm/v1/players/{pid}/ban"),
            serde_json::to_vec(&json!({ "reason": "smoke" })).unwrap(),
            "550e8400-e29b-41d4-a716-446655440999",
            now,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let text = scrape().await;
    for name in [
        srv_metrics::WS_CONNECTIONS,
        srv_metrics::NIGHTS_RUNNING,
        srv_metrics::SETTLE_FAILURES,
        srv_metrics::GM_ACTIONS,
        srv_metrics::SAVE_CONFLICTS,
    ] {
        assert!(
            text.lines().any(|l| !l.starts_with('#') && l.starts_with(name)),
            "指标端口输出缺少 {name}：\n{text}"
        );
    }
}

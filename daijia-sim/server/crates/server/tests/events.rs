//! DS-353：业务事件表（`game_events`）集成测试。

mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use server::app::{router, AppState};
use server::base::engine::{GameEngine, GameImpl};
use server::base::events::{record, GameEvent};
use server::base::jobs::{expire_stale_nights, prune_game_events, STALE_AFTER_MS};
use simcore::RunOutcome;
use server::base::wx::{WxClient, WxError, WxFuture, WxIdentity};
use sqlx::PgPool;
use tower::ServiceExt;

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = app.clone().oneshot(req).await.expect("请求");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.expect("读响应体");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, body)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("系统时间")
        .as_millis() as i64
}

async fn fetch_events(pool: &PgPool, player_id: i64, kind: &str) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT data FROM game_events WHERE player_id = $1 AND kind = $2 ORDER BY id",
    )
    .bind(player_id)
    .bind(kind)
    .fetch_all(pool)
    .await
    .expect("查询事件")
}

async fn count_all_events(pool: &PgPool, player_id: i64) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game_events WHERE player_id = $1")
        .bind(player_id)
        .fetch_one(pool)
        .await
        .expect("统计事件")
}

struct MockWx {
    openids: HashMap<&'static str, &'static str>,
}

impl WxClient for MockWx {
    fn jscode2session<'a>(&'a self, code: &'a str) -> WxFuture<'a> {
        Box::pin(async move {
            self.openids
                .get(code)
                .map(|o| WxIdentity {
                    openid: o.to_string(),
                })
                .ok_or(WxError::InvalidCode)
        })
    }
}

fn chapter_delta_night(new_ch: u32, new_day: u32, net: i64) -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        move |start, _ctx, _seed, _input| {
            let mut st = start.clone();
            st["ch"] = json!(new_ch);
            st["day"] = json!(new_day);
            Ok(RunOutcome {
                state: st,
                result: json!({ "net": net, "bankrupt": false }),
                hash: "delta".to_string(),
                checkpoints: Vec::new(),
                checkpoint_ticks: daijia::config::cfg().night.checkpoint_ticks,
                ledger: Vec::new(),
            })
        },
    )))
}

/// 第二次跑晚失败，其余走真实引擎。
fn fail_on_second_night() -> Arc<dyn GameEngine> {
    let calls = Arc::new(AtomicU32::new(0));
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(
        move |start, ctx, seed, input| {
            if calls.fetch_add(1, Ordering::SeqCst) >= 1 {
                return Err("second night exploded".to_string());
            }
            GameImpl::<daijia::Daijia>::new().run(start, ctx, seed, input)
        },
    )))
}

fn always_fail_night() -> Arc<dyn GameEngine> {
    Arc::new(common::FakeEngine::new(std::sync::Arc::new(|_start, _ctx, _seed, _input| {
        Err("boom".to_string())
    })))
}

fn start_req(cookie: &str) -> Request<Body> {
    Request::post("/api/daijia/run/start")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
        .expect("请求")
}

fn finish_req(cookie: &str, night_id: i64) -> Request<Body> {
    Request::post("/api/daijia/run/finish")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "nightId": night_id,
                "inputLog": [],
                "checkpoints": []
            })
            .to_string(),
        ))
        .expect("请求")
}

#[tokio::test]
async fn run_started_on_anon_and_first_wx_login_only() {
    let (pool, url) = common::fresh_db().await;
    let wx = MockWx {
        openids: HashMap::from([("c1", "openid-1"), ("c2", "openid-1")]),
    };
    let app = router(AppState::new(pool.clone(), common::config(&url)).with_wx(Arc::new(wx)));

    // 1. 匿名建号写 1 条 run_started
    let (st, anon_body) = send(
        &app,
        Request::post("/api/auth/anon")
            .header(header::ORIGIN, "https://game.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"city":"jiangcheng"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let recovery_code = anon_body["recoveryCode"].as_str().unwrap().to_string();
    let anon_pid: i64 = sqlx::query_scalar("SELECT player_id FROM sessions ORDER BY created_at DESC LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let events = fetch_events(&pool, anon_pid, "run_started").await;
    assert_eq!(events, vec![json!({ "day": 1, "ch": 1 })]);

    // 恢复码登录不新建存档，不写 run_started
    let (st, _) = send(
        &app,
        Request::post("/api/auth/recover")
            .header(header::ORIGIN, "https://game.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "code": recovery_code }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(fetch_events(&pool, anon_pid, "run_started").await.len(), 1);

    // 2. 微信首登写 1 条 run_started；二次登录同 openid 不再写
    let (st, wx1) = send(
        &app,
        Request::post("/api/auth/wx")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "code": "c1" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token1 = wx1["token"].as_str().unwrap();
    let wx_pid: i64 = sqlx::query_scalar("SELECT player_id FROM sessions WHERE token_hash = $1")
        .bind(&server::base::session::hash_token(token1)[..])
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_ne!(wx_pid, anon_pid);

    let wx_events = fetch_events(&pool, wx_pid, "run_started").await;
    assert_eq!(wx_events, vec![json!({ "day": 1, "ch": 1 })]);

    let (st, _) = send(
        &app,
        Request::post("/api/auth/wx")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "code": "c2" }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(fetch_events(&pool, wx_pid, "run_started").await.len(), 1);
}

#[tokio::test]
async fn night_settled_recorded_for_finish_batch_and_expired() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));

    // 1. finish 路径 + 重复提交幂等
    let c1 = common::anon_login(&app, "jiangcheng").await;
    let p1 = common::player_of(&pool, &c1).await;
    let (st, start1) = send(&app, start_req(&c1)).await;
    assert_eq!(st, StatusCode::OK);
    let nid1 = start1["nightId"].as_i64().unwrap();
    let (st, fin1) = send(&app, finish_req(&c1, nid1)).await;
    assert_eq!(st, StatusCode::OK);

    // 重复提交不产生第二条事件
    let (st, _) = send(&app, finish_req(&c1, nid1)).await;
    assert_eq!(st, StatusCode::OK);

    let ev1 = fetch_events(&pool, p1, "night_settled").await;
    assert_eq!(ev1.len(), 1);
    assert_eq!(
        ev1[0],
        json!({
            "nightId": nid1,
            "status": "finished",
            "day": fin1["result"]["state"]["day"],
            // 章号从 1 数：存档 ch 0 是第 1 章
            "ch": fin1["result"]["state"]["ch"].as_u64().unwrap() + 1,
            "net": fin1["result"]["net"],
            "bankrupt": fin1["result"]["bankrupt"],
        })
    );

    // 2. batch 路径（设置 2 点储备，连续跑 2 晚）
    let c2 = common::anon_login(&app, "jiangcheng").await;
    let p2 = common::player_of(&pool, &c2).await;
    sqlx::query("UPDATE saves SET charges = 2, charges_at = now() WHERE player_id = $1")
        .bind(p2)
        .execute(&pool)
        .await
        .unwrap();
    let (st, batch_body) = send(
        &app,
        Request::post("/api/night/batch")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c2}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(batch_body["played"], json!(2));

    let ev2 = fetch_events(&pool, p2, "night_settled").await;
    assert_eq!(ev2.len(), 2);
    assert!(ev2.iter().all(|d| d["status"] == "finished"));
    assert_ne!(ev2[0]["nightId"], ev2[1]["nightId"]);

    // 3. expired 路径
    let c3 = common::anon_login(&app, "jiangcheng").await;
    let p3 = common::player_of(&pool, &c3).await;
    let (st, start3) = send(&app, start_req(&c3)).await;
    assert_eq!(st, StatusCode::OK);
    let nid3 = start3["nightId"].as_i64().unwrap();

    let settled = expire_stale_nights(&pool, &(Arc::new(server::games::daijia::DaijiaServer::new(Arc::new(GameImpl::<daijia::Daijia>::new()))) as Arc<dyn server::base::game_server::GameServer>), now_ms() + STALE_AFTER_MS + 1_000)
        .await
        .unwrap();
    assert_eq!(settled, 1);

    let ev3 = fetch_events(&pool, p3, "night_settled").await;
    assert_eq!(ev3.len(), 1);
    assert_eq!(ev3[0]["nightId"], json!(nid3));
    assert_eq!(ev3[0]["status"], json!("expired"));
}

#[tokio::test]
async fn chapter_completed_on_both_day_cmd_and_night_settle() {
    let (pool, url) = common::fresh_db().await;

    // 1. 白天 cmd (reviewAck) 过章
    let day_app = router(AppState::new(pool.clone(), common::config(&url)));
    let c1 = common::anon_login(&day_app, "jiangcheng").await;
    let p1 = common::player_of(&pool, &c1).await;

    let mut st = daijia::new_state();
    st.ch = 0;
    st.ch_done = true;
    st.day = 6;
    sqlx::query("UPDATE saves SET data = $2::jsonb WHERE player_id = $1")
        .bind(p1)
        .bind(serde_json::to_value(&st).unwrap())
        .execute(&pool)
        .await
        .unwrap();

    let cmd_req = || {
        Request::post("/api/daijia/cmd")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c1}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "cmdId": "review-ack-1",
                    "baseVersion": 1,
                    "cmd": { "type": "reviewAck" }
                })
                .to_string(),
            ))
            .unwrap()
    };
    let (status, cmd_body) = send(&day_app, cmd_req()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cmd_body["state"]["ch"], json!(1));

    // 幂等重放不重复写 chapter_completed
    let (status_replay, _) = send(&day_app, cmd_req()).await;
    assert_eq!(status_replay, StatusCode::OK);

    let day_ch_events = fetch_events(&pool, p1, "chapter_completed").await;
    assert_eq!(day_ch_events, vec![json!({ "ch": 1, "day": 6 })]);

    // 2. 夜间 settle_one 章节号变大时写 chapter_completed
    let up_app = router(
        AppState::with_engine(pool.clone(), common::config(&url), chapter_delta_night(1, 2, 120)),
    );
    let c2 = common::anon_login(&up_app, "jiangcheng").await;
    let p2 = common::player_of(&pool, &c2).await;
    let (s, start2) = send(&up_app, start_req(&c2)).await;
    assert_eq!(s, StatusCode::OK);
    let nid2 = start2["nightId"].as_i64().unwrap();
    let (s, _) = send(&up_app, finish_req(&c2, nid2)).await;
    assert_eq!(s, StatusCode::OK);

    assert_eq!(
        fetch_events(&pool, p2, "chapter_completed").await,
        vec![json!({ "ch": 1, "day": 2 })]
    );
    assert_eq!(
        fetch_events(&pool, p2, "night_settled").await,
        vec![json!({
            "nightId": nid2,
            "status": "finished",
            "day": 2,
            "ch": 1,
            "net": 120,
            "bankrupt": false,
        })]
    );

    // 3. 降级（ch 变小）不写 chapter_completed
    let down_app = router(
        AppState::with_engine(pool.clone(), common::config(&url), chapter_delta_night(0, 30, -50)),
    );
    let c3 = common::anon_login(&down_app, "jiangcheng").await;
    let p3 = common::player_of(&pool, &c3).await;
    let mut st3 = daijia::new_state();
    st3.ch = 1;
    st3.day = 29;
    sqlx::query("UPDATE saves SET data = $2::jsonb WHERE player_id = $1")
        .bind(p3)
        .bind(serde_json::to_value(&st3).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (s, start3) = send(&down_app, start_req(&c3)).await;
    assert_eq!(s, StatusCode::OK);
    let nid3 = start3["nightId"].as_i64().unwrap();
    let (s, _) = send(&down_app, finish_req(&c3, nid3)).await;
    assert_eq!(s, StatusCode::OK);

    assert_eq!(fetch_events(&pool, p3, "night_settled").await.len(), 1);
    assert!(fetch_events(&pool, p3, "chapter_completed").await.is_empty());
}

#[tokio::test]
async fn run_reset_records_pre_reset_day_and_ch() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    let mut st = daijia::new_state();
    st.bankrupt = true;
    st.day = 9;
    st.ch = 2;
    sqlx::query("UPDATE saves SET data = $2::jsonb WHERE player_id = $1")
        .bind(pid)
        .bind(serde_json::to_value(&st).unwrap())
        .execute(&pool)
        .await
        .unwrap();

    let (status, _) = send(
        &app,
        Request::post("/api/reset")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    assert_eq!(
        fetch_events(&pool, pid, "run_reset").await,
        vec![json!({ "day": 9, "ch": 3 })]
    );
    // 重开写 run_reset，不再写 run_started
    assert_eq!(fetch_events(&pool, pid, "run_started").await.len(), 1);
}

#[tokio::test]
async fn ad_claimed_records_event_on_success() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    let (st, _) = send(
        &app,
        Request::post("/api/ad/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    sqlx::query("UPDATE ad_views SET started_at = now() - interval '35 seconds' WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();

    let (st, _) = send(
        &app,
        Request::post("/api/ad/claim")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={cookie}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    assert_eq!(
        fetch_events(&pool, pid, "ad_claimed").await,
        vec![json!({})]
    );
}

#[tokio::test]
async fn rollback_leaves_no_events() {
    let (pool, url) = common::fresh_db().await;

    // 1. 直接事务回滚不留事件
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let c1 = common::anon_login(&app, "jiangcheng").await;
    let p1 = common::player_of(&pool, &c1).await;
    let before = count_all_events(&pool, p1).await;
    {
        let mut tx = pool.begin().await.unwrap();
        record(&mut tx, p1, &GameEvent::AdClaimed).await.unwrap();
        tx.rollback().await.unwrap();
    }
    assert_eq!(count_all_events(&pool, p1).await, before);

    // 2. 拒绝分支（未破产 reset / 未满 30 秒 ad/claim / 未过章 reviewAck）不写事件
    let (st, _) = send(
        &app,
        Request::post("/api/reset")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c1}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = send(
        &app,
        Request::post("/api/ad/start")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c1}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send(
        &app,
        Request::post("/api/ad/claim")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c1}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    let (st, _) = send(
        &app,
        Request::post("/api/daijia/cmd")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c1}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "cmdId": "bad-ack",
                    "baseVersion": 1,
                    "cmd": { "type": "reviewAck" }
                })
                .to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(count_all_events(&pool, p1).await, before);

    // 3. batch 第 1 晚成功写入事件、第 2 晚引擎报错导致整笔事务回滚：不留任何 night_settled
    let batch_fail_app = router(
        AppState::with_engine(pool.clone(), common::config(&url), fail_on_second_night()),
    );
    let c2 = common::anon_login(&batch_fail_app, "jiangcheng").await;
    let p2 = common::player_of(&pool, &c2).await;
    sqlx::query("UPDATE saves SET charges = 2, charges_at = now() WHERE player_id = $1")
        .bind(p2)
        .execute(&pool)
        .await
        .unwrap();

    let (st, _) = send(
        &batch_fail_app,
        Request::post("/api/night/batch")
            .header(header::ORIGIN, "https://game.example")
            .header(header::COOKIE, format!("__Host-sid={c2}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "simVersion": daijia::SIM_VERSION }).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(fetch_events(&pool, p2, "night_settled").await.is_empty());
    let nights_count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE player_id = $1")
        .bind(p2)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(nights_count, 0);

    // 4. finish 报错回滚不写事件
    let fail_finish_app = router(
        AppState::with_engine(pool.clone(), common::config(&url), always_fail_night()),
    );
    let c3 = common::anon_login(&fail_finish_app, "jiangcheng").await;
    let p3 = common::player_of(&pool, &c3).await;
    let (st, start3) = send(&fail_finish_app, start_req(&c3)).await;
    assert_eq!(st, StatusCode::OK);
    let nid3 = start3["nightId"].as_i64().unwrap();
    let (st, _) = send(&fail_finish_app, finish_req(&c3, nid3)).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(fetch_events(&pool, p3, "night_settled").await.is_empty());
}

#[tokio::test]
async fn prune_game_events_deletes_only_expired_rows() {
    let (pool, url) = common::fresh_db().await;
    let app = router(AppState::new(pool.clone(), common::config(&url)));
    let cookie = common::anon_login(&app, "jiangcheng").await;
    let pid = common::player_of(&pool, &cookie).await;

    // 清除 run_started 以便精确核对数量
    sqlx::query("DELETE FROM game_events WHERE player_id = $1")
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();

    for _ in 0..3 {
        sqlx::query(
            "INSERT INTO game_events (player_id, kind, data, at) \
             VALUES ($1, 'ad_claimed', '{}'::jsonb, now() - interval '91 days')",
        )
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();
    }
    for _ in 0..2 {
        sqlx::query(
            "INSERT INTO game_events (player_id, kind, data, at) \
             VALUES ($1, 'ad_claimed', '{}'::jsonb, now() - interval '10 days')",
        )
        .bind(pid)
        .execute(&pool)
        .await
        .unwrap();
    }

    let deleted = prune_game_events(&pool, 90, now_ms()).await.unwrap();
    assert_eq!(deleted, 3);
    assert_eq!(count_all_events(&pool, pid).await, 2);
}

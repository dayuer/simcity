//! `/api/turf/challenge` 集成测试（DS-51、DS-113）。

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use serde_json::Value;
use server::app::{router, AppState};
use server::games::daijia::district::challenge::execute_challenge;
use server::base::error::Code;
use server::base::ws::WsHub;
use daijia::power::{challenge_wins, state_power, TURF_BUFF_KEY};
use daijia::{new_state, Driver, State};
use simcore::Rng;
use sqlx::PgPool;
use tower::ServiceExt;

/// 固定的非休赛期时钟：周一 10:00 CST，避免周日 22:00-24:00 偶发 409 offseason。
const NON_OFFSEASON_MS: i64 = (316_800 + 10 * 3600) * 1000;

async fn setup_player_with_tokens(
    pool: &PgPool,
    app: &axum::Router,
    tokens: i32,
) -> (i64, String) {
    let cookie = common::anon_login(app, "jiangcheng").await;
    let pid: i64 = sqlx::query_scalar(
        "SELECT player_id FROM sessions ORDER BY created_at DESC, player_id DESC LIMIT 1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE saves SET tokens = $2, tokens_at = to_timestamp(($3)::float8 / 1000.0) WHERE player_id = $1",
    )
    .bind(pid)
    .bind(tokens)
    .bind(NON_OFFSEASON_MS)
    .execute(pool)
    .await
    .unwrap();
    (pid, cookie)
}

async fn post_challenge(app: axum::Router, cookie: &str, slot: i16) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri("/api/turf/challenge")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "https://game.example")
        .header(header::COOKIE, format!("__Host-sid={cookie}"))
        .body(Body::from(format!(r#"{{"slot":{slot}}}"#)))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 64)
        .await
        .unwrap();
    let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, val)
}

#[tokio::test]
async fn concurrent_challenges_on_same_slot_only_one_succeeds_and_loser_keeps_token() {
    let (pool, url) = common::fresh_db().await;
    let app = router(
        AppState::new(pool.clone(), common::config(&url))
            .with_clock(Arc::new(|| NON_OFFSEASON_MS)),
    );

    let (p1, c1) = setup_player_with_tokens(&pool, &app, 2).await;
    let (p2, c2) = setup_player_with_tokens(&pool, &app, 2).await;

    let (r1, r2) = tokio::join!(
        post_challenge(app.clone(), &c1, 3),
        post_challenge(app.clone(), &c2, 3),
    );

    let ok_count = [r1.0 == StatusCode::OK, r2.0 == StatusCode::OK]
        .iter()
        .filter(|x| **x)
        .count();
    assert_eq!(ok_count, 1, "并发挑战同一商圈恰好一个生效: r1={r1:?} r2={r2:?}");

    let (winner_id, loser_id, loser_resp) = if r1.0 == StatusCode::OK {
        (p1, p2, r2)
    } else {
        (p2, p1, r1)
    };
    assert_eq!(loser_resp.0, StatusCode::CONFLICT);
    assert_eq!(loser_resp.1["error"], "shielded");

    let winner_tokens: i32 =
        sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
            .bind(winner_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let loser_tokens: i32 =
        sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
            .bind(loser_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(winner_tokens, 1, "胜者消耗 1 张出车令");
    assert_eq!(loser_tokens, 2, "遇保护期的后到者不扣出车令");
}

#[tokio::test]
async fn rejects_no_tokens_shielded_max_turfs_cooldown_and_offseason() {
    let (pool, url) = common::fresh_db().await;
    let app = router(
        AppState::new(pool.clone(), common::config(&url))
            .with_clock(Arc::new(|| NON_OFFSEASON_MS)),
    );
    let ws = WsHub::default();

    let (p1, _c1) = setup_player_with_tokens(&pool, &app, 0).await;
    // 1. no_tokens
    let err = execute_challenge(&pool, &ws, p1, 0, NON_OFFSEASON_MS, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::NoTokens);

    // 补充 5 张出车令，占领 0, 1, 2 号商圈后第 4 个被 max_turfs 拒绝。
    sqlx::query("UPDATE saves SET tokens = 5 WHERE player_id = $1")
        .bind(p1)
        .execute(&pool)
        .await
        .unwrap();
    for slot in 0..3 {
        let out = execute_challenge(&pool, &ws, p1, slot, NON_OFFSEASON_MS, None)
            .await
            .unwrap();
        assert!(out.won);
    }
    // 2. max_turfs
    let err = execute_challenge(&pool, &ws, p1, 4, NON_OFFSEASON_MS, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::MaxTurfs);

    // 3. shielded（p2 在保护期内挑战 p1 的 0 号商圈）
    let (p2, _c2) = setup_player_with_tokens(&pool, &app, 3).await;
    let err = execute_challenge(&pool, &ws, p2, 0, NON_OFFSEASON_MS + 60_000, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::Shielded);
    let p2_tokens: i32 = sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
        .bind(p2)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(p2_tokens, 3, "保护期被拒不扣出车令");

    // 4. 保护期过后（+2h 1m），选一个 daijia::power::challenge_wins 判负的种子 -> 再挑战触发 cooldown
    let after_shield_ms = NON_OFFSEASON_MS + 2 * 3_600_000 + 60_000;
    let p1_data: Value = sqlx::query_scalar("SELECT data FROM saves WHERE player_id = $1")
        .bind(p1)
        .fetch_one(&pool)
        .await
        .unwrap();
    let p2_data: Value = sqlx::query_scalar("SELECT data FROM saves WHERE player_id = $1")
        .bind(p2)
        .fetch_one(&pool)
        .await
        .unwrap();
    let p1_power = state_power(&serde_json::from_value::<State>(p1_data).unwrap());
    let p2_power = state_power(&serde_json::from_value::<State>(p2_data).unwrap());
    let lose_seed = (0u32..1000)
        .find(|&s| !challenge_wins(p2_power, p1_power, &mut Rng::new(s)))
        .expect("必能找到判负种子");
    let lose_out = execute_challenge(&pool, &ws, p2, 0, after_shield_ms, Some(lose_seed))
        .await
        .unwrap();
    assert!(!lose_out.won);
    let err = execute_challenge(&pool, &ws, p2, 0, after_shield_ms + 60_000, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::Cooldown);

    // 5. offseason（周日 22:00 CST）
    let sun_2200_ms = (316_800 + 6 * 86_400 + 22 * 3600) * 1000;
    let err = execute_challenge(&pool, &ws, p2, 5, sun_2200_ms, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::Offseason);

    // 6. 易主时结算前任占领分钟并写战报：选一个必胜种子让 p2 拿下 p1 的 1 号商圈。
    let win_seed = (0u32..1000)
        .find(|&s| challenge_wins(p2_power, p1_power, &mut Rng::new(s)))
        .expect("必能找到判胜种子");
    let later_ms = NON_OFFSEASON_MS + 3 * 3_600_000; // 占领了 180 分钟
    let win_out = execute_challenge(&pool, &ws, p2, 1, later_ms, Some(win_seed))
        .await
        .unwrap();
    assert!(win_out.won);
    let minutes: i64 =
        sqlx::query_scalar("SELECT minutes FROM season_scores WHERE player_id = $1")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(minutes, 180);
    let report_cnt: i64 =
        sqlx::query_scalar("SELECT count(*) FROM reports WHERE player_id = $1 AND won")
            .bind(p1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(report_cnt, 1);
}

#[tokio::test]
async fn same_player_concurrent_requests_with_one_token_never_double_spend() {
    let (pool, url) = common::fresh_db().await;
    let app = router(
        AppState::new(pool.clone(), common::config(&url))
            .with_clock(Arc::new(|| NON_OFFSEASON_MS)),
    );
    let (p1, c1) = setup_player_with_tokens(&pool, &app, 1).await;

    let mut handles = Vec::new();
    for slot in 0..5i16 {
        let app = app.clone();
        let c1 = c1.clone();
        handles.push(tokio::spawn(async move { post_challenge(app, &c1, slot).await }));
    }
    let mut ok_count = 0;
    let mut no_tokens_count = 0;
    for h in handles {
        let (status, body) = h.await.unwrap();
        if status == StatusCode::OK {
            ok_count += 1;
        } else if status == StatusCode::CONFLICT && body["error"] == "no_tokens" {
            no_tokens_count += 1;
        } else {
            panic!("unexpected response: {status} {body}");
        }
    }
    assert_eq!(ok_count, 1, "仅有 1 张出车令时最多成功 1 次");
    assert_eq!(no_tokens_count, 4);

    let tokens: i32 = sqlx::query_scalar("SELECT tokens FROM saves WHERE player_id = $1")
        .bind(p1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tokens, 0);
}

#[tokio::test]
async fn power_matches_sim_state_power_with_real_state_and_seed_replays_duel() {
    let (pool, url) = common::fresh_db().await;
    let app = router(
        AppState::new(pool.clone(), common::config(&url))
            .with_clock(Arc::new(|| NON_OFFSEASON_MS)),
    );
    let ws = WsHub::default();

    let (p1, _) = setup_player_with_tokens(&pool, &app, 3).await;
    let (p2, _) = setup_player_with_tokens(&pool, &app, 3).await;

    // 构造真实 daijia::types::State（含浮点 stars/skill、buffs.turf）。
    let mut def_state = new_state();
    def_state.drivers = vec![
        Driver {
            id: 1,
            name: "张师傅".into(),
            skill: 1.75,
            morale: 85,
            stars: 2.5,
            nights: 4,
            ..Default::default()
        },
        Driver {
            id: 2,
            name: "李师傅".into(),
            skill: 1.25,
            morale: 80,
            stars: 1.5,
            nights: 2,
            ..Default::default()
        },
    ];
    def_state.up.station = true;
    def_state.buffs.insert(TURF_BUFF_KEY.to_string(), 2);

    let mut atk_state = new_state();
    atk_state.drivers = vec![Driver {
        id: 1,
        name: "王师傅".into(),
        skill: 2.25,
        morale: 90,
        stars: 3.5,
        nights: 6,
        ..Default::default()
    }];
    atk_state.up.heat = true;
    atk_state.up.station = true;
    atk_state.buffs.insert(TURF_BUFF_KEY.to_string(), 1);

    sqlx::query("UPDATE saves SET data = $2 WHERE player_id = $1")
        .bind(p1)
        .bind(serde_json::to_value(&def_state).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE saves SET data = $2 WHERE player_id = $1")
        .bind(p2)
        .bind(serde_json::to_value(&atk_state).unwrap())
        .execute(&pool)
        .await
        .unwrap();

    // p1 先占领 2 号商圈，2 小时后 p2 发起挑战。
    assert!(
        execute_challenge(&pool, &ws, p1, 2, NON_OFFSEASON_MS, None)
            .await
            .unwrap()
            .won
    );
    let out = execute_challenge(&pool, &ws, p2, 2, NON_OFFSEASON_MS + 3 * 3_600_000, None)
        .await
        .unwrap();

    assert_eq!(out.attacker_power, state_power(&atk_state));
    assert_eq!(out.defender_power, state_power(&def_state));

    // 用数据库里记录的 seed 和双方战力复算胜负，结果必须完全一致。
    let (db_seed, db_atk, db_def, db_won): (i64, i64, i64, bool) = sqlx::query_as(
        "SELECT seed, attacker_power, defender_power, won
         FROM challenges
         WHERE attacker_id = $1 AND slot = 2
         ORDER BY id DESC LIMIT 1",
    )
    .bind(p2)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(db_seed, i64::from(out.seed));
    assert_eq!(
        challenge_wins(db_atk as u64, db_def as u64, &mut Rng::new(db_seed as u32)),
        db_won
    );
}

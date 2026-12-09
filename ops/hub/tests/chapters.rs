//! 关卡（章节）监控接口 `GET /api/games/{g}/chapters` 集成测试。

mod common;

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{capability, ChapterInfo, GameInfo, Manifest, PROTOCOL_VERSION};

use ops_hub::routes::chapters::ChaptersResponse;

use common::{get_with_cookie, json_body, setup_app, verify_wire_request};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn manifest_with_chapters(chapters: Vec<ChapterInfo>) -> Manifest {
    Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "abc123".into(),
            sim_version: 10,
            config_hash: "cfg-1".into(),
        },
        capabilities: vec![capability::EVENTS_READ.into()],
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: None,
        chapters,
    }
}

async fn insert_event(
    pool: &sqlx::PgPool,
    source_id: i64,
    player_id: i64,
    kind: &str,
    data: Value,
    at_ms: i64,
) {
    sqlx::query(
        "INSERT INTO game_events (game, source_id, player_id, kind, data, at) \
         VALUES ('daijia', $1, $2, $3, $4, to_timestamp($5::double precision / 1000.0))",
    )
    .bind(source_id)
    .bind(player_id)
    .bind(kind)
    .bind(data)
    .bind(at_ms)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn hand_crafted_events_match_exact_funnel_nights_stuck_and_bankrupt_stats() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("chapters_exact", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(manifest_with_chapters(vec![
                ChapterInfo {
                    n: 1,
                    title: "江城初夜".into(),
                },
                ChapterInfo {
                    n: 2,
                    title: "霓虹路口".into(),
                },
                ChapterInfo {
                    n: 3,
                    title: "深夜高峰".into(),
                },
            ]))
        })
        .mount(&mock)
        .await;

    let t0 = now_ms();
    let mut seq = 1_i64;
    let mut push = |player_id: i64, kind: &'static str, data: Value, at_ms: i64| {
        let id = seq;
        seq += 1;
        (id, player_id, kind, data, at_ms)
    };

    let mut events = Vec::new();

    // 玩家 1：第 1 局 10 天前开局（第1章 2 晚过章，第2章破产）；第 2 局 2 天前重开，1 天前 ad_claimed（无 ch）
    events.push(push(
        1,
        "run_started",
        json!({"day": 1, "ch": 1}),
        t0 - 10 * DAY_MS,
    ));
    events.push(push(
        1,
        "night_settled",
        json!({"nightId": 101, "status": "finished", "day": 1, "ch": 1, "net": 100, "bankrupt": false}),
        t0 - 10 * DAY_MS + HOUR_MS,
    ));
    events.push(push(
        1,
        "night_settled",
        json!({"nightId": 102, "status": "finished", "day": 2, "ch": 1, "net": 200, "bankrupt": false}),
        t0 - 10 * DAY_MS + 2 * HOUR_MS,
    ));
    events.push(push(
        1,
        "chapter_completed",
        json!({"ch": 1, "day": 2}),
        t0 - 10 * DAY_MS + 3 * HOUR_MS,
    ));
    events.push(push(
        1,
        "night_settled",
        json!({"nightId": 103, "status": "finished", "day": 3, "ch": 2, "net": -500, "bankrupt": true}),
        t0 - 10 * DAY_MS + 4 * HOUR_MS,
    ));

    events.push(push(
        1,
        "run_reset",
        json!({"day": 1, "ch": 1}),
        t0 - 2 * DAY_MS,
    ));
    events.push(push(
        1,
        "night_settled",
        json!({"nightId": 104, "status": "finished", "day": 1, "ch": 1, "net": 150, "bankrupt": false}),
        t0 - 2 * DAY_MS + HOUR_MS,
    ));
    events.push(push(1, "ad_claimed", json!({}), t0 - DAY_MS));

    // 玩家 2：15 天前开局，第1章 4 晚过章，第2章 3 晚过章，5 天前停在第3章
    events.push(push(
        2,
        "run_started",
        json!({"day": 1, "ch": 1}),
        t0 - 15 * DAY_MS,
    ));
    for i in 0..4 {
        events.push(push(
            2,
            "night_settled",
            json!({"nightId": 201 + i, "status": "finished", "day": 1 + i, "ch": 1, "net": 100, "bankrupt": false}),
            t0 - 15 * DAY_MS + (i + 1) * HOUR_MS,
        ));
    }
    events.push(push(
        2,
        "chapter_completed",
        json!({"ch": 1, "day": 4}),
        t0 - 15 * DAY_MS + 5 * HOUR_MS,
    ));
    for i in 0..3 {
        events.push(push(
            2,
            "night_settled",
            json!({"nightId": 210 + i, "status": "finished", "day": 5 + i, "ch": 2, "net": 200, "bankrupt": false}),
            t0 - 15 * DAY_MS + (6 + i) * HOUR_MS,
        ));
    }
    events.push(push(
        2,
        "chapter_completed",
        json!({"ch": 2, "day": 7}),
        t0 - 15 * DAY_MS + 9 * HOUR_MS,
    ));
    events.push(push(
        2,
        "night_settled",
        json!({"nightId": 220, "status": "finished", "day": 8, "ch": 3, "net": 300, "bankrupt": false}),
        t0 - 5 * DAY_MS,
    ));

    // 玩家 3：40 天前开局（默认 30 天口径外，60 天口径内），第1章 1 晚过章，38 天前停在第2章
    events.push(push(
        3,
        "run_started",
        json!({"day": 1, "ch": 1}),
        t0 - 40 * DAY_MS,
    ));
    events.push(push(
        3,
        "night_settled",
        json!({"nightId": 301, "status": "finished", "day": 1, "ch": 1, "net": 100, "bankrupt": false}),
        t0 - 40 * DAY_MS + HOUR_MS,
    ));
    events.push(push(
        3,
        "chapter_completed",
        json!({"ch": 1, "day": 1}),
        t0 - 40 * DAY_MS + 2 * HOUR_MS,
    ));
    events.push(push(
        3,
        "night_settled",
        json!({"nightId": 302, "status": "finished", "day": 2, "ch": 2, "net": 50, "bankrupt": false}),
        t0 - 38 * DAY_MS,
    ));

    // 玩家 4：6 天前开局，第1章 3 晚过章，4 天前在第2章破产并停在第2章
    events.push(push(
        4,
        "run_started",
        json!({"day": 1, "ch": 1}),
        t0 - 6 * DAY_MS,
    ));
    for i in 0..3 {
        events.push(push(
            4,
            "night_settled",
            json!({"nightId": 401 + i, "status": "finished", "day": 1 + i, "ch": 1, "net": 120, "bankrupt": false}),
            t0 - 6 * DAY_MS + (i + 1) * HOUR_MS,
        ));
    }
    events.push(push(
        4,
        "chapter_completed",
        json!({"ch": 1, "day": 3}),
        t0 - 6 * DAY_MS + 4 * HOUR_MS,
    ));
    events.push(push(
        4,
        "night_settled",
        json!({"nightId": 404, "status": "finished", "day": 4, "ch": 2, "net": -800, "bankrupt": true}),
        t0 - 4 * DAY_MS,
    ));

    for (id, pid, kind, data, at_ms) in events {
        insert_event(&tdb.pool, id, pid, kind, data, at_ms).await;
    }

    // 1. 默认最近 30 天 + stuckDays=3
    let resp_default = get_with_cookie(&app, &cookie, "/api/games/daijia/chapters").await;
    assert_eq!(resp_default.status(), StatusCode::OK);
    let body_default: ChaptersResponse =
        serde_json::from_value(json_body(resp_default).await).unwrap();

    assert_eq!(body_default.stuck_days, 3);
    assert_eq!(body_default.total_runs, 4);
    assert_eq!(body_default.total_players, 4);
    assert_eq!(body_default.chapters.len(), 3);

    let c1 = &body_default.chapters[0];
    assert_eq!(c1.n, 1);
    assert_eq!(c1.title, "江城初夜");
    assert_eq!(c1.current_players, 1);
    assert_eq!(c1.reached_runs, 4);
    assert!((c1.pass_rate.unwrap() - 0.75).abs() < 1e-9);
    assert!((c1.avg_nights_to_pass.unwrap() - 3.0).abs() < 1e-9);
    assert!((c1.median_nights_to_pass.unwrap() - 3.0).abs() < 1e-9);
    assert_eq!(c1.stuck_players, 0);
    assert_eq!(c1.bankrupt_runs, 0);

    let c2 = &body_default.chapters[1];
    assert_eq!(c2.n, 2);
    assert_eq!(c2.title, "霓虹路口");
    assert_eq!(c2.current_players, 2);
    assert_eq!(c2.reached_runs, 3);
    assert!((c2.pass_rate.unwrap() - (1.0 / 3.0)).abs() < 1e-9);
    assert!((c2.avg_nights_to_pass.unwrap() - 3.0).abs() < 1e-9);
    assert!((c2.median_nights_to_pass.unwrap() - 3.0).abs() < 1e-9);
    assert_eq!(c2.stuck_players, 2);
    assert_eq!(c2.bankrupt_runs, 2);

    let c3 = &body_default.chapters[2];
    assert_eq!(c3.n, 3);
    assert_eq!(c3.title, "深夜高峰");
    assert_eq!(c3.current_players, 1);
    assert_eq!(c3.reached_runs, 1);
    assert_eq!(c3.pass_rate, None);
    assert_eq!(c3.avg_nights_to_pass, None);
    assert_eq!(c3.median_nights_to_pass, None);
    assert_eq!(c3.stuck_players, 1);
    assert_eq!(c3.bankrupt_runs, 0);

    // 2. 切换 stuckDays=7：第2章卡关从 2 降为 1（仅玩家3），第3章卡关从 1 降为 0
    let resp_stuck7 =
        get_with_cookie(&app, &cookie, "/api/games/daijia/chapters?stuckDays=7").await;
    assert_eq!(resp_stuck7.status(), StatusCode::OK);
    let body_stuck7: ChaptersResponse =
        serde_json::from_value(json_body(resp_stuck7).await).unwrap();
    assert_eq!(body_stuck7.stuck_days, 7);
    assert_eq!(body_stuck7.chapters[0].stuck_players, 0);
    assert_eq!(body_stuck7.chapters[1].stuck_players, 1);
    assert_eq!(body_stuck7.chapters[2].stuck_players, 0);

    // 3. 扩大时间范围到最近 60 天：纳入玩家 3 的局，总局数变 5，第1章过章晚数 [1,2,3,4] 平均/中位数均为 2.5
    let from_60 = t0 - 60 * DAY_MS;
    let to_end = t0 + DAY_MS;
    let resp_60 = get_with_cookie(
        &app,
        &cookie,
        &format!("/api/games/daijia/chapters?from={from_60}&to={to_end}&stuckDays=3"),
    )
    .await;
    assert_eq!(resp_60.status(), StatusCode::OK);
    let body_60: ChaptersResponse = serde_json::from_value(json_body(resp_60).await).unwrap();
    assert_eq!(body_60.total_runs, 5);

    let c1_60 = &body_60.chapters[0];
    assert_eq!(c1_60.reached_runs, 5);
    assert!((c1_60.pass_rate.unwrap() - 0.8).abs() < 1e-9);
    assert!((c1_60.avg_nights_to_pass.unwrap() - 2.5).abs() < 1e-9);
    assert!((c1_60.median_nights_to_pass.unwrap() - 2.5).abs() < 1e-9);

    let c2_60 = &body_60.chapters[1];
    assert_eq!(c2_60.reached_runs, 4);
    assert!((c2_60.pass_rate.unwrap() - 0.25).abs() < 1e-9);
    assert_eq!(c2_60.bankrupt_runs, 2);

    tdb.teardown().await;
}

#[tokio::test]
async fn unlisted_chapter_falls_back_to_default_title_and_empty_manifest_chapter_has_zero_counts() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) =
        setup_app("chapters_fallback", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200).set_body_json(manifest_with_chapters(vec![
                ChapterInfo {
                    n: 1,
                    title: "序章".into(),
                },
                ChapterInfo {
                    n: 2,
                    title: "未开荒章".into(),
                },
            ]))
        })
        .mount(&mock)
        .await;

    let t0 = now_ms();
    insert_event(
        &tdb.pool,
        1,
        10,
        "run_started",
        json!({"day": 1, "ch": 1}),
        t0 - 2 * DAY_MS,
    )
    .await;
    insert_event(
        &tdb.pool,
        2,
        10,
        "night_settled",
        json!({"nightId": 1, "status": "finished", "day": 1, "ch": 4, "net": 10, "bankrupt": false}),
        t0 - DAY_MS,
    )
    .await;

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/chapters").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: ChaptersResponse = serde_json::from_value(json_body(resp).await).unwrap();

    assert_eq!(body.chapters.len(), 3);
    assert_eq!(body.chapters[0].n, 1);
    assert_eq!(body.chapters[0].title, "序章");
    assert_eq!(body.chapters[0].reached_runs, 1);

    assert_eq!(body.chapters[1].n, 2);
    assert_eq!(body.chapters[1].title, "未开荒章");
    assert_eq!(body.chapters[1].current_players, 0);
    assert_eq!(body.chapters[1].reached_runs, 1);

    assert_eq!(body.chapters[2].n, 4);
    assert_eq!(body.chapters[2].title, "第 4 章");
    assert_eq!(body.chapters[2].current_players, 1);
    assert_eq!(body.chapters[2].reached_runs, 1);

    tdb.teardown().await;
}

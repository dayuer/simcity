//! 业务事件同步（`events.read`）、游标推进、去重与 `/api/games/{g}/events/status` 集成测试。

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request as WireRequest, ResponseTemplate};

use ops_protocol::{capability, GameEventRecord, GameInfo, Manifest, PROTOCOL_VERSION};

use ops_hub::events::{sync_events_for_game, EventsStatusResponse};
use ops_hub::games::ManifestCache;
use ops_hub::gm::GmClient;

use common::{game_config, get_with_cookie, json_body, setup_app, verify_wire_request};

fn manifest_with_capabilities(capabilities: Vec<&str>) -> Manifest {
    Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".into(),
            name: "超级代驾".into(),
            build: "abc123".into(),
            sim_version: 10,
            config_hash: "cfg-1".into(),
        },
        capabilities: capabilities.into_iter().map(str::to_string).collect(),
        player_summary: vec![],
        grants: vec![],
        ops_config: BTreeMap::new(),
        gameplay_config: None,
        chapters: vec![],
    }
}

fn make_event(id: i64) -> GameEventRecord {
    let player_id = 1000 + (id % 5);
    match id % 3 {
        0 => GameEventRecord {
            id,
            player_id,
            kind: "run_started".into(),
            data: json!({ "day": 1, "ch": 1 }),
            at: 1_700_000_000_000 + id * 1000,
        },
        1 => GameEventRecord {
            id,
            player_id,
            kind: "night_settled".into(),
            data: json!({
                "nightId": id,
                "status": "finished",
                "day": 2,
                "ch": 1,
                "net": 500,
                "bankrupt": false,
            }),
            at: 1_700_000_000_000 + id * 1000,
        },
        _ => GameEventRecord {
            id,
            player_id,
            kind: "chapter_completed".into(),
            data: json!({ "ch": 1, "day": 3 }),
            at: 1_700_000_000_000 + id * 1000,
        },
    }
}

#[tokio::test]
async fn sync_paginates_two_pages_advances_cursor_and_reports_status() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) =
        setup_app("events_two_pages", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200)
                .set_body_json(manifest_with_capabilities(vec![capability::EVENTS_READ]))
        })
        .mount(&mock)
        .await;

    let page1: Vec<GameEventRecord> = (1..=1000).map(make_event).collect();
    let page2: Vec<GameEventRecord> = (1001..=1003).map(make_event).collect();

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "0"))
        .and(query_param("limit", "1000"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events 第 1 页验签失败");
            ResponseTemplate::new(200).set_body_json(&page1)
        })
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "1000"))
        .and(query_param("limit", "1000"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events 第 2 页验签失败");
            ResponseTemplate::new(200).set_body_json(&page2)
        })
        .expect(1)
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();

    let stats = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("两页事件同步应成功");
    assert_eq!(stats.fetched, 1003);
    assert_eq!(stats.inserted, 1003);
    assert_eq!(stats.skipped_duplicate, 0);
    assert_eq!(stats.pages, 2);
    assert_eq!(stats.gap_warnings, 0);
    assert_eq!(stats.last_cursor, Some(1003));

    let db_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM game_events WHERE game = 'daijia'")
            .fetch_one(&tdb.pool)
            .await
            .unwrap();
    assert_eq!(db_count, 1003);

    let cursor: String = sqlx::query_scalar(
        "SELECT cursor FROM sync_cursors WHERE game = 'daijia' AND stream = 'events'",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(cursor, "1003");

    let (player_id, kind, data, at_ms): (i64, String, serde_json::Value, i64) = sqlx::query_as(
        "SELECT player_id, kind, data, round(extract(epoch from at) * 1000)::bigint \
         FROM game_events WHERE game = 'daijia' AND source_id = 1003",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(player_id, 1003);
    assert_eq!(kind, "night_settled");
    assert_eq!(data["nightId"], 1003);
    assert_eq!(data["ch"], 1);
    assert_eq!(at_ms, 1_700_000_000_000 + 1003 * 1000);

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/events/status").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let status_body: EventsStatusResponse = serde_json::from_value(json_body(resp).await).unwrap();
    assert_eq!(status_body.cursor, 1003);
    assert!(status_body.last_synced_at.is_some());
    assert_eq!(status_body.count, 1003);

    tdb.teardown().await;
}

#[tokio::test]
async fn duplicate_sync_does_not_insert_duplicates() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("events_dedup", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200)
                .set_body_json(manifest_with_capabilities(vec![capability::EVENTS_READ]))
        })
        .mount(&mock)
        .await;

    let page1: Vec<GameEventRecord> = (1..=1000).map(make_event).collect();
    let page2: Vec<GameEventRecord> = (1001..=1003).map(make_event).collect();

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "0"))
        .and(query_param("limit", "1000"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events 第 1 页验签失败");
            ResponseTemplate::new(200).set_body_json(&page1)
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "1000"))
        .and(query_param("limit", "1000"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events 第 2 页验签失败");
            ResponseTemplate::new(200).set_body_json(&page2)
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "1003"))
        .and(query_param("limit", "1000"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events 空页验签失败");
            ResponseTemplate::new(200).set_body_json(Vec::<GameEventRecord>::new())
        })
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();

    let first = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("首次同步应成功");
    assert_eq!(first.inserted, 1003);

    // 游标已在 1003，无新事件时增量同步不新增数据
    let idle = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("空增量同步应成功");
    assert_eq!(idle.fetched, 0);
    assert_eq!(idle.inserted, 0);
    assert_eq!(idle.last_cursor, Some(1003));

    // 人为把游标重置回 0 后重放同一批事件，ON CONFLICT DO NOTHING 保证不重不漏
    sqlx::query("UPDATE sync_cursors SET cursor = '0' WHERE game = 'daijia' AND stream = 'events'")
        .execute(&tdb.pool)
        .await
        .unwrap();

    let replay = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("重放同一批事件应幂等成功");
    assert_eq!(replay.fetched, 1003);
    assert_eq!(replay.inserted, 0);
    assert_eq!(replay.skipped_duplicate, 1003);
    assert_eq!(replay.last_cursor, Some(1003));

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/events/status").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let status_body: EventsStatusResponse = serde_json::from_value(json_body(resp).await).unwrap();
    assert_eq!(status_body.cursor, 1003);
    assert_eq!(status_body.count, 1003);

    tdb.teardown().await;
}

#[tokio::test]
async fn game_without_events_read_capability_is_skipped() {
    let mock = MockServer::start().await;
    let Some((tdb, app, cookie)) = setup_app("events_no_cap", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200)
                .set_body_json(manifest_with_capabilities(vec![capability::PLAYER_SEARCH]))
        })
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();

    let stats = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("无能力游戏应直接跳过");
    assert_eq!(stats.fetched, 0);
    assert_eq!(stats.inserted, 0);
    assert_eq!(stats.last_cursor, None);

    let db_count: i64 = sqlx::query_scalar("SELECT count(*) FROM game_events")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(db_count, 0);

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/events/status").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let status_body: EventsStatusResponse = serde_json::from_value(json_body(resp).await).unwrap();
    assert_eq!(status_body.cursor, 0);
    assert_eq!(status_body.last_synced_at, None);
    assert_eq!(status_body.count, 0);

    tdb.teardown().await;
}

#[tokio::test]
async fn cursor_gap_logs_warning_and_continues() {
    let mock = MockServer::start().await;
    let Some((tdb, _app, _cookie)) = setup_app("events_gap", &mock.uri(), BTreeMap::new()).await
    else {
        return;
    };

    sqlx::query(
        "INSERT INTO sync_cursors (game, stream, cursor) VALUES ('daijia', 'events', '10')",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();

    Mock::given(method("GET"))
        .and(path("/gm/v1/manifest"))
        .respond_with(|req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("manifest 验签失败");
            ResponseTemplate::new(200)
                .set_body_json(manifest_with_capabilities(vec![capability::EVENTS_READ]))
        })
        .mount(&mock)
        .await;

    let gapped_events = vec![make_event(50), make_event(51)];
    Mock::given(method("GET"))
        .and(path("/gm/v1/events"))
        .and(query_param("after", "10"))
        .and(query_param("limit", "1000"))
        .respond_with(move |req: &WireRequest| {
            verify_wire_request(req, "daijia").expect("events gap 验签失败");
            ResponseTemplate::new(200).set_body_json(&gapped_events)
        })
        .expect(1)
        .mount(&mock)
        .await;

    let cfg = game_config(&mock.uri(), BTreeMap::new());
    let gm = GmClient::new(cfg.games);
    let cache = ManifestCache::default();

    let stats = sync_events_for_game(&tdb.pool, &gm, &cache, "daijia")
        .await
        .expect("游标断档时应告警并继续同步");
    assert_eq!(stats.fetched, 2);
    assert_eq!(stats.inserted, 2);
    assert_eq!(stats.gap_warnings, 1);
    assert_eq!(stats.last_cursor, Some(51));

    let cursor: String = sqlx::query_scalar(
        "SELECT cursor FROM sync_cursors WHERE game = 'daijia' AND stream = 'events'",
    )
    .fetch_one(&tdb.pool)
    .await
    .unwrap();
    assert_eq!(cursor, "51");

    tdb.teardown().await;
}

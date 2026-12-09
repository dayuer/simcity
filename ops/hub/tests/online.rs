//! 在线监控接口 `GET /api/games/{g}/online` 集成测试。

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use ops_hub::app::{build_router, AppState};
use ops_hub::games::sync_games;
use ops_hub::routes::online::{HourlyPoint, OnlineResponse};

use common::{game_config, get_with_cookie, json_body, login_cookie, TestDb};

fn setup_online_app(
    tdb: &TestDb,
    prom_url: &str,
    prometheus_job: Option<&str>,
) -> (AppState, axum::Router) {
    let mut cfg = game_config("http://127.0.0.1:19999", BTreeMap::new());
    cfg.prometheus_url = prom_url.to_string();
    if let Some(g) = cfg.games.get_mut("daijia") {
        g.prometheus_job = prometheus_job.map(str::to_string);
    }
    let state = AppState::new(tdb.pool.clone(), cfg);
    let router = build_router(state.clone());
    (state, router)
}

async fn insert_event_at_sql(
    pool: &sqlx::PgPool,
    source_id: i64,
    player_id: i64,
    at_sql_expr: &str,
) {
    let sql = format!(
        "INSERT INTO game_events (game, source_id, player_id, kind, data, at) \
         VALUES ('daijia', $1, $2, 'run_started', '{{}}'::jsonb, {at_sql_expr})"
    );
    sqlx::query(&sql)
        .bind(source_id)
        .bind(player_id)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn queries_prometheus_with_configured_job_and_computes_dau() {
    let prom = MockServer::start().await;
    let Some(tdb) = TestDb::setup("online_ok").await else {
        return;
    };
    let (state, app) = setup_online_app(&tdb, &prom.uri(), Some("custom-sim"));
    sync_games(&tdb.pool, &state.config.games).await.unwrap();
    let cookie = login_cookie(&app, &tdb.pool).await;

    Mock::given(method("GET"))
        .and(path("/api/v1/query"))
        .and(query_param(
            "query",
            "sum(ws_connections{job=\"custom-sim\"})",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": {
                "resultType": "vector",
                "result": [
                    {
                        "metric": {},
                        "value": [1_732_874_400.0, "42"]
                    }
                ]
            }
        })))
        .expect(1)
        .mount(&prom)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v1/query_range"))
        .and(query_param(
            "query",
            "sum(max_over_time(ws_connections{job=\"custom-sim\"}[1h]))",
        ))
        .and(query_param("step", "1h"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": {
                "resultType": "matrix",
                "result": [
                    {
                        "metric": {},
                        "values": [
                            [1_732_870_800.0, "18"],
                            [1_732_874_400.0, "45"]
                        ]
                    }
                ]
            }
        })))
        .expect(1)
        .mount(&prom)
        .await;

    let today_noon =
        "((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') + interval '12 hours') AT TIME ZONE 'Asia/Shanghai')";
    let yesterday_noon =
        "((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') - interval '12 hours') AT TIME ZONE 'Asia/Shanghai')";
    let old_day =
        "((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') - interval '35 days') AT TIME ZONE 'Asia/Shanghai')";

    // 今天：玩家 101 两条、玩家 102 一条（去重后 DAU = 2）
    insert_event_at_sql(&tdb.pool, 1, 101, today_noon).await;
    insert_event_at_sql(&tdb.pool, 2, 101, today_noon).await;
    insert_event_at_sql(&tdb.pool, 3, 102, today_noon).await;
    // 昨天：玩家 101 一条（DAU = 1）
    insert_event_at_sql(&tdb.pool, 4, 101, yesterday_noon).await;
    // 35 天前：超出 30 天窗口，不计入
    insert_event_at_sql(&tdb.pool, 5, 999, old_day).await;

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/online").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: OnlineResponse = serde_json::from_value(json_body(resp).await).unwrap();

    assert_eq!(body.now, Some(42));
    assert_eq!(
        body.hourly,
        Some(vec![
            HourlyPoint {
                at: 1_732_870_800_000,
                value: 18
            },
            HourlyPoint {
                at: 1_732_874_400_000,
                value: 45
            },
        ])
    );
    assert!(!body.prometheus_unavailable);
    assert_eq!(body.prometheus_error, None);

    assert_eq!(body.dau.len(), 30);
    assert_eq!(body.dau[29].active_players, 2);
    assert_eq!(body.dau[28].active_players, 1);
    let sum_dau: i64 = body.dau.iter().map(|d| d.active_players).sum();
    assert_eq!(sum_dau, 3);

    tdb.teardown().await;
}

#[tokio::test]
async fn returns_dau_and_unavailable_hint_when_prometheus_fails() {
    let prom = MockServer::start().await;
    let Some(tdb) = TestDb::setup("online_prom_down").await else {
        return;
    };
    let (state, app) = setup_online_app(&tdb, &prom.uri(), Some("sim"));
    sync_games(&tdb.pool, &state.config.games).await.unwrap();
    let cookie = login_cookie(&app, &tdb.pool).await;

    Mock::given(method("GET"))
        .and(path("/api/v1/query"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&prom)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/query_range"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&prom)
        .await;

    let today_noon =
        "((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') + interval '12 hours') AT TIME ZONE 'Asia/Shanghai')";
    insert_event_at_sql(&tdb.pool, 1, 201, today_noon).await;

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/online").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: OnlineResponse = serde_json::from_value(json_body(resp).await).unwrap();

    assert_eq!(body.now, None);
    assert_eq!(body.hourly, None);
    assert!(body.prometheus_unavailable);
    assert!(body
        .prometheus_error
        .as_deref()
        .is_some_and(|s| !s.is_empty()));
    assert_eq!(body.dau.len(), 30);
    assert_eq!(body.dau[29].active_players, 1);

    tdb.teardown().await;
}

#[tokio::test]
async fn returns_unavailable_when_prometheus_job_missing() {
    let prom = MockServer::start().await;
    let Some(tdb) = TestDb::setup("online_no_job").await else {
        return;
    };
    let (state, app) = setup_online_app(&tdb, &prom.uri(), None);
    sync_games(&tdb.pool, &state.config.games).await.unwrap();
    let cookie = login_cookie(&app, &tdb.pool).await;

    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&prom)
        .await;

    let today_noon =
        "((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') + interval '12 hours') AT TIME ZONE 'Asia/Shanghai')";
    insert_event_at_sql(&tdb.pool, 1, 301, today_noon).await;

    let resp = get_with_cookie(&app, &cookie, "/api/games/daijia/online").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: OnlineResponse = serde_json::from_value(json_body(resp).await).unwrap();

    assert_eq!(body.now, None);
    assert_eq!(body.hourly, None);
    assert!(body.prometheus_unavailable);
    assert_eq!(body.dau.len(), 30);
    assert_eq!(body.dau[29].active_players, 1);

    tdb.teardown().await;
}

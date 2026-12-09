//! Prometheus 告警拉取（wiremock）、生命周期持久化与 `/api/alerts` 接口集成测试。

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use ops_hub::alerts::AlertsResponse;
use ops_hub::app::{build_router, AppState};
use ops_hub::games::sync_games;

use common::{game_config, get_with_cookie, json_body, login_cookie, TestDb};

fn setup_state_and_router(tdb: &TestDb, prom_url: &str) -> (AppState, axum::Router) {
    let mut cfg = game_config("http://127.0.0.1:19999", BTreeMap::new());
    cfg.prometheus_url = prom_url.to_string();
    let state = AppState::new(tdb.pool.clone(), cfg);
    let router = build_router(state.clone());
    (state, router)
}

#[tokio::test]
async fn firing_deduplicates_resolves_and_marks_monitor_down_without_mutating_db() {
    let prom = MockServer::start().await;
    let Some(tdb) = TestDb::setup("alerts_lifecycle").await else {
        return;
    };
    let (state, app) = setup_state_and_router(&tdb, &prom.uri());
    sync_games(&tdb.pool, &state.config.games).await.unwrap();
    let cookie = login_cookie(&app, &tdb.pool).await;

    // 1. 第一轮：一条 firing + 一条 pending（仅 firing 入库，且 started_at 取 activeAt）
    let active_at = "2026-11-29T08:00:00Z";
    let g1 = Mock::given(method("GET"))
        .and(path("/api/v1/alerts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": {
                "alerts": [
                    {
                        "labels": {
                            "alertname": "GameDown",
                            "severity": "critical",
                            "job": "sim",
                            "instance": "sim-server:9100"
                        },
                        "annotations": {
                            "summary": "游戏服务 sim-server 不可达"
                        },
                        "state": "firing",
                        "activeAt": active_at,
                        "value": "0"
                    },
                    {
                        "labels": {
                            "alertname": "DiskLow",
                            "severity": "warning"
                        },
                        "annotations": {
                            "summary": "根分区不足"
                        },
                        "state": "pending",
                        "activeAt": "2026-11-29T08:01:00Z",
                        "value": "0.14"
                    }
                ]
            }
        })))
        .mount_as_scoped(&prom)
        .await;

    let stats1 = state.alerts.poll_once(&tdb.pool).await.unwrap();
    assert_eq!(stats1.firing, 1);
    assert_eq!(stats1.resolved, 0);
    assert!(!state.alerts.is_monitor_down());

    let resp1 = get_with_cookie(&app, &cookie, "/api/alerts").await;
    assert_eq!(resp1.status(), StatusCode::OK);
    let body1: AlertsResponse = serde_json::from_value(json_body(resp1).await).unwrap();
    assert!(!body1.monitor_down);
    assert_eq!(body1.active.len(), 1);
    assert!(body1.history.is_empty());
    let first_id = body1.active[0].id;
    let first_started_at = body1.active[0].started_at;
    assert_eq!(body1.active[0].alertname, "GameDown");
    assert_eq!(body1.active[0].severity, "critical");
    assert_eq!(body1.active[0].summary, "游戏服务 sim-server 不可达");
    assert_eq!(body1.active[0].value, "0");
    assert!(body1.active[0].resolved_at.is_none());
    // 2026-11-29T08:00:00Z = 1795939200000 ms
    let expected_ms: i64 =
        sqlx::query_scalar("SELECT round(extract(epoch from $1::timestamptz) * 1000)::bigint")
            .bind(active_at)
            .fetch_one(&tdb.pool)
            .await
            .unwrap();
    assert_eq!(first_started_at, expected_ms);

    // 2. 第二轮：同一条告警仍在 firing（value 变化），不重复插入，保留原 id 与 started_at
    drop(g1);
    let g2 = Mock::given(method("GET"))
        .and(path("/api/v1/alerts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": {
                "alerts": [
                    {
                        "labels": {
                            "instance": "sim-server:9100",
                            "job": "sim",
                            "severity": "critical",
                            "alertname": "GameDown"
                        },
                        "annotations": {
                            "summary": "游戏服务 sim-server 不可达"
                        },
                        "state": "firing",
                        "activeAt": "2026-11-29T08:05:00Z",
                        "value": "0.00"
                    }
                ]
            }
        })))
        .mount_as_scoped(&prom)
        .await;

    let stats2 = state.alerts.poll_once(&tdb.pool).await.unwrap();
    assert_eq!(stats2.firing, 1);
    let total_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_events")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(total_rows, 1, "重复 firing 不得插入第二条记录");

    let resp2 = get_with_cookie(&app, &cookie, "/api/alerts").await;
    let body2: AlertsResponse = serde_json::from_value(json_body(resp2).await).unwrap();
    assert_eq!(body2.active.len(), 1);
    assert_eq!(body2.active[0].id, first_id);
    assert_eq!(body2.active[0].started_at, first_started_at);
    assert_eq!(body2.active[0].value, "0.00");

    // 3. 第三轮：Prometheus 返回 500（不可达），monitorDown=true 且数据库原状态保持不变
    drop(g2);
    let g3 = Mock::given(method("GET"))
        .and(path("/api/v1/alerts"))
        .respond_with(ResponseTemplate::new(500))
        .mount_as_scoped(&prom)
        .await;

    assert!(state.alerts.poll_once(&tdb.pool).await.is_err());
    assert!(state.alerts.is_monitor_down());

    let resp3 = get_with_cookie(&app, &cookie, "/api/alerts").await;
    let body3: AlertsResponse = serde_json::from_value(json_body(resp3).await).unwrap();
    assert!(body3.monitor_down);
    assert_eq!(body3.active.len(), 1);
    assert_eq!(body3.active[0].id, first_id);
    assert!(body3.active[0].resolved_at.is_none());
    assert!(body3.history.is_empty());

    // 4. 第四轮：告警消失，resolved_at 被写入且出现在 7 天历史里，monitorDown 恢复 false
    drop(g3);
    let _g4 = Mock::given(method("GET"))
        .and(path("/api/v1/alerts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": { "alerts": [] }
        })))
        .mount_as_scoped(&prom)
        .await;

    let stats4 = state.alerts.poll_once(&tdb.pool).await.unwrap();
    assert_eq!(stats4.firing, 0);
    assert_eq!(stats4.resolved, 1);
    assert!(!state.alerts.is_monitor_down());

    let resp4 = get_with_cookie(&app, &cookie, "/api/alerts").await;
    let body4: AlertsResponse = serde_json::from_value(json_body(resp4).await).unwrap();
    assert!(!body4.monitor_down);
    assert!(body4.active.is_empty());
    assert_eq!(body4.history.len(), 1);
    assert_eq!(body4.history[0].id, first_id);
    assert_eq!(body4.history[0].started_at, first_started_at);
    assert!(body4.history[0].resolved_at.is_some());

    tdb.teardown().await;
}

#[tokio::test]
async fn unreachable_prometheus_sets_monitor_down_sorts_severity_and_prunes_30d() {
    let prom = MockServer::start().await;
    let Some(tdb) = TestDb::setup("alerts_sort_prune").await else {
        return;
    };

    // 测试连接完全失败（关闭 MockServer）
    let unreachable_uri = prom.uri();
    drop(prom);
    let (state_down, app_down) = setup_state_and_router(&tdb, &unreachable_uri);
    sync_games(&tdb.pool, &state_down.config.games)
        .await
        .unwrap();
    let cookie = login_cookie(&app_down, &tdb.pool).await;

    // 预先写入：1 条未恢复告警、1 条 10 天前恢复告警（保留但不进 7 天历史）、1 条 35 天前恢复告警（应被清理）
    sqlx::query(
        "INSERT INTO alert_events (fingerprint, alertname, severity, summary, labels, value, started_at, resolved_at) \
         VALUES ('fp-active', 'DiskLow', 'warning', '磁盘告警', '{}'::jsonb, '0.1', now() - interval '1 hour', NULL), \
                ('fp-10d', 'Old10d', 'warning', '10天前告警', '{}'::jsonb, '1', now() - interval '10 days', now() - interval '10 days' + interval '5 minutes'), \
                ('fp-35d', 'Old35d', 'critical', '35天前告警', '{}'::jsonb, '1', now() - interval '35 days', now() - interval '35 days' + interval '5 minutes')",
    )
    .execute(&tdb.pool)
    .await
    .unwrap();

    assert!(state_down.alerts.poll_once(&tdb.pool).await.is_err());
    assert!(state_down.alerts.is_monitor_down());

    // 不可达时数据库不得改动（3 条原封不动）
    let count_during_outage: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_events")
        .fetch_one(&tdb.pool)
        .await
        .unwrap();
    assert_eq!(count_during_outage, 3);

    // 重新启动可达 Prometheus，验证 severity 排序与 30 天清理 + 7 天历史窗口
    let prom2 = MockServer::start().await;
    let (state2, app2) = setup_state_and_router(&tdb, &prom2.uri());
    Mock::given(method("GET"))
        .and(path("/api/v1/alerts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "data": {
                "alerts": [
                    {
                        "labels": { "alertname": "DiskLow", "severity": "warning" },
                        "annotations": { "summary": "磁盘告警" },
                        "state": "firing",
                        "activeAt": "2026-11-29T07:00:00Z",
                        "value": "0.1"
                    },
                    {
                        "labels": { "alertname": "GameDown", "severity": "critical" },
                        "annotations": { "summary": "游戏挂了" },
                        "state": "firing",
                        "activeAt": "2026-11-29T06:00:00Z",
                        "value": "0"
                    }
                ]
            }
        })))
        .mount(&prom2)
        .await;

    let stats = state2.alerts.poll_once(&tdb.pool).await.unwrap();
    assert_eq!(stats.firing, 2);
    assert_eq!(stats.pruned, 1, "超过 30 天的历史应被清理");

    let remaining_fps: Vec<String> =
        sqlx::query_scalar("SELECT fingerprint FROM alert_events ORDER BY fingerprint")
            .fetch_all(&tdb.pool)
            .await
            .unwrap();
    assert!(!remaining_fps.contains(&"fp-35d".to_string()));
    assert!(remaining_fps.contains(&"fp-10d".to_string()));

    let resp = get_with_cookie(&app2, &cookie, "/api/alerts").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: AlertsResponse = serde_json::from_value(json_body(resp).await).unwrap();
    assert!(!body.monitor_down);
    assert_eq!(body.active.len(), 2);
    assert_eq!(body.active[0].severity, "critical");
    assert_eq!(body.active[0].alertname, "GameDown");
    assert_eq!(body.active[1].severity, "warning");
    assert_eq!(
        body.history
            .iter()
            .map(|h| h.fingerprint.as_str())
            .collect::<Vec<_>>(),
        vec!["fp-active"],
        "仅刚恢复的告警出现在 7 天历史中，10 天前与 35 天前记录均不得出现"
    );

    tdb.teardown().await;
}

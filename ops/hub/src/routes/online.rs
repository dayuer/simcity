//! 在线监控接口：`GET /api/games/{game_id}/online`（当前 WebSocket 连接数、7 天按小时趋势、30 天 DAU）。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, Row};

use crate::app::AppState;
use crate::auth::AuthAdmin;

const PROMETHEUS_TIMEOUT: Duration = Duration::from_secs(5);
const RANGE_DAYS_SECS: u64 = 7 * 86_400;

/// 7 天按小时趋势单点。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HourlyPoint {
    pub at: i64,
    pub value: i64,
}

/// 每日活跃玩家数单点。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DauPoint {
    pub date: String,
    pub active_players: i64,
}

impl<'r> FromRow<'r, PgRow> for DauPoint {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            date: row.try_get("date")?,
            active_players: row.try_get("active_players")?,
        })
    }
}

/// `GET /api/games/{game_id}/online` 响应体。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineResponse {
    pub now: Option<i64>,
    pub hourly: Option<Vec<HourlyPoint>>,
    pub prometheus_unavailable: bool,
    pub prometheus_error: Option<String>,
    pub dau: Vec<DauPoint>,
}

#[derive(Debug, Deserialize)]
struct PromQueryEnvelope<T> {
    status: String,
    data: Option<T>,
}

#[derive(Debug, Deserialize)]
struct PromVectorData {
    #[serde(default)]
    result: Vec<PromVectorItem>,
}

#[derive(Debug, Deserialize)]
struct PromVectorItem {
    value: (f64, String),
}

#[derive(Debug, Deserialize)]
struct PromMatrixData {
    #[serde(default)]
    result: Vec<PromMatrixItem>,
}

#[derive(Debug, Deserialize)]
struct PromMatrixItem {
    #[serde(default)]
    values: Vec<(f64, String)>,
}

const DAU_SQL: &str = r#"
WITH days AS (
    SELECT generate_series(
        date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') - interval '29 days',
        date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai'),
        interval '1 day'
    )::date AS day
),
counts AS (
    SELECT
        (at AT TIME ZONE 'Asia/Shanghai')::date AS day,
        COUNT(DISTINCT player_id)::bigint AS active_players
    FROM game_events
    WHERE game = $1
      AND at >= ((date_trunc('day', now() AT TIME ZONE 'Asia/Shanghai') - interval '29 days') AT TIME ZONE 'Asia/Shanghai')
    GROUP BY 1
)
SELECT
    to_char(d.day, 'YYYY-MM-DD') AS date,
    COALESCE(c.active_players, 0)::bigint AS active_players
FROM days d
LEFT JOIN counts c ON c.day = d.day
ORDER BY d.day ASC
"#;

async fn query_prometheus_instant(
    client: &reqwest::Client,
    prometheus_url: &str,
    job: &str,
) -> Result<i64, String> {
    let url = format!("{}/api/v1/query", prometheus_url.trim_end_matches('/'));
    let promql = format!("sum(ws_connections{{job=\"{job}\"}})");
    let resp = client
        .get(&url)
        .query(&[("query", promql.as_str())])
        .send()
        .await
        .map_err(|e| format!("请求 Prometheus 即时查询失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Prometheus 即时查询返回 HTTP {}", resp.status()));
    }

    let body: PromQueryEnvelope<PromVectorData> = resp
        .json()
        .await
        .map_err(|e| format!("解析 Prometheus 即时查询响应失败: {e}"))?;
    if body.status != "success" {
        return Err(format!("Prometheus 即时查询状态异常: {}", body.status));
    }
    let data = body
        .data
        .ok_or_else(|| "Prometheus 即时查询缺少 data 字段".to_string())?;

    let Some(first) = data.result.into_iter().next() else {
        return Ok(0);
    };
    let val: f64 = first
        .value
        .1
        .trim()
        .parse()
        .map_err(|e| format!("解析 Prometheus 数值失败: {e}"))?;
    if !val.is_finite() {
        return Err("Prometheus 返回非有限数值".into());
    }
    Ok(val.round() as i64)
}

async fn query_prometheus_hourly(
    client: &reqwest::Client,
    prometheus_url: &str,
    job: &str,
    end_sec: u64,
) -> Result<Vec<HourlyPoint>, String> {
    let url = format!(
        "{}/api/v1/query_range",
        prometheus_url.trim_end_matches('/')
    );
    let promql = format!("sum(max_over_time(ws_connections{{job=\"{job}\"}}[1h]))");
    let start_sec = end_sec.saturating_sub(RANGE_DAYS_SECS);
    let start_str = start_sec.to_string();
    let end_str = end_sec.to_string();

    let resp = client
        .get(&url)
        .query(&[
            ("query", promql.as_str()),
            ("start", start_str.as_str()),
            ("end", end_str.as_str()),
            ("step", "1h"),
        ])
        .send()
        .await
        .map_err(|e| format!("请求 Prometheus 区间查询失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Prometheus 区间查询返回 HTTP {}", resp.status()));
    }

    let body: PromQueryEnvelope<PromMatrixData> = resp
        .json()
        .await
        .map_err(|e| format!("解析 Prometheus 区间查询响应失败: {e}"))?;
    if body.status != "success" {
        return Err(format!("Prometheus 区间查询状态异常: {}", body.status));
    }
    let data = body
        .data
        .ok_or_else(|| "Prometheus 区间查询缺少 data 字段".to_string())?;

    let Some(series) = data.result.into_iter().next() else {
        return Ok(Vec::new());
    };

    let mut points = Vec::with_capacity(series.values.len());
    for (ts_sec, raw_val) in series.values {
        if let Ok(val) = raw_val.trim().parse::<f64>() {
            if ts_sec.is_finite() && val.is_finite() {
                points.push(HourlyPoint {
                    at: (ts_sec * 1000.0).round() as i64,
                    value: val.round() as i64,
                });
            }
        }
    }
    Ok(points)
}

/// `GET /api/games/{game_id}/online`：返回实时在线连接数、7 天小时趋势和 30 天 DAU。
pub async fn get_online(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    let Some(game) = state.config.games.get(&game_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("未注册的游戏: {game_id}") })),
        )
            .into_response();
    };

    let dau = match sqlx::query_as::<_, DauPoint>(DAU_SQL)
        .bind(&game_id)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "查询 30 天 DAU 失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询每日活跃玩家数失败" })),
            )
                .into_response();
        }
    };

    let Some(job) = game.prometheus_job.as_deref() else {
        return (
            StatusCode::OK,
            Json(OnlineResponse {
                now: None,
                hourly: None,
                prometheus_unavailable: true,
                prometheus_error: Some("该游戏未配置 prometheus_job，无法查询实时连接数".into()),
                dau,
            }),
        )
            .into_response();
    };

    let client = match reqwest::Client::builder()
        .timeout(PROMETHEUS_TIMEOUT)
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(game = %game_id, error = %err, "构造 Prometheus HTTP 客户端失败");
            return (
                StatusCode::OK,
                Json(OnlineResponse {
                    now: None,
                    hourly: None,
                    prometheus_unavailable: true,
                    prometheus_error: Some("监控不可用：无法初始化 Prometheus 查询客户端".into()),
                    dau,
                }),
            )
                .into_response();
        }
    };

    let end_sec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("系统时间早于 UNIX 纪元")
        .as_secs();

    let (now_res, hourly_res) = tokio::join!(
        query_prometheus_instant(&client, &state.config.prometheus_url, job),
        query_prometheus_hourly(&client, &state.config.prometheus_url, job, end_sec)
    );

    let mut prometheus_unavailable = false;
    let mut prometheus_error = None;

    let now = match now_res {
        Ok(v) => Some(v),
        Err(err) => {
            tracing::warn!(game = %game_id, job = %job, error = %err, "Prometheus 实时连接数查询失败");
            prometheus_unavailable = true;
            prometheus_error = Some("监控不可用：无法从 Prometheus 获取在线连接数".into());
            None
        }
    };

    let hourly = match hourly_res {
        Ok(v) => Some(v),
        Err(err) => {
            tracing::warn!(game = %game_id, job = %job, error = %err, "Prometheus 7 天趋势查询失败");
            prometheus_unavailable = true;
            if prometheus_error.is_none() {
                prometheus_error = Some("监控不可用：无法从 Prometheus 获取在线连接数".into());
            }
            None
        }
    };

    (
        StatusCode::OK,
        Json(OnlineResponse {
            now,
            hourly,
            prometheus_unavailable,
            prometheus_error,
            dau,
        }),
    )
        .into_response()
}

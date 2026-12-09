//! Prometheus 告警定时拉取、状态持久化与 `/api/alerts` 接口。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Row};

use crate::app::AppState;

const ALERT_SELECT_COLS: &str = "\
id, fingerprint, alertname, severity, summary, labels, value, \
round(extract(epoch from started_at) * 1000)::bigint AS started_at, \
CASE WHEN resolved_at IS NULL THEN NULL \
     ELSE round(extract(epoch from resolved_at) * 1000)::bigint END AS resolved_at";

/// 返回给前端的告警事件记录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AlertEventDto {
    pub id: i64,
    pub fingerprint: String,
    pub alertname: String,
    pub severity: String,
    pub summary: String,
    pub labels: Value,
    pub value: String,
    pub started_at: i64,
    pub resolved_at: Option<i64>,
}

impl<'r> FromRow<'r, PgRow> for AlertEventDto {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            fingerprint: row.try_get("fingerprint")?,
            alertname: row.try_get("alertname")?,
            severity: row.try_get("severity")?,
            summary: row.try_get("summary")?,
            labels: row.try_get("labels")?,
            value: row.try_get("value")?,
            started_at: row.try_get("started_at")?,
            resolved_at: row.try_get("resolved_at")?,
        })
    }
}

/// `GET /api/alerts` 响应体。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AlertsResponse {
    pub active: Vec<AlertEventDto>,
    pub history: Vec<AlertEventDto>,
    pub monitor_down: bool,
}

/// 单次轮询统计结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PollStats {
    pub firing: usize,
    pub resolved: u64,
    pub pruned: u64,
}

#[derive(Debug, Deserialize)]
struct PromAlertsEnvelope {
    status: String,
    data: Option<PromAlertsData>,
}

#[derive(Debug, Deserialize)]
struct PromAlertsData {
    #[serde(default)]
    alerts: Vec<PromAlertItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromAlertItem {
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    annotations: BTreeMap<String, String>,
    #[serde(default)]
    state: String,
    #[serde(default)]
    active_at: Option<String>,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Clone)]
struct FiringAlert {
    fingerprint: String,
    alertname: String,
    severity: String,
    summary: String,
    labels_json: Value,
    value: String,
    active_at: Option<String>,
}

/// 按 `alertname` 与按字典序排序后的 `labels` 计算稳定 SHA-256 指纹。
pub fn compute_fingerprint(alertname: &str, labels: &BTreeMap<String, String>) -> String {
    let encoded = serde_json::to_vec(&(alertname, labels)).unwrap_or_default();
    let digest = Sha256::digest(&encoded);
    hex::encode(digest)
}

fn sanitize_rfc3339(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    // YYYY-MM-DDTHH:MM:SS
    let is_digits = |slice: &[u8]| !slice.is_empty() && slice.iter().all(|b| b.is_ascii_digit());
    if !is_digits(&bytes[0..4])
        || bytes[4] != b'-'
        || !is_digits(&bytes[5..7])
        || bytes[7] != b'-'
        || !is_digits(&bytes[8..10])
        || (bytes[10] != b'T' && bytes[10] != b't' && bytes[10] != b' ')
        || !is_digits(&bytes[11..13])
        || bytes[13] != b':'
        || !is_digits(&bytes[14..16])
        || bytes[16] != b':'
        || !is_digits(&bytes[17..19])
    {
        return None;
    }

    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: u32 = s[11..13].parse().ok()?;
    let minute: u32 = s[14..16].parse().ok()?;
    let second: u32 = s[17..19].parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    let mut rest = &s[19..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let frac_len = after_dot.bytes().take_while(|b| b.is_ascii_digit()).count();
        if frac_len == 0 || frac_len > 9 {
            return None;
        }
        rest = &after_dot[frac_len..];
    }

    if rest == "Z" || rest == "z" {
        return Some(s.to_string());
    }
    let tz = rest.as_bytes();
    if tz.len() == 6
        && (tz[0] == b'+' || tz[0] == b'-')
        && is_digits(&tz[1..3])
        && tz[3] == b':'
        && is_digits(&tz[4..6])
    {
        let tz_h: u32 = rest[1..3].parse().ok()?;
        let tz_m: u32 = rest[4..6].parse().ok()?;
        if tz_h <= 23 && tz_m <= 59 {
            return Some(s.to_string());
        }
    }

    None
}

/// Prometheus 告警轮询器与状态缓存。
pub struct AlertMonitor {
    prometheus_url: String,
    http: reqwest::Client,
    monitor_down: Arc<AtomicBool>,
}

impl AlertMonitor {
    pub fn new(prometheus_url: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            prometheus_url: prometheus_url
                .into()
                .trim()
                .trim_end_matches('/')
                .to_string(),
            http,
            monitor_down: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 监控本身是否处于不可达/异常状态。
    pub fn is_monitor_down(&self) -> bool {
        self.monitor_down.load(Ordering::Relaxed)
    }

    /// 显式设置监控不可用标记（供测试或故障注入）。
    pub fn set_monitor_down(&self, down: bool) {
        self.monitor_down.store(down, Ordering::Relaxed);
    }

    /// 请求一次 Prometheus `/api/v1/alerts` 并同步数据库状态。
    /// 若 Prometheus 不可达或响应非法，不改动数据库并置 `monitor_down = true`。
    pub async fn poll_once(&self, pool: &PgPool) -> Result<PollStats, String> {
        let url = format!("{}/api/v1/alerts", self.prometheus_url);
        let resp = match self.http.get(&url).send().await {
            Ok(r) => r,
            Err(err) => {
                self.monitor_down.store(true, Ordering::Relaxed);
                return Err(format!("请求 Prometheus 告警接口失败: {err}"));
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            self.monitor_down.store(true, Ordering::Relaxed);
            return Err(format!("Prometheus 返回非成功状态码: {status}"));
        }

        let body: PromAlertsEnvelope = match resp.json().await {
            Ok(v) => v,
            Err(err) => {
                self.monitor_down.store(true, Ordering::Relaxed);
                return Err(format!("解析 Prometheus 告警响应失败: {err}"));
            }
        };

        if body.status != "success" {
            self.monitor_down.store(true, Ordering::Relaxed);
            return Err(format!("Prometheus 响应状态异常: {}", body.status));
        }

        let Some(data) = body.data else {
            self.monitor_down.store(true, Ordering::Relaxed);
            return Err("Prometheus 响应缺少 data 字段".into());
        };

        let mut firing_map: BTreeMap<String, FiringAlert> = BTreeMap::new();
        for item in data.alerts {
            if !item.state.eq_ignore_ascii_case("firing") {
                continue;
            }
            let alertname = item
                .labels
                .get("alertname")
                .cloned()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "unknown".to_string());
            let severity = item
                .labels
                .get("severity")
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "warning".to_string());
            let summary = item
                .annotations
                .get("summary")
                .cloned()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| alertname.clone());
            let fingerprint = compute_fingerprint(&alertname, &item.labels);
            let labels_json = serde_json::to_value(&item.labels).unwrap_or_else(|_| json!({}));
            let active_at = sanitize_rfc3339(item.active_at.as_deref());

            firing_map.insert(
                fingerprint.clone(),
                FiringAlert {
                    fingerprint,
                    alertname,
                    severity,
                    summary,
                    labels_json,
                    value: item.value,
                    active_at,
                },
            );
        }

        let firing_list: Vec<FiringAlert> = firing_map.into_values().collect();
        let active_fps: Vec<String> = firing_list.iter().map(|a| a.fingerprint.clone()).collect();

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| format!("开启告警同步事务失败: {e}"))?;

        for alert in &firing_list {
            sqlx::query(
                "INSERT INTO alert_events \
                 (fingerprint, alertname, severity, summary, labels, value, started_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, COALESCE($7::timestamptz, now())) \
                 ON CONFLICT (fingerprint) WHERE resolved_at IS NULL \
                 DO UPDATE SET \
                     alertname = EXCLUDED.alertname, \
                     severity = EXCLUDED.severity, \
                     summary = EXCLUDED.summary, \
                     labels = EXCLUDED.labels, \
                     value = EXCLUDED.value",
            )
            .bind(&alert.fingerprint)
            .bind(&alert.alertname)
            .bind(&alert.severity)
            .bind(&alert.summary)
            .bind(&alert.labels_json)
            .bind(&alert.value)
            .bind(alert.active_at.as_deref())
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("写入 firing 告警失败: {e}"))?;
        }

        let resolved = sqlx::query(
            "UPDATE alert_events \
             SET resolved_at = now() \
             WHERE resolved_at IS NULL \
               AND NOT (fingerprint = ANY($1))",
        )
        .bind(&active_fps)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("更新恢复告警时间失败: {e}"))?
        .rows_affected();

        let pruned = sqlx::query(
            "DELETE FROM alert_events \
             WHERE resolved_at IS NOT NULL \
               AND resolved_at < now() - interval '30 days'",
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("清理过期告警历史失败: {e}"))?
        .rows_affected();

        tx.commit()
            .await
            .map_err(|e| format!("提交告警同步事务失败: {e}"))?;

        self.monitor_down.store(false, Ordering::Relaxed);

        Ok(PollStats {
            firing: firing_list.len(),
            resolved,
            pruned,
        })
    }
}

/// `GET /api/alerts`：返回当前触发告警、最近 7 天已恢复历史及监控连通状态。
pub async fn list_alerts(State(state): State<AppState>) -> Response {
    let active_sql = format!(
        "SELECT {ALERT_SELECT_COLS} FROM alert_events \
         WHERE resolved_at IS NULL \
         ORDER BY CASE severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END ASC, \
                  started_at DESC, id DESC"
    );
    let history_sql = format!(
        "SELECT {ALERT_SELECT_COLS} FROM alert_events \
         WHERE resolved_at IS NOT NULL \
           AND resolved_at >= now() - interval '7 days' \
         ORDER BY resolved_at DESC, id DESC"
    );

    let active = match sqlx::query_as::<_, AlertEventDto>(&active_sql)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::error!(error = %err, "查询活动告警失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询告警失败" })),
            )
                .into_response();
        }
    };

    let history = match sqlx::query_as::<_, AlertEventDto>(&history_sql)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => rows,
        Err(err) => {
            tracing::error!(error = %err, "查询 7 天告警历史失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询告警历史失败" })),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        Json(AlertsResponse {
            active,
            history,
            monitor_down: state.alerts.is_monitor_down(),
        }),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_deterministic_across_label_insertion_order() {
        let mut a = BTreeMap::new();
        a.insert("severity".into(), "critical".into());
        a.insert("job".into(), "sim".into());
        a.insert("instance".into(), "sim-server:9100".into());

        let mut b = BTreeMap::new();
        b.insert("instance".into(), "sim-server:9100".into());
        b.insert("severity".into(), "critical".into());
        b.insert("job".into(), "sim".into());

        assert_eq!(
            compute_fingerprint("GameDown", &a),
            compute_fingerprint("GameDown", &b)
        );
        assert_ne!(
            compute_fingerprint("GameDown", &a),
            compute_fingerprint("High5xx", &a)
        );
    }

    #[test]
    fn sanitize_rfc3339_accepts_valid_and_rejects_invalid() {
        assert_eq!(
            sanitize_rfc3339(Some("2026-11-29T10:15:30.123456Z")).as_deref(),
            Some("2026-11-29T10:15:30.123456Z")
        );
        assert_eq!(
            sanitize_rfc3339(Some("2026-11-29T17:15:30+07:00")).as_deref(),
            Some("2026-11-29T17:15:30+07:00")
        );
        assert!(sanitize_rfc3339(Some("not-a-timestamp")).is_none());
        assert!(sanitize_rfc3339(Some("")).is_none());
        assert!(sanitize_rfc3339(None).is_none());
    }
}

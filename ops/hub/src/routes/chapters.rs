//! 关卡（章节）漏斗与卡关分布统计接口：`GET /api/games/{game_id}/chapters`。

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Row};

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::sync::load_manifest;

const DEFAULT_RANGE_DAYS: i64 = 30;
const DEFAULT_STUCK_DAYS: i32 = 3;
const MIN_STUCK_DAYS: i32 = 1;
const MAX_STUCK_DAYS: i32 = 365;
const MS_PER_DAY: i64 = 86_400_000;

/// `GET /api/games/{game_id}/chapters` 查询参数。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub stuck_days: Option<i32>,
}

/// 单个章节的统计结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterStatsItem {
    pub n: i32,
    pub title: String,
    pub current_players: i64,
    pub reached_runs: i64,
    pub pass_rate: Option<f64>,
    pub avg_nights_to_pass: Option<f64>,
    pub median_nights_to_pass: Option<f64>,
    pub stuck_players: i64,
    pub bankrupt_runs: i64,
}

/// `GET /api/games/{game_id}/chapters` 响应体。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersResponse {
    pub from: i64,
    pub to: i64,
    pub stuck_days: i32,
    pub total_runs: i64,
    pub total_players: i64,
    pub chapters: Vec<ChapterStatsItem>,
}

struct ChapterStatsRow {
    n: i32,
    current_players: i64,
    reached_runs: i64,
    reached_next_runs: i64,
    avg_nights_to_pass: Option<f64>,
    median_nights_to_pass: Option<f64>,
    stuck_players: i64,
    bankrupt_runs: i64,
    total_runs: i64,
    total_players: i64,
}

impl<'r> FromRow<'r, PgRow> for ChapterStatsRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            n: row.try_get("n")?,
            current_players: row.try_get("current_players")?,
            reached_runs: row.try_get("reached_runs")?,
            reached_next_runs: row.try_get("reached_next_runs")?,
            avg_nights_to_pass: row.try_get("avg_nights_to_pass")?,
            median_nights_to_pass: row.try_get("median_nights_to_pass")?,
            stuck_players: row.try_get("stuck_players")?,
            bankrupt_runs: row.try_get("bankrupt_runs")?,
            total_runs: row.try_get("total_runs")?,
            total_players: row.try_get("total_players")?,
        })
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("系统时间早于 UNIX 纪元")
        .as_millis() as i64
}

fn is_plain_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}

async fn parse_timestamp_param(
    pool: &PgPool,
    raw: Option<&str>,
    is_end: bool,
) -> Result<Option<i64>, String> {
    let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if let Ok(ms) = text.parse::<i64>() {
        return Ok(Some(ms));
    }
    let normalized = if is_plain_date(text) {
        if is_end {
            format!("{text}T23:59:59.999Z")
        } else {
            format!("{text}T00:00:00Z")
        }
    } else {
        text.to_string()
    };
    let parsed: i64 =
        sqlx::query_scalar("SELECT round(extract(epoch from $1::timestamptz) * 1000)::bigint")
            .bind(&normalized)
            .fetch_one(pool)
            .await
            .map_err(|_| format!("时间参数格式非法: {text}"))?;
    Ok(Some(parsed))
}

const CHAPTERS_STATS_SQL: &str = r#"
WITH ordered_events AS (
    SELECT
        player_id,
        source_id,
        kind,
        at,
        CASE
            WHEN jsonb_typeof(data -> 'ch') = 'number'
                 AND (data ->> 'ch') ~ '^[0-9]+$'
            THEN (data ->> 'ch')::int
            ELSE NULL
        END AS ch,
        (
            kind = 'night_settled'
            AND jsonb_typeof(data -> 'bankrupt') = 'boolean'
            AND (data ->> 'bankrupt')::boolean = true
        ) AS is_bankrupt
    FROM game_events
    WHERE game = $1
),
tagged_runs AS (
    SELECT
        player_id,
        source_id,
        kind,
        at,
        ch,
        is_bankrupt,
        SUM(CASE WHEN kind IN ('run_started', 'run_reset') THEN 1 ELSE 0 END)
            OVER (PARTITION BY player_id ORDER BY at ASC, source_id ASC) AS run_seq
    FROM ordered_events
),
run_summary AS (
    SELECT
        player_id,
        run_seq,
        MIN(at) AS started_at,
        MAX(at) AS last_event_at,
        MAX(ch) AS max_ch,
        (ARRAY_AGG(ch ORDER BY at DESC, source_id DESC) FILTER (WHERE ch IS NOT NULL))[1] AS last_ch
    FROM tagged_runs
    GROUP BY player_id, run_seq
),
latest_player_runs AS (
    SELECT DISTINCT ON (player_id)
        player_id,
        run_seq,
        last_ch,
        last_event_at
    FROM run_summary
    ORDER BY player_id, run_seq DESC, last_event_at DESC
),
cohort_runs AS (
    SELECT player_id, run_seq, max_ch
    FROM run_summary
    WHERE started_at >= to_timestamp($2::double precision / 1000.0)
      AND started_at <= to_timestamp($3::double precision / 1000.0)
),
cohort_events AS (
    SELECT t.player_id, t.run_seq, t.kind, t.ch, t.is_bankrupt, c.max_ch
    FROM tagged_runs t
    INNER JOIN cohort_runs c
        ON t.player_id = c.player_id AND t.run_seq = c.run_seq
),
all_chapters AS (
    SELECT DISTINCT ch AS n FROM tagged_runs WHERE ch IS NOT NULL
    UNION
    SELECT UNNEST($5::int[]) AS n
),
current_stats AS (
    SELECT
        last_ch AS n,
        COUNT(*)::bigint AS current_players,
        COUNT(*) FILTER (WHERE last_event_at < now() - make_interval(days => $4))::bigint AS stuck_players
    FROM latest_player_runs
    WHERE last_ch IS NOT NULL
    GROUP BY last_ch
),
reached_stats AS (
    SELECT
        ac.n,
        COUNT(c.player_id)::bigint AS reached_runs,
        COUNT(*) FILTER (WHERE c.max_ch >= ac.n + 1)::bigint AS reached_next_runs
    FROM all_chapters ac
    LEFT JOIN cohort_runs c ON c.max_ch >= ac.n
    GROUP BY ac.n
),
passed_run_nights AS (
    SELECT
        player_id,
        run_seq,
        ch AS n,
        COUNT(*) FILTER (WHERE kind = 'night_settled')::double precision AS nights_count,
        BOOL_OR(kind = 'chapter_completed') AS has_completed,
        MAX(max_ch) AS run_max_ch
    FROM cohort_events
    WHERE ch IS NOT NULL
    GROUP BY player_id, run_seq, ch
),
nights_stats AS (
    SELECT
        n,
        AVG(nights_count)::double precision AS avg_nights_to_pass,
        PERCENTILE_CONT(0.5) WITHIN GROUP (ORDER BY nights_count)::double precision AS median_nights_to_pass
    FROM passed_run_nights
    WHERE (has_completed OR run_max_ch > n) AND nights_count > 0
    GROUP BY n
),
bankrupt_stats AS (
    SELECT
        ch AS n,
        COUNT(DISTINCT (player_id, run_seq))::bigint AS bankrupt_runs
    FROM cohort_events
    WHERE is_bankrupt AND ch IS NOT NULL
    GROUP BY ch
),
totals AS (
    SELECT
        (SELECT COUNT(*)::bigint FROM cohort_runs) AS total_runs,
        (SELECT COUNT(*)::bigint FROM latest_player_runs WHERE last_ch IS NOT NULL) AS total_players
)
SELECT
    ac.n,
    COALESCE(cs.current_players, 0)::bigint AS current_players,
    COALESCE(rs.reached_runs, 0)::bigint AS reached_runs,
    COALESCE(rs.reached_next_runs, 0)::bigint AS reached_next_runs,
    ns.avg_nights_to_pass,
    ns.median_nights_to_pass,
    COALESCE(cs.stuck_players, 0)::bigint AS stuck_players,
    COALESCE(bs.bankrupt_runs, 0)::bigint AS bankrupt_runs,
    tot.total_runs,
    tot.total_players
FROM all_chapters ac
CROSS JOIN totals tot
LEFT JOIN current_stats cs ON cs.n = ac.n
LEFT JOIN reached_stats rs ON rs.n = ac.n
LEFT JOIN nights_stats ns ON ns.n = ac.n
LEFT JOIN bankrupt_stats bs ON bs.n = ac.n
ORDER BY ac.n ASC
"#;

/// `GET /api/games/{game_id}/chapters?from=&to=&stuckDays=`：返回每章人数、漏斗、晚数、卡关与破产分布。
pub async fn get_chapters(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game_id): Path<String>,
    Query(query): Query<ChaptersQuery>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("未注册的游戏: {game_id}") })),
        )
            .into_response();
    }

    let stuck_days = query.stuck_days.unwrap_or(DEFAULT_STUCK_DAYS);
    if !(MIN_STUCK_DAYS..=MAX_STUCK_DAYS).contains(&stuck_days) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": format!("stuckDays 须在 {MIN_STUCK_DAYS} 到 {MAX_STUCK_DAYS} 之间")
            })),
        )
            .into_response();
    }

    let default_to = now_ms();
    let to_ms = match parse_timestamp_param(&state.pool, query.to.as_deref(), true).await {
        Ok(Some(v)) => v,
        Ok(None) => default_to,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response();
        }
    };
    let from_ms = match parse_timestamp_param(&state.pool, query.from.as_deref(), false).await {
        Ok(Some(v)) => v,
        Ok(None) => to_ms - DEFAULT_RANGE_DAYS * MS_PER_DAY,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response();
        }
    };

    if from_ms > to_ms {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "开始时间 from 不能晚于结束时间 to" })),
        )
            .into_response();
    }

    let mut manifest_titles: BTreeMap<i32, String> = BTreeMap::new();
    match load_manifest(&state.gm, &state.manifest_cache, &game_id).await {
        Ok(manifest) => {
            for ch in manifest.chapters {
                if let Ok(n) = i32::try_from(ch.n) {
                    let trimmed = ch.title.trim();
                    if !trimmed.is_empty() {
                        manifest_titles.insert(n, trimmed.to_string());
                    } else {
                        manifest_titles
                            .entry(n)
                            .or_insert_with(|| format!("第 {n} 章"));
                    }
                }
            }
        }
        Err(err) => {
            tracing::warn!(
                game = %game_id,
                error = %err,
                "拉取清单章节标题失败，降级使用默认章节名"
            );
        }
    }

    let manifest_chapter_nums: Vec<i32> = manifest_titles.keys().copied().collect();

    let rows = match sqlx::query_as::<_, ChapterStatsRow>(CHAPTERS_STATS_SQL)
        .bind(&game_id)
        .bind(from_ms)
        .bind(to_ms)
        .bind(stuck_days)
        .bind(&manifest_chapter_nums)
        .fetch_all(&state.pool)
        .await
    {
        Ok(r) => r,
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "查询章节统计失败");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询章节统计失败" })),
            )
                .into_response();
        }
    };

    let total_runs = rows.first().map(|r| r.total_runs).unwrap_or(0);
    let total_players = rows.first().map(|r| r.total_players).unwrap_or(0);
    let max_chapter_n = rows.iter().map(|r| r.n).max().unwrap_or(0);

    let chapters = rows
        .into_iter()
        .map(|row| {
            let pass_rate =
                if row.reached_runs > 0 && (row.n < max_chapter_n || row.reached_next_runs > 0) {
                    Some(row.reached_next_runs as f64 / row.reached_runs as f64)
                } else {
                    None
                };
            let title = manifest_titles
                .get(&row.n)
                .cloned()
                .unwrap_or_else(|| format!("第 {} 章", row.n));
            ChapterStatsItem {
                n: row.n,
                title,
                current_players: row.current_players,
                reached_runs: row.reached_runs,
                pass_rate,
                avg_nights_to_pass: row.avg_nights_to_pass,
                median_nights_to_pass: row.median_nights_to_pass,
                stuck_players: row.stuck_players,
                bankrupt_runs: row.bankrupt_runs,
            }
        })
        .collect();

    (
        StatusCode::OK,
        Json(ChaptersResponse {
            from: from_ms,
            to: to_ms,
            stuck_days,
            total_runs,
            total_players,
            chapters,
        }),
    )
        .into_response()
}

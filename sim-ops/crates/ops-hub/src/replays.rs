//! 哈希不一致排查队列、手动回放任务发起与回放结果分页查询接口。

use std::path::PathBuf;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgRow;
use sqlx::{FromRow, Postgres, QueryBuilder, Row};

use ops_protocol::{GmError, NightRecord};

use crate::app::AppState;
use crate::audit::{self, LocalAuditParams};
use crate::auth::AuthAdmin;
use crate::gm::GmCallError;

const VALID_CONCLUSIONS: [&str; 4] = ["open", "code_bug", "client_env", "compensated"];
const DEFAULT_LINES_LIMIT: usize = 100;
const MAX_LINES_LIMIT: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvestigationItem {
    pub id: i64,
    pub game: String,
    pub night_id: i64,
    pub player_id: i64,
    pub sim_version: i32,
    pub job_id: Option<i64>,
    pub job_status: Option<String>,
    pub job_error: Option<String>,
    pub config_inferred: bool,
    pub build_sha: Option<String>,
    pub config_hash: Option<String>,
    pub divergence: Option<Value>,
    pub conclusion: String,
    pub link: Option<String>,
    pub note: Option<String>,
    pub audit_id: Option<i64>,
    pub created_at: i64,
}

impl<'r> FromRow<'r, PgRow> for InvestigationItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            game: row.try_get("game")?,
            night_id: row.try_get("night_id")?,
            player_id: row.try_get("player_id")?,
            sim_version: row.try_get("sim_version")?,
            job_id: row.try_get("job_id")?,
            job_status: row.try_get("job_status")?,
            job_error: row.try_get("job_error")?,
            config_inferred: row.try_get("config_inferred")?,
            build_sha: row.try_get("build_sha")?,
            config_hash: row.try_get("config_hash")?,
            divergence: row.try_get("divergence")?,
            conclusion: row.try_get("conclusion")?,
            link: row.try_get("link")?,
            note: row.try_get("note")?,
            audit_id: row.try_get("audit_id")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct InvestigationFilter {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInvestigationBody {
    pub conclusion: String,
    pub link: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareSideInput {
    pub build_sha: String,
    pub config_hash: Option<String>,
    pub config_text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReplayRequest {
    pub kind: String,
    pub night_id: Option<i64>,
    pub night: Option<NightRecord>,
    pub build_sha: Option<String>,
    pub config_hash: Option<String>,
    pub night_ids: Option<Vec<i64>>,
    pub nights: Option<Vec<NightRecord>>,
    pub a: Option<CompareSideInput>,
    pub b: Option<CompareSideInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayJobDetail {
    pub id: i64,
    pub game: String,
    pub kind: String,
    pub status: String,
    pub summary: Option<Value>,
    pub error: Option<String>,
    pub result_path: Option<String>,
    pub config_inferred: bool,
    pub night_id: Option<i64>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

impl<'r> FromRow<'r, PgRow> for ReplayJobDetail {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            game: row.try_get("game")?,
            kind: row.try_get("kind")?,
            status: row.try_get("status")?,
            summary: row.try_get("summary")?,
            error: row.try_get("error")?,
            result_path: row.try_get("result_path")?,
            config_inferred: row.try_get("config_inferred")?,
            night_id: row.try_get("night_id")?,
            created_at: row.try_get("created_at")?,
            started_at: row.try_get("started_at")?,
            finished_at: row.try_get("finished_at")?,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct ReplayLinesQuery {
    pub from: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayLinesResponse {
    pub total: usize,
    pub from: usize,
    pub limit: usize,
    pub lines: Vec<Value>,
}

const SELECT_INVESTIGATION_SQL: &str = "\
SELECT i.id, i.game, i.night_id, i.player_id, i.sim_version, i.job_id, \
       j.status AS job_status, \
       j.error AS job_error, \
       COALESCE((j.params->>'configInferred')::boolean, false) AS config_inferred, \
       j.params->>'buildSha' AS build_sha, \
       j.params->>'configHash' AS config_hash, \
       COALESCE(i.divergence, j.summary) AS divergence, \
       i.conclusion, i.link, i.note, i.audit_id, \
       (extract(epoch from i.created_at) * 1000)::bigint AS created_at \
FROM investigations i \
LEFT JOIN replay_jobs j ON j.id = i.job_id";

const SELECT_REPLAY_JOB_COLS: &str = "\
id, game, kind, status, summary, error, result_path, \
COALESCE((params->>'configInferred')::boolean, false) AS config_inferred, \
CASE WHEN jsonb_typeof(params->'night'->'id') = 'number' THEN (params->'night'->>'id')::bigint ELSE NULL END AS night_id, \
(extract(epoch from created_at) * 1000)::bigint AS created_at, \
CASE WHEN started_at IS NOT NULL THEN (extract(epoch from started_at) * 1000)::bigint ELSE NULL END AS started_at, \
CASE WHEN finished_at IS NOT NULL THEN (extract(epoch from finished_at) * 1000)::bigint ELSE NULL END AS finished_at";

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn gm_error_response(err: GmCallError) -> Response {
    match err {
        GmCallError::HttpStatus { status, body } => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            if let Ok(gm_err) = serde_json::from_str::<GmError>(&body) {
                return (
                    code,
                    Json(json!({
                        "code": gm_err.code,
                        "message": gm_err.message,
                        "error": gm_err.message,
                    })),
                )
                    .into_response();
            }
            err_resp(code, format!("GM 返回 HTTP {status}: {body}"))
        }
        GmCallError::UnknownGame(g) => {
            err_resp(StatusCode::NOT_FOUND, format!("未注册的游戏: {g}"))
        }
        other => err_resp(StatusCode::BAD_GATEWAY, other.to_string()),
    }
}

fn clean_opt_text(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// `GET /api/games/{game_id}/investigations?status=`：查询哈希不一致排查队列。
pub async fn list_investigations(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game): Path<String>,
    Query(q): Query<InvestigationFilter>,
) -> Response {
    let status_filter = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(st) = status_filter {
        if !VALID_CONCLUSIONS.contains(&st) {
            return err_resp(StatusCode::BAD_REQUEST, format!("非法排查结论筛选值: {st}"));
        }
    }

    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(SELECT_INVESTIGATION_SQL);
    qb.push(" WHERE i.game = ");
    qb.push_bind(&game);
    if let Some(st) = status_filter {
        qb.push(" AND i.conclusion = ");
        qb.push_bind(st);
    }
    qb.push(" ORDER BY i.created_at DESC, i.id DESC LIMIT 200");

    match qb
        .build_query_as::<InvestigationItem>()
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(game = %game, error = %err, "查询排查队列失败");
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, "查询排查队列失败")
        }
    }
}

/// `PATCH /api/games/{game_id}/investigations/{id}`：更新排查结论、issue 链接与备注，并写入本地审计日志。
pub async fn update_investigation(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game, id)): Path<(String, i64)>,
    Json(body): Json<UpdateInvestigationBody>,
) -> Response {
    let conclusion = body.conclusion.trim().to_string();
    if !VALID_CONCLUSIONS.contains(&conclusion.as_str()) {
        return err_resp(
            StatusCode::BAD_REQUEST,
            format!("非法的排查结论: {conclusion}"),
        );
    }
    let link = clean_opt_text(body.link);
    let note = clean_opt_text(body.note);

    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, "开启排查更新事务失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "数据库事务启动失败");
        }
    };

    let prev = match sqlx::query(
        "SELECT conclusion, link, note FROM investigations WHERE id = $1 AND game = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(&game)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return err_resp(StatusCode::NOT_FOUND, format!("未找到排查记录 #{id}"));
        }
        Err(err) => {
            tracing::error!(error = %err, id, "读取排查记录失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "读取排查记录失败");
        }
    };

    let prev_conclusion: String = prev.try_get("conclusion").unwrap_or_default();
    let prev_link: Option<String> = prev.try_get("link").ok().flatten();
    let prev_note: Option<String> = prev.try_get("note").ok().flatten();

    let before_json = json!({
        "conclusion": prev_conclusion,
        "link": prev_link,
        "note": prev_note,
    });
    let after_json = json!({
        "conclusion": conclusion,
        "link": link,
        "note": note,
    });
    let req_json = json!({
        "conclusion": conclusion,
        "link": link,
        "note": note,
    });

    let target = format!("investigation:{id}");
    let path = format!("/api/games/{game}/investigations/{id}");
    let audit_entry = match audit::record_local_audit_tx(
        &mut tx,
        LocalAuditParams {
            operator: &admin.username,
            game: &game,
            action: "investigation.update",
            target: &target,
            path: &path,
            request: &req_json,
            before: Some(&before_json),
            after: Some(&after_json),
        },
    )
    .await
    {
        Ok(entry) => entry,
        Err(err) => {
            tracing::error!(error = %err, id, "写入排查审计日志失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "写入审计日志失败");
        }
    };

    if let Err(err) = sqlx::query(
        "UPDATE investigations SET conclusion = $1, link = $2, note = $3, audit_id = $4 \
         WHERE id = $5 AND game = $6",
    )
    .bind(&conclusion)
    .bind(&link)
    .bind(&note)
    .bind(audit_entry.id)
    .bind(id)
    .bind(&game)
    .execute(&mut *tx)
    .await
    {
        tracing::error!(error = %err, id, "更新排查结论失败");
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "更新排查记录失败");
    }

    if let Err(err) = tx.commit().await {
        tracing::error!(error = %err, id, "提交排查更新事务失败");
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "提交数据库事务失败");
    }

    let query_sql = format!("{SELECT_INVESTIGATION_SQL} WHERE i.id = $1 AND i.game = $2");
    match sqlx::query_as::<_, InvestigationItem>(&query_sql)
        .bind(id)
        .bind(&game)
        .fetch_one(&state.pool)
        .await
    {
        Ok(item) => Json(item).into_response(),
        Err(err) => {
            tracing::error!(error = %err, id, "回读排查记录失败");
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, "回读排查记录失败")
        }
    }
}

async fn resolve_build_and_config(
    pool: &sqlx::PgPool,
    game: &str,
    requested_build: Option<&str>,
    sim_version: Option<u32>,
    requested_cfg: Option<&str>,
    night_cfg: Option<&str>,
) -> Result<(String, String, bool), (StatusCode, String)> {
    let (build_sha, artifact_cfg) =
        if let Some(sha) = requested_build.map(str::trim).filter(|s| !s.is_empty()) {
            let row = sqlx::query(
                "SELECT build_sha, config_hash FROM artifacts WHERE game = $1 AND build_sha = $2",
            )
            .bind(game)
            .bind(sha)
            .fetch_optional(pool)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("查询归档失败: {e}"),
                )
            })?
            .ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    format!("未找到归档 buildSha: {sha}"),
                )
            })?;
            (
                row.try_get::<String, _>("build_sha").unwrap_or_default(),
                row.try_get::<String, _>("config_hash").unwrap_or_default(),
            )
        } else if let Some(ver) = sim_version {
            let ver_i32 = i32::try_from(ver)
                .map_err(|_| (StatusCode::BAD_REQUEST, format!("非法 simVersion: {ver}")))?;
            let row = sqlx::query(
                "SELECT build_sha, config_hash FROM artifacts \
             WHERE game = $1 AND sim_version = $2 \
             ORDER BY created_at ASC, build_sha ASC LIMIT 1",
            )
            .bind(game)
            .bind(ver_i32)
            .fetch_optional(pool)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("查询版本归档失败: {e}"),
                )
            })?
            .ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    format!("无法精确回放：缺少版本 {ver} 的归档"),
                )
            })?;
            (
                row.try_get::<String, _>("build_sha").unwrap_or_default(),
                row.try_get::<String, _>("config_hash").unwrap_or_default(),
            )
        } else {
            return Err((
                StatusCode::BAD_REQUEST,
                "缺少 buildSha 或 simVersion".to_string(),
            ));
        };

    let candidate_cfg = requested_cfg
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| night_cfg.map(str::trim).filter(|s| !s.is_empty()));

    let (config_hash, config_inferred) = match candidate_cfg {
        Some("embedded") => ("embedded".to_string(), false),
        Some(ch) => {
            let exists = sqlx::query_scalar::<_, i32>(
                "SELECT 1 FROM configs WHERE game = $1 AND config_hash = $2",
            )
            .bind(game)
            .bind(ch)
            .fetch_optional(pool)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("查询配置失败: {e}"),
                )
            })?
            .is_some();
            if exists {
                (ch.to_string(), false)
            } else {
                (artifact_cfg, true)
            }
        }
        None => (artifact_cfg, true),
    };

    Ok((build_sha, config_hash, config_inferred))
}

/// `POST /api/games/{game_id}/replays`：手动发起 `single`、`locate` 或 `compare` 回放任务。
pub async fn create_replay(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game): Path<String>,
    Json(body): Json<CreateReplayRequest>,
) -> Response {
    let kind = body.kind.trim().to_string();
    let params = match kind.as_str() {
        "single" | "locate" => {
            let night = if let Some(n) = body.night {
                n
            } else if let Some(night_id) = body.night_id {
                match state
                    .gm
                    .gm_get::<NightRecord>(
                        &game,
                        &admin.username,
                        &format!("/gm/v1/nights/{night_id}"),
                    )
                    .await
                {
                    Ok(n) => n,
                    Err(err) => return gm_error_response(err),
                }
            } else {
                return err_resp(StatusCode::BAD_REQUEST, "必须提供 nightId 或 night");
            };

            let (build_sha, config_hash, config_inferred) = match resolve_build_and_config(
                &state.pool,
                &game,
                body.build_sha.as_deref(),
                Some(night.sim_version),
                body.config_hash.as_deref(),
                Some(&night.config_hash),
            )
            .await
            {
                Ok(v) => v,
                Err((st, msg)) => return err_resp(st, msg),
            };

            json!({
                "buildSha": build_sha,
                "configHash": config_hash,
                "configInferred": config_inferred,
                "night": night,
            })
        }
        "compare" => {
            let Some(spec_a) = body.a else {
                return err_resp(StatusCode::BAD_REQUEST, "compare 任务缺少 A 组版本配置");
            };
            let Some(spec_b) = body.b else {
                return err_resp(StatusCode::BAD_REQUEST, "compare 任务缺少 B 组版本配置");
            };

            let (a_sha, a_cfg, _) = match resolve_build_and_config(
                &state.pool,
                &game,
                Some(&spec_a.build_sha),
                None,
                spec_a.config_hash.as_deref(),
                None,
            )
            .await
            {
                Ok(v) => v,
                Err((st, msg)) => return err_resp(st, msg),
            };

            let (b_sha, b_cfg, _) = match resolve_build_and_config(
                &state.pool,
                &game,
                Some(&spec_b.build_sha),
                None,
                spec_b.config_hash.as_deref(),
                None,
            )
            .await
            {
                Ok(v) => v,
                Err((st, msg)) => return err_resp(st, msg),
            };

            let nights: Vec<NightRecord> = if let Some(ns) = body.nights {
                if ns.is_empty() {
                    return err_resp(StatusCode::BAD_REQUEST, "nights 不能为空");
                }
                ns
            } else if let Some(ids) = body.night_ids {
                if ids.is_empty() {
                    return err_resp(StatusCode::BAD_REQUEST, "nightIds 不能为空");
                }
                let mut fetched = Vec::with_capacity(ids.len());
                for nid in ids {
                    match state
                        .gm
                        .gm_get::<NightRecord>(
                            &game,
                            &admin.username,
                            &format!("/gm/v1/nights/{nid}"),
                        )
                        .await
                    {
                        Ok(n) => fetched.push(n),
                        Err(err) => return gm_error_response(err),
                    }
                }
                fetched
            } else {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    "compare 任务必须提供 nightIds 或 nights",
                );
            };

            let a_text = clean_opt_text(spec_a.config_text);
            let b_text = clean_opt_text(spec_b.config_text);

            for (label, sha, has_text) in [
                ("A", a_sha.as_str(), a_text.is_some()),
                ("B", b_sha.as_str(), b_text.is_some()),
            ] {
                if has_text {
                    let supports_install: bool = sqlx::query_scalar(
                        "SELECT has_install_config FROM artifacts WHERE game = $1 AND build_sha = $2",
                    )
                    .bind(&game)
                    .bind(sha)
                    .fetch_one(&state.pool)
                    .await
                    .unwrap_or(false);
                    if !supports_install {
                        return err_resp(
                            StatusCode::BAD_REQUEST,
                            format!(
                                "{label} 组归档 {sha} 不支持 install_config，无法注入 configText"
                            ),
                        );
                    }
                }
            }

            let mut a_obj = json!({ "buildSha": a_sha, "configHash": a_cfg });
            if let Some(txt) = a_text {
                a_obj["configText"] = Value::String(txt);
            }
            let mut b_obj = json!({ "buildSha": b_sha, "configHash": b_cfg });
            if let Some(txt) = b_text {
                b_obj["configText"] = Value::String(txt);
            }

            json!({
                "nights": nights,
                "a": a_obj,
                "b": b_obj,
            })
        }
        other => {
            return err_resp(
                StatusCode::BAD_REQUEST,
                format!("不支持的回放类型: {other}"),
            );
        }
    };

    let sql = format!(
        "INSERT INTO replay_jobs (game, kind, params, status) \
         VALUES ($1, $2, $3, 'queued') RETURNING {SELECT_REPLAY_JOB_COLS}"
    );
    match sqlx::query_as::<_, ReplayJobDetail>(&sql)
        .bind(&game)
        .bind(&kind)
        .bind(&params)
        .fetch_one(&state.pool)
        .await
    {
        Ok(job) => (StatusCode::CREATED, Json(job)).into_response(),
        Err(err) => {
            tracing::error!(game = %game, kind = %kind, error = %err, "创建回放任务失败");
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, "创建回放任务失败")
        }
    }
}

/// `GET /api/replays/{id}`：查询回放任务状态与摘要。
pub async fn get_replay(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(id): Path<i64>,
) -> Response {
    let sql = format!("SELECT {SELECT_REPLAY_JOB_COLS} FROM replay_jobs WHERE id = $1");
    match sqlx::query_as::<_, ReplayJobDetail>(&sql)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
    {
        Ok(Some(job)) => Json(job).into_response(),
        Ok(None) => err_resp(StatusCode::NOT_FOUND, format!("未找到回放任务 #{id}")),
        Err(err) => {
            tracing::error!(id, error = %err, "查询回放任务失败");
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, "查询回放任务失败")
        }
    }
}

/// `GET /api/replays/{id}/lines?from=&limit=`：分页读取回放 JSONL 结果文件。
pub async fn get_replay_lines(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(id): Path<i64>,
    Query(q): Query<ReplayLinesQuery>,
) -> Response {
    let row = match sqlx::query("SELECT result_path FROM replay_jobs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return err_resp(StatusCode::NOT_FOUND, format!("未找到回放任务 #{id}")),
        Err(err) => {
            tracing::error!(id, error = %err, "读取回放任务路径失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "读取回放任务失败");
        }
    };

    let from = q.from.unwrap_or(0);
    let limit = q
        .limit
        .unwrap_or(DEFAULT_LINES_LIMIT)
        .clamp(1, MAX_LINES_LIMIT);

    let result_path_opt: Option<String> = row.try_get("result_path").ok().flatten();
    let candidate = match result_path_opt.filter(|s| !s.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => state.replays_dir.join(format!("{id}.jsonl")),
    };

    if !tokio::fs::try_exists(&candidate).await.unwrap_or(false) {
        return Json(ReplayLinesResponse {
            total: 0,
            from,
            limit,
            lines: Vec::new(),
        })
        .into_response();
    }

    let Ok(canon_root) = tokio::fs::canonicalize(&state.replays_dir).await else {
        return err_resp(StatusCode::FORBIDDEN, "回放目录不存在或不可访问");
    };
    let Ok(canon_file) = tokio::fs::canonicalize(&candidate).await else {
        return err_resp(StatusCode::NOT_FOUND, "回放结果文件不存在");
    };
    if !canon_file.starts_with(&canon_root) {
        return err_resp(StatusCode::FORBIDDEN, "拒绝访问回放目录外的文件");
    }

    let content = match tokio::fs::read_to_string(&canon_file).await {
        Ok(c) => c,
        Err(err) => {
            tracing::error!(id, path = %canon_file.display(), error = %err, "读取回放 JSONL 文件失败");
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "读取回放结果文件失败");
        }
    };

    let all_non_empty: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    let total = all_non_empty.len();
    let start = from.min(total);
    let end = start.saturating_add(limit).min(total);

    let mut lines = Vec::with_capacity(end.saturating_sub(start));
    for raw_line in &all_non_empty[start..end] {
        match serde_json::from_str::<Value>(raw_line) {
            Ok(v) => lines.push(v),
            Err(err) => {
                tracing::error!(id, error = %err, "解析回放 JSONL 行失败");
                return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "回放结果文件格式损坏");
            }
        }
    }

    Json(ReplayLinesResponse {
        total,
        from,
        limit,
        lines,
    })
    .into_response()
}

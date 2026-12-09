//! 玩法数值配置读取、校验、影响预估采样与 GitHub 自动开 PR 接口。

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use octocrab::params::repos::Reference;
use octocrab::Octocrab;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgRow;
use sqlx::{FromRow, Row};
use uuid::Uuid;

use ops_protocol::{
    capability, GameplayConfigSpec, NightBrief, NightRecord, PlayerBrief,
    ValidateGameplayConfigRequest, ValidateGameplayConfigResponse,
};

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::gm::GmCallError;
use crate::replays::ReplayJobDetail;
use crate::routes::{build_gm_path_with_query, gm_error_response};

const MAX_IMPACT_SAMPLE_NIGHTS: usize = 2000;
const MAX_PLAYER_NIGHT_PAGES: usize = 20;
const NIGHTS_PAGE_LIMIT: usize = 100;
const LIMITATION_NOTE: &str =
    "只回放已有夜晚的开局，不模拟玩家在新数值下改变选择；合并前仍需在本机跑 scripts/check.sh";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameplayConfigPayload {
    pub repo: String,
    pub path: String,
    pub base_sha: String,
    pub file_sha: String,
    pub text: String,
    pub schema: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactRequest {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigChangeItem {
    pub path: String,
    pub old_value: Value,
    pub new_value: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProposalRequest {
    pub base_sha: String,
    pub file_sha: Option<String>,
    pub text: String,
    pub title: String,
    pub impact_job_id: Option<i64>,
    #[serde(default)]
    pub changes: Vec<ConfigChangeItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetPercentilesSummary {
    pub p10: f64,
    pub p50: f64,
    pub p90: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareImpactSummary {
    pub count: usize,
    #[serde(default)]
    pub failed_count: usize,
    pub hash_differs: usize,
    pub net_a: NetPercentilesSummary,
    pub net_b: NetPercentilesSummary,
    pub bankrupt_a: usize,
    pub bankrupt_b: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigProposalItem {
    pub id: i64,
    pub game: String,
    pub base_sha: String,
    pub branch: String,
    pub pr_url: String,
    pub impact_job_id: Option<i64>,
    pub audit_id: Option<i64>,
    pub created_at: i64,
}

impl<'r> FromRow<'r, PgRow> for ConfigProposalItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            game: row.try_get("game")?,
            base_sha: row.try_get("base_sha")?,
            branch: row.try_get("branch")?,
            pr_url: row.try_get("pr_url")?,
            impact_job_id: row.try_get("impact_job_id")?,
            audit_id: row.try_get("audit_id")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

fn err_resp(status: StatusCode, code: &str, msg: impl Into<String>) -> Response {
    let text = msg.into();
    (
        status,
        Json(json!({
            "code": code,
            "message": text,
            "error": text,
        })),
    )
        .into_response()
}

fn split_owner_repo(repo_full: &str) -> Result<(&str, &str), String> {
    let trimmed = repo_full.trim();
    let mut parts = trimmed.split('/');
    let owner = parts.next().unwrap_or_default().trim();
    let repo = parts.next().unwrap_or_default().trim();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return Err(format!("非法的 GitHub 仓库标识: {repo_full}"));
    }
    Ok((owner, repo))
}

async fn load_gameplay_spec(
    state: &AppState,
    game_id: &str,
    operator: &str,
) -> Result<GameplayConfigSpec, Box<Response>> {
    if !state.config.games.contains_key(game_id) {
        return Err(Box::new(err_resp(
            StatusCode::NOT_FOUND,
            "UNKNOWN_GAME",
            format!("未注册的游戏: {game_id}"),
        )));
    }

    let manifest = if let Some(cached) = state.manifest_cache.get(game_id).await {
        cached
    } else {
        match state.gm.gm_get(game_id, operator, "/gm/v1/manifest").await {
            Ok(m) => {
                state.manifest_cache.insert(game_id.to_string(), m).await;
                state.manifest_cache.get(game_id).await.unwrap()
            }
            Err(err) => return Err(Box::new(gm_error_response(err))),
        }
    };

    if !manifest
        .capabilities
        .iter()
        .any(|c| c == capability::GAMEPLAY_CONFIG_VALIDATE)
    {
        return Err(Box::new(err_resp(
            StatusCode::BAD_REQUEST,
            "CAPABILITY_UNSUPPORTED",
            "该游戏清单未启用 gameplayConfig.validate 能力",
        )));
    }

    manifest.gameplay_config.ok_or_else(|| {
        Box::new(err_resp(
            StatusCode::BAD_REQUEST,
            "MISSING_GAMEPLAY_CONFIG_SPEC",
            "该游戏清单未声明 gameplayConfig 配置位置与 Schema",
        ))
    })
}

fn build_octocrab(state: &AppState) -> Result<Octocrab, Box<Response>> {
    let token = state
        .github_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            Box::new(err_resp(
                StatusCode::SERVICE_UNAVAILABLE,
                "MISSING_GITHUB_TOKEN",
                "未配置环境变量 GITHUB_TOKEN，无法访问 GitHub 仓库",
            ))
        })?;

    Octocrab::builder()
        .base_uri(state.github_api_base.as_str())
        .map_err(|e| {
            Box::new(err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "INVALID_GITHUB_BASE",
                format!("GitHub API 地址配置非法: {e}"),
            ))
        })?
        .personal_token(token.to_string())
        .build()
        .map_err(|e| {
            Box::new(err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "GITHUB_CLIENT_INIT_FAILED",
                format!("初始化 GitHub 客户端失败: {e}"),
            ))
        })
}

/// 通过 GM 遍历最近活跃玩家的夜晚列表，收集最多 `max_nights` 晚已结算的完整夜晚记录。
pub async fn sample_recent_settled_nights(
    gm: &crate::gm::GmClient,
    game_id: &str,
    operator: &str,
    max_nights: usize,
) -> Result<Vec<NightRecord>, GmCallError> {
    if max_nights == 0 {
        return Ok(Vec::new());
    }

    let players_path = build_gm_path_with_query("/gm/v1/players", &[("q", String::new())]);
    let players = gm
        .gm_get::<Vec<PlayerBrief>>(game_id, operator, &players_path)
        .await?;

    let mut sampled_ids = Vec::new();
    let mut seen_ids = HashSet::new();

    'players_loop: for player in players {
        let mut before: Option<i64> = None;
        for _ in 0..MAX_PLAYER_NIGHT_PAGES {
            let mut pairs = vec![("limit", NIGHTS_PAGE_LIMIT.to_string())];
            if let Some(b) = before {
                pairs.push(("before", b.to_string()));
            }
            let nights_path =
                build_gm_path_with_query(&format!("/gm/v1/players/{}/nights", player.id), &pairs);
            let page = gm
                .gm_get::<Vec<NightBrief>>(game_id, operator, &nights_path)
                .await?;
            if page.is_empty() {
                break;
            }

            let page_len = page.len();
            let mut min_id: Option<i64> = None;

            for night in page {
                min_id = Some(match min_id {
                    Some(cur) => cur.min(night.id),
                    None => night.id,
                });
                if night.settled_at.is_some() && seen_ids.insert(night.id) {
                    sampled_ids.push(night.id);
                    if sampled_ids.len() >= max_nights {
                        break 'players_loop;
                    }
                }
            }

            if page_len < NIGHTS_PAGE_LIMIT {
                break;
            }
            match (min_id, before) {
                (Some(m), Some(prev)) if m < prev => before = Some(m),
                (Some(m), None) => before = Some(m),
                _ => break,
            }
        }
    }

    let mut records = Vec::with_capacity(sampled_ids.len());
    for night_id in sampled_ids {
        let rec = gm
            .gm_get::<NightRecord>(game_id, operator, &format!("/gm/v1/nights/{night_id}"))
            .await?;
        records.push(rec);
    }
    Ok(records)
}

/// 将 Unix 秒时间戳转为 UTC `YYYYMMDD`（使用 Howard Hinnant 公历算法）。
fn format_utc_yyyymmdd(epoch_secs: u64) -> String {
    let z = (epoch_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}{m:02}{d:02}")
}

fn current_utc_yyyymmdd() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc_yyyymmdd(secs)
}

/// 生成合法且唯一的 Git 分支名：`ops/config-YYYYMMDD-<短描述>`。
pub fn build_branch_name(title: &str, audit_id: i64, yyyymmdd: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash && matches!(ch, ' ' | '-' | '_' | '.' | '/') {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 24 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        format!("ops/config-{yyyymmdd}-p{audit_id}")
    } else {
        format!("ops/config-{yyyymmdd}-{slug}-{audit_id}")
    }
}

fn format_compact_json(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".to_string())
}

fn escape_md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn format_pct(part: usize, total: usize) -> String {
    if total == 0 {
        return "0.0%".to_string();
    }
    format!("{:.1}%", (part as f64) * 100.0 / (total as f64))
}

fn format_delta(before: f64, after: f64) -> String {
    let diff = after - before;
    if diff >= 0.0 {
        format!("+{diff:.2}")
    } else {
        format!("{diff:.2}")
    }
}

/// 生成包含旧值→新值变更清单、影响预估摘要、审计编号与局限说明的 PR 描述。
pub fn render_pr_body(
    changes: &[ConfigChangeItem],
    impact: Option<&CompareImpactSummary>,
    impact_job_id: Option<i64>,
    audit_id: i64,
    config_hash: Option<&str>,
) -> String {
    let mut out = String::new();

    out.push_str("## 数值变更（旧值 → 新值）\n\n");
    if changes.is_empty() {
        out.push_str("- 无逐项字段差异记录（已提交完整配置原文）。\n");
    } else {
        out.push_str("| 配置路径 | 旧值 | 新值 |\n| --- | --- | --- |\n");
        for ch in changes {
            let path = escape_md_cell(&ch.path);
            let old_s = escape_md_cell(&format_compact_json(&ch.old_value));
            let new_s = escape_md_cell(&format_compact_json(&ch.new_value));
            out.push_str(&format!("| `{path}` | `{old_s}` | `{new_s}` |\n"));
        }
    }

    out.push_str("\n## 影响预估\n\n");
    if let Some(s) = impact {
        let rate_a = format_pct(s.bankrupt_a, s.count);
        let rate_b = format_pct(s.bankrupt_b, s.count);
        out.push_str(&format!("- 对比样本晚数：{} 晚", s.count));
        if s.failed_count > 0 {
            out.push_str(&format!("（失败 {} 晚）", s.failed_count));
        }
        out.push('\n');
        out.push_str(&format!(
            "- 哈希不同的晚数：{} / {}\n",
            s.hash_differs, s.count
        ));
        out.push_str(&format!(
            "- 净收入 p10：{:.2} → {:.2}（{}）\n",
            s.net_a.p10,
            s.net_b.p10,
            format_delta(s.net_a.p10, s.net_b.p10)
        ));
        out.push_str(&format!(
            "- 净收入 p50：{:.2} → {:.2}（{}）\n",
            s.net_a.p50,
            s.net_b.p50,
            format_delta(s.net_a.p50, s.net_b.p50)
        ));
        out.push_str(&format!(
            "- 净收入 p90：{:.2} → {:.2}（{}）\n",
            s.net_a.p90,
            s.net_b.p90,
            format_delta(s.net_a.p90, s.net_b.p90)
        ));
        out.push_str(&format!(
            "- 破产率：{}/{} ({rate_a}) → {}/{} ({rate_b})\n",
            s.bankrupt_a, s.count, s.bankrupt_b, s.count
        ));
    } else {
        out.push_str("- 未附带已完成的影响预估任务。\n");
    }

    out.push_str("\n## 审计与校验\n\n");
    out.push_str(&format!("- 审计编号：#{audit_id}\n"));
    if let Some(jid) = impact_job_id {
        out.push_str(&format!("- 影响预估任务：#{jid}\n"));
    }
    if let Some(h) = config_hash {
        out.push_str(&format!("- 校验配置哈希：`{h}`\n"));
    }

    out.push_str("\n## 局限说明\n\n");
    out.push_str(LIMITATION_NOTE);
    out.push('\n');

    out
}

/// `GET /api/games/{game_id}/gameplay-config`：通过 GitHub API 读取 `main` 上配置文件原文与提交 SHA。
pub async fn get_gameplay_config(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    let spec = match load_gameplay_spec(&state, &game_id, &admin.username).await {
        Ok(s) => s,
        Err(resp) => return *resp,
    };
    let (owner, repo) = match split_owner_repo(&spec.repo) {
        Ok(pair) => pair,
        Err(msg) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_REPO", msg),
    };
    let crab = match build_octocrab(&state) {
        Ok(c) => c,
        Err(resp) => return *resp,
    };

    let git_ref = match crab
        .repos(owner, repo)
        .get_ref(&Reference::Branch("main".to_string()))
        .await
    {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!(repo = %spec.repo, error = %err, "获取 GitHub main 分支引用失败");
            return err_resp(
                StatusCode::BAD_GATEWAY,
                "GITHUB_API_ERROR",
                format!("读取 GitHub main 分支失败: {err}"),
            );
        }
    };

    let base_sha = match git_ref.object {
        octocrab::models::repos::Object::Commit { sha, .. }
        | octocrab::models::repos::Object::Tag { sha, .. } => sha,
        _ => {
            return err_resp(
                StatusCode::BAD_GATEWAY,
                "GITHUB_API_ERROR",
                "GitHub main 分支引用不是有效的提交对象",
            );
        }
    };

    let mut content_items = match crab
        .repos(owner, repo)
        .get_content()
        .path(&spec.path)
        .r#ref(&base_sha)
        .send()
        .await
    {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(repo = %spec.repo, path = %spec.path, error = %err, "读取 GitHub 配置文件失败");
            return err_resp(
                StatusCode::BAD_GATEWAY,
                "GITHUB_API_ERROR",
                format!("读取 GitHub 配置文件失败: {err}"),
            );
        }
    };

    let Some(file) = content_items.take_items().into_iter().next() else {
        return err_resp(
            StatusCode::BAD_GATEWAY,
            "GITHUB_API_ERROR",
            format!("GitHub 返回的 {} 内容为空", spec.path),
        );
    };

    let Some(text) = file.decoded_content() else {
        return err_resp(
            StatusCode::BAD_GATEWAY,
            "GITHUB_API_ERROR",
            format!("无法解码 GitHub 文件 {} 的 Base64 内容", spec.path),
        );
    };

    Json(GameplayConfigPayload {
        repo: spec.repo,
        path: spec.path,
        base_sha,
        file_sha: file.sha,
        text,
        schema: spec.schema,
    })
    .into_response()
}

/// `POST /api/games/{game_id}/gameplay-config/validate`：透传 GM `gameplay-config/validate` 校验。
pub async fn validate_gameplay_config(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
    Json(body): Json<ValidateGameplayConfigRequest>,
) -> Response {
    if let Err(resp) = load_gameplay_spec(&state, &game_id, &admin.username).await {
        return *resp;
    }
    match state
        .gm
        .gm_write::<ValidateGameplayConfigResponse, ValidateGameplayConfigRequest>(
            &game_id,
            &admin.username,
            Uuid::new_v4(),
            "POST",
            "/gm/v1/gameplay-config/validate",
            &body,
        )
        .await
    {
        Ok(resp) => Json(resp).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `POST /api/games/{game_id}/gameplay-config/impact`：采样最近 2000 晚已结算夜晚并创建 compare 回放任务。
pub async fn create_gameplay_config_impact(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
    Json(body): Json<ImpactRequest>,
) -> Response {
    if body.text.trim().is_empty() {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "EMPTY_CONFIG_TEXT",
            "配置原文不能为空",
        );
    }

    if let Err(resp) = load_gameplay_spec(&state, &game_id, &admin.username).await {
        return *resp;
    }

    let latest_art = match sqlx::query(
        "SELECT build_sha, config_hash, has_install_config FROM artifacts \
         WHERE game = $1 ORDER BY created_at DESC, sim_version DESC, build_sha DESC LIMIT 1",
    )
    .bind(&game_id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return err_resp(
                StatusCode::BAD_REQUEST,
                "NO_ARTIFACT",
                "当前游戏尚未登记任何模拟归档，无法运行影响预估",
            );
        }
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "查询最新归档失败");
            return err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DB_ERROR",
                "查询最新归档失败",
            );
        }
    };

    let build_sha: String = latest_art.try_get("build_sha").unwrap_or_default();
    let config_hash: String = latest_art.try_get("config_hash").unwrap_or_default();
    let has_install_config: bool = latest_art.try_get("has_install_config").unwrap_or(false);
    if !has_install_config {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "ARTIFACT_NO_INSTALL_CONFIG",
            format!("最新归档 {build_sha} 不支持 install_config，无法执行配置对比"),
        );
    }

    let nights = match sample_recent_settled_nights(
        &state.gm,
        &game_id,
        &admin.username,
        MAX_IMPACT_SAMPLE_NIGHTS,
    )
    .await
    {
        Ok(list) => list,
        Err(err) => return gm_error_response(err),
    };

    if nights.is_empty() {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "NO_SETTLED_NIGHTS",
            "游戏暂无已结算的夜晚记录，无法进行影响预估",
        );
    }

    let params = json!({
        "nights": nights,
        "a": {
            "buildSha": build_sha,
            "configHash": config_hash,
        },
        "b": {
            "buildSha": build_sha,
            "configHash": config_hash,
            "configText": body.text,
        },
    });

    let sql = "INSERT INTO replay_jobs (game, kind, params, status) \
               VALUES ($1, 'compare', $2, 'queued') \
               RETURNING id, game, kind, status, summary, error, result_path, \
               COALESCE((params->>'configInferred')::boolean, false) AS config_inferred, \
               NULL::bigint AS night_id, \
               (extract(epoch from created_at) * 1000)::bigint AS created_at, \
               NULL::bigint AS started_at, \
               NULL::bigint AS finished_at";

    match sqlx::query_as::<_, ReplayJobDetail>(sql)
        .bind(&game_id)
        .bind(&params)
        .fetch_one(&state.pool)
        .await
    {
        Ok(job) => (StatusCode::CREATED, Json(job)).into_response(),
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "创建影响预估 compare 任务失败");
            err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DB_ERROR",
                "创建影响预估任务失败",
            )
        }
    }
}

/// `POST /api/games/{game_id}/gameplay-config/proposals`：二次校验配置、记录审计并在游戏仓库开 PR。
pub async fn create_gameplay_config_proposal(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
    Json(body): Json<CreateProposalRequest>,
) -> Response {
    let base_sha = body.base_sha.trim().to_string();
    let title = body.title.trim().to_string();
    if base_sha.is_empty() || title.is_empty() || body.text.trim().is_empty() {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "INVALID_PROPOSAL_INPUT",
            "baseSha、title 与配置原文均不能为空",
        );
    }

    let spec = match load_gameplay_spec(&state, &game_id, &admin.username).await {
        Ok(s) => s,
        Err(resp) => return *resp,
    };
    let (owner, repo) = match split_owner_repo(&spec.repo) {
        Ok(pair) => pair,
        Err(msg) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_REPO", msg),
    };

    // 开 PR 前必须再次通过 GM validate；不通过直接返回 400
    let validate_resp = match state
        .gm
        .gm_write::<ValidateGameplayConfigResponse, ValidateGameplayConfigRequest>(
            &game_id,
            &admin.username,
            Uuid::new_v4(),
            "POST",
            "/gm/v1/gameplay-config/validate",
            &ValidateGameplayConfigRequest {
                text: body.text.clone(),
            },
        )
        .await
    {
        Ok(v) => v,
        Err(err) => return gm_error_response(err),
    };

    if !validate_resp.ok {
        let first_err = validate_resp
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "玩法配置校验未通过".to_string());
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "code": "INVALID_GAMEPLAY_CONFIG",
                "message": first_err,
                "error": first_err,
                "errors": validate_resp.errors,
            })),
        )
            .into_response();
    }

    let impact_summary: Option<CompareImpactSummary> = if let Some(job_id) = body.impact_job_id {
        let row = match sqlx::query(
            "SELECT kind, status, summary FROM replay_jobs WHERE id = $1 AND game = $2",
        )
        .bind(job_id)
        .bind(&game_id)
        .fetch_optional(&state.pool)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    "INVALID_IMPACT_JOB",
                    format!("未找到影响预估任务 #{job_id}"),
                );
            }
            Err(err) => {
                tracing::error!(job_id, error = %err, "查询影响预估任务失败");
                return err_resp(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "DB_ERROR",
                    "查询影响预估任务失败",
                );
            }
        };
        let kind: String = row.try_get("kind").unwrap_or_default();
        let st: String = row.try_get("status").unwrap_or_default();
        if kind != "compare" {
            return err_resp(
                StatusCode::BAD_REQUEST,
                "INVALID_IMPACT_JOB",
                "关联的回放任务不是 compare 类型",
            );
        }
        if st != "done" {
            return err_resp(
                StatusCode::BAD_REQUEST,
                "IMPACT_JOB_NOT_DONE",
                format!("影响预估任务 #{job_id} 尚未完成（当前状态：{st}）"),
            );
        }
        let sum_val: Option<Value> = row.try_get("summary").ok().flatten();
        match sum_val {
            Some(v) => match serde_json::from_value::<CompareImpactSummary>(v) {
                Ok(parsed) => Some(parsed),
                Err(err) => {
                    return err_resp(
                        StatusCode::BAD_REQUEST,
                        "INVALID_IMPACT_SUMMARY",
                        format!("影响预估任务 #{job_id} 摘要格式无效: {err}"),
                    );
                }
            },
            None => None,
        }
    } else {
        None
    };

    let crab = match build_octocrab(&state) {
        Ok(c) => c,
        Err(resp) => return *resp,
    };

    // 先写 pending 审计记录，以获取用于 PR 描述和分支后缀的 audit_id
    let request_id = Uuid::new_v4();
    let target = format!("{}:{}", spec.repo, spec.path);
    let gm_path = format!("/api/games/{game_id}/gameplay-config/proposals");
    let req_json = json!({
        "baseSha": base_sha,
        "title": title,
        "impactJobId": body.impact_job_id,
        "changes": body.changes,
        "configHash": validate_resp.hash,
    });
    let before_json = json!({ "baseSha": base_sha });

    let audit_id: i64 = match sqlx::query_scalar(
        "INSERT INTO audit_log \
         (operator, game, action, target, request_id, gm_method, gm_path, request, before, status) \
         VALUES ($1, $2, 'gameplayConfig.propose', $3, $4, 'LOCAL', $5, $6, $7, 'pending') \
         RETURNING id",
    )
    .bind(&admin.username)
    .bind(&game_id)
    .bind(&target)
    .bind(request_id)
    .bind(&gm_path)
    .bind(&req_json)
    .bind(&before_json)
    .fetch_one(&state.pool)
    .await
    {
        Ok(id) => id,
        Err(err) => {
            tracing::error!(error = %err, "写入 gameplayConfig.propose pending 审计失败");
            return err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "AUDIT_ERROR",
                "写入审计日志失败",
            );
        }
    };

    let branch = build_branch_name(&title, audit_id, &current_utc_yyyymmdd());
    let pr_body = render_pr_body(
        &body.changes,
        impact_summary.as_ref(),
        body.impact_job_id,
        audit_id,
        validate_resp.hash.as_deref(),
    );

    let github_result: Result<(String, u64), String> = async {
        crab.repos(owner, repo)
            .create_ref(&Reference::Branch(branch.clone()), &base_sha)
            .await
            .map_err(|e| format!("创建分支 {branch} 失败: {e}"))?;

        let blob_sha = match body
            .file_sha
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(sha) => sha.to_string(),
            None => {
                let mut items = crab
                    .repos(owner, repo)
                    .get_content()
                    .path(&spec.path)
                    .r#ref(&base_sha)
                    .send()
                    .await
                    .map_err(|e| format!("读取原文件 SHA 失败: {e}"))?;
                items
                    .take_items()
                    .into_iter()
                    .next()
                    .map(|f| f.sha)
                    .ok_or_else(|| format!("未找到原文件 {}", spec.path))?
            }
        };

        crab.repos(owner, repo)
            .update_file(&spec.path, &title, body.text.as_bytes(), &blob_sha)
            .branch(&branch)
            .send()
            .await
            .map_err(|e| format!("提交 {} 修改失败: {e}", spec.path))?;

        let pr = crab
            .pulls(owner, repo)
            .create(&title, &branch, "main")
            .body(&pr_body)
            .send()
            .await
            .map_err(|e| format!("创建 GitHub PR 失败: {e}"))?;

        let pr_url = pr
            .html_url
            .map(|u| u.to_string())
            .unwrap_or_else(|| pr.url.clone());
        Ok((pr_url, pr.number))
    }
    .await;

    let (pr_url, pr_number) = match github_result {
        Ok(res) => res,
        Err(err_msg) => {
            let _ = sqlx::query("UPDATE audit_log SET status = 'failed', error = $1 WHERE id = $2")
                .bind(&err_msg)
                .bind(audit_id)
                .execute(&state.pool)
                .await;
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "code": "GITHUB_API_ERROR",
                    "message": err_msg,
                    "error": err_msg,
                    "auditId": audit_id,
                })),
            )
                .into_response();
        }
    };

    let after_json = json!({
        "branch": branch,
        "prUrl": pr_url,
        "prNumber": pr_number,
        "configHash": validate_resp.hash,
        "impactJobId": body.impact_job_id,
    });
    if let Err(err) =
        sqlx::query("UPDATE audit_log SET status = 'ok', after = $1, error = NULL WHERE id = $2")
            .bind(&after_json)
            .bind(audit_id)
            .execute(&state.pool)
            .await
    {
        tracing::error!(audit_id, error = %err, "更新 gameplayConfig.propose 审计状态失败");
    }

    let insert_sql = "INSERT INTO config_proposals \
                      (game, base_sha, branch, pr_url, impact_job_id, audit_id) \
                      VALUES ($1, $2, $3, $4, $5, $6) \
                      RETURNING id, game, base_sha, branch, pr_url, impact_job_id, audit_id, \
                      round(extract(epoch from created_at) * 1000)::bigint AS created_at";

    match sqlx::query_as::<_, ConfigProposalItem>(insert_sql)
        .bind(&game_id)
        .bind(&base_sha)
        .bind(&branch)
        .bind(&pr_url)
        .bind(body.impact_job_id)
        .bind(audit_id)
        .fetch_one(&state.pool)
        .await
    {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "保存 config_proposals 记录失败");
            err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DB_ERROR",
                "PR 已创建但保存提案记录失败",
            )
        }
    }
}

/// `GET /api/games/{game_id}/gameplay-config/proposals`：查询最近提交的玩法数值 PR 记录。
pub async fn list_gameplay_config_proposals(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return err_resp(
            StatusCode::NOT_FOUND,
            "UNKNOWN_GAME",
            format!("未注册的游戏: {game_id}"),
        );
    }

    let sql = "SELECT id, game, base_sha, branch, pr_url, impact_job_id, audit_id, \
               round(extract(epoch from created_at) * 1000)::bigint AS created_at \
               FROM config_proposals WHERE game = $1 \
               ORDER BY created_at DESC, id DESC LIMIT 50";

    match sqlx::query_as::<_, ConfigProposalItem>(sql)
        .bind(&game_id)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(game = %game_id, error = %err, "查询玩法数值 PR 记录失败");
            err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DB_ERROR",
                "查询提案记录失败",
            )
        }
    }
}

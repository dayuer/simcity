//! 发布归档扫描（incoming 目录）、wasm 导出探测与归档/配置列表接口。

use std::path::{Path, PathBuf};

use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Row};

use crate::app::AppState;
use crate::auth::AuthAdmin;

/// 一个归档目录必须有的文件：wasm-bindgen 的 node 胶水和 wasm（`<game>.js`、`<game>_bg.wasm`，
/// 名字由游戏的 crate 名决定）、`install_config(城市, 剧本)` 的两份配置原文、元信息。
fn required_files(game: &str) -> [String; 5] {
    [
        format!("{game}.js"),
        format!("{game}_bg.wasm"),
        "city.jsonc".to_string(),
        format!("{game}.jsonc"),
        "meta.json".to_string(),
    ]
}

/// `meta.json` 归档元信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactMeta {
    pub game: String,
    pub build_sha: String,
    pub sim_version: u32,
    pub config_hash: String,
    pub built_at: String,
}

/// `GET /api/games/{g}/artifacts` 返回项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactItem {
    pub game: String,
    pub build_sha: String,
    pub sim_version: i32,
    pub config_hash: String,
    pub dir: String,
    pub has_install_config: bool,
    pub has_state_hash_now: bool,
    pub created_at: i64,
}

impl<'r> FromRow<'r, PgRow> for ArtifactItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            game: row.try_get("game")?,
            build_sha: row.try_get("build_sha")?,
            sim_version: row.try_get("sim_version")?,
            config_hash: row.try_get("config_hash")?,
            dir: row.try_get("dir")?,
            has_install_config: row.try_get("has_install_config")?,
            has_state_hash_now: row.try_get("has_state_hash_now")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// `GET /api/games/{g}/configs` 返回项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigItem {
    pub game: String,
    pub config_hash: String,
    pub path: String,
}

impl<'r> FromRow<'r, PgRow> for ConfigItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            game: row.try_get("game")?,
            config_hash: row.try_get("config_hash")?,
            path: row.try_get("path")?,
        })
    }
}

/// 单次 incoming 扫描统计结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub registered: usize,
    pub duplicates: usize,
    pub failed: usize,
    pub skipped_not_ready: usize,
}

/// 扫描胶水 `<game>.js` 文本中的标识符，判断是否导出了 `install_config` 与 `state_hash_now`。
pub fn detect_sim_exports(sim_js_text: &str) -> (bool, bool) {
    let mut has_install_config = false;
    let mut has_state_hash_now = false;
    for token in sim_js_text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        match token {
            "install_config" => has_install_config = true,
            "state_hash_now" => has_state_hash_now = true,
            _ => {}
        }
        if has_install_config && has_state_hash_now {
            break;
        }
    }
    (has_install_config, has_state_hash_now)
}

fn is_safe_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment.contains('/')
        && !segment.contains('\\')
        && !segment.contains('\0')
}

async fn read_sorted_subdirs(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut rd = tokio::fs::read_dir(dir)
        .await
        .map_err(|e| format!("读取目录 {} 失败: {e}", dir.display()))?;
    let mut out = Vec::new();
    while let Some(entry) = rd
        .next_entry()
        .await
        .map_err(|e| format!("遍历目录 {} 失败: {e}", dir.display()))?
    {
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        out.push((name, entry.path()));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

async fn mark_failed(entry_path: &Path, entry_name: &str) {
    let Some(parent) = entry_path.parent() else {
        return;
    };
    let failed_path = parent.join(format!("{entry_name}.failed"));
    if tokio::fs::try_exists(&failed_path).await.unwrap_or(false) {
        let _ = tokio::fs::remove_dir_all(&failed_path).await;
    }
    if let Err(err) = tokio::fs::rename(entry_path, &failed_path).await {
        tracing::error!(
            src = %entry_path.display(),
            dst = %failed_path.display(),
            error = %err,
            "将损坏归档目录改名为 .failed 失败"
        );
    }
}

async fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    tokio::fs::create_dir_all(dst).await?;
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((cur_src, cur_dst)) = stack.pop() {
        let mut rd = tokio::fs::read_dir(&cur_src).await?;
        while let Some(entry) = rd.next_entry().await? {
            let file_type = entry.file_type().await?;
            let src_child = entry.path();
            let dst_child = cur_dst.join(entry.file_name());
            if file_type.is_dir() {
                tokio::fs::create_dir_all(&dst_child).await?;
                stack.push((src_child, dst_child));
            } else if file_type.is_file() {
                tokio::fs::copy(&src_child, &dst_child).await?;
            }
        }
    }
    Ok(())
}

async fn try_cleanup_incoming_dir(src: &Path, game: &str, build_sha: &str) {
    match tokio::fs::remove_dir_all(src).await {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            tracing::warn!(
                game = %game,
                build_sha = %build_sha,
                dir = %src.display(),
                error = %err,
                "无法删除已处理的 incoming 源目录，已跳过清理"
            );
        }
    }
}

async fn move_dir(src: &Path, dst: &Path, game: &str, build_sha: &str) -> Result<(), String> {
    match tokio::fs::rename(src, dst).await {
        Ok(()) => Ok(()),
        Err(_rename_err) => {
            if tokio::fs::try_exists(dst).await.unwrap_or(false) {
                return Err(format!("目标归档目录已存在: {}", dst.display()));
            }
            let parent = dst
                .parent()
                .ok_or_else(|| format!("目标归档路径缺少父目录: {}", dst.display()))?;
            let tmp_dst = parent.join(format!(".{build_sha}.{}.tmp", uuid::Uuid::new_v4()));
            if let Err(err) = copy_dir_recursive(src, &tmp_dst).await {
                let _ = tokio::fs::remove_dir_all(&tmp_dst).await;
                return Err(format!("复制归档目录到 {} 失败: {err}", dst.display()));
            }
            if let Err(err) = tokio::fs::rename(&tmp_dst, dst).await {
                let _ = tokio::fs::remove_dir_all(&tmp_dst).await;
                if !tokio::fs::try_exists(dst).await.unwrap_or(false) {
                    return Err(format!("落盘归档目录 {} 失败: {err}", dst.display()));
                }
            }
            // 生产环境 incoming 可能为 root 只读挂载，源目录清理失败仅告警，不阻断入库
            try_cleanup_incoming_dir(src, game, build_sha).await;
            Ok(())
        }
    }
}

struct ValidatedArtifact {
    meta: ArtifactMeta,
    sim_version_i32: i32,
    has_install_config: bool,
    has_state_hash_now: bool,
}

async fn validate_incoming_entry(
    game: &str,
    entry_name: &str,
    entry_path: &Path,
) -> Result<ValidatedArtifact, String> {
    if !is_safe_segment(entry_name) || entry_name == "configs" {
        return Err(format!("非法归档目录名: {entry_name}"));
    }

    for file in required_files(game) {
        let p = entry_path.join(&file);
        let Ok(meta) = tokio::fs::metadata(&p).await else {
            return Err(format!("缺少必需文件 {file}"));
        };
        if !meta.is_file() {
            return Err(format!("{file} 不是普通文件"));
        }
    }

    let meta_bytes = tokio::fs::read(entry_path.join("meta.json"))
        .await
        .map_err(|e| format!("读取 meta.json 失败: {e}"))?;
    let meta: ArtifactMeta =
        serde_json::from_slice(&meta_bytes).map_err(|e| format!("解析 meta.json 失败: {e}"))?;

    if meta.game != game {
        return Err(format!(
            "meta.game ({}) 与目录所属游戏 ({game}) 不一致",
            meta.game
        ));
    }
    if meta.build_sha != entry_name {
        return Err(format!(
            "meta.buildSha ({}) 与目录名 ({entry_name}) 不一致",
            meta.build_sha
        ));
    }
    if !is_safe_segment(&meta.config_hash) {
        return Err(format!("非法的 meta.configHash: {}", meta.config_hash));
    }
    if meta.built_at.trim().is_empty() {
        return Err("meta.builtAt 不能为空".to_string());
    }
    let sim_version_i32 = i32::try_from(meta.sim_version)
        .map_err(|_| format!("meta.simVersion 超出范围: {}", meta.sim_version))?;

    let sim_js_text = tokio::fs::read_to_string(entry_path.join(format!("{game}.js")))
        .await
        .map_err(|e| format!("读取 {game}.js 失败: {e}"))?;
    let (has_install_config, has_state_hash_now) = detect_sim_exports(&sim_js_text);

    Ok(ValidatedArtifact {
        meta,
        sim_version_i32,
        has_install_config,
        has_state_hash_now,
    })
}

async fn write_config_if_absent(
    src_gameplay: &Path,
    configs_dir: &Path,
    config_hash: &str,
) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(configs_dir)
        .await
        .map_err(|e| format!("创建配置目录 {} 失败: {e}", configs_dir.display()))?;
    let dst = configs_dir.join(format!("{config_hash}.jsonc"));
    if !tokio::fs::try_exists(&dst).await.unwrap_or(false) {
        let tmp = configs_dir.join(format!(".{config_hash}.{}.tmp", uuid::Uuid::new_v4()));
        tokio::fs::copy(src_gameplay, &tmp)
            .await
            .map_err(|e| format!("复制配置文件失败: {e}"))?;
        if let Err(err) = tokio::fs::rename(&tmp, &dst).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            if !tokio::fs::try_exists(&dst).await.unwrap_or(false) {
                return Err(format!("落盘配置文件 {} 失败: {err}", dst.display()));
            }
        }
    }
    Ok(dst)
}

enum EntryOutcome {
    Registered,
    Duplicate,
    ValidationFailed,
    SkippedNotReady,
}

async fn process_one_entry(
    pool: &PgPool,
    artifacts_root: &Path,
    game: &str,
    entry_name: &str,
    entry_path: &Path,
) -> Result<EntryOutcome, String> {
    let ready_ok = tokio::fs::metadata(entry_path.join("READY"))
        .await
        .map(|m| m.is_file())
        .unwrap_or(false);
    if !ready_ok {
        return Ok(EntryOutcome::SkippedNotReady);
    }

    let validated = match validate_incoming_entry(game, entry_name, entry_path).await {
        Ok(v) => v,
        Err(reason) => {
            tracing::warn!(
                game = %game,
                build_sha = %entry_name,
                dir = %entry_path.display(),
                reason = %reason,
                "incoming 归档校验失败，已重命名为 .failed"
            );
            mark_failed(entry_path, entry_name).await;
            return Ok(EntryOutcome::ValidationFailed);
        }
    };

    let game_root = artifacts_root.join(game);
    let dest_dir = game_root.join(&validated.meta.build_sha);
    let dest_meta = match tokio::fs::metadata(&dest_dir).await {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("检查目标归档目录 {} 失败: {e}", dest_dir.display())),
    };
    if let Some(ref m) = dest_meta {
        if !m.is_dir() {
            return Err(format!("目标归档路径不是目录: {}", dest_dir.display()));
        }
    }
    let dest_exists = dest_meta.is_some();

    let already_in_db =
        sqlx::query_scalar::<_, i32>("SELECT 1 FROM artifacts WHERE game = $1 AND build_sha = $2")
            .bind(game)
            .bind(&validated.meta.build_sha)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("查询 artifacts 表失败: {e}"))?
            .is_some();

    if already_in_db && dest_exists {
        try_cleanup_incoming_dir(entry_path, game, &validated.meta.build_sha).await;
        return Ok(EntryOutcome::Duplicate);
    }

    tokio::fs::create_dir_all(&game_root)
        .await
        .map_err(|e| format!("创建游戏归档目录 {} 失败: {e}", game_root.display()))?;

    let config_dst = write_config_if_absent(
        &entry_path.join(format!("{game}.jsonc")),
        &game_root.join("configs"),
        &validated.meta.config_hash,
    )
    .await?;

    if dest_exists {
        try_cleanup_incoming_dir(entry_path, game, &validated.meta.build_sha).await;
    } else {
        move_dir(entry_path, &dest_dir, game, &validated.meta.build_sha).await?;
    }

    let dest_dir_str = dest_dir.to_string_lossy().into_owned();
    let config_dst_str = config_dst.to_string_lossy().into_owned();

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("开启归档登记事务失败: {e}"))?;

    sqlx::query(
        "INSERT INTO configs (game, config_hash, path) VALUES ($1, $2, $3) \
         ON CONFLICT (game, config_hash) DO NOTHING",
    )
    .bind(game)
    .bind(&validated.meta.config_hash)
    .bind(&config_dst_str)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("登记 configs 表失败: {e}"))?;

    let inserted = sqlx::query(
        "INSERT INTO artifacts \
         (game, build_sha, sim_version, config_hash, dir, has_install_config, has_state_hash_now) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (game, build_sha) DO NOTHING",
    )
    .bind(game)
    .bind(&validated.meta.build_sha)
    .bind(validated.sim_version_i32)
    .bind(&validated.meta.config_hash)
    .bind(&dest_dir_str)
    .bind(validated.has_install_config)
    .bind(validated.has_state_hash_now)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("登记 artifacts 表失败: {e}"))?;

    tx.commit()
        .await
        .map_err(|e| format!("提交归档登记事务失败: {e}"))?;

    if inserted.rows_affected() == 0 {
        Ok(EntryOutcome::Duplicate)
    } else {
        Ok(EntryOutcome::Registered)
    }
}

/// 扫描 `<artifacts_root>/incoming/<game>/<build_sha>/` 并登记所有已写入 `READY` 的归档。
pub async fn scan_incoming(pool: &PgPool, artifacts_root: &Path) -> Result<ScanReport, String> {
    let incoming_root = artifacts_root.join("incoming");
    if !tokio::fs::try_exists(&incoming_root)
        .await
        .map_err(|e| format!("检查 incoming 目录失败: {e}"))?
    {
        return Ok(ScanReport::default());
    }

    let mut report = ScanReport::default();
    let game_dirs = read_sorted_subdirs(&incoming_root).await?;

    for (game, game_incoming_dir) in game_dirs {
        if !is_safe_segment(&game) || game == "incoming" || game == "configs" {
            tracing::warn!(game = %game, "跳过非法游戏归档目录名");
            continue;
        }

        let entries = match read_sorted_subdirs(&game_incoming_dir).await {
            Ok(list) => list,
            Err(err) => {
                tracing::warn!(game = %game, dir = %game_incoming_dir.display(), error = %err, "读取游戏 incoming 目录失败，已跳过");
                continue;
            }
        };

        for (entry_name, entry_path) in entries {
            if entry_name.ends_with(".failed") {
                continue;
            }

            match process_one_entry(pool, artifacts_root, &game, &entry_name, &entry_path).await {
                Ok(EntryOutcome::Registered) => report.registered += 1,
                Ok(EntryOutcome::Duplicate) => report.duplicates += 1,
                Ok(EntryOutcome::ValidationFailed) => report.failed += 1,
                Ok(EntryOutcome::SkippedNotReady) => report.skipped_not_ready += 1,
                Err(err) => {
                    tracing::warn!(
                        game = %game,
                        build_sha = %entry_name,
                        dir = %entry_path.display(),
                        error = %err,
                        "处理 incoming 归档异常，已隔离跳过"
                    );
                    report.failed += 1;
                }
            }
        }
    }

    Ok(report)
}

/// `GET /api/games/{game_id}/artifacts`：按 `sim_version` 倒序返回游戏归档列表。
pub async fn list_artifacts(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    AxumPath(game): AxumPath<String>,
) -> Response {
    let sql = "SELECT game, build_sha, sim_version, config_hash, dir, \
                      has_install_config, has_state_hash_now, \
                      (extract(epoch from created_at) * 1000)::bigint AS created_at \
               FROM artifacts WHERE game = $1 \
               ORDER BY sim_version DESC, created_at ASC";
    match sqlx::query_as::<_, ArtifactItem>(sql)
        .bind(&game)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(game = %game, error = %err, "查询归档列表失败");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询归档列表失败" })),
            )
                .into_response()
        }
    }
}

/// `GET /api/games/{g}/configs`：返回游戏已归档的配置列表。
pub async fn list_configs(
    State(state): State<AppState>,
    _admin: AuthAdmin,
    AxumPath(game): AxumPath<String>,
) -> Response {
    let sql =
        "SELECT game, config_hash, path FROM configs WHERE game = $1 ORDER BY config_hash ASC";
    match sqlx::query_as::<_, ConfigItem>(sql)
        .bind(&game)
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(game = %game, error = %err, "查询配置归档列表失败");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询配置归档列表失败" })),
            )
                .into_response()
        }
    }
}

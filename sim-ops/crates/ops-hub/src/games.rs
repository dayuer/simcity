//! 已注册游戏同步、列表查询与清单缓存透传。

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Row};
use tokio::sync::RwLock;

use ops_protocol::Manifest;

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::config::GameRuntimeConfig;

/// 清单内存缓存默认 TTL（60 秒）。
pub const MANIFEST_CACHE_TTL: Duration = Duration::from_secs(60);

/// `GET /api/games` 返回项。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameListItem {
    pub id: String,
    pub name: String,
}

impl<'r> FromRow<'r, PgRow> for GameListItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
        })
    }
}

/// 按游戏编号缓存的 GM 清单。
pub struct ManifestCache {
    ttl: Duration,
    entries: RwLock<HashMap<String, (Manifest, Instant)>>,
}

impl ManifestCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: RwLock::new(HashMap::new()),
        }
    }

    pub async fn get(&self, game_id: &str) -> Option<Manifest> {
        let guard = self.entries.read().await;
        let (manifest, fetched_at) = guard.get(game_id)?;
        if fetched_at.elapsed() < self.ttl {
            Some(manifest.clone())
        } else {
            None
        }
    }

    pub async fn insert(&self, game_id: String, manifest: Manifest) {
        let mut guard = self.entries.write().await;
        guard.insert(game_id, (manifest, Instant::now()));
    }
}

impl Default for ManifestCache {
    fn default() -> Self {
        Self::new(MANIFEST_CACHE_TTL)
    }
}

/// 启动时把 `ops-hub.toml` 中的游戏同步到 `games` 表（以配置为准覆盖）。
pub async fn sync_games(
    pool: &PgPool,
    games: &BTreeMap<String, GameRuntimeConfig>,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let ids: Vec<String> = games.keys().cloned().collect();
    if ids.is_empty() {
        sqlx::query("DELETE FROM games").execute(&mut *tx).await?;
    } else {
        sqlx::query("DELETE FROM games WHERE NOT (id = ANY($1))")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
    }

    for game in games.values() {
        sqlx::query(
            "INSERT INTO games (id, name, gm_base_url) VALUES ($1, $2, $3) \
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, gm_base_url = EXCLUDED.gm_base_url",
        )
        .bind(&game.id)
        .bind(&game.name)
        .bind(&game.gm_base_url)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await
}

/// `GET /api/games`：返回已注册游戏列表。
pub async fn list_games(State(state): State<AppState>, _admin: AuthAdmin) -> Response {
    match sqlx::query_as::<_, GameListItem>("SELECT id, name FROM games ORDER BY id ASC")
        .fetch_all(&state.pool)
        .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => {
            tracing::error!(error = %err, "查询游戏列表失败");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "查询游戏列表失败" })),
            )
                .into_response()
        }
    }
}

/// `GET /api/games/{id}/manifest`：透传游戏清单（带 60 秒内存缓存）。
pub async fn get_manifest(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
) -> Response {
    if !state.config.games.contains_key(&game_id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("未注册的游戏: {game_id}") })),
        )
            .into_response();
    }

    if let Some(cached) = state.manifest_cache.get(&game_id).await {
        return Json(cached).into_response();
    }

    match state
        .gm
        .gm_get::<Manifest>(&game_id, &admin.username, "/gm/v1/manifest")
        .await
    {
        Ok(manifest) => {
            state.manifest_cache.insert(game_id, manifest.clone()).await;
            Json(manifest).into_response()
        }
        Err(err) => {
            tracing::warn!(game = %game_id, error = %err, "拉取游戏清单失败");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": err.to_string() })),
            )
                .into_response()
        }
    }
}

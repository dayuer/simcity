//! Axum 路由与应用共享状态组装。

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use governor::DefaultKeyedRateLimiter;
use serde_json::json;
use sqlx::PgPool;

use crate::alerts::{self, AlertMonitor};
use crate::artifacts;
use crate::audit;
use crate::auth;
use crate::config::{self, Config};
use crate::events;
use crate::gameplay_config;
use crate::games::{self, ManifestCache};
use crate::gm::GmClient;
use crate::moderation;
use crate::replays;
use crate::routes;
use crate::static_files;

/// 应用运行期共享状态。
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub login_limiter: Arc<DefaultKeyedRateLimiter<String>>,
    pub gm: Arc<GmClient>,
    pub manifest_cache: Arc<ManifestCache>,
    pub artifacts_dir: PathBuf,
    pub replays_dir: PathBuf,
    pub github_token: Option<String>,
    pub github_api_base: String,
    pub alerts: Arc<AlertMonitor>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> Self {
        let gm = GmClient::new(config.games.clone());
        Self::with_gm_client(pool, config, gm)
    }

    pub fn with_gm_client(pool: PgPool, config: Config, gm: GmClient) -> Self {
        let alerts = Arc::new(AlertMonitor::new(&config.prometheus_url));
        Self {
            pool,
            config: Arc::new(config),
            login_limiter: Arc::new(auth::new_login_limiter()),
            gm: Arc::new(gm),
            manifest_cache: Arc::new(ManifestCache::default()),
            artifacts_dir: config::artifacts_dir_from_env(),
            replays_dir: config::replays_dir_from_env(),
            github_token: config::github_token_from_env(),
            github_api_base: config::github_api_base_from_env(),
            alerts,
        }
    }

    /// 覆盖归档目录路径（供集成测试注入临时目录）。
    pub fn with_artifacts_dir(mut self, dir: PathBuf) -> Self {
        self.artifacts_dir = dir;
        self
    }

    /// 覆盖回放结果目录路径（供集成测试注入临时目录）。
    pub fn with_replays_dir(mut self, dir: PathBuf) -> Self {
        self.replays_dir = dir;
        self
    }

    /// 覆盖 GitHub 访问令牌（供集成测试注入）。
    pub fn with_github_token(mut self, token: impl Into<String>) -> Self {
        let trimmed = token.into().trim().to_string();
        self.github_token = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        self
    }

    /// 覆盖 GitHub API 基础地址（供 wiremock 集成测试注入）。
    pub fn with_github_api_base(mut self, base: impl Into<String>) -> Self {
        self.github_api_base = base.into().trim().trim_end_matches('/').to_string();
        self
    }
}

/// `GET /api/health`：探测数据库连接。
async fn health(State(state): State<AppState>) -> Response {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(err) => {
            tracing::error!(error = %err, "健康检查查库失败");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "ok": false })),
            )
                .into_response()
        }
    }
}

/// 组装完整 HTTP 路由；除 `/api/health`、`/api/login`、`/api/logout` 外，其余 `/api/*` 一律要求会话。
pub fn build_router(state: AppState) -> Router {
    let protected_api = Router::new()
        .route("/me", get(auth::me))
        .route("/alerts", get(alerts::list_alerts))
        .route("/games", get(games::list_games))
        .route("/games/{game_id}/manifest", get(games::get_manifest))
        .route(
            "/games/{game_id}/events/status",
            get(events::get_events_status),
        )
        .route(
            "/games/{game_id}/chapters",
            get(routes::chapters::get_chapters),
        )
        .route("/games/{game_id}/online", get(routes::online::get_online))
        .route("/games/{game_id}/artifacts", get(artifacts::list_artifacts))
        .route("/games/{game_id}/configs", get(artifacts::list_configs))
        .route(
            "/games/{game_id}/investigations",
            get(replays::list_investigations),
        )
        .route(
            "/games/{game_id}/investigations/{id}",
            patch(replays::update_investigation),
        )
        .route("/games/{game_id}/replays", post(replays::create_replay))
        .route("/replays/{id}", get(replays::get_replay))
        .route("/replays/{id}/lines", get(replays::get_replay_lines))
        .route(
            "/games/{game_id}/players",
            get(routes::players::search_players),
        )
        .route(
            "/games/{game_id}/players/{player_id}",
            get(routes::players::get_player),
        )
        .route(
            "/games/{game_id}/players/{player_id}/nights",
            get(routes::players::list_player_nights),
        )
        .route(
            "/games/{game_id}/nights/{night_id}",
            get(routes::players::get_night),
        )
        .route(
            "/games/{game_id}/players/{player_id}/commands",
            get(routes::players::list_player_commands),
        )
        .route(
            "/games/{game_id}/players/{player_id}/ban",
            post(routes::player_actions::ban_player),
        )
        .route(
            "/games/{game_id}/players/{player_id}/unban",
            post(routes::player_actions::unban_player),
        )
        .route(
            "/games/{game_id}/players/{player_id}/rename",
            post(routes::player_actions::rename_player),
        )
        .route(
            "/games/{game_id}/players/{player_id}/restore/preview",
            post(routes::restore::preview_restore),
        )
        .route(
            "/games/{game_id}/players/{player_id}/restore",
            post(routes::restore::execute_restore),
        )
        .route("/grant-caps", get(routes::grants::get_grant_caps))
        .route(
            "/games/{game_id}/grants",
            post(routes::grants::create_grants),
        )
        .route("/confirm-words", get(routes::ops_config::get_confirm_words))
        .route(
            "/games/{game_id}/ops-config",
            get(routes::ops_config::get_ops_config),
        )
        .route(
            "/games/{game_id}/ops-config/{key}",
            put(routes::ops_config::put_ops_config),
        )
        .route(
            "/games/{game_id}/moderation",
            get(moderation::list_moderation),
        )
        .route(
            "/games/{game_id}/moderation/{id}/approve",
            post(moderation::approve_moderation),
        )
        .route(
            "/games/{game_id}/moderation/{id}/resolve",
            post(moderation::resolve_moderation),
        )
        .route(
            "/games/{game_id}/gameplay-config",
            get(gameplay_config::get_gameplay_config),
        )
        .route(
            "/games/{game_id}/gameplay-config/validate",
            post(gameplay_config::validate_gameplay_config),
        )
        .route(
            "/games/{game_id}/gameplay-config/impact",
            post(gameplay_config::create_gameplay_config_impact),
        )
        .route(
            "/games/{game_id}/gameplay-config/proposals",
            get(gameplay_config::list_gameplay_config_proposals)
                .post(gameplay_config::create_gameplay_config_proposal),
        )
        .route("/audit", get(audit::list_audit))
        .route("/audit/{id}/retry", post(audit::retry_audit))
        .fallback(|| async {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "接口不存在" })),
            )
        })
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ))
        .with_state(state.clone());

    let api = Router::new()
        .route("/health", get(health))
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .fallback_service(protected_api);

    let static_dir = state.config.static_dir.clone();
    let mut router = Router::new().nest("/api", api).with_state(state);
    if let Some(dir) = static_dir {
        router = router.fallback(move |uri: Uri| {
            let root = dir.clone();
            async move { static_files::serve(&root, uri).await }
        });
    }
    router.layer(middleware::from_fn(auth::security_headers))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::net::SocketAddr;

    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn api_fallback_stays_401_even_with_static_dir() {
        let dir = std::env::temp_dir().join(format!("ops-app-static-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("index.html"), b"<html>ops-web</html>")
            .await
            .unwrap();

        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://postgres@127.0.0.1:5432/postgres")
            .unwrap();
        let cfg = Config {
            database_url: "postgres://postgres@127.0.0.1:5432/postgres".into(),
            listen: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
            static_dir: Some(dir.clone()),
            prometheus_url: config::DEFAULT_PROMETHEUS_URL.to_string(),
            grant_caps: BTreeMap::new(),
            confirm_words: BTreeMap::new(),
            games: BTreeMap::new(),
        };
        let app = build_router(AppState::new(pool, cfg));

        let api_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/unknown")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(api_resp.status(), StatusCode::UNAUTHORIZED);

        let spa_resp = app
            .oneshot(
                Request::builder()
                    .uri("/audit")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spa_resp.status(), StatusCode::OK);
        let body = spa_resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"<html>ops-web</html>");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

//! 路由表和共享状态。这里是组装点：底座路由 + 每个剧本专有的路由 merge 上来。

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use sqlx::postgres::PgPool;

use crate::base::config::Config;
use crate::base::engine::GameImpl;
use crate::base::error::{ApiError, Code};
use crate::base::guard::{ip_limit, maintenance_guard, origin_guard, security_headers, Limits, BODY_LIMIT};
use crate::base::metrics;
use crate::base::ops_config::OpsConfigCache;
use crate::base::session::{cookie_slot, SessionCache};
use crate::base::ws::{ws_handler, WsHub};
use crate::base::wx::{HttpWxClient, WxClient};
use crate::base::{auth, cmd, runs};
use crate::games::daijia::district::rank::RankCache;
use crate::games::daijia::DaijiaServer;
use crate::games::{Registry};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub sessions: Arc<SessionCache>,
    pub limits: Arc<Limits>,
    /// 剧本注册表（现在只有代驾；引擎和钩子都从这里拿）。
    pub games: Arc<Registry>,
    pub ws: Arc<WsHub>,
    /// 身家榜缓存。剧本专有（代驾），但 WS 连接/断开的钩子和测试注入都走 AppState。
    pub ranks: Arc<RankCache>,
    pub clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    /// 微信小游戏登录（jscode2session）。测试里换成 mock，不访问外网。
    pub wx: Arc<dyn WxClient>,
    /// 运营配置缓存（维护模式、公告、屏蔽词）。
    pub ops: Arc<OpsConfigCache>,
}

impl AppState {
    /// 命令和结算都用真实的剧本引擎（现在只有代驾）。
    pub fn new(pool: PgPool, config: Config) -> Self {
        Self::with_engine(pool, config, Arc::new(GameImpl::<daijia::Daijia>::new()))
    }

    /// 指定引擎（测试用）：包成代驾的 `DaijiaServer` 放进注册表。
    pub fn with_engine(pool: PgPool, config: Config, engine: Arc<dyn crate::base::engine::GameEngine>) -> Self {
        Self::with_game(pool, config, Arc::new(DaijiaServer::new(engine)))
    }

    /// 指定整个剧本服务端（测试用）。
    pub fn with_game(pool: PgPool, config: Config, srv: Arc<dyn crate::base::game_server::GameServer>) -> Self {
        let wx: Arc<dyn WxClient> = Arc::new(HttpWxClient::from_config(&config));
        Self {
            wx,
            ops: Arc::new(OpsConfigCache::default()),
            pool,
            config: Arc::new(config),
            sessions: Arc::new(SessionCache::default()),
            limits: Arc::new(Limits::new()),
            games: Arc::new(Registry::single(srv)),
            ws: Arc::new(WsHub::default()),
            ranks: Arc::new(RankCache::default()),
            clock: Arc::new(crate::base::clock::now_ms),
        }
    }

    /// 路径里没有 `{game}` 段的入口（登录、GM、周期任务）用的「当前剧本」：
    /// 取注册表里的第一个。开局、收工、命令的入口用 `games.get(Path(game))`。
    pub fn default_game(
        &self,
    ) -> Result<&Arc<dyn crate::base::game_server::GameServer>, ApiError> {
        self.games
            .first()
            .ok_or_else(|| ApiError::internal("没有已注册的剧本"))
    }

    /// WS 连上/断开时通知所有剧本（底座不认识榜单，剧本自己决定推送什么）。
    pub async fn on_ws_presence(&self, player_id: i64, group_id: i64) {
        for srv in self.games.all() {
            srv.on_ws_presence(self, player_id, group_id).await;
        }
    }

    /// 玩家所属的广播分组 id（现在是片区 id；SQL 里有剧本的列名，所以放在组装点）。
    pub async fn player_group(&self, player_id: i64) -> Result<Option<i64>, sqlx::Error> {
        sqlx::query_scalar("SELECT district_id FROM players WHERE id = $1")
            .bind(player_id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 替换 WebSocket 频道中心（测试慢连接 resync / 心跳超时用）。
    pub fn with_ws(mut self, ws: Arc<WsHub>) -> Self {
        self.ws = ws;
        self
    }

    /// 替换排行榜缓存（测试节流窗口用）。
    pub fn with_ranks(mut self, ranks: Arc<RankCache>) -> Self {
        self.ranks = ranks;
        self
    }

    /// 替换微信登录客户端（测试用 mock）。
    pub fn with_wx(mut self, wx: Arc<dyn WxClient>) -> Self {
        self.wx = wx;
        self
    }

    /// 替换服务器时钟（测试注入固定时间用）。
    pub fn with_clock(mut self, clock: Arc<dyn Fn() -> i64 + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }
}

pub fn router(state: AppState) -> Router {
    let mut router = Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/health", get(health))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/anon", post(auth::anon))
        .route("/api/auth/wx", post(auth::wx_login))
        .route("/api/auth/recover", post(auth::recover))
        .route("/api/auth/reset-code", post(auth::reset_code))
        .route("/api/cities", get(crate::base::cities::list))
        // 开局、收工、白天命令是底座流程，路径带剧本段（规格 §5.3）；旧路径直接删掉。
        .route("/api/{game}/cmd", post(cmd::cmd))
        .route("/api/{game}/run/start", post(runs::start))
        .route("/api/{game}/run/finish", post(runs::finish));

    // 每个剧本把自己的专有路由 merge 进来（路径不变）。
    for srv in state.games.all() {
        router = router.merge(srv.routes());
    }

    #[cfg(feature = "dev-login")]
    {
        router = router.route("/api/auth/dev", post(auth::dev_login));
    }

    router
        .route_layer(middleware::from_fn(track))
        // fallback 必须在全局 layer 之前注册，这样未知路径也带安全头、也过限流。
        .fallback(fallback)
        .layer(middleware::from_fn_with_state(state.clone(), maintenance_guard))
        .layer(middleware::from_fn_with_state(state.clone(), origin_guard))
        .layer(middleware::from_fn_with_state(state.clone(), ip_limit))
        .layer(middleware::from_fn(cookie_slot))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// 没有匹配的路由：/api 下返回统一的 404 JSON，其他路径交给静态页面。
async fn fallback(uri: axum::http::Uri, req_method: axum::http::Method) -> Response {
    if uri.path().starts_with("/api/") || uri.path() == "/api" {
        return ApiError::new(Code::NotFound).into_response();
    }
    if req_method != axum::http::Method::GET && req_method != axum::http::Method::HEAD {
        return ApiError::new(Code::NotFound).into_response();
    }
    crate::base::static_files::serve(uri).await
}

/// 记录每个路由的请求数和耗时。路由未匹配时不经过这里。
async fn track(req: Request, next: Next) -> Response {
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_else(|| "unmatched".to_owned());
    let method = req.method().to_string();
    let start = Instant::now();
    let resp = next.run(req).await;
    let status = resp.status().as_u16().to_string();
    ::metrics::counter!(metrics::REQUESTS, "route" => route.clone(), "method" => method, "status" => status)
        .increment(1);
    ::metrics::histogram!(metrics::DURATION, "route" => route)
        .record(start.elapsed().as_secs_f64());
    resp
}

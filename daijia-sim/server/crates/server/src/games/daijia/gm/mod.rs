//! 代驾专有的 GM 接口：玩法数值、剧本档案、玩家存档操作、恢复、发放。
//! 这些接口读写代驾的存档列和配置，所以留在代驾（通用的 GM 中间件和鉴权在
//! [`crate::base::gm`]，由 main.rs 把两边的路由合到同一个 GM 监听上）。

pub mod gameplay;
pub mod grants;
pub mod manifest;
pub mod players;
pub mod restore;

use axum::routing::{get, post};
use axum::Router;

use serde_json::Value;

use crate::app::AppState;

/// 摘要里的「章节」：存档 `ch` 从 0 数，GM 展示从 1 数（第 1 章 = 1），
/// 和 game_events 的章号、清单里的 `chapters[].n` 一致。存档里没有 `ch` 时为 null。
pub(crate) fn chapter_no(save: &Value) -> Value {
    save.get("ch")
        .and_then(Value::as_u64)
        .map(|ch| Value::from(ch + 1))
        .unwrap_or(Value::Null)
}

/// 代驾专有的 GM 路由（带 body 上限；签名中间件由底座的 router_with 统一挂）。
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/gm/v1/manifest", get(manifest::get))
        .route("/gm/v1/players", get(players::list))
        .route("/gm/v1/players/{id}", get(players::detail))
        .route("/gm/v1/players/{id}/nights", get(players::player_nights))
        .route("/gm/v1/players/{id}/commands", get(players::commands))
        .route("/gm/v1/nights/{id}", get(players::night_detail))
        .route("/gm/v1/nights", get(players::nights))
        .route("/gm/v1/grants", post(grants::create))
        .route("/gm/v1/players/{id}/restore", post(restore::restore))
        .route(
            "/gm/v1/gameplay-config/validate",
            post(gameplay::validate),
        )
        // 玩法数值配置校验的请求体上限是 1 MB，其余 256 KB：取大者，粒度由各自 handler 把关。
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024))
}

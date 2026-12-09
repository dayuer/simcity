//! 代驾专有的路由（规格 §5.3：这些接口只有代驾有，第二个剧本来了再决定它们的形状）。
//! 路径保持不变；由 [`crate::games::daijia::DaijiaServer::routes`] 挂进总路由表。

pub mod ad;
pub mod batch;
pub mod district;
pub mod me;
pub mod name;
pub mod reports;
pub mod turf;

use axum::routing::{get, post};
use axum::Router;

use crate::app::AppState;
use crate::games::daijia::gameplay;

/// 代驾专有路由。`/api/night/start`、`/api/night/finish`、`/api/cmd` 是底座的
/// （[`crate::base::runs`]、[`crate::base::cmd`]），在 app.rs 的路由表里挂。
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/daijia/config", get(gameplay::get_config))
        .route("/api/me", get(me::me))
        .route("/api/reset", post(me::reset))
        .route("/api/district", get(district::get_district))
        .route("/api/name", post(name::set_name))
        .route("/api/night/batch", post(batch::batch))
        .route("/api/ad/start", post(ad::start))
        .route("/api/ad/claim", post(ad::claim))
        .route("/api/turf/challenge", post(turf::challenge))
        .route("/api/reports/read", post(reports::read))
}

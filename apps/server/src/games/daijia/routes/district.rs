//! `/api/district`：一次性返回片区信息、12 个商圈、身家榜/赛季榜和在线玩家（DS-54）。

use axum::extract::State;
use axum::Json;

use crate::app::AppState;
use crate::games::daijia::district::rank::{load_district_page, DistrictResp};
use crate::base::error::ApiError;
use crate::base::session::Session;

pub async fn get_district(
    State(state): State<AppState>,
    session: Session,
) -> Result<Json<DistrictResp>, ApiError> {
    let resp =
        load_district_page(&state.pool, &state.ws, &state.ranks, session.player_id).await?;
    Ok(Json(resp))
}

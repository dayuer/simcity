//! `/api/turf/challenge`：玩家消耗出车令挑战商圈（DS-51）。

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;

use crate::app::AppState;
use crate::games::daijia::district::challenge::{execute_challenge, ChallengeOutcome};
use crate::base::error::{json_rejection, ApiError};
use crate::base::session::Session;

#[derive(Deserialize)]
pub struct ChallengeReq {
    pub slot: i16,
}

pub async fn challenge(
    State(state): State<AppState>,
    session: Session,
    body: Result<Json<ChallengeReq>, JsonRejection>,
) -> Result<Json<ChallengeOutcome>, ApiError> {
    let Json(req) = body.map_err(json_rejection)?;
    let now = (state.clock)();
    let outcome =
        execute_challenge(&state.pool, &state.ws, session.player_id, req.slot, now, None).await?;
    if outcome.won {
        crate::games::daijia::district::rank::notify_player_rank_changed(
            &state.pool,
            &state.ws,
            &state.ranks,
            session.player_id,
        )
        .await;
    }
    Ok(Json(outcome))
}

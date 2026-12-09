//! `GET /gm/v1/events?after=<id>&limit=<n>`：按 id 升序拉取业务事件（只读，游标分页）。

use axum::extract::{Query, State};
use axum::Json;
use ops_protocol::GameEventRecord;
use serde::Deserialize;
use sqlx::Row;

use super::GmErrorResp;
use crate::app::AppState;

const DEFAULT_LIMIT: i64 = 500;
const MAX_LIMIT: i64 = 1000;

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub after: Option<i64>,
    pub limit: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<EventsQuery>,
) -> Result<Json<Vec<GameEventRecord>>, GmErrorResp> {
    let after = query.after.unwrap_or(0);
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let rows = sqlx::query(
        "SELECT id, player_id, kind, data, \
                (EXTRACT(EPOCH FROM at) * 1000)::BIGINT AS at \
         FROM game_events WHERE id > $1 ORDER BY id ASC LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(&state.pool)
    .await
    .map_err(GmErrorResp::internal)?;
    let out = rows
        .iter()
        .map(|r| {
            Ok(GameEventRecord {
                id: r.try_get("id")?,
                player_id: r.try_get("player_id")?,
                kind: r.try_get("kind")?,
                data: r.try_get("data")?,
                at: r.try_get("at")?,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()
        .map_err(GmErrorResp::internal)?;
    Ok(Json(out))
}

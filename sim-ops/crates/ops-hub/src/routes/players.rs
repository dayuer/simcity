//! 玩家与夜晚只读代理路由（需登录，不记录审计）。

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use ops_protocol::{CommandEntry, NightBrief, NightRecord, PlayerBrief, PlayerDetail};

use crate::app::AppState;
use crate::auth::AuthAdmin;
use crate::routes::{build_gm_path_with_query, gm_error_response};

#[derive(Debug, Deserialize)]
pub struct SearchPlayersQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListNightsQuery {
    pub before: Option<i64>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ListCommandsQuery {
    pub after: Option<i64>,
    pub limit: Option<u32>,
}

/// `GET /api/games/{game_id}/players?q=` → `GET /gm/v1/players?q=`
pub async fn search_players(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path(game_id): Path<String>,
    Query(query): Query<SearchPlayersQuery>,
) -> Response {
    let gm_path = build_gm_path_with_query("/gm/v1/players", &[("q", query.q.unwrap_or_default())]);
    match state
        .gm
        .gm_get::<Vec<PlayerBrief>>(&game_id, &admin.username, &gm_path)
        .await
    {
        Ok(list) => Json(list).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `GET /api/games/{game_id}/players/{player_id}` → `GET /gm/v1/players/{player_id}`
pub async fn get_player(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
) -> Response {
    let gm_path = format!("/gm/v1/players/{player_id}");
    match state
        .gm
        .gm_get::<PlayerDetail>(&game_id, &admin.username, &gm_path)
        .await
    {
        Ok(detail) => Json(detail).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `GET /api/games/{game_id}/players/{player_id}/nights?before=&limit=` → GM 同路径
pub async fn list_player_nights(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
    Query(query): Query<ListNightsQuery>,
) -> Response {
    let mut pairs = Vec::new();
    if let Some(before) = query.before {
        pairs.push(("before", before.to_string()));
    }
    if let Some(limit) = query.limit {
        pairs.push(("limit", limit.to_string()));
    }
    let gm_path = build_gm_path_with_query(&format!("/gm/v1/players/{player_id}/nights"), &pairs);
    match state
        .gm
        .gm_get::<Vec<NightBrief>>(&game_id, &admin.username, &gm_path)
        .await
    {
        Ok(nights) => Json(nights).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `GET /api/games/{game_id}/nights/{night_id}` → `GET /gm/v1/nights/{night_id}`
pub async fn get_night(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, night_id)): Path<(String, i64)>,
) -> Response {
    let gm_path = format!("/gm/v1/nights/{night_id}");
    match state
        .gm
        .gm_get::<NightRecord>(&game_id, &admin.username, &gm_path)
        .await
    {
        Ok(record) => Json(record).into_response(),
        Err(err) => gm_error_response(err),
    }
}

/// `GET /api/games/{game_id}/players/{player_id}/commands?after=&limit=` → GM 同路径
pub async fn list_player_commands(
    State(state): State<AppState>,
    admin: AuthAdmin,
    Path((game_id, player_id)): Path<(String, i64)>,
    Query(query): Query<ListCommandsQuery>,
) -> Response {
    let mut pairs = Vec::new();
    if let Some(after) = query.after {
        pairs.push(("after", after.to_string()));
    }
    if let Some(limit) = query.limit {
        pairs.push(("limit", limit.to_string()));
    }
    let gm_path = build_gm_path_with_query(&format!("/gm/v1/players/{player_id}/commands"), &pairs);
    match state
        .gm
        .gm_get::<Vec<CommandEntry>>(&game_id, &admin.username, &gm_path)
        .await
    {
        Ok(commands) => Json(commands).into_response(),
        Err(err) => gm_error_response(err),
    }
}

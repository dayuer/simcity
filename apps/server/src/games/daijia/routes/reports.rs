//! `/api/reports/read` 与未读战报查询（DS-56、roadmap §2.1）。

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use ts_rs::TS;

use crate::app::AppState;
use crate::games::daijia::district::model::turf_name;
use crate::base::error::{json_rejection, ApiError};
use crate::base::session::Session;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReportView {
    pub id: i64,
    pub district_id: i64,
    pub slot: i16,
    pub slot_name: &'static str,
    pub attacker_id: i64,
    pub attacker_name: String,
    pub won: bool,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadBody {
    pub up_to: i64,
}

/// 查询玩家未读战报，按时间倒序返回（最多 50 条）。
pub async fn unread_reports(
    conn: &mut PgConnection,
    player_id: i64,
) -> Result<Vec<ReportView>, ApiError> {
    let rows: Vec<(i64, i64, i16, i64, String, bool, i64)> = sqlx::query_as(
        "SELECT id, district_id, slot, attacker_id, attacker_name, won, \
                (extract(epoch from created_at) * 1000)::bigint \
         FROM reports \
         WHERE player_id = $1 AND read_at IS NULL \
         ORDER BY created_at DESC, id DESC \
         LIMIT 50",
    )
    .bind(player_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, district_id, slot, attacker_id, attacker_name, won, created_at)| ReportView {
                id,
                district_id,
                slot,
                slot_name: turf_name(slot),
                attacker_id,
                attacker_name,
                won,
                created_at,
            },
        )
        .collect())
}

/// 把 `id <= upTo` 的未读战报标记为已读。
pub async fn read(
    State(state): State<AppState>,
    session: Session,
    body: Result<Json<ReadBody>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    sqlx::query(
        "UPDATE reports \
         SET read_at = COALESCE(read_at, now()) \
         WHERE player_id = $1 AND read_at IS NULL AND id <= $2",
    )
    .bind(session.player_id)
    .bind(body.up_to)
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

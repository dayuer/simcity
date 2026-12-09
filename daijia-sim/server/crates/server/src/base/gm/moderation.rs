//! GM 公司名审核队列接口（DS-340 实现）。

use axum::extract::{Query, State};
use axum::Json;
use ops_protocol::{NameChange, NameChangeSource, NameVerdict};
use serde::Deserialize;
use sqlx::Row;

use crate::app::AppState;

use super::GmErrorResp;

#[derive(Debug, Deserialize)]
pub struct NamesQuery {
    pub after: Option<i64>,
    pub limit: Option<i64>,
}

pub async fn names(
    State(state): State<AppState>,
    Query(query): Query<NamesQuery>,
) -> Result<Json<Vec<NameChange>>, GmErrorResp> {
    let after = query.after.unwrap_or(0);
    let limit = query.limit.unwrap_or(50).clamp(1, 200);

    let rows = sqlx::query(
        "SELECT id, player_id, old_name, new_name, source, verdict, operator, \
                (EXTRACT(EPOCH FROM created_at) * 1000)::BIGINT AS created_at \
         FROM name_changes \
         WHERE id > $1 \
         ORDER BY id ASC LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let source_str: String = row.try_get("source")?;
        let source = match source_str.as_str() {
            "gm" => NameChangeSource::Gm,
            _ => NameChangeSource::Player,
        };
        let verdict_str: String = row.try_get("verdict")?;
        let verdict = match verdict_str.as_str() {
            "pass" => NameVerdict::Pass,
            "risky" => NameVerdict::Risky,
            _ => NameVerdict::Unchecked,
        };
        out.push(NameChange {
            id: row.try_get("id")?,
            player_id: row.try_get("player_id")?,
            old_name: row.try_get("old_name")?,
            new_name: row.try_get("new_name")?,
            source,
            verdict,
            operator: row.try_get("operator")?,
            created_at: row.try_get("created_at")?,
        });
    }

    Ok(Json(out))
}

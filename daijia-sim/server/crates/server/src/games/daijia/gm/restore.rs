//! GM 存档回档接口（DS-343 实现）：预览与执行。

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use ops_protocol::{RestorePreview, RestoreRequest, RestoreResult};
use serde_json::Value;
use sqlx::PgConnection;

use crate::app::AppState;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::district::rank::notify_player_rank_changed;
use crate::games::daijia::save_ext::{lock_full, save_back_full};

use crate::base::gm::{with_idempotency, GmAuth, GmErrorResp};

fn save_summary(data: &Value, cumulative_earned: i64) -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    m.insert("day".to_string(), data.get("day").cloned().unwrap_or(Value::Null));
    m.insert(
        "chapter".to_string(),
        super::chapter_no(data),
    );
    m.insert(
        "cash".to_string(),
        data.get("cash").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "cumulativeEarned".to_string(),
        Value::from(cumulative_earned),
    );
    m
}

fn not_rolled_back_items() -> Vec<String> {
    vec![
        "地盘归属".to_string(),
        "赛季占领分钟".to_string(),
        "储备和出车令".to_string(),
    ]
}

struct RestorePlan {
    after_state: Value,
    after_earned: i64,
    summary_before: BTreeMap<String, Value>,
    summary_after: BTreeMap<String, Value>,
    voided_nights: u32,
    ledger_affected: u32,
    gm_grants_affected: u32,
    not_rolled_back: Vec<String>,
}

async fn prepare_restore(
    conn: &mut PgConnection,
    player_id: i64,
    night_id: i64,
    max_nights: i64,
    before_data: &Value,
    before_earned: i64,
) -> Result<RestorePlan, GmErrorResp> {
    let running: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM runs WHERE player_id = $1 AND game = $2 AND status = 'running' LIMIT 1",
    )
    .bind(player_id)
    .bind(GAME_ID)
    .fetch_optional(&mut *conn)
    .await?;
    if running.is_some() {
        return Err(GmErrorResp::conflict(
            "NIGHT_RUNNING",
            "player has a running night",
        ));
    }

    let recent_nights: Vec<(i64, Value)> = sqlx::query_as(
        "SELECT id, start_snapshot FROM runs \
         WHERE player_id = $1 AND game = $2 AND status <> 'voided' \
         ORDER BY id DESC LIMIT $3",
    )
    .bind(player_id)
    .bind(GAME_ID)
    .bind(max_nights)
    .fetch_all(&mut *conn)
    .await?;

    let target = recent_nights
        .into_iter()
        .find(|(id, _)| *id == night_id)
        .ok_or_else(|| {
            GmErrorResp::conflict(
                "RESTORE_UNAVAILABLE",
                format!("night {night_id} is not within the recent {max_nights} non-voided nights"),
            )
        })?;

    let snapshot = target.1;
    let after_state = snapshot
        .get("state")
        .cloned()
        .ok_or_else(|| GmErrorResp::internal("start_snapshot missing state"))?;
    let after_earned = snapshot
        .get("cumulativeEarned")
        .and_then(Value::as_i64)
        .unwrap_or(0);

    let voided_nights: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM runs WHERE player_id = $1 AND game = $2 AND status <> 'voided' AND id >= $3",
    )
    .bind(player_id)
    .bind(GAME_ID)
    .bind(night_id)
    .fetch_one(&mut *conn)
    .await?;

    let (ledger_affected, gm_grants_affected): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE kind LIKE 'gm_grant%') \
         FROM ledger \
         WHERE player_id = $1 AND applied_at IS NOT NULL AND voided_by_restore = false \
           AND applied_at >= (SELECT started_at FROM runs WHERE id = $2)",
    )
    .bind(player_id)
    .bind(night_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(RestorePlan {
        summary_before: save_summary(before_data, before_earned),
        summary_after: save_summary(&after_state, after_earned),
        after_state,
        after_earned,
        voided_nights: voided_nights.max(0) as u32,
        ledger_affected: ledger_affected.max(0) as u32,
        gm_grants_affected: gm_grants_affected.max(0) as u32,
        not_rolled_back: not_rolled_back_items(),
    })
}

pub async fn restore(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Path(id): Path<i64>,
    Json(req): Json<RestoreRequest>,
) -> Result<Json<Value>, GmErrorResp> {
    let max_nights = state.config.gm_restore_max_nights;

    if req.dry_run {
        let mut conn = state.pool.acquire().await?;
        let save: Option<(Value, i64)> =
            sqlx::query_as("SELECT data, cumulative_earned FROM saves WHERE player_id = $1 AND game = $2")
                .bind(id)
                .bind(GAME_ID)
                .fetch_optional(&mut *conn)
                .await?;
        let Some((before_data, before_earned)) = save else {
            return Err(GmErrorResp::not_found("player not found"));
        };
        let plan = prepare_restore(
            &mut conn,
            id,
            req.night_id,
            max_nights,
            &before_data,
            before_earned,
        )
        .await?;
        let preview = RestorePreview {
            save_summary_before: plan.summary_before,
            save_summary_after: plan.summary_after,
            voided_nights: plan.voided_nights,
            ledger_affected: plan.ledger_affected,
            gm_grants_affected: plan.gm_grants_affected,
            not_rolled_back: plan.not_rolled_back,
        };
        return Ok(Json(
            serde_json::to_value(preview).map_err(GmErrorResp::internal)?,
        ));
    }

    let target = format!("player:{id}");
    let night_id = req.night_id;
    let result = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "player.restoreSnapshot",
        &target,
        move |conn| {
            Box::pin(async move {
                let exists: Option<i32> =
                    sqlx::query_scalar("SELECT 1 FROM players WHERE id = $1")
                        .bind(id)
                        .fetch_optional(&mut *conn)
                        .await?;
                if exists.is_none() {
                    return Err(GmErrorResp::not_found("player not found"));
                }

                let mut save_row = lock_full(&mut *conn, id)
                    .await
                    .map_err(|e| GmErrorResp::internal(format!("{e:?}")))?;
                let plan = prepare_restore(
                    &mut *conn,
                    id,
                    night_id,
                    max_nights,
                    &save_row.data,
                    save_row.ext.cumulative_earned,
                )
                .await?;

                save_row.data = plan.after_state;
                save_row.ext.cumulative_earned = plan.after_earned;
                let new_version = save_back_full(&mut *conn, &save_row, true)
                    .await
                    .map_err(|e| GmErrorResp::internal(format!("{e:?}")))?;

                sqlx::query(
                    "UPDATE runs SET status = 'voided' \
                     WHERE player_id = $1 AND game = $2 AND status <> 'voided' AND id >= $3",
                )
                .bind(id)
                .bind(GAME_ID)
                .bind(night_id)
                .execute(&mut *conn)
                .await?;

                sqlx::query(
                    "UPDATE ledger SET voided_by_restore = true \
                     WHERE player_id = $1 AND applied_at IS NOT NULL AND voided_by_restore = false \
                       AND applied_at >= (SELECT started_at FROM runs WHERE id = $2)",
                )
                .bind(id)
                .bind(night_id)
                .execute(&mut *conn)
                .await?;

                Ok(RestoreResult {
                    applied: true,
                    save_version: new_version,
                    save_summary_before: plan.summary_before,
                    save_summary_after: plan.summary_after,
                    voided_nights: plan.voided_nights,
                    ledger_affected: plan.ledger_affected,
                    gm_grants_affected: plan.gm_grants_affected,
                    not_rolled_back: plan.not_rolled_back,
                })
            })
        },
    )
    .await?;

    notify_player_rank_changed(&state.pool, &state.ws, &state.ranks, id).await;
    state.ws.close_player(id);

    Ok(Json(
        serde_json::to_value(result).map_err(GmErrorResp::internal)?,
    ))
}

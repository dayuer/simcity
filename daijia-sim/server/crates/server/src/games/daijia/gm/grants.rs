//! GM 批量补偿接口（DS-342 实现）。

use axum::extract::State;
use axum::{Extension, Json};
use ops_protocol::{GrantOutcome, GrantRequest, GrantStatus};

use crate::app::AppState;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::save_ext::{lock_full, save_back_full};

use crate::base::gm::{with_idempotency, GmAuth, GmErrorResp};

pub async fn create(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Json(req): Json<GrantRequest>,
) -> Result<Json<Vec<GrantOutcome>>, GmErrorResp> {
    let key = req.key.trim().to_string();
    if key.is_empty() {
        return Err(GmErrorResp::bad_request("BAD_KEY", "grant key must not be empty"));
    }

    let target = format!("grant:{key}");
    let items = req.items;
    let outcomes = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "player.grant",
        &target,
        move |conn| {
            Box::pin(async move {
                let mut outcomes = Vec::with_capacity(items.len());
                for item in items {
                    if item.amount <= 0 {
                        outcomes.push(GrantOutcome {
                            player_id: item.player_id,
                            status: GrantStatus::Refused,
                            reason: Some("amount must be positive".to_string()),
                        });
                        continue;
                    }

                    let kind = item.kind.as_str();
                    if !matches!(kind, "cash" | "charges" | "tokens") {
                        outcomes.push(GrantOutcome {
                            player_id: item.player_id,
                            status: GrantStatus::Refused,
                            reason: Some(format!("unknown grant kind: {kind}")),
                        });
                        continue;
                    }

                    let exists: Option<i32> =
                        sqlx::query_scalar("SELECT 1 FROM players WHERE id = $1")
                            .bind(item.player_id)
                            .fetch_optional(&mut *conn)
                            .await?;
                    if exists.is_none() {
                        outcomes.push(GrantOutcome {
                            player_id: item.player_id,
                            status: GrantStatus::Refused,
                            reason: Some("player not found".to_string()),
                        });
                        continue;
                    }

                    let dedup_key = format!("{key}:{}:{kind}", item.player_id);
                    if kind == "cash" {
                        let inserted: Option<i64> = sqlx::query_scalar(
                            "INSERT INTO ledger (player_id, game, amount, kind, dedup_key) \
                             VALUES ($1, $2, $3, 'gm_grant', $4) \
                             ON CONFLICT (dedup_key) DO NOTHING \
                             RETURNING id",
                        )
                        .bind(item.player_id)
                        .bind(GAME_ID)
                        .bind(item.amount)
                        .bind(&dedup_key)
                        .fetch_optional(&mut *conn)
                        .await?;
                        if inserted.is_none() {
                            outcomes.push(GrantOutcome {
                                player_id: item.player_id,
                                status: GrantStatus::AlreadyGranted,
                                reason: None,
                            });
                        } else {
                            outcomes.push(GrantOutcome {
                                player_id: item.player_id,
                                status: GrantStatus::Granted,
                                reason: None,
                            });
                        }
                    } else {
                        let Ok(delta) = i32::try_from(item.amount) else {
                            outcomes.push(GrantOutcome {
                                player_id: item.player_id,
                                status: GrantStatus::Refused,
                                reason: Some("amount overflow".to_string()),
                            });
                            continue;
                        };
                        let ledger_kind = if kind == "charges" {
                            "gm_grant_charges"
                        } else {
                            "gm_grant_tokens"
                        };
                        let inserted: Option<i64> = sqlx::query_scalar(
                            "INSERT INTO ledger (player_id, game, amount, kind, dedup_key, applied_at) \
                             VALUES ($1, $2, 0, $3, $4, now()) \
                             ON CONFLICT (dedup_key) DO NOTHING \
                             RETURNING id",
                        )
                        .bind(item.player_id)
                        .bind(GAME_ID)
                        .bind(ledger_kind)
                        .bind(&dedup_key)
                        .fetch_optional(&mut *conn)
                        .await?;
                        if inserted.is_none() {
                            outcomes.push(GrantOutcome {
                                player_id: item.player_id,
                                status: GrantStatus::AlreadyGranted,
                                reason: None,
                            });
                            continue;
                        }

                        let mut save_row = lock_full(&mut *conn, item.player_id)
                            .await
                            .map_err(|e| GmErrorResp::internal(format!("{e:?}")))?;
                        if kind == "charges" {
                            save_row.ext.charges = save_row.ext.charges.saturating_add(delta);
                        } else {
                            save_row.ext.tokens = save_row.ext.tokens.saturating_add(delta);
                        }
                        save_back_full(&mut *conn, &save_row, false)
                            .await
                            .map_err(|e| GmErrorResp::internal(format!("{e:?}")))?;

                        outcomes.push(GrantOutcome {
                            player_id: item.player_id,
                            status: GrantStatus::Granted,
                            reason: None,
                        });
                    }
                }
                Ok(outcomes)
            })
        },
    )
    .await?;

    Ok(Json(outcomes))
}

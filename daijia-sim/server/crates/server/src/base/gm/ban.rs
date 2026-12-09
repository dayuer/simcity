//! GM 封号、解封、强制改名接口（DS-341 实现）。

use axum::extract::{Path, State};
use axum::{Extension, Json};
use ops_protocol::{ActionResult, BanRequest, RenameRequest, UnbanRequest};

use crate::app::AppState;
use crate::base::name_log::{record_name_change, NameSource, NameVerdict};
use crate::base::names;

use super::{with_idempotency, GmAuth, GmErrorResp};

pub async fn ban(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Path(id): Path<i64>,
    Json(req): Json<BanRequest>,
) -> Result<Json<ActionResult>, GmErrorResp> {
    let target = format!("player:{id}");
    let reason = req.reason;
    let res = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "player.ban",
        &target,
        move |conn| {
            Box::pin(async move {
                let found: Option<i64> = sqlx::query_scalar(
                    "UPDATE players SET banned = true WHERE id = $1 RETURNING id",
                )
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
                if found.is_none() {
                    return Err(GmErrorResp::not_found("player not found"));
                }

                sqlx::query("DELETE FROM sessions WHERE player_id = $1")
                    .bind(id)
                    .execute(&mut *conn)
                    .await?;

                Ok(ActionResult {
                    ok: true,
                    message: Some(reason),
                })
            })
        },
    )
    .await?;

    state.sessions.remove_player(id);
    state.ws.close_player(id);
    Ok(Json(res))
}

pub async fn unban(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Path(id): Path<i64>,
    Json(req): Json<UnbanRequest>,
) -> Result<Json<ActionResult>, GmErrorResp> {
    let target = format!("player:{id}");
    let reason = req.reason;
    let res = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "player.unban",
        &target,
        move |conn| {
            Box::pin(async move {
                let found: Option<i64> = sqlx::query_scalar(
                    "UPDATE players SET banned = false WHERE id = $1 RETURNING id",
                )
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
                if found.is_none() {
                    return Err(GmErrorResp::not_found("player not found"));
                }

                Ok(ActionResult {
                    ok: true,
                    message: Some(reason),
                })
            })
        },
    )
    .await?;

    Ok(Json(res))
}

pub async fn rename(
    State(state): State<AppState>,
    Extension(auth): Extension<GmAuth>,
    Path(id): Path<i64>,
    Json(req): Json<RenameRequest>,
) -> Result<Json<ActionResult>, GmErrorResp> {
    let cleaned = names::validate(&req.name, &state.ops.blocked_words())
        .map_err(|_| GmErrorResp::bad_request("BAD_NAME", "invalid company name"))?;

    let target = format!("player:{id}");
    let operator = auth.operator.clone();
    let reason = req.reason;
    let res = with_idempotency(
        &state.pool,
        auth.request_id,
        &auth.operator,
        "player.rename",
        &target,
        move |conn| {
            Box::pin(async move {
                let old_name: Option<Option<String>> = sqlx::query_scalar(
                    "SELECT company_name FROM players WHERE id = $1 FOR UPDATE",
                )
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
                let Some(old_name) = old_name else {
                    return Err(GmErrorResp::not_found("player not found"));
                };

                sqlx::query("UPDATE players SET company_name = $2 WHERE id = $1")
                    .bind(id)
                    .bind(&cleaned)
                    .execute(&mut *conn)
                    .await?;

                record_name_change(
                    &mut *conn,
                    id,
                    old_name.as_deref(),
                    &cleaned,
                    NameSource::Gm,
                    NameVerdict::Pass,
                    Some(&operator),
                )
                .await?;

                Ok(ActionResult {
                    ok: true,
                    message: Some(reason),
                })
            })
        },
    )
    .await?;

    // 通知类副作用走剧本钩子。
    let srv = state.default_game().map_err(|e| GmErrorResp::internal(format!("{e:?}")))?;
    srv.after_commit(&state, id).await;
    Ok(Json(res))
}

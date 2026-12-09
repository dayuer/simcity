//! 看 30 秒经营小知识补一晚：夜晚储备用完时（包括当天自动补充额度用完），看满 30 秒马上开下一晚。
//! 这样补的一晚不占每日自动补充额度。
//!
//! 计时在服务器：`/api/ad/start` 记下开始时间，`/api/ad/claim` 满 30 秒才发一晚，
//! 客户端跳过广告页面也领不到。储备还有的时候领取不加（只在用完时补到 1）。
//! 现在客户端放的是一个 30 秒的广告位，以后接真广告平台只换客户端那一页。

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use ts_rs::TS;

use crate::app::AppState;
use crate::base::error::{ApiError, Code};
use crate::base::clock::now_ms;
use crate::games::daijia::save_ext::{lock_full, refill_save, save_back_full};
use crate::base::session::Session;

/// 一次广告要看多久（毫秒）。
pub const AD_MS: i64 = 30_000;
/// 网络和计时误差的宽限（毫秒）：满 29 秒就算看完。
const AD_SLACK_MS: i64 = 1_000;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AdStartResp {
    pub started_at: i64,
    pub ad_ms: i64,
    pub ready_at: i64,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AdClaimResp {
    pub night_charges: i32,
    pub next_charge_at: Option<i64>,
}

/// 开始看广告：记下开始时间（重复开始就从这次重新计时）。
pub async fn start(State(state): State<AppState>, session: Session) -> Result<Json<AdStartResp>, ApiError> {
    let now = now_ms();
    sqlx::query(
        "INSERT INTO ad_views (player_id, started_at) VALUES ($1, to_timestamp(($2)::float8 / 1000.0)) \
         ON CONFLICT (player_id) DO UPDATE SET started_at = EXCLUDED.started_at",
    )
    .bind(session.player_id)
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(Json(AdStartResp { started_at: now, ad_ms: AD_MS, ready_at: now + AD_MS }))
}

/// 看完领一晚：满 30 秒才发；储备用完时补到 1，还有储备就不加。
pub async fn claim(State(state): State<AppState>, session: Session) -> Result<Json<AdClaimResp>, ApiError> {
    let now = now_ms();
    let mut tx = state.pool.begin().await?;
    let started: Option<i64> = sqlx::query_scalar(
        "SELECT (extract(epoch from started_at) * 1000)::bigint FROM ad_views WHERE player_id = $1 FOR UPDATE",
    )
    .bind(session.player_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(started) = started else {
        return Err(ApiError::new(Code::NotFound));
    };
    if now - started < AD_MS - AD_SLACK_MS {
        return Err(ApiError::new(Code::Cooldown).with("readyAt", started + AD_MS));
    }
    sqlx::query("DELETE FROM ad_views WHERE player_id = $1")
        .bind(session.player_id)
        .execute(&mut *tx)
        .await?;
    let mut save = lock_full(&mut tx, session.player_id).await?;
    refill_save(&mut save.ext, now);
    if save.ext.charges <= 0 {
        save.ext.charges = 1;
    }
    save_back_full(&mut tx, &save, false).await?;
    crate::base::events::record(&mut tx, session.player_id, &crate::base::events::GameEvent::AdClaimed).await?;
    tx.commit().await?;
    Ok(Json(AdClaimResp {
        night_charges: save.ext.charges,
        next_charge_at: save.ext.next_charge_at(),
    }))
}

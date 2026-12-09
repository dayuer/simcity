//! `/api/me`：返回存档，并按时间补充储备和出车令、入账待入账的流水（规格 2.3、roadmap B5）。

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::app::AppState;
use crate::base::engine::new_player_seed;
use crate::base::error::{ApiError, Code};
use crate::base::session::Session;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::routes::reports::{unread_reports, ReportView};
use crate::games::daijia::save_ext::{apply_pending_ledger, lock_full, refill_save, save_back_full, FullSave};

/// 占位：sim 的版本号。DS-16 在 sim 里定义后改为从 sim 导入。
pub const SIM_VERSION: i32 = daijia::SIM_VERSION as i32;

/// 客户端带了玩法配置哈希时必须和服务器当前的一致，否则 426 reload（让页面刷新、重新拉配置）。
/// 没带的（老客户端）不检查。
pub fn check_config_hash(client: Option<&str>) -> Result<(), ApiError> {
    match client {
        Some(h) if h != daijia::config::config_hash() => Err(ApiError::new(crate::base::error::Code::Reload)
            .with("simVersion", SIM_VERSION)
            .with("configHash", daijia::config::config_hash())),
        _ => Ok(()),
    }
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RunningNight {
    pub night_id: i64,
    pub started_at: i64,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MaintenanceView {
    pub until: Option<i64>,
    pub text: String,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NoticeView {
    pub id: String,
    pub text: String,
    pub until: Option<i64>,
}

/// roadmap §2.2 的 MeResp。时间都是 Unix 毫秒。
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MeResp {
    pub player_id: i64,
    pub company_name: Option<String>,
    pub city_code: String,
    pub city_name: String,
    pub district_id: Option<i64>,
    pub sim_version: i32,
    pub version: i64,
    #[ts(as = "daijia::State")]
    pub state: Value,
    pub night_charges: i32,
    pub next_charge_at: Option<i64>,
    pub tokens: i32,
    pub next_token_at: Option<i64>,
    pub running_night: Option<RunningNight>,
    pub reports: Vec<ReportView>,
    pub maintenance: Option<MaintenanceView>,
    pub notice: Option<NoticeView>,
}

pub async fn me(State(state): State<AppState>, session: Session) -> Result<Json<MeResp>, ApiError> {
    let now = (state.clock)();
    let mut tx = state.pool.begin().await?;

    let mut save = lock_full(&mut tx, session.player_id).await?;

    // 夜晚进行中，流水不入账：结束后下一次 /api/me 再入账。
    let running: Option<(i64, i64)> = sqlx::query_as(
        "SELECT id, (extract(epoch from started_at) * 1000)::bigint FROM runs \
         WHERE player_id = $1 AND game = $2 AND status = 'running'",
    )
    .bind(session.player_id)
    .bind(GAME_ID)
    .fetch_optional(&mut *tx)
    .await?;

    let mut data_changed = false;
    if running.is_none() {
        let FullSave { base, ext } = &mut save;
        data_changed = apply_pending_ledger(&mut tx, session.player_id, ext, &mut base.data, now).await?;
    }
    refill_save(&mut save.ext, now);

    let version = save_back_full(&mut tx, &save, data_changed).await?;

    let (company_name, city_code, district_id): (Option<String>, String, Option<i64>) =
        sqlx::query_as("SELECT company_name, city, district_id FROM players WHERE id = $1")
            .bind(session.player_id)
            .fetch_one(&mut *tx)
            .await?;
    let reports = unread_reports(&mut tx, session.player_id).await?;

    tx.commit().await?;

    let m = state.ops.maintenance();
    let maintenance = if m.on {
        Some(MaintenanceView {
            until: m.until,
            text: m.text,
        })
    } else {
        None
    };
    let n = state.ops.notice();
    let notice = match (n.id, n.text.trim().is_empty(), n.until) {
        (Some(id), false, until) if until.is_none_or(|u| u > now) => Some(NoticeView {
            id,
            text: n.text,
            until,
        }),
        _ => None,
    };

    Ok(Json(MeResp {
        player_id: session.player_id,
        company_name,
        city_name: crate::base::cities::name_of(&city_code).to_string(),
        city_code,
        district_id,
        sim_version: SIM_VERSION,
        version,
        state: normalized_state(save.data.clone()),
        night_charges: save.ext.charges,
        next_charge_at: save.ext.next_charge_at(),
        tokens: save.ext.tokens,
        next_token_at: save.ext.next_token_at(),
        running_night: running.map(|(night_id, started_at)| RunningNight {
            night_id,
            started_at,
        }),
        reports,
        maintenance,
        notice,
    }))
}

/// 破产或被收购终局后重开一局（`POST /api/reset`）：重置存档至第 1 天，保留账号、公司名与夜晚储备。
pub async fn reset(
    State(state): State<AppState>,
    session: Session,
) -> Result<Json<Value>, ApiError> {
    let srv = state.games.get(GAME_ID)?;
    let mut tx = state.pool.begin().await?;
    let mut save = lock_full(&mut tx, session.player_id).await?;

    let running: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM runs WHERE player_id = $1 AND game = $2 AND status = 'running'",
    )
    .bind(session.player_id)
    .bind(GAME_ID)
    .fetch_optional(&mut *tx)
    .await?;
    if running.is_some() {
        return Err(ApiError::new(Code::NightRunning));
    }

    let ended = srv.engine().is_over(&save.data);
    if !ended {
        return Err(ApiError::new(Code::CmdRejected).with("reason", "not_ended"));
    }

    let (old_day, old_ch) = crate::base::events::state_day_ch(&save.data);
    save.data = srv.engine().new_state(new_player_seed(), &serde_json::Value::Null);
    save.ext.cumulative_earned = 0;
    let version = save_back_full(&mut tx, &save, true).await?;
    crate::base::events::record(
        &mut tx,
        session.player_id,
        &crate::base::events::GameEvent::RunReset {
            day: old_day,
            ch: old_ch,
        },
    )
    .await?;
    tx.commit().await?;

    Ok(Json(serde_json::json!({
        "version": version,
        "state": normalized_state(save.data.clone()),
    })))
}

/// 存档原样存的是写入时的 JSON；旧档缺新字段（如司机的 orders、lastEarn）。
/// 发给前端前过一遍 sim 的 State，补齐默认值，前端拿到的永远是当前版本的完整结构。
/// 解析不了（理论上不会）就原样发，不挡登录。
fn normalized_state(data: Value) -> Value {
    match serde_json::from_value::<daijia::types::State>(data.clone()) {
        Ok(mut st) => {
            st.migrate_legacy();
            serde_json::to_value(st).unwrap_or(data)
        }
        Err(_) => data,
    }
}

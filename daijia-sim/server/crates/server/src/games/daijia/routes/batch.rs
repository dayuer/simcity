//! `/api/night/batch`：一键跑完夜晚储备（roadmap B7，规格 2.3）。
//! 每一晚都由服务器自动重跑（无客户端日志），破产即停，返回实际跑了几晚。
//! 自动派单改版后派单从第 1 晚起常开，批量跑只看储备和跑批条件（2026-11-20 §11）。

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::Json;
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::AppState;
use crate::base::clock::now_ms;
use crate::base::error::{json_rejection, ApiError, Code};
use crate::base::runs::{replay, settle_one, RunRow};
use crate::base::session::Session;
use crate::games::daijia::GAME_ID;
use crate::games::daijia::routes::me::SIM_VERSION;
use crate::games::daijia::save_ext::{apply_pending_ledger, lock_full, refill_save, write_ext, FullSave};
use crate::games::daijia::turf_lookup::{district_turf_owners, owned_slots};

/// 存档是否允许连续跑晚（未破产、没有待选 BUFF）。读不出来的存档按 500 处理。
fn check_can_batch(data: &Value) -> Result<bool, ApiError> {
    let st: daijia::State = serde_json::from_value(data.clone()).map_err(ApiError::internal)?;
    Ok(daijia::can_batch(&st))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchBody {
    pub sim_version: i32,
    /// 页面当前用的玩法配置哈希（带了就要和服务器一致）。
    #[serde(default)]
    pub config_hash: Option<String>,
}

pub async fn batch(
    state: State<AppState>,
    session: Session,
    body: Result<Json<BatchBody>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let res = batch_inner(state, session, body).await;
    if let Err(ref e) = res {
        if e.code == Code::Internal {
            crate::base::metrics::record_settle_failure(crate::base::metrics::SETTLE_PATH_BATCH);
        }
    }
    res
}

async fn batch_inner(
    State(state): State<AppState>,
    session: Session,
    body: Result<Json<BatchBody>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    if body.sim_version != SIM_VERSION {
        return Err(ApiError::new(Code::Reload).with("simVersion", SIM_VERSION));
    }
    crate::games::daijia::routes::me::check_config_hash(body.config_hash.as_deref())?;

    let srv = state.games.get(GAME_ID)?;
    let mut tx = state.pool.begin().await?;
    let mut save = lock_full(&mut tx, session.player_id).await?;

    let running: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM runs WHERE player_id = $1 AND game = $2 AND status = 'running')",
    )
    .bind(session.player_id)
    .bind(GAME_ID)
    .fetch_one(&mut *tx)
    .await?;
    if running {
        return Err(ApiError::new(Code::NightRunning));
    }
    if srv.engine().is_over(&save.data) {
        return Err(ApiError::new(Code::Bankrupt));
    }
    if !check_can_batch(&save.data)? {
        return Err(ApiError::new(Code::CmdRejected).with("reason", "buff_pending"));
    }

    let now = now_ms();
    {
        let FullSave { base, ext } = &mut save;
        apply_pending_ledger(&mut tx, session.player_id, ext, &mut base.data, now).await?;
    }
    refill_save(&mut save.ext, now);
    if save.ext.charges <= 0 {
        let next = save.ext.next_charge_at();
        return Err(ApiError::new(Code::NoCharges).with("nextChargeAt", next));
    }

    let mut played = 0_i64;
    let mut net = 0_i64;
    while save.ext.charges > 0 {
        // 连续跑晚只在可以跑批的存档上进行：破产或有待选 BUFF 时停下。
        if !check_can_batch(&save.data)? {
            break;
        }
        save.ext.charges -= 1;
        // 前一晚的地盘费要在这一晚开始前入账，否则快照里的现金偏高，「破产即停」会失效（DS-30 审查）。
        {
            let FullSave { base, ext } = &mut save;
            apply_pending_ledger(&mut tx, session.player_id, ext, &mut base.data, now_ms()).await?;
        }
        let seed = rand::thread_rng().next_u32() as i64;
        let ctx = json!({
            "ownedSlots": owned_slots(&mut tx, session.player_id).await?,
            "fareBonusPct": 0,
        });
        let turf_owners = district_turf_owners(&mut tx, session.player_id).await?;
        let snapshot = json!({
            "state": save.data.clone(),
            "ctx": ctx,
            "turfOwners": turf_owners,
            "cumulativeEarned": save.ext.cumulative_earned,
        });
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO runs (player_id, game, sim_version, seed, config_hash, start_snapshot) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(session.player_id)
        .bind(GAME_ID)
        .bind(srv.engine().sim_version() as i32)
        .bind(seed)
        .bind(srv.config_hash())
        .bind(&snapshot)
        .fetch_one(&mut *tx)
        .await?;

        let night = RunRow {
            id,
            player_id: session.player_id,
            game: GAME_ID.to_string(),
            seed,
            snapshot,
        };
        // 自动派单常开（拍板超时走默认），批量夜传空操作日志即可。
        // 这一晚的快照取决于上一晚写回的存档，所以批量跑只能在事务里逐晚重跑；计算仍在阻塞线程池里。
        let input = json!([]);
        let run = replay(Arc::clone(srv), &night, &input).await?;
        let settled = settle_one(
            &mut tx,
            &mut save.base,
            &night,
            srv.as_ref(),
            run,
            &input,
            None,
            None,
            "finished",
        )
        .await?;
        // 储备的扣减和累计净赚是剧本专有列，底座的 settle_one 只写 data/version，
        // 这里把内存里的剧本列（含刚结算的净赚）补写进库。
        save.ext.cumulative_earned += settled.net.max(0);
        write_ext(&mut tx, session.player_id, &save.ext).await?;
        played += 1;
        net += settled.net;
        if settled.bankrupt {
            break;
        }
    }

    tx.commit().await?;
    if played > 0 {
        crate::games::daijia::district::rank::notify_player_rank_changed(
            &state.pool,
            &state.ws,
            &state.ranks,
            session.player_id,
        )
        .await;
    }
    Ok(Json(json!({
        "played": played,
        "net": net,
        "version": save.version,
        "state": save.data,
    })))
}

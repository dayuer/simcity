//! 代驾剧本在服务端的实现（规格 §5.2）：`GameServer` 钩子（开局上下文、夜晚储备、
//! 地盘费、身家榜推送）和代驾专有的路由。底座（[`crate::base`]）不认识这里。

pub mod district;
pub mod gameplay;
pub mod gm;
pub mod jobs;
pub mod refill;
pub mod routes;
pub mod save_ext;
pub mod season;
pub mod settle_ext;
pub mod turf_lookup;
pub mod wire;

use std::sync::Arc;

use axum::Router;
use futures_util::future::BoxFuture;
use serde_json::{json, Map, Value};
use simcore::{Game, RunOutcome};
use sqlx::PgConnection;

use crate::app::AppState;
use crate::base::engine::GameEngine;
use crate::base::error::{ApiError, Code};
use crate::base::game_server::{BeforeStart, GameServer, NewPlayer};
use crate::base::runs::RunRow;
use crate::games::daijia::save_ext::{load_ext, write_ext};

/// 代驾的服务端实现：包着引擎，实现各钩子。
pub struct DaijiaServer {
    engine: Arc<dyn GameEngine>,
}

impl DaijiaServer {
    pub fn new(engine: Arc<dyn GameEngine>) -> Self {
        Self { engine }
    }
}

/// 代驾的剧本 id（也是 [`crate::games::registry`] 里的键）。
pub const GAME_ID: &str = ::daijia::Daijia::ID;

impl GameServer for DaijiaServer {
    fn engine(&self) -> &dyn GameEngine {
        self.engine.as_ref()
    }

    fn config_hash(&self) -> &'static str {
        daijia::config::config_hash()
    }

    fn on_new_player<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        seed: u64,
    ) -> BoxFuture<'a, Result<NewPlayer, ApiError>> {
        Box::pin(async move {
            let initial = self.engine.new_state(seed, &Value::Null);
            // 新账号夜晚储备从上限开始（`refill.charge_cap`）；出车令规格未定，保持 0。
            let inserted = sqlx::query(
                "INSERT INTO saves (player_id, game, data, charges) VALUES ($1, $2, $3::jsonb, $4) \
                 ON CONFLICT (player_id, game) DO NOTHING",
            )
            .bind(player_id)
            .bind(GAME_ID)
            .bind(initial.to_string())
            .bind(daijia::config::cfg().refill.charge_cap)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            let created = inserted == 1;
            if created {
                // 玩家刚建好：读 handlers 刚插进去的城市，把玩家分进一个片区。
                let (city,): (String,) =
                    sqlx::query_as("SELECT city FROM players WHERE id = $1")
                        .bind(player_id)
                        .fetch_one(&mut *tx)
                        .await?;
                district::assign::assign_player_to_district(tx, player_id, &city).await?;
            }
            Ok(NewPlayer {
                state: initial,
                created,
            })
        })
    }

    fn before_start<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        state: &'a mut Value,
        now_ms: i64,
    ) -> BoxFuture<'a, Result<BeforeStart, ApiError>> {
        Box::pin(async move {
            let mut ext = load_ext(tx, player_id).await?;
            // 先把待入账的流水入账，再按时间补充储备；没有储备不能开夜。
            let data_changed =
                save_ext::apply_pending_ledger(tx, player_id, &mut ext, state, now_ms).await?;
            save_ext::refill_save(&mut ext, now_ms);
            if ext.charges <= 0 {
                return Err(ApiError::new(Code::NoCharges).with("nextChargeAt", ext.next_charge_at()));
            }
            ext.charges -= 1;

            // 开局上下文：本片区地盘归属（自己和别人占的槽位）。
            let owned = turf_lookup::owned_slots(tx, player_id).await?;
            let turf_owners = turf_lookup::district_turf_owners(tx, player_id).await?;
            write_ext(tx, player_id, &ext).await?;

            let env = json!({ "ownedSlots": owned, "fareBonusPct": 0 });
            let mut snapshot_extra = Map::new();
            snapshot_extra.insert("turfOwners".to_string(), json!(turf_owners));
            snapshot_extra.insert("cumulativeEarned".to_string(), json!(ext.cumulative_earned));
            Ok(BeforeStart {
                env,
                snapshot_extra,
                data_changed,
            })
        })
    }

    fn after_settle<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        run: &'a RunRow,
        outcome: &'a RunOutcome,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        Box::pin(async move {
            settle_ext::add_cumulative_earned(tx, run.player_id, outcome).await?;
            settle_ext::settle_turf_owner_fees(tx, run, &outcome.result).await?;
            Ok(())
        })
    }

    fn apply_pending<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        state: &'a mut Value,
    ) -> BoxFuture<'a, Result<bool, ApiError>> {
        Box::pin(async move {
            let mut ext = load_ext(tx, player_id).await?;
            let changed = save_ext::apply_pending_ledger(tx, player_id, &mut ext, state, crate::base::clock::now_ms()).await?;
            if changed {
                write_ext(tx, player_id, &ext).await?;
            }
            Ok(changed)
        })
    }

    fn after_commit<'a>(&'a self, app: &'a AppState, player_id: i64) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            district::rank::notify_player_rank_changed(&app.pool, &app.ws, &app.ranks, player_id)
                .await;
        })
    }

    fn on_ws_presence<'a>(
        &'a self,
        app: &'a AppState,
        _player_id: i64,
        group_id: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            app.ranks
                .notify_presence_changed(app.pool.clone(), app.ws.clone(), group_id);
        })
    }

    fn routes(&self) -> Router<AppState> {
        routes::router()
    }

    fn check_input(
        &self,
        input: &Value,
        client_checkpoints: Option<&[String]>,
    ) -> Result<(), ApiError> {
        check_run_input(input, client_checkpoints)
    }
}

/// 输入日志的上限（规格 5.5）：条数不超过 2000，若是数组且带 tick，则 tick 在整晚
/// 范围内（0..night::TICKS）且不减；大小不超过 64 KB。检查点序列不超过一晚的采样数、
/// 每条不超过 128 字符。输入形状由 [`Daijia::run`] 再验一次（那边管解析，这边管 400）。
fn check_run_input(
    input: &Value,
    client_checkpoints: Option<&[String]>,
) -> Result<(), ApiError> {
    const MAX_ENTRIES: usize = 2000;
    const MAX_TICK: i64 = daijia::night::TICKS as i64;
    const MAX_BYTES: usize = 64 * 1024;

    if let Some(checkpoints) = client_checkpoints {
        let interval = daijia::config::cfg().night.checkpoint_ticks as usize;
        let max_checkpoints = (daijia::night::TICKS as usize) / interval + 1;
        if checkpoints.len() > max_checkpoints || checkpoints.iter().any(|h| h.len() > 128) {
            return Err(ApiError::new(Code::BadBody));
        }
    }
    if input.to_string().len() > MAX_BYTES {
        return Err(ApiError::new(Code::TooManyInputs));
    }
    let Some(entries) = input.as_array() else {
        // null / 空对象也在这里放行；形状解析由 Daijia::run 做，坏的返回 400。
        if daijia::game::parse_inputs(input).is_err() {
            return Err(ApiError::new(Code::BadBody));
        }
        return Ok(());
    };
    if entries.len() > MAX_ENTRIES {
        return Err(ApiError::new(Code::TooManyInputs));
    }
    let mut last = 0;
    for e in entries {
        let Some(tick) = e.get("tick") else { continue };
        let tick = tick.as_i64().ok_or_else(|| ApiError::new(Code::BadBody))?;
        if !(0..MAX_TICK).contains(&tick) || tick < last {
            return Err(ApiError::new(Code::BadBody));
        }
        last = tick;
    }
    // 数组里的元素也要能读成 Input，坏的返回 400。
    if daijia::game::parse_inputs(input).is_err() {
        return Err(ApiError::new(Code::BadBody));
    }
    Ok(())
}

//! 开局和收工（规格 4.4、5.5）：一局只有一个在跑、版本与配置校验、冻结快照、
//! 事务外重放、去重结算、写库。底座只做这些通用流程；扣资源、开局上下文、
//! 通知都是 [`GameServer`] 钩子（剧本实现在 `games` 模块里）。
//!
//! 重放是纯 CPU 计算，放在阻塞线程池里做，不占处理网络的 tokio 工作线程；同时重跑的
//! 局数不超过 CPU 核数。重放只依赖快照、种子和操作日志，所以 finish 和过期结算先在
//! 事务外重跑，再加锁写入，锁里不做计算。

use std::sync::{Arc, OnceLock};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::Json;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use tokio::sync::Semaphore;

use crate::app::AppState;
use crate::base::error::{json_rejection, ApiError, Code};
use crate::base::game_server::{BeforeStart, GameServer};
use crate::base::metrics;
use crate::base::save::{lock_save, save_back, SaveRow};
use crate::base::session::Session;
use simcore::{CmdError, RunOutcome};

/// 一条正在进行或待结算的局。局按剧本分开（规格 §5.3）：`game` 是剧本 id。
pub struct RunRow {
    pub id: i64,
    pub player_id: i64,
    pub game: String,
    pub seed: i64,
    pub snapshot: Value,
}

/// 同时重跑的局数上限：CPU 核数。多出来的请求排队等，不去抢处理网络的线程。
fn replay_permits() -> &'static Semaphore {
    static PERMITS: OnceLock<Semaphore> = OnceLock::new();
    PERMITS.get_or_init(|| {
        Semaphore::new(std::thread::available_parallelism().map_or(1, |n| n.get()))
    })
}

/// 用快照、种子和操作日志重放一局（在阻塞线程池里）。引擎 panic 也只让这一局失败
/// （DS-30 审查：过期结算任务不能因一局 panic 整个停掉）。
pub async fn replay(
    srv: Arc<dyn GameServer>,
    run: &RunRow,
    input: &Value,
) -> Result<RunOutcome, ApiError> {
    let _permit = replay_permits()
        .acquire()
        .await
        .map_err(|_| ApiError::internal("重跑排队失败"))?;
    let state = run.snapshot["state"].clone();
    let ctx = run.snapshot["ctx"].clone();
    let seed = run.seed;
    let input = input.clone();
    tokio::task::spawn_blocking(move || srv.engine().run(&state, &ctx, seed as u64, &input))
        .await
        .map_err(|_| ApiError::internal("结算引擎 panic"))?
        .map_err(|e| ApiError::internal(format!("结算失败：{e}")))
}

/// 客户端带了配置哈希时必须和服务器当前的一致，否则 426 reload（让页面刷新、重新拉配置）。
/// 没带的（老客户端）不检查。
pub fn check_config_hash(srv: &dyn GameServer, client: Option<&str>) -> Result<(), ApiError> {
    match client {
        Some(h) if h != srv.config_hash() => Err(ApiError::new(Code::Reload)
            .with("simVersion", srv.engine().sim_version() as i32)
            .with("configHash", srv.config_hash())),
        _ => Ok(()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBody {
    pub sim_version: i32,
    /// 页面当前用的玩法配置哈希（带了就要和服务器一致）。
    #[serde(default)]
    pub config_hash: Option<String>,
}

/// 开局响应。`start` / `ctx` 由剧本解释（底座只透传）；给前端的强类型声明在
/// 给前端的强类型声明在剧本侧的 wire 模块（导出文件名不变，仍是 NightStartResp.ts）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStartResp {
    pub night_id: i64,
    pub seed: i64,
    pub start: Value,
    pub ctx: Value,
    pub started_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishBody {
    pub night_id: i64,
    pub input_log: Value,
    pub client_hash: Option<String>,
    /// 客户端按检查点间隔采样的哈希序列；缺此字段说明是旧客户端，返回 426 reload。
    #[serde(default)]
    pub checkpoints: Option<Vec<String>>,
}

/// 开始一局：版本检查 → 配置哈希检查 → 已有进行中的一局则直接返回那一局 → 钩子扣资源、查外部事实 → 冻结快照。
pub async fn start(
    State(state): State<AppState>,
    Path(game): Path<String>,
    session: Session,
    body: Result<Json<StartBody>, JsonRejection>,
) -> Result<Json<RunStartResp>, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    let srv = state.games.get(&game)?;
    let game = srv.engine().id();

    if body.sim_version != srv.engine().sim_version() as i32 {
        return Err(ApiError::new(Code::Reload)
            .with("simVersion", srv.engine().sim_version() as i32));
    }
    check_config_hash(srv.as_ref(), body.config_hash.as_deref())?;

    let mut tx = state.pool.begin().await?;
    let mut save = lock_save(&mut tx, session.player_id, game).await?;
    // 结束的存档不能开新局（规格：破产后只能从头开档，本阶段返回 400 bankrupt）。
    if srv.engine().is_over(&save.data) {
        return Err(ApiError::new(Code::Bankrupt));
    }

    // 已有一局在跑：返回那一局（客户端可以接着跑）。
    let running: Option<(i64, i64, i64, Value)> = sqlx::query_as(
        "SELECT id, seed, (extract(epoch from started_at) * 1000)::bigint, start_snapshot \
         FROM runs WHERE player_id = $1 AND game = $2 AND status = 'running'",
    )
    .bind(session.player_id)
    .bind(game)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((night_id, seed, started_at, snapshot)) = running {
        // 规格：409 的响应里直接带上那一局的 RunStartResp 字段。
        let run = RunStartResp {
            night_id,
            seed,
            start: snapshot["state"].clone(),
            ctx: snapshot["ctx"].clone(),
            started_at,
        };
        let mut err = ApiError::new(Code::NightRunning);
        if let Value::Object(fields) = serde_json::to_value(run).map_err(ApiError::internal)? {
            for (k, v) in fields {
                err = err.with(&k, v);
            }
        }
        return Err(err);
    }

    // 钩子：待入账流水入账、按时间补资源并扣掉一份、查开局的外部事实。
    let now = (state.clock)();
    let started: BeforeStart = srv
        .before_start(&mut tx, session.player_id, &mut save.data, now)
        .await?;

    let seed = rand::thread_rng().next_u32() as i64;
    let ctx = match srv.engine().start_run(&save.data, seed as u64, &started.env) {
        Ok(ctx) => ctx,
        Err(CmdError::Rejected(reason)) => {
            return Err(ApiError::new(Code::CmdRejected).with("reason", reason))
        }
        Err(CmdError::Invalid(e)) => return Err(ApiError::internal(e)),
    };
    let mut snapshot = Map::new();
    snapshot.insert("state".to_string(), save.data.clone());
    snapshot.insert("ctx".to_string(), ctx.clone());
    for (k, v) in started.snapshot_extra {
        snapshot.insert(k, v);
    }

    let inserted: (i64, i64) = sqlx::query_as(
        "INSERT INTO runs (player_id, game, sim_version, seed, config_hash, start_snapshot) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, (extract(epoch from started_at) * 1000)::bigint",
    )
    .bind(session.player_id)
    .bind(game)
    .bind(srv.engine().sim_version() as i32)
    .bind(seed)
    .bind(srv.config_hash())
    .bind(Value::Object(snapshot))
    .fetch_one(&mut *tx)
    .await?;

    save_back(&mut tx, &save, started.data_changed).await?;
    tx.commit().await?;

    Ok(Json(RunStartResp {
        night_id: inserted.0,
        seed,
        start: save.data,
        ctx,
        started_at: inserted.1,
    }))
}

/// 结算一局。客户端只交操作日志（不交结果）；服务器用快照和种子重跑，结果以服务器为准。
/// 重复提交返回第一次的结果，不再入账。
pub async fn finish(
    state: State<AppState>,
    Path(game): Path<String>,
    session: Session,
    body: Result<Json<FinishBody>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let res = finish_inner(state, game, session, body).await;
    if let Err(ref e) = res {
        if e.code == Code::Internal {
            metrics::record_settle_failure(metrics::SETTLE_PATH_FINISH);
        }
    }
    res
}

async fn finish_inner(
    State(state): State<AppState>,
    game: String,
    session: Session,
    body: Result<Json<FinishBody>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let Json(body) = body.map_err(json_rejection)?;
    let srv = state.games.get(&game)?;
    let game = srv.engine().id();
    let Some(checkpoints) = body.checkpoints else {
        return Err(ApiError::new(Code::Reload)
            .with("simVersion", srv.engine().sim_version() as i32));
    };
    srv.as_ref()
        .check_input(&body.input_log, Some(&checkpoints))?;
    if body.client_hash.as_deref().is_some_and(|h| h.len() > 128) {
        return Err(ApiError::new(Code::BadBody));
    }

    // 先不加锁读出这一局，在事务外重跑：快照和种子开局后不再改，重跑结果只取决于它们和操作日志。
    let row: Option<(String, i64, Value, Option<Value>)> = sqlx::query_as(
        "SELECT status, seed, start_snapshot, result FROM runs \
         WHERE id = $1 AND player_id = $2",
    )
    .bind(body.night_id)
    .bind(session.player_id)
    .fetch_optional(&state.pool)
    .await?;
    let (status, seed, snapshot, stored) = row.ok_or_else(|| ApiError::new(Code::NotFound))?;
    if status != "running" {
        // 已经结算过：返回第一次的结果。
        return Ok(Json(stored.unwrap_or(Value::Null)));
    }
    let run_row = RunRow {
        id: body.night_id,
        player_id: session.player_id,
        game: game.to_string(),
        seed,
        snapshot,
    };
    let run = replay(Arc::clone(srv), &run_row, &body.input_log).await?;

    let mut tx = state.pool.begin().await?;
    // 与 start 相同的加锁顺序：先存档，再那一局。同一局的并发提交在这里串行。
    let mut save = lock_save(&mut tx, session.player_id, game).await?;
    let row: Option<(String, Option<Value>)> = sqlx::query_as(
        "SELECT status, result FROM runs WHERE id = $1 AND player_id = $2 FOR UPDATE",
    )
    .bind(body.night_id)
    .bind(session.player_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, stored) = row.ok_or_else(|| ApiError::new(Code::NotFound))?;
    if status != "running" {
        // 重跑期间被别的提交（或过期结算、GM 回档）抢先处理了：返回库里的结果。
        tx.commit().await?;
        return Ok(Json(stored.unwrap_or(Value::Null)));
    }

    let settled = settle_one(
        &mut tx,
        &mut save,
        &run_row,
        srv.as_ref(),
        run,
        &body.input_log,
        body.client_hash.as_deref(),
        Some(&checkpoints),
        "finished",
    )
    .await?;
    let response = settled.response;
    tx.commit().await?;
    srv.after_commit(&state, session.player_id).await;
    Ok(Json(response))
}

/// 结算的结果：对外的响应，以及批量跑需要的数字。
pub struct Settled {
    pub response: Value,
    pub net: i64,
    pub bankrupt: bool,
}

/// 把重放结果写进库。`run` 必须是用这一局的快照、种子和 `input` 重放出来的（[`replay`]）。
/// `client_hash` 为空表示没有客户端哈希（批量跑、过期结算），此时 hashMatch 为 null。
/// 调用方必须已经持有该玩家存档的行锁，并且在同一个事务里。
#[allow(clippy::too_many_arguments)]
pub async fn settle_one(
    conn: &mut PgConnection,
    save: &mut SaveRow,
    run_row: &RunRow,
    srv: &dyn GameServer,
    run: RunOutcome,
    input: &Value,
    client_hash: Option<&str>,
    client_checkpoints: Option<&[String]>,
    status: &str,
) -> Result<Settled, ApiError> {
    // 只有服务器算出的哈希才算数；客户端哈希只用于比对和计数。
    let hash_match = client_hash.map(|h| h == run.hash);
    if hash_match == Some(false) {
        metrics::record_hash_mismatch();
    }

    let (_, old_ch) = crate::base::events::state_day_ch(&save.data);
    save.data = run.state.clone();
    save.version = save_back(conn, save, true).await?;

    // 这一局要写进流水的钱（剧本在 outcome.ledger 里给，amount 带正负号）。
    for entry in &run.ledger {
        sqlx::query("INSERT INTO ledger (player_id, game, amount, kind, run_id) VALUES ($1, $2, $3, $4, $5)")
            .bind(run_row.player_id)
            .bind(&run_row.game)
            .bind(entry.amount)
            .bind(&entry.kind)
            .bind(run_row.id)
            .execute(&mut *conn)
            .await?;
    }
    // 钩子：剧本专有的结算尾巴（累计进存档的专有列、给其他玩家的分成流水）。
    srv.after_settle(conn, run_row, &run).await?;

    let response = json!({
        "result": run.result,
        "version": save.version,
        "hashMatch": hash_match,
        "versionChanged": true,
    });
    sqlx::query(
        "UPDATE runs SET status = $2, settled_at = now(), input_log = $3, \
             client_hash = $4, server_hash = $5, hash_match = $6, result = $7, \
             client_checkpoints = $8, server_checkpoints = $9, checkpoint_ticks = $10 \
         WHERE id = $1",
    )
    .bind(run_row.id)
    .bind(status)
    .bind(input)
    .bind(client_hash)
    .bind(&run.hash)
    .bind(hash_match)
    .bind(&response)
    .bind(client_checkpoints.map(|c| json!(c)))
    .bind(json!(&run.checkpoints))
    .bind(run.checkpoint_ticks as i32)
    .execute(&mut *conn)
    .await?;

    let net = run.result["net"].as_i64().unwrap_or(0);
    // 结束与否由引擎读状态；状态读不出来（测试的假引擎）时退回结算结果里的标志。
    // 真实引擎两者同真同假：end == Bankrupt 时状态里 bankrupt 必为真。
    let bankrupt = srv.engine().is_over(&run.state) || run.result["bankrupt"].as_bool().unwrap_or(false);
    let (day, new_ch) = crate::base::events::state_day_ch(&save.data);
    crate::base::events::record(
        conn,
        run_row.player_id,
        &crate::base::events::GameEvent::NightSettled {
            night_id: run_row.id,
            status: status.to_string(),
            day,
            ch: old_ch, // 这一晚是在哪一章跑的（结算后可能已进下一章）
            net,
            bankrupt,
        },
    )
    .await?;
    if new_ch > old_ch {
        crate::base::events::record(
            conn,
            run_row.player_id,
            &crate::base::events::GameEvent::ChapterCompleted { ch: old_ch, day },
        )
        .await?;
    }

    Ok(Settled {
        response,
        net,
        bankrupt,
    })
}

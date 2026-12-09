//! 剧本在服务端的钩子（规格 §5.2、计划 D2）。底座的流程在固定的点调用；
//! 剧本专有的表和列由剧本自己读写。异步钩子返回 `BoxFuture`，不加 async-trait 依赖。

use axum::Router;
use futures_util::future::BoxFuture;
use serde_json::Value;
use simcore::RunOutcome;
use sqlx::PgConnection;

use crate::app::AppState;
use crate::base::engine::GameEngine;
use crate::base::error::ApiError;
use crate::base::runs::RunRow;

/// [`GameServer::on_new_player`] 的返回。
pub struct NewPlayer {
    /// 初始存档状态。
    pub state: Value,
    /// 存档是这次新建的（老玩家再来登录是 false，不重复记录开局事件、不重新分配）。
    pub created: bool,
}

/// [`GameServer::before_start`] 的返回：开局上下文的外部事实、要并进开局快照的
/// 额外字段、以及存档状态是否被改动（要抬版本号）。
pub struct BeforeStart {
    /// 传给 `GameEngine::start_run` 的外部事实。
    pub env: Value,
    /// 并进开局快照的剧本专有字段（如冻结的外部事实和剧本专有的累计值）。
    pub snapshot_extra: serde_json::Map<String, Value>,
    /// 底座写回存档时是否按「内容变了」抬版本号。
    pub data_changed: bool,
}

/// 剧本在服务端的钩子。每个钩子只出现在底座流程的一个固定调用点。
pub trait GameServer: Send + Sync {
    /// 这个剧本的引擎。
    fn engine(&self) -> &dyn GameEngine;

    /// 服务端当前使用的配置哈希（开局校验、写进 runs.config_hash）。
    fn config_hash(&self) -> &'static str;

    /// 新玩家第一次进这个剧本：给存档发初始状态（种子由底座发）、做剧本自己的分配。
    /// 老玩家再来登录时存档已存在，返回 `created: false`，什么都不改。
    fn on_new_player<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        seed: u64,
    ) -> BoxFuture<'a, Result<NewPlayer, ApiError>>;

    /// 开局前：扣资源、查外部事实。可以就地改写 `state`；
    /// 剧本专有的列由剧本自己写库（同一个事务）。
    fn before_start<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        state: &'a mut Value,
        now_ms: i64,
    ) -> BoxFuture<'a, Result<BeforeStart, ApiError>>;

    /// 结算入库后、提交前。
    fn after_settle<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        run: &'a RunRow,
        outcome: &'a RunOutcome,
    ) -> BoxFuture<'a, Result<(), ApiError>>;

    /// 读存档前，把还没入账的流水并进 state。返回是否改动了 state。
    fn apply_pending<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        player_id: i64,
        state: &'a mut Value,
    ) -> BoxFuture<'a, Result<bool, ApiError>>;

    /// 提交后（事务外）：通知类副作用。
    fn after_commit<'a>(&'a self, app: &'a AppState, player_id: i64) -> BoxFuture<'a, ()>;

    /// 有人连上或断开 WS（底座不认识榜单，剧本自己决定要不要推送）。
    fn on_ws_presence<'a>(&'a self, app: &'a AppState, player_id: i64, group_id: i64)
        -> BoxFuture<'a, ()>;

    /// 这个剧本专有的路由（路径由剧本定；底座的路由表 merge 它）。
    fn routes(&self) -> Router<AppState>;

    /// 校验收工提交的输入形状（形状由剧本定；
    /// 顺带校验客户端检查点序列的条数与长度）。
    fn check_input(&self, input: &Value, client_checkpoints: Option<&[String]>)
        -> Result<(), ApiError>;
}

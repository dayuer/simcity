//! `simcore::Game` 的对象安全包装（规格 §5.2、计划 D2）。服务端只认这里的
//! `GameEngine`：测试可以注入自己的引擎，正式引擎是 [`GameImpl`] 包住剧本实现。

use std::marker::PhantomData;

use serde_json::Value;
use simcore::{CmdError, Game, RunOutcome};

/// 服务端用的引擎接口：`simcore::Game` 的动态分发版本（同步；重跑在阻塞线程池里做）。
pub trait GameEngine: Send + Sync {
    fn id(&self) -> &'static str;
    fn sim_version(&self) -> u32;
    fn new_state(&self, seed: u64, opts: &Value) -> Value;
    fn apply_command(&self, state: &Value, cmd: &Value) -> Result<Value, CmdError>;
    fn start_run(&self, state: &Value, seed: u64, env: &Value) -> Result<Value, CmdError>;
    fn run(&self, start: &Value, ctx: &Value, seed: u64, input: &Value)
        -> Result<RunOutcome, String>;
    fn is_over(&self, state: &Value) -> bool;
}

/// 把任何一个 `simcore::Game` 包成 `dyn GameEngine`。
pub struct GameImpl<G: Game>(PhantomData<fn() -> G>);

impl<G: Game> GameImpl<G> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<G: Game> Default for GameImpl<G> {
    fn default() -> Self {
        Self::new()
    }
}

impl<G: Game> GameEngine for GameImpl<G> {
    fn id(&self) -> &'static str {
        G::ID
    }
    fn sim_version(&self) -> u32 {
        G::SIM_VERSION
    }
    fn new_state(&self, seed: u64, opts: &Value) -> Value {
        G::new_state(seed, opts)
    }
    fn apply_command(&self, state: &Value, cmd: &Value) -> Result<Value, CmdError> {
        G::apply_command(state, cmd)
    }
    fn start_run(&self, state: &Value, seed: u64, env: &Value) -> Result<Value, CmdError> {
        G::start_run(state, seed, env)
    }
    fn run(&self, start: &Value, ctx: &Value, seed: u64, input: &Value) -> Result<RunOutcome, String> {
        G::run(start, ctx, seed, input)
    }
    fn is_over(&self, state: &Value) -> bool {
        G::is_over(state)
    }
}

/// 为新开局或重开一家生成随机地图种子（每个玩家每局全新模块化地图）。
/// 0 是「未指定」，`city::MAP_SEED` 是确定性测试的固定种子，都要避开。
/// 这是「给新玩家发种子」，不是规则；规则只管 `new_state(seed)`。
pub fn new_player_seed() -> u64 {
    let mut seed: u32 = rand::random();
    if seed == 0 || seed == city::MAP_SEED {
        seed = seed.wrapping_add(1).max(1);
    }
    seed as u64
}

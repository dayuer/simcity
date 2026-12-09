//! 剧本接口（规格 §5.1）。服务端和 wasm 包装只认它；进出都是 JSON，剧本内部用强类型。

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdError {
    /// 存档、快照或上下文读不出来：服务端 500。
    Invalid(String),
    /// 规则不允许：服务端 400，字符串原样给客户端。
    Rejected(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    pub kind: String,
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub state: Value,
    /// 原样回给客户端的结算。
    pub result: Value,
    pub hash: String,
    /// 回合制剧本可以为空。
    pub checkpoints: Vec<String>,
    pub checkpoint_ticks: u32,
    /// 这一局要写进流水的钱。
    pub ledger: Vec<LedgerEntry>,
}

pub trait Game {
    const ID: &'static str;
    const SIM_VERSION: u32;

    fn new_state(seed: u64, opts: &Value) -> Value;
    fn apply_command(state: &Value, cmd: &Value) -> Result<Value, CmdError>;
    /// 开一局：校验能不能开，给出这一局的上下文。`env` 是服务端查好的外部事实，由剧本自己解释。
    fn start_run(state: &Value, seed: u64, env: &Value) -> Result<Value, CmdError>;
    /// 用开局快照 + 上下文 + 种子 + 玩家操作日志重放出结果。纯函数。
    fn run(start: &Value, ctx: &Value, seed: u64, input: &Value) -> Result<RunOutcome, String>;
    /// 存档是否已经结束（不能再开局）。
    fn is_over(state: &Value) -> bool;
}

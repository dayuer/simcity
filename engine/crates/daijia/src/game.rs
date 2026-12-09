//! 代驾剧本的 `simcore::Game` 实现（规格 §5.1、计划 D1）。只做序列化和格式转换；
//! 规则只在 `crate` 的 night / command 模块里，这里一个业务判断都不加。
//! 逻辑从 server/src/engine.rs 原样搬来，错误字符串和字节形状保持不变。

use serde_json::{json, Value};
use simcore::{CmdError, Game, RunOutcome};

use crate::command::{apply_command, CmdError as RuleError, Command};
use crate::night::run_night_with_checkpoints;
use crate::types::{new_state_with_seed, Input, NightCtx, NightEnd, State};

/// 把操作日志转成 `sim` 的输入。`null` 和空对象视为没有操作；否则必须是数组。
/// 服务端在收工前预检输入形状（坏的返回 400），真正的解析在 [`Game::run`] 里。
pub fn parse_inputs(log: &Value) -> Result<Vec<Input>, String> {
    match log {
        Value::Null => Ok(Vec::new()),
        Value::Object(m) if m.is_empty() => Ok(Vec::new()),
        Value::Array(items) => items
            .iter()
            .map(|v| serde_json::from_value::<Input>(v.clone()).map_err(|e| e.to_string()))
            .collect(),
        _ => Err("inputLog 必须是数组".to_string()),
    }
}

/// 存档 JSON 读不出来时的错误（服务端 500），措辞和原来一致。
fn invalid_state(e: serde_json::Error) -> CmdError {
    CmdError::Invalid(format!("存档格式错误：{e}"))
}

/// 规则拒绝原因：sim 的错误名（snake_case），例如 not_enough_cash。
fn rejected_reason(e: RuleError) -> CmdError {
    let reason = serde_json::to_value(e)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "rejected".to_string());
    CmdError::Rejected(reason)
}

/// 存档里的状态是否已经破产（不能再开局）。
fn is_over_state(st: &State) -> bool {
    st.bankrupt
}

/// 代驾剧本：白天命令、跑一晚和开局上下文的实现。
pub struct Daijia;

impl Game for Daijia {
    const ID: &'static str = "daijia";
    const SIM_VERSION: u32 = crate::SIM_VERSION;

    fn new_state(seed: u64, _opts: &Value) -> Value {
        serde_json::to_value(new_state_with_seed(seed as u32)).expect("sim 的状态可以序列化")
    }

    fn apply_command(state: &Value, cmd: &Value) -> Result<Value, CmdError> {
        let mut st: State = serde_json::from_value(state.clone()).map_err(invalid_state)?;
        st.migrate_legacy();
        // 命令格式不对是客户端的错，按规则拒绝（400），不是服务器错误。
        let Ok(command) = serde_json::from_value::<Command>(cmd.clone()) else {
            return Err(CmdError::Rejected("bad_command".to_string()));
        };
        match apply_command(&mut st, &command) {
            Ok(()) => {
                let next = serde_json::to_value(&st).map_err(|e| CmdError::Invalid(e.to_string()))?;
                Ok(next)
            }
            Err(e) => Err(rejected_reason(e)),
        }
    }

    fn start_run(state: &Value, _seed: u64, env: &Value) -> Result<Value, CmdError> {
        let st: State = serde_json::from_value(state.clone()).map_err(invalid_state)?;
        if is_over_state(&st) {
            return Err(CmdError::Rejected("bankrupt".to_string()));
        }
        // 和 routes/night.rs 现在拼的 ctx 字节相同。
        Ok(json!({
            "ownedSlots": env["ownedSlots"],
            "fareBonusPct": 0,
        }))
    }

    fn run(start: &Value, ctx: &Value, seed: u64, input: &Value) -> Result<RunOutcome, String> {
        let mut st: State =
            serde_json::from_value(start.clone()).map_err(|e| format!("存档格式错误：{e}"))?;
        st.migrate_legacy();
        let ctx: NightCtx =
            serde_json::from_value(ctx.clone()).map_err(|e| format!("ctx 格式错误：{e}"))?;
        let inputs = parse_inputs(input)?;
        let (r, checkpoints) = run_night_with_checkpoints(&st, &ctx, seed as u32, &inputs);

        let mut result = serde_json::to_value(&r).map_err(|e| e.to_string())?;
        // 服务器用到的两个字段：是否破产（批量跑、开夜的判断），以及净赚（累计净赚）。
        result["bankrupt"] = json!(r.end == NightEnd::Bankrupt);
        Ok(RunOutcome {
            state: serde_json::to_value(&r.state).map_err(|e| e.to_string())?,
            result,
            hash: format!("{:016x}", simcore::state_hash(&r.state)),
            checkpoints,
            checkpoint_ticks: crate::config::cfg().night.checkpoint_ticks,
            // sim 的地盘费还没有实现（DS-53），目前没有要入账的流水。
            ledger: Vec::new(),
        })
    }

    fn is_over(state: &Value) -> bool {
        match serde_json::from_value::<State>(state.clone()) {
            Ok(st) => is_over_state(&st),
            // 读不出来的存档交给 run / start_run 报 Invalid（500）；这里按未结束处理。
            Err(_) => false,
        }
    }
}

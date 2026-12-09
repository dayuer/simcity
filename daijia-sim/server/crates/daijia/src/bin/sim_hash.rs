//! 原生侧的确定性检查程序。
//! 从标准输入读用例（每行一个 JSON），对每个用例输出一行哈希结果。
//! 用例格式与 scripts/determinism.mjs 生成的一致：
//!   {"state": State, "cmds": [Command...], "ctx": NightCtx, "seed": u32, "inputs": [Input...]}
//! 输出格式：`<每条命令的结果>|<命令后状态哈希>|<夜结果哈希>`，命令结果为 ok 或错误码。

use std::io::{self, BufRead, Write};

use serde::Deserialize;
use serde_json::Value;

use daijia::json;

#[derive(Deserialize)]
struct Case {
    state: Value,
    cmds: Vec<Value>,
    ctx: Value,
    seed: u32,
    inputs: Vec<Value>,
}

fn run_case(case: &Case) -> Result<String, String> {
    let mut state = case.state.to_string();
    let mut outcomes: Vec<String> = Vec::with_capacity(case.cmds.len());
    for cmd in &case.cmds {
        let out: Value = serde_json::from_str(&json::apply_command_json(&state, &cmd.to_string())?)
            .map_err(|e| e.to_string())?;
        if let Some(s) = out.get("state") {
            state = s.to_string();
            outcomes.push("ok".to_string());
        } else {
            let code = out
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            outcomes.push(code);
        }
    }
    let state_hash = json::state_hash_json(&state)?;
    let ctx = case.ctx.to_string();
    let inputs = Value::Array(case.inputs.clone()).to_string();
    let result = json::run_night_json(&state, &ctx, case.seed, &inputs)?;
    let night_hash = json::night_hash_json(&result)?;
    Ok(format!("{}|{}|{}", outcomes.join(","), state_hash, night_hash))
}

fn main() {
    // `sim_hash --config-hash`：只打印当前（内置默认）玩法配置的哈希，确定性检查拿它和 wasm 侧比。
    if std::env::args().any(|a| a == "--config-hash") {
        println!("{}", daijia::config::config_hash());
        return;
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for (n, line) in stdin.lock().lines().enumerate() {
        let line = line.expect("read stdin");
        if line.trim().is_empty() {
            continue;
        }
        let case: Case = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("case {n}: bad JSON: {e}"));
        let row = run_case(&case).unwrap_or_else(|e| panic!("case {n}: {e}"));
        writeln!(out, "{row}").expect("write stdout");
    }
}

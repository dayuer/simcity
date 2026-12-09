//! compare-proto.mjs 用：逐行读 {state, ctx, seed, inputs?}（NDJSON），每行跑一晚
//! （不给 inputs 就空操作、自动派单跑完），输出一晚统计 {done, lost, net, end, pickup}。
//! pickup 是平均接驾时间（游戏分钟），引导热区的对照实验用。

use std::io::{BufRead, Write};

use serde::Serialize;
use daijia::night::run_night;
use daijia::types::{Input, NightCtx, State};

#[derive(Serialize)]
struct Row {
    day: u32,
    done: u32,
    lost: u32,
    net: i64,
    end: String,
    /// 平均接驾时间（游戏分钟）；没有完成单时为空。
    pickup: Option<f64>,
}

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for line in stdin.lock().lines() {
        let line = line.expect("读行");
        if line.trim().is_empty() {
            continue;
        }
        let case: serde_json::Value = serde_json::from_str(&line).expect("用例是 JSON");
        let state: State = serde_json::from_value(case["state"].clone()).expect("state 反序列化");
        let ctx: NightCtx = serde_json::from_value(case["ctx"].clone()).expect("ctx 反序列化");
        let seed = case["seed"].as_u64().expect("seed") as u32;
        let inputs: Vec<Input> = match case.get("inputs") {
            Some(v) => serde_json::from_value(v.clone()).expect("inputs 反序列化"),
            None => Vec::new(),
        };
        let r = run_night(&state, &ctx, seed, &inputs);
        let pickup = if r.state.stat.wait_n > 0 {
            Some(r.state.stat.wait_sum / r.state.stat.wait_n as f64)
        } else {
            None
        };
        let row = Row {
            day: case["state"]["day"].as_u64().unwrap_or(0) as u32,
            done: r.done,
            lost: r.lost,
            net: r.net,
            end: format!("{:?}", r.end),
            pickup,
        };
        writeln!(out, "{}", serde_json::to_string(&row).expect("序列化")).expect("写行");
    }
}

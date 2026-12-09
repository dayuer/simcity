//! 比对测试用（tests/orders.test.mjs）：从夜晚开始跑 N 个 tick（不收工），
//! 把订单生成轨迹和现场快照打成一行 JSON。stdin 吃一个用例，stdout 吐结果。

use std::io::Read;

use daijia::night::run_prefix;
use daijia::types::{NightCtx, State};

fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).expect("读 stdin");
    let case: serde_json::Value = serde_json::from_str(&s).expect("用例是 JSON");
    let state: State = serde_json::from_value(case["state"].clone()).expect("state 反序列化");
    let ctx: NightCtx = serde_json::from_value(case["ctx"].clone()).expect("ctx 反序列化");
    let seed = case["seed"].as_u64().expect("seed") as u32;
    let ticks = case["ticks"].as_u64().expect("ticks") as u32;
    let out = run_prefix(&state, &ctx, seed, ticks);
    println!("{}", serde_json::to_string(&out).expect("序列化"));
}

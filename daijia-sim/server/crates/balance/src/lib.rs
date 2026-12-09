//! 平衡机器人 · 因果体检（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md）。
//! 一次只改一个白天经营决策，同一批种子跑 A / B 两组，看结果方向是否符合真实运营。
//! 只在离线用，不进 wasm，不进服务端。

pub mod metrics;
pub mod policy;
pub mod probe;
pub mod report;
pub mod stats;

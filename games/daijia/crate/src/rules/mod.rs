//! 阶段 0 定稿玩法的规则数据，从原型 index.html 逐项移植（DS-37）。
//! 本模块只有数据和纯函数：夜间怎么用这些数据在 `night` 模块（DS-38/39）。
//! 与原型的比对基准在 `tests/fixtures/proto-rules.json`（由 tools/prototype/export-proto-rules.mjs 导出），
//! 比对测试在 `tests/proto_rules.rs`。改这里的数值必须先改原型并重新导出。

pub mod accident;
pub mod alliance;
pub mod buffs;
pub mod cards;
pub mod chapters;
pub mod characters;
pub mod constants;
pub mod contract;
pub mod insurance;
pub mod decisions;
pub mod demand;
pub mod equipment;
pub mod events;
pub mod jump;
pub mod lawsuit;
pub mod ops;
pub mod platform;
pub mod reputation;
pub mod retention;
pub mod rivals;
pub mod system;
pub mod tiers;
pub mod title;

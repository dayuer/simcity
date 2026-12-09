//! 各剧本共用的确定性底座：随机数和状态哈希。不认识任何业务。

pub mod game;
pub mod hash;
pub mod rng;

pub use game::{CmdError, Game, LedgerEntry, RunOutcome};
pub use hash::{fnv1a64, state_hash};
pub use rng::Rng;

//! W4 跨周官司（江城第一 §3.3，w4-decide：三选一 + 几周后出结果）。
//!
//! 伤人重事故之后，伤者可能起诉。法院看司机和公司是不是「雇佣关系」：公司管排班
//! 派单，基本会被认定为执行职务、公司担责；**多层转单**（单子经万象聚合平台进来）
//! 的最说不清，公司更难全身而退。玩家在白天三选一：
//! - 请律师：先付律师费，胜率最高；
//! - 和解：赔一笔固定的和解款，不赌胜率，一周内结案；
//! - 硬扛：不花钱，赌法院判不下来；输了要连诉讼费一起赔。
//!
//! 判决几周后回来，上「江城晚报」（界面在 DS-218）。
//! 数值为初值，平衡回归归 DS-218。

use crate::config::cfg;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 官司的应对方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LawsuitStrategy {
    /// 请律师：先付律师费，胜率最高。
    Lawyer,
    /// 庭外和解：赔一笔和解款，不赌胜率，一周内结案。
    Settle,
    /// 硬扛：不花钱，赌；输了连诉讼费一起赔。
    Tough,
}

impl LawsuitStrategy {
    /// 按选项下标取策略（0 请律师 / 1 和解 / 2 硬扛，和拍板事件的下标习惯一致）。
    pub fn from_choice(i: u32) -> Option<LawsuitStrategy> {
        match i {
            0 => Some(LawsuitStrategy::Lawyer),
            1 => Some(LawsuitStrategy::Settle),
            2 => Some(LawsuitStrategy::Tough),
            _ => None,
        }
    }

    /// 选这个策略当场要付的钱（律师费 / 0 / 0）。
    pub fn fee(self) -> i64 {
        match self {
            LawsuitStrategy::Lawyer => cfg().lawsuit.lawyer_fee,
            LawsuitStrategy::Settle | LawsuitStrategy::Tough => 0,
        }
    }
}


/// 伤者索赔额：事故定损的一半，夹在 6–40 万之间。
pub fn suit_claim(accident_claim: i64) -> i64 {
    (accident_claim / 2).clamp(60_000, 400_000)
}

/// 某策略在给定转单层数下公司全身而退的胜率。和解不赌（按达成和解处理，记 1.0）。
pub fn win_p(strategy: LawsuitStrategy, layers: u32) -> f64 {
    let base = match strategy {
        LawsuitStrategy::Lawyer => cfg().lawsuit.lawyer_win,
        LawsuitStrategy::Settle => return 1.0,
        LawsuitStrategy::Tough => cfg().lawsuit.tough_win,
    };
    (base - f64::from(layers.saturating_sub(1)) * cfg().lawsuit.layer_penalty).max(0.0)
}

/// 和解金额。
pub fn settle_amount(claim: i64) -> i64 {
    (claim as f64 * cfg().lawsuit.settle_share).round() as i64
}

/// 硬扛判输时要赔的钱（判赔 + 诉讼费）。
pub fn tough_loss(claim: i64) -> i64 {
    (claim as f64 * cfg().lawsuit.tough_loss_mult).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_strategies_differ_in_cost_and_odds() {
        // 花费：请律师当场 8,000、和解按比例、硬扛不先花钱
        assert_eq!(LawsuitStrategy::Lawyer.fee(), cfg().lawsuit.lawyer_fee);
        assert_eq!(LawsuitStrategy::Tough.fee(), 0);
        // 按比例算的，别写死：随 config 调（DS-306 改过 settle_share / tough_loss_mult）
        assert_eq!(settle_amount(200_000), (200_000.0 * cfg().lawsuit.settle_share).round() as i64);
        assert_eq!(tough_loss(200_000), (200_000.0 * cfg().lawsuit.tough_loss_mult).round() as i64);
        // 胜率：律师最高、硬扛最低，且随转单层数下降
        assert!(win_p(LawsuitStrategy::Lawyer, 1) > win_p(LawsuitStrategy::Tough, 1));
        assert!(win_p(LawsuitStrategy::Lawyer, 1) - win_p(LawsuitStrategy::Tough, 1) > 0.3);
        assert!(win_p(LawsuitStrategy::Lawyer, 2) < win_p(LawsuitStrategy::Lawyer, 1));
        assert!(win_p(LawsuitStrategy::Tough, 3) <= win_p(LawsuitStrategy::Tough, 2));
        // 和解不赌
        assert_eq!(win_p(LawsuitStrategy::Settle, 1), 1.0);
    }

    #[test]
    fn suit_claim_is_half_the_accident_claim_within_bounds() {
        assert_eq!(suit_claim(500_000), 250_000);
        assert_eq!(suit_claim(100_000), 60_000);
        assert_eq!(suit_claim(900_000), 400_000);
    }

    #[test]
    fn choices_map_to_strategies() {
        assert_eq!(LawsuitStrategy::from_choice(0), Some(LawsuitStrategy::Lawyer));
        assert_eq!(LawsuitStrategy::from_choice(1), Some(LawsuitStrategy::Settle));
        assert_eq!(LawsuitStrategy::from_choice(2), Some(LawsuitStrategy::Tough));
        assert_eq!(LawsuitStrategy::from_choice(3), None);
    }
}

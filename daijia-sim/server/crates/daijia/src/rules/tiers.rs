//! 司机等级（P0-3：青铜 → 白银 → 黄金 → 王者）。
//! 等级由星级 + 累计完成单数共同决定；用于派单优先级、VIP/长途准入、按等级设抽成。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 司机等级，按从低到高排序（支持直接 `>=` / `<` 比较）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DriverTier {
    Bronze = 0,
    Silver = 1,
    Gold = 2,
    King = 3,
}

impl DriverTier {
    /// 转为数组下标（0..4）。
    pub const fn idx(self) -> usize {
        self as usize
    }

    /// 所有等级按从低到高排列。
    pub const ALL: [DriverTier; 4] = [
        DriverTier::Bronze,
        DriverTier::Silver,
        DriverTier::Gold,
        DriverTier::King,
    ];
}

pub use crate::config::TierDef;
use crate::config::cfg;

/// 按星级和累计完成单数计算司机当前等级。
pub fn driver_tier(stars: f64, orders: u32) -> DriverTier {
    for def in cfg().tiers.defs.iter().rev() {
        if stars + 1e-9 >= def.min_stars && orders >= def.min_orders {
            return def.tier;
        }
    }
    DriverTier::Bronze
}

/// 取指定等级的定义。
pub fn tier_def(tier: DriverTier) -> &'static TierDef {
    &cfg().tiers.defs[tier.idx()]
}

/// 取下一等级的定义（王者已满级，返回 None）。
pub fn next_tier_def(tier: DriverTier) -> Option<&'static TierDef> {
    cfg().tiers.defs.get(tier.idx() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_thresholds_match_stars_and_orders() {
        // 新手开局：★4.70, 0 单 -> 青铜
        assert_eq!(driver_tier(4.70, 0), DriverTier::Bronze);
        // 单数够但星级不够，仍为上一档
        assert_eq!(driver_tier(4.65, 20), DriverTier::Bronze);
        // 达到白银：★4.70 + 5 单
        assert_eq!(driver_tier(4.70, 5), DriverTier::Silver);
        // 达到黄金：★4.70 + 22 单
        assert_eq!(driver_tier(4.70, 21), DriverTier::Silver);
        assert_eq!(driver_tier(4.70, 22), DriverTier::Gold);
        // 熟手初始条件即达黄金
        assert_eq!(driver_tier(4.85, cfg().tiers.senior_init_orders()), DriverTier::Gold);
        // 王者需要 ★4.85 + 60 单
        assert_eq!(driver_tier(4.84, 60), DriverTier::Gold);
        assert_eq!(driver_tier(4.85, 59), DriverTier::Gold);
        assert_eq!(driver_tier(4.85, 60), DriverTier::King);
    }

    #[test]
    fn vip_long_and_dispatch_bonus_increase_with_tier() {
        assert!(!tier_def(DriverTier::Bronze).vip_long);
        assert!(!tier_def(DriverTier::Silver).vip_long);
        assert!(tier_def(DriverTier::Gold).vip_long);
        assert!(tier_def(DriverTier::King).vip_long);
        assert!(tier_def(DriverTier::King).dispatch_bonus > tier_def(DriverTier::Gold).dispatch_bonus);
        assert!(tier_def(DriverTier::Gold).dispatch_bonus > tier_def(DriverTier::Silver).dispatch_bonus);
    }
}

//! 系统服务费（DS-286，规格 2026-11-22-labor-costs §3）：
//! 调度系统按近 `fee_window_nights` 晚完成单数在 `system.fee_tiers` 里分档，按单收费；
//! 有热区预测时每单再加 `heat_per_order` 的算力费。

use crate::config::cfg;

/// 近 `total` 单落在第几档（下标）。档位起点严格递增，第一档从 0 起。
pub fn tier_of(total: u32) -> usize {
    let mut idx = 0;
    for (i, t) in cfg().system.fee_tiers.iter().enumerate() {
        if f64::from(total) >= t[0] {
            idx = i;
        } else {
            break;
        }
    }
    idx
}

/// 每单费率（元/单），不含热区预测附加费。
pub fn rate_for(total: u32) -> f64 {
    cfg().system.fee_tiers[tier_of(total)][1]
}

/// 档位名（默认三档：基础 / 标准 / 企业）。换档提示用。
pub fn tier_name(idx: usize) -> &'static str {
    match idx {
        0 => "基础档",
        1 => "标准档",
        2 => "企业档",
        _ => "更高档",
    }
}

/// 一晚的系统服务费：当晚完成单数 ×（费率 + 热区预测附加费）。
pub fn night_fee(done: u32, heat: bool, total: u32) -> f64 {
    let rate = rate_for(total) + if heat { cfg().system.heat_per_order } else { 0.0 };
    f64::from(done) * rate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_charge_by_recent_30_night_orders() {
        // 1,500 以下 ¥0.3；1,500–3,000 ¥0.4；3,000 以上 ¥2.9
        assert_eq!(rate_for(0), 0.3);
        assert_eq!(rate_for(1_499), 0.3);
        assert_eq!(rate_for(1_500), 0.4);
        assert_eq!(rate_for(2_999), 0.4);
        assert_eq!(rate_for(3_000), 2.9);
        // 按单收：100 单 × 费率
        assert_eq!(night_fee(100, false, 1_499), 30.0);
        assert_eq!(night_fee(100, false, 1_500), 40.0);
        assert_eq!(night_fee(100, false, 3_000), 290.0);
    }

    #[test]
    fn heat_forecast_adds_thirty_cents_per_order() {
        assert_eq!(night_fee(100, true, 1_500), 70.0);
        assert_eq!(night_fee(0, true, 1_500), 0.0);
    }
}

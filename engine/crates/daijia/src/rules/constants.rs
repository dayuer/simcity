//! 全局常量与定价、抽成、星期表。数值与原型 index.html 的 constants 段一致。

use crate::config::cfg;
pub use crate::config::{FarePlan, PriceTier, TakeTier};

/// 一个地块的像素边长。
pub const TILE: u32 = 8;
/// 竞争对手的名字（架空）。
pub const RIVAL: &str = "快马代驾";

/// 星期文案，周一在前。
pub const DOW: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
/// 招人时司机名字的候选池（用完按先后复用）。
pub const DRIVER_NAMES: [&str; 20] = [
    "老张", "小李", "王师傅", "刘哥", "陈师傅", "小赵", "孙姐", "周哥", "吴师傅", "郑哥",
    "小马", "黄师傅", "老何", "杨哥", "小林", "许师傅", "老韩", "冯姐", "曹师傅", "小邓",
];

/// 某个游戏分钟落在第几档起步价。
pub fn fare_tier_of(t_min: f64) -> usize {
    cfg().fare.tier_from_min.iter().rposition(|&from| t_min >= from).unwrap_or(0)
}

/// 车费构成明细。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FareBreakdown {
    pub base: f64,
    pub extra_km: f64,
    pub wait_fee: f64,
    pub return_fee: f64,
    pub total: f64,
}

/// 按价格方案算一单的车费构成。`t_min` 是下单时刻（游戏分钟），决定起步价档位。
pub fn compute_fare(
    plan: &FarePlan,
    km: f64,
    t_min: f64,
    is_long: bool,
    wait_min: f64,
) -> FareBreakdown {
    let base = plan.base[fare_tier_of(t_min)] as f64;
    let over = (km - plan.base_km).max(0.0);
    // 不足一段按一段算；用一个小容差免得 20.0000001 公里被多算一段
    let blocks = if over > 1e-9 { libm::ceil(over / plan.block_km - 1e-9) } else { 0.0 };
    let extra_km = blocks * plan.block_fee as f64;
    let wait_fee = (wait_min - plan.wait_free_min).max(0.0) * plan.wait_per_min;
    let return_fee = if is_long {
        (base + extra_km) * plan.return_pct
    } else {
        0.0
    };
    FareBreakdown {
        base,
        extra_km,
        wait_fee,
        return_fee,
        total: base + extra_km + wait_fee + return_fee,
    }
}


/// 兼职司机按时薪（元/小时）与天气（是否雨雪/暴雨）决定今晚上线概率（DS-184）。
/// 时薪越高上线率越高，雨雪天明显下降。
pub fn driver_online_prob(hourly_yuan: f64, bad_wx: bool) -> f64 {
    let f = &cfg().fare;
    let base = (f.online_base + hourly_yuan.max(0.0) * f.online_per_yuan).clamp(f.online_base, f.online_cap);
    let wx_mult = if bad_wx { f.online_bad_wx_mult } else { 1.0 };
    (base * wx_mult).clamp(f.online_floor, f.online_cap)
}

/// 估算单个司机的近期时薪（元/小时；未上过工的新人按当前方案和抽成兜底估算）。
pub fn driver_hourly_yuan(state: &crate::types::State, d: &crate::types::Driver) -> f64 {
    if d.nights > 0 {
        (d.last_earn as f64 / cfg().economy.shift_hours).max(0.0)
    } else {
        let p = state.effective_fare_plan().mult;
        let take_idx = state.effective_take(d.tier());
        let f = &cfg().fare;
        let t = f.takes.get(take_idx as usize).map_or(f.take_fallback, |tk| tk.v);
        f.newcomer_hourly_base * p * (1.0 - t)
    }
}

/// 白天展示的「今晚预计上线 N 人」（不轮休司机的上线概率期望之和取整，DS-184）。
pub fn expected_online_drivers(state: &crate::types::State) -> u32 {
    // 今晚的天气是城市事实：雨天和雨雪以上的恶劣天压低上线率
    let bad_wx = matches!(
        crate::calendar::day_info(state).weather,
        "rain" | "storm" | "snow"
    );
    let sum: f64 = state
        .drivers
        .iter()
        .filter(|d| !d.shift_off && !d.training)
        .map(|d| driver_online_prob(driver_hourly_yuan(state, d), bad_wx))
        .sum();
    sum.round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_and_takes_match_source_order() {
        let f = &cfg().fare;
        assert_eq!(f.prices[0].n, "实惠");
        assert_eq!(f.prices[2].mult, 1.25);
        assert_eq!(f.takes[0].v, 0.0);
        assert_eq!(f.takes[3].v, 0.2);
        assert_eq!(cfg().economy.take_morale, [10, 5, 1, -4]);
    }

    #[test]
    fn dow_mult_friday_saturday_are_busy() {
        let m = &cfg().economy.dow_mult;
        assert!(m[0] >= 0.8 && m[0] <= 0.85);
        assert!(m[3] == 1.0);
        assert!(m[4] >= 1.3 && m[4] <= 1.6);
        assert!(m[5] >= 1.3 && m[5] <= 1.6);
        assert!(m[6] == 0.9);
        assert!(m[5] > m[3] && m[3] > m[0]);
    }
}

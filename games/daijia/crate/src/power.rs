//! 地盘挑战战力与胜率判定（规格 3.3）。
//! 全程使用整数与定点运算，保证原生与 WASM 逐位一致。

use crate::config::cfg;
use simcore::rng::Rng;

use crate::types::State;

/// 地头蛇 BUFF 的键名（地盘挑战战力 +10%/层）。
pub const TURF_BUFF_KEY: &str = "turf";

/// 战力缩放基数：1.000 战力对应 1000。
pub const POWER_SCALE: u64 = 1000;

/// 计算玩家当前战力（单位：千分之一战力，即 1.000 战力 = 1000）。
///
/// 公式：Σ(司机星级 × 司机技能) × 装备系数 × (1 + 地头蛇层数 × 10%)
/// - 装备系数从 1.0 起算，每拥有一个系统（司管岗位/heat/station）+0.1
///   （自动派单改版：auto/center 人人常开；DS-170：ebike 改为司机个人购买）
/// - 地头蛇最多叠加 `BUFF_MAX` 层
pub fn state_power(state: &State) -> u64 {
    let driver_sum_micro: u64 = state
        .drivers
        .iter()
        .map(|d| {
            let stars_m = libm::round(d.stars.max(0.0) * 1000.0) as u64;
            let skill_m = libm::round(d.skill.max(0.0) * 1000.0) as u64;
            stars_m.saturating_mul(skill_m)
        })
        .fold(0u64, u64::saturating_add);

    let up = &state.up;
    // 司管按「岗位已开」算一个系统（DS-284：从买断装备改成岗位 + 雇人）
    let equip_count = [state.staff.manager_post, up.heat, up.station]
        .into_iter()
        .filter(|&owned| owned)
        .count() as u64;
    let equip_tenths = 10 + equip_count;

    let turf_stacks = u64::from(
        state
            .buffs
            .get(TURF_BUFF_KEY)
            .copied()
            .unwrap_or(0)
            .min(cfg().economy.buff_max),
    );
    let turf_tenths = 10 + turf_stacks;

    // driver_sum_micro 放大了 10^6，equip_tenths 与 turf_tenths 各放大 10 倍，共 10^8。
    // 除以 10^5（四舍五入）得到放大 10^3 的千分战力。
    let raw = u128::from(driver_sum_micro)
        * u128::from(equip_tenths)
        * u128::from(turf_tenths);
    ((raw + 50_000) / 100_000) as u64
}

/// 胜率（万分比 0..=10_000）：A² / (A² + (1.1 × D)²)。
/// 等价于 100·A² / (100·A² + 121·D²)。进攻方战力为 0 时返回 0。
pub fn win_rate_bps(attacker_power: u64, defender_power: u64) -> u32 {
    if attacker_power == 0 {
        return 0;
    }
    let a2 = u128::from(attacker_power) * u128::from(attacker_power) * 100;
    let d2 = u128::from(defender_power) * u128::from(defender_power) * 121;
    let denom = a2 + d2;
    ((a2 * 10_000 + denom / 2) / denom) as u32
}

/// 用确定性 `Rng` 判定单次挑战是否由进攻方获胜。
pub fn challenge_wins(attacker_power: u64, defender_power: u64, rng: &mut Rng) -> bool {
    if attacker_power == 0 {
        return false;
    }
    let a2 = u128::from(attacker_power) * u128::from(attacker_power) * 100;
    let d2 = u128::from(defender_power) * u128::from(defender_power) * 121;
    let denom = a2 + d2;
    let draw = u128::from(rng.next_u32());
    draw * denom < (a2 << 32)
}

/// 直接以攻防双方 `State` 判定挑战胜负。
pub fn challenge_state(attacker: &State, defender: &State, rng: &mut Rng) -> bool {
    challenge_wins(state_power(attacker), state_power(defender), rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{new_state, Driver};

    fn make_driver(id: u32, stars: f64, skill: f64) -> Driver {
        Driver {
            id,
            name: format!("司机{id}"),
            skill,
            morale: 70,
            stars,
            ..Default::default()
        }
    }

    #[test]
    fn power_matches_spec_formula() {
        let mut st = new_state();
        st.drivers = vec![make_driver(1, 4.7, 1.0), make_driver(2, 4.8, 1.05)];
        // 4.7 * 1.0 + 4.8 * 1.05 = 4.7 + 5.04 = 9.74 -> 9740
        assert_eq!(state_power(&st), 9740);

        // 拥有 2 个系统（1.2 倍）+ 1 层地头蛇（1.1 倍）
        st.staff.manager_post = true;
        st.up.heat = true;
        st.buffs.insert(TURF_BUFF_KEY.to_string(), 1);
        // 9.74 * 1.2 * 1.1 = 12.8568 -> 12857
        assert_eq!(state_power(&st), 12_857);

        // 地头蛇层数上限为 BUFF_MAX (3)
        st.buffs.insert(TURF_BUFF_KEY.to_string(), 99);
        // 9.74 * 1.2 * 1.3 = 15.1944 -> 15194
        assert_eq!(state_power(&st), 15_194);
    }

    #[test]
    fn edge_cases_zero_power() {
        let mut rng = Rng::new(42);
        assert_eq!(win_rate_bps(0, 0), 0);
        assert_eq!(win_rate_bps(0, 5000), 0);
        assert_eq!(win_rate_bps(5000, 0), 10_000);
        assert!(!challenge_wins(0, 0, &mut rng));
        assert!(!challenge_wins(0, 5000, &mut rng));
        assert!(challenge_wins(5000, 0, &mut rng));
    }

    #[test]
    fn equal_power_win_rate_is_about_45_percent() {
        // 理论值：100 / (100 + 121) = 45.2488...%
        assert_eq!(win_rate_bps(10_000, 10_000), 4525);

        let trials = 20_000;
        let mut rng = Rng::new(2026_1119);
        let mut wins = 0u32;
        for _ in 0..trials {
            if challenge_wins(10_000, 10_000, &mut rng) {
                wins += 1;
            }
        }
        let rate = f64::from(wins) / f64::from(trials);
        assert!(
            (0.43..=0.47).contains(&rate),
            "战力相等时进攻方胜率应约 45%，实测 {rate:.4} ({wins}/{trials})"
        );
    }

    #[test]
    fn one_third_power_win_rate_is_about_8_percent() {
        // 理论值：100 / (100 + 121 * 9) = 100 / 1189 = 8.4104...%
        assert_eq!(win_rate_bps(10_000, 30_000), 841);

        let trials = 20_000;
        let mut rng = Rng::new(1999_0303);
        let mut wins = 0u32;
        for _ in 0..trials {
            if challenge_wins(10_000, 30_000, &mut rng) {
                wins += 1;
            }
        }
        let rate = f64::from(wins) / f64::from(trials);
        assert!(
            (0.07..=0.10).contains(&rate),
            "战力只有三分之一时进攻方胜率应约 8%，实测 {rate:.4} ({wins}/{trials})"
        );
    }

    #[test]
    fn challenge_is_deterministic_with_same_seed() {
        let mut a = new_state();
        a.drivers = vec![make_driver(1, 4.7, 1.0)];
        let mut b = new_state();
        b.drivers = vec![make_driver(1, 4.7, 1.0)];

        let mut r1 = Rng::new(777);
        let mut r2 = Rng::new(777);
        let seq1: Vec<bool> = (0..100).map(|_| challenge_state(&a, &b, &mut r1)).collect();
        let seq2: Vec<bool> = (0..100).map(|_| challenge_state(&a, &b, &mut r2)).collect();
        assert_eq!(seq1, seq2);
    }
}

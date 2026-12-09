//! 代驾的路况刷新：把需求曲线、季节天气节日和散场爆单折成每格压力，交给 [`city::roads::RoadState`]
//! 分档、算通行成本（docs/superpowers/specs/2026-11-21-weighted-roads.md §3）。
//!
//! 城市部分（衰减表、档位换算、事件位）在 [`city::roads`]；这里只留剧本自己的两件事：
//! [`refresh`]（跨时段重算的门）和 [`pressure`]（每格压力怎么算）。压力来源：商圈高峰
//! （复用出单的需求曲线）、散场爆单、封桥绕行。整个过程不读随机数，只看 tick、日历、已触发的事件。

use city::roads::ZONES;
use city::{Zone, BRIDGES, RIVER};
use city::{MAP_H, MAP_W};

use super::Night;
use crate::config::cfg;
use crate::rules::demand;

/// 跨进新的路况时段、或者事件有变化时重算成本表。路况关着什么都不做。
pub fn refresh(n: &mut Night) {
    // 道路物理（开关、时段、档位表）是城市事实，在 city::config；加压参数（zone_weight / burst_add）在剧本配置
    if !city::config::cfg().roads.enabled {
        return;
    }
    let t = n.last_min;
    n.roads.expire_bursts(t);
    let epoch = libm::floor((t - f64::from(cfg().night.night_start)) / f64::from(city::config::cfg().roads.epoch_min)) as i64;
    if !n.roads.needs_recompute(epoch) {
        return;
    }
    n.roads.mark_computed(epoch);

    let p = pressure(n, t);
    let cost = n.roads.apply_pressure(&p, &n.city.road_tiles);
    n.paths.set_costs(&cost);
}

/// 每格的路况压力（只有路格可能非 0）。
fn pressure(n: &Night, t: f64) -> Vec<f64> {
    let rc = &cfg().roads;
    let zw = &rc.zone_weight;
    let dow = crate::calendar::demand_dow(&n.info);
    let is_summer = n.info.season == city::calendar::Season::Summer;
    let is_hol = n.react.is_hol;
    let gmax = demand::gmax_for_context(dow, is_summer, is_hol);
    let mut zone_p = [0.0f64; ZONES.len()];
    for (zi, &z) in ZONES.iter().enumerate() {
        let w = match z {
            Zone::Food => zw.food,
            Zone::Night => zw.night,
            Zone::Snack => zw.snack,
            Zone::Cbd => zw.cbd,
            _ => zw.hotel,
        };
        let g = demand::g_for_context(z, t, dow, is_summer, is_hol);
        zone_p[zi] = w * g / gmax * super::spawn::biz_k(n, z);
    }
    for &(zi, _) in n.roads.bursts() {
        zone_p[zi] += rc.burst_add;
    }
    let mut p = vec![0.0f64; (MAP_W * MAP_H) as usize];
    for &(tile, zi, k) in n.roads.reach() {
        p[tile as usize] += zone_p[zi] * k;
    }
    if let Some(closed) = n.roads.bridge() {
        let c = &n.city;
        let spill = city::config::cfg().roads.bridge_spill;
        let y0 = RIVER[0].saturating_sub(spill);
        let y1 = (RIVER[1] + spill).min(MAP_H - 1);
        for (bi, b) in BRIDGES.iter().enumerate() {
            if bi == closed {
                continue;
            }
            for &col in b.cols {
                for y in y0..=y1 {
                    let tile = y * MAP_W + col;
                    let g = c.grid[tile as usize];
                    if g == 1 || g == 3 {
                        p[tile as usize] += city::config::cfg().roads.detour_add;
                    }
                }
            }
        }
    }
    p
}

// 城市部分（RoadState / for_city / on_burst / set_bridge / congestion / 档位换算）在 city::roads；
// 下面这些测试用到 Night（需求曲线、日历），留在代驾。

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::new_state_json;
    use crate::types::{NightCtx, State};
    use city::{Zone, BRIDGES, RIVER};
    use city::path::FREE;

    fn night_on(day: u32) -> Night {
        let mut st: State = serde_json::from_str(&new_state_json()).unwrap();
        crate::night::tests_support::set_night(&mut st, day);
        Night::new(st, NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }, 1)
    }

    /// 跑到某个游戏分钟（整分钟边界上已经 refresh 过）。
    fn run_to(n: &mut Night, minute: f64) {
        while n.last_min < minute {
            super::super::step(n);
        }
    }

    /// 靠近 z 商圈（衰减 ≥ 0.75）的路格的档位总和。5×5 大街区里每条路都挨着某个商圈，
    /// 单格最高档看不出谁在高峰，所以比总和。
    fn level_sum_near(n: &Night, z: Zone) -> u32 {
        let zi = ZONES.iter().position(|&x| x == z).unwrap();
        n.roads.reach().iter().filter(|r| r.1 == zi && r.2 >= 0.75).map(|r| u32::from(n.roads.level()[r.0 as usize])).sum()
    }

    #[test]
    fn bar_street_jams_at_its_saturday_peak_but_not_early_evening() {
        // day 6 = 周六（dow 5）
        let mut n = night_on(6);
        run_to(&mut n, 20.5 * 60.0);
        let early = level_sum_near(&n, Zone::Night);
        run_to(&mut n, 24.4 * 60.0);
        let peak = level_sum_near(&n, Zone::Night);
        assert!(peak >= 1, "周六酒吧街高峰附近应该至少缓行，实际档位总和 {peak}");
        assert!(early < peak, "20:30 的酒吧街（{early}）应该比高峰（{peak}）畅通");
    }

    #[test]
    fn closing_a_bridge_slows_the_other_two() {
        let mut n = night_on(2);
        run_to(&mut n, 19.0 * 60.0);
        let before = n.roads.level().to_vec();
        n.roads.set_bridge(Some(1));
        refresh(&mut n);
        for (bi, b) in BRIDGES.iter().enumerate() {
            if bi == 1 {
                continue;
            }
            let lv = n.roads.level()[(RIVER[0] * MAP_W + b.cols[0]) as usize];
            assert!(lv >= 1, "封中山大桥时 {} 应该至少缓行，实际 {lv}", b.n);
        }
        n.roads.set_bridge(None);
        refresh(&mut n);
        assert_eq!(n.roads.level(), before, "解封后绕行压力应该撤掉");
    }

    #[test]
    fn refresh_is_a_no_op_inside_one_epoch() {
        let mut n = night_on(3);
        run_to(&mut n, 21.0 * 60.0);
        let a = n.paths.costs().to_vec();
        run_to(&mut n, 21.0 * 60.0 + 9.0);
        assert_eq!(a, n.paths.costs(), "同一路况时段内成本表不变");
    }

    #[test]
    fn congestion_lists_only_jammed_road_tiles_in_order() {
        let mut n = night_on(6);
        run_to(&mut n, 24.4 * 60.0);
        let cg = n.roads.congestion();
        assert!(!cg.is_empty());
        assert!(cg.windows(2).all(|w| w[0].0 < w[1].0));
        let c = city::city();
        assert!(cg.iter().all(|&(t, l, k)| (1..=3).contains(&l) && k > FREE && c.road_tiles.contains(&t)));
    }
}

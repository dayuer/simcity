//! 商圈动态溢价（规格 2026-11-21-dispatch-matching.md §5）。
//! 每 surge_win 分钟按 12 个商圈槽扫一次供需比，档位升降带迟滞；
//! 订单生成时乘当前档位，并按价格敏感度抽一次劝退。

use super::{driver, turf_slot_of_lot_in, Night, OrderKind, OrderState, SLOTS};
use crate::config::cfg;
use city::MAP_W;

/// 每个商圈槽的溢价状态。
#[derive(Debug, Clone)]
pub struct SurgeState {
    /// 当前档位下标（指向 dispatch.surge_levels）。
    pub level: Vec<usize>,
    /// 最近 recent_win 分钟内本槽新生成订单的时刻。
    pub recent: Vec<Vec<f64>>,
    /// 下一次扫描的时刻。
    pub next_scan: f64,
}

impl Default for SurgeState {
    fn default() -> Self {
        Self::new()
    }
}

impl SurgeState {
    pub fn new() -> SurgeState {
        SurgeState {
            level: vec![0; SLOTS as usize],
            recent: vec![Vec::new(); SLOTS as usize],
            next_scan: cfg().night.night_start as f64 + cfg().dispatch.surge_win,
        }
    }
}

/// 某槽当前的溢价倍数。
pub fn mult_of_slot(n: &Night, slot: usize) -> f64 {
    cfg().dispatch.surge_levels[n.surge.level[slot]]
}

/// 上限对应的最高档位下标。
fn cap_level(cap: f64) -> usize {
    let lv = &cfg().dispatch.surge_levels;
    lv.iter().rposition(|&x| x <= cap + 1e-9).unwrap_or(0)
}

/// 一次扫描的升降档规则：返回新档位。
pub fn next_level(cur: usize, ratio: f64, cap: f64) -> usize {
    let d = &cfg().dispatch;
    let top = cap_level(cap);
    let lv = if ratio >= d.surge_up {
        cur + 1
    } else if ratio <= d.surge_down {
        cur.saturating_sub(1)
    } else {
        cur
    };
    lv.min(top)
}

/// 劝退概率（规格 §5.5）。
pub fn quit_p(kind: OrderKind, m: f64) -> f64 {
    let d = &cfg().dispatch;
    let sens = match kind {
        OrderKind::Normal => d.sens_normal,
        OrderKind::Vip => d.sens_vip,
        OrderKind::Long => d.sens_long,
    };
    (sens * d.surge_quit_k * (m - 1.0)).clamp(0.0, 1.0)
}

/// 天气加价 × 商圈溢价，再按总封顶截断。
pub fn total_mult(weather: f64, zone: f64) -> f64 {
    (weather * zone).min(cfg().dispatch.surge_total_cap.max(weather))
}

/// 到点就扫一次。在 `step()` 里每 tick 调用。
pub fn maybe_scan(n: &mut Night) {
    if n.t + 1e-9 >= n.surge.next_scan {
        scan(n);
        n.surge.next_scan += cfg().dispatch.surge_win;
    }
}

fn scan(n: &mut Night) {
    let d = &cfg().dispatch;
    let c = std::sync::Arc::clone(&n.city);
    let t = n.t;
    // 最近 recent_win 分钟的生成记录
    for r in &mut n.surge.recent {
        r.retain(|&t0| t - t0 <= d.recent_win);
    }
    // 每槽的场所入口坐标
    let mut slot_venues: Vec<Vec<(i32, i32)>> = vec![Vec::new(); SLOTS as usize];
    for &v in &c.venues {
        slot_venues[turf_slot_of_lot_in(&c, v)].push((c.lots[v].ex as i32, c.lots[v].ey as i32));
    }
    let near = |tile: u32, pts: &[(i32, i32)], r: i32| {
        let (x, y) = ((tile % MAP_W) as i32, (tile / MAP_W) as i32);
        pts.iter().any(|&(px, py)| (px - x).abs() + (py - y).abs() <= r)
    };
    let cap = n.st.surge_cap;
    let mut raised: Vec<usize> = Vec::new();
    for (slot, venues) in slot_venues.iter().enumerate() {
        let waiting = n
            .orders
            .iter()
            .filter(|o| o.state == OrderState::Wait && turf_slot_of_lot_in(&c, o.v) == slot)
            .count() as f64;
        let demand = waiting + d.recent_w * n.surge.recent[slot].len() as f64;
        let supply = n
            .drivers
            .iter()
            .filter(|dr| {
                driver::avail(dr)
                    && (dr.home.is_some_and(|h| super::turf_slot_of_lot(h) == slot)
                        || near(dr.agent.cur_tile(), venues, d.supply_tiles))
            })
            .count() as f64;
        let ratio = demand / supply.max(0.5);
        let cur = n.surge.level[slot];
        let nxt = next_level(cur, ratio, cap);
        if nxt > cur {
            raised.push(slot);
        }
        n.surge.level[slot] = nxt;
    }
    // 升档广播（规格 §5.5）：附近 Idle（不含 Returning）的空闲司机重选蹲守点
    for slot in raised {
        let movers: Vec<usize> = (0..n.drivers.len())
            .filter(|&di| {
                let dr = &n.drivers[di];
                matches!(dr.state, driver::DrState::Idle)
                    && driver::avail(dr)
                    && near(dr.agent.cur_tile(), &slot_venues[slot], d.surge_broadcast_tiles)
            })
            .collect();
        for di in movers {
            driver::send_to_hot(n, di);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use city::city;

    #[test]
    fn levels_step_one_at_a_time_with_hysteresis_and_cap() {
        let d = &cfg().dispatch;
        assert_eq!(next_level(0, d.surge_up, 1.5), 1, "升一档");
        assert_eq!(next_level(1, 99.0, 1.5), 2, "每次最多升一档");
        assert_eq!(next_level(2, (d.surge_up + d.surge_down) / 2.0, 1.5), 2, "中间不动");
        assert_eq!(next_level(2, d.surge_down, 1.5), 1, "降一档");
        assert_eq!(next_level(0, d.surge_down, 1.5), 0, "不会低于 1.0");
        assert_eq!(next_level(2, 99.0, 1.2), 2, "×1.2 封顶 = 下标 2");
        assert_eq!(next_level(3, 99.0, 1.2), 2, "上限调低后立刻压回");
        assert_eq!(next_level(0, 99.0, 1.0), 0, "上限 1.0 = 关");
    }

    #[test]
    fn quit_probability_by_kind() {
        assert!((quit_p(OrderKind::Normal, 1.3) - 0.45).abs() < 1e-9);
        assert!((quit_p(OrderKind::Vip, 1.3) - 0.135).abs() < 1e-9);
        assert_eq!(quit_p(OrderKind::Normal, 1.0), 0.0);
    }

    #[test]
    fn weather_and_zone_multiply_under_total_cap() {
        assert!((total_mult(1.0, 1.2) - 1.2).abs() < 1e-9);
        assert!((total_mult(1.3, 1.2) - 1.56).abs() < 1e-9);
        assert!((total_mult(1.3, 1.5) - cfg().dispatch.surge_total_cap).abs() < 1e-9);
    }

    use crate::night::tests_support::{fresh_night_for_tests, mk_wait_order};

    #[test]
    fn scan_raises_level_where_orders_pile_up() {
        let mut n = fresh_night_for_tests(61);
        n.st.surge_cap = 1.5;
        // 所有司机下线：每个槽供给 0（按 0.5 算）
        for d in &mut n.drivers {
            d.state = driver::DrState::Off;
        }
        let v = city().venues[0];
        let slot = crate::night::turf_slot_of_lot(v);
        // 本槽堆 1 张等着的单：D = 1，r = 1 / 0.5 = 2 → 升档
        n.orders = vec![mk_wait_order(1, v, n.t)];
        scan(&mut n);
        assert_eq!(n.surge.level[slot], 1);
        let other = (slot + 1) % SLOTS as usize;
        assert_eq!(n.surge.level[other], 0, "别的槽不动");
        // 单子没了：r = 0 → 降档
        n.orders.clear();
        scan(&mut n);
        assert_eq!(n.surge.level[slot], 0);
    }

    #[test]
    fn surge_off_keeps_fares_and_rng_stream() {
        // 上限 1.0（关）：档位永远是 0，不抽劝退，没有劝退单
        let mut n = fresh_night_for_tests(62);
        n.st.surge_cap = 1.0;
        for _ in 0..2000 {
            crate::night::step(&mut n);
        }
        assert!(n.surge.level.iter().all(|&l| l == 0));
        assert_eq!(n.stats.surge_quit, 0);
        assert!(n.orders.iter().all(|o| o.surge == 1.0));
    }

    #[test]
    fn surging_zone_pulls_idle_drivers() {
        // 同一个司机、同一个随机种子：给某个槽 ×1.5 后，蹲守点更常落在这个槽
        let pick = |surge_slot: Option<usize>| {
            let mut hits = 0;
            for seed in 0..60u32 {
                let mut n = fresh_night_for_tests(700 + seed);
                n.drivers.truncate(1);
                if let Some(s) = surge_slot {
                    n.surge.level[s] = cfg().dispatch.surge_levels.len() - 1;
                }
                driver::send_to_hot(&mut n, 0);
                let home = n.drivers[0].home.unwrap();
                if Some(crate::night::turf_slot_of_lot(home)) == surge_slot.or(Some(0)) {
                    hits += 1;
                }
            }
            hits
        };
        assert!(pick(Some(0)) > pick(None), "溢价的槽吸引更多司机");
    }

    #[test]
    fn surge_on_busy_night_quits_some_orders() {
        // 爆单夜只有两个司机、上限 1.5：等待单在商圈堆积，档位升上去，
        // 后续落进溢价槽的单按价格敏感度被劝退。
        // 用户量拉到需求曲线的封顶（growth = 0.45 + users/700，上限 2.8）造真忙夜；
        // n_demand 在 Night::new 里算好，改完 users 要重算。
        let mut n = fresh_night_for_tests(63);
        n.st.surge_cap = 1.5;
        n.st.users = 20_000;
        n.n_demand = crate::night::spawn::demand_n(&n);
        n.drivers.truncate(2);
        for _ in 0..2000 {
            crate::night::step(&mut n);
        }
        assert!(n.stats.surge_quit > 0, "爆单夜必有人被溢价劝退");
    }
}

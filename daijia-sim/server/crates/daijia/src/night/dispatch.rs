//! 批处理派单（规格 2026-11-21-dispatch-matching.md §2–§4）。
//!
//! 每 `dispatch.batch_win` 分钟跑一次：
//! 1. 召回：空闲司机按 grid_cell 分桶，每张等着的单只看曼哈顿半径 R 内的桶；
//! 2. 硬过滤：空闲、ETA 上限、等级门槛、体力、不接偏远单；
//! 3. 费用：ETA − 等级减免 − 策略减免，转成整数（加平局序号）；
//! 4. KM 求「派出单数最多、总费用最小」；逐对 driver::assign。
//!
//! 全程不消耗随机数。

use city::km;
use super::{driver, Night, OrderKind, OrderState};
use crate::config::cfg;
use city::MAP_W;
use crate::rules::tiers::{tier_def, DriverTier};

/// 玩家可选的派单策略 key。
pub const STRATEGIES: &[&str] = &["nearest", "quality", "idle", "global"];

/// 费用的整数精度：1 = 0.0001 分钟。
const SCALE: f64 = 10_000.0;

/// 到窗边界就跑一次批处理。在 `step()` 里每 tick 调用。
pub fn maybe_run(n: &mut Night) {
    if n.t + 1e-9 >= n.next_batch {
        let waiting = n.orders.iter().filter(|o| o.state == OrderState::Wait).count();
        run_batch(n);
        n.next_batch += batch_window(&n.st.dispatch_strategy, waiting);
    }
}

/// 下一批的窗长：全局均衡遇到爆单（等着的单够多）改成每个 tick 一批，其余按 `batch_win`。
fn batch_window(strategy: &str, waiting: usize) -> f64 {
    let d = &cfg().dispatch;
    if strategy == "global" && waiting >= d.global_burst_pool as usize {
        d.global_burst_win
    } else {
        d.batch_win
    }
}

/// 偏远单：长途，或公里数 ≥ remote_km。
pub fn is_remote(kind: OrderKind, km: f64) -> bool {
    kind == OrderKind::Long || km >= cfg().dispatch.remote_km
}

/// 预计本单疲劳（规格 §3.2）：接驾骑车 + 开车的每分钟疲劳率读 drivers.fat_to_pickup / fat_driving，
/// 和夜里状态机累计疲劳同一来源。
pub fn est_fatigue(pickup_min: f64, km: f64, wxd_car: f64) -> f64 {
    let d = &cfg().drivers;
    let drive_min = km / (driver::spd_car(wxd_car) * city::config::cfg().map.km_per_tile);
    d.fat_to_pickup * pickup_min + d.fat_driving * drive_min
}

/// 接驾基础费用（分钟）。就近 / 高分 / 久未接单按 ETA 本身，总接驾时间最短；
/// 全局均衡按 ETA² / ETA 上限：同样是整批一起求最优，但远单的代价按平方放大，
/// 「一单 1 分钟、一单 8 分钟」会比「两单各 5 分钟」贵，匹配结果就把接驾时间拉平。
/// 除以上限是为了让它仍是分钟量纲，和等级减免、策略减免能直接相加。
fn base_cost(strategy: &str, eta: f64, cap: f64) -> f64 {
    if strategy == "global" && cap > 0.0 {
        eta * eta / cap
    } else {
        eta
    }
}

/// 策略减免（分钟）。
fn strategy_bonus(strategy: &str, stars: f64, idle_min: f64) -> f64 {
    let d = &cfg().dispatch;
    match strategy {
        "quality" => d.quality_k * ((stars - 4.5) / 0.5).clamp(0.0, 1.0),
        "idle" => d.idle_k * idle_min.clamp(0.0, d.idle_cap),
        _ => 0.0,
    }
}

/// 司机 `di` 能不能接这张单：等级门槛、不接偏远单、能走到、ETA 不超上限、体力够。能接就返回接驾 ETA（分钟）。
/// `field` 是这张单场所入口的距离场。批处理和测试共用这一份判断。
pub(super) fn feasible_eta(n: &Night, di: usize, o: &super::Order, field: &[i32], cap: f64, fat_cap: f64) -> Option<f64> {
    let d = &n.drivers[di];
    let m = &n.st.drivers[d.idx];
    let tier = m.tier();
    // 快马筛掉的司机不接平台导流单（仍可接自家电话单；历史线任务 16）
    if o.platform.is_some() && m.screened {
        return None;
    }
    // 等级门槛（现有规则）
    if (o.kind == OrderKind::Vip && !(tier >= DriverTier::Gold && d.fat <= cfg().drivers.vip_max_fat))
        || (o.kind == OrderKind::Long && tier < DriverTier::Gold)
    {
        return None;
    }
    // 不接偏远单
    if m.no_remote && is_remote(o.kind, o.km) {
        return None;
    }
    // 返程难之后，这个司机今晚不再接偏远单（return_trip.remote_km）
    if d.refuse_remote && cfg().return_trip.is_remote(o.km) {
        return None;
    }
    let tiles = field[d.agent.cur_tile() as usize];
    if tiles < 0 {
        return None;
    }
    // 距离场是成本单位（格数 × FREE，路况关时每格 = FREE），换回格数再除速度
    let eta = f64::from(tiles) / f64::from(city::path::FREE) / driver::spd_bike(m.ebike, n.wx.bike, m.skill, d.fat);
    if eta > cap {
        return None;
    }
    // 体力
    if d.fat + est_fatigue(eta, o.km, n.wx.car) > fat_cap {
        return None;
    }
    Some(eta)
}

/// 跑一次批处理派单。
pub fn run_batch(n: &mut Night) {
    let c = std::sync::Arc::clone(&n.city);
    let cap = cfg().night.auto_range * (1.0 + 0.3 * n.buff_n("eyes"));
    let fat_cap = cfg().dispatch.fat_cap;
    let strategy = n.st.dispatch_strategy.clone();

    // 空闲司机
    let free: Vec<usize> = (0..n.drivers.len()).filter(|&di| driver::avail(&n.drivers[di])).collect();
    if free.is_empty() {
        return;
    }
    // 召回半径：ETA 上限 × 全队最快骑车速度（疲劳 0、有电动车按电动车）
    let vmax = free
        .iter()
        .map(|&di| {
            let m = &n.st.drivers[n.drivers[di].idx];
            driver::spd_bike(m.ebike, n.wx.bike, m.skill, 0.0)
        })
        .fold(0.0f64, f64::max);
    let radius = (cap * vmax).ceil() as i32;
    // 分桶：key = (bx, by)，值 = 司机下标（按下标升序）
    let cell = cfg().dispatch.grid_cell as i32;
    let mut buckets: std::collections::BTreeMap<(i32, i32), Vec<usize>> = std::collections::BTreeMap::new();
    for &di in &free {
        let t = n.drivers[di].agent.cur_tile() as i32;
        buckets.entry(((t % MAP_W as i32) / cell, (t / MAP_W as i32) / cell)).or_default().push(di);
    }

    // 池里的单（按订单在列表里的顺序，序号即平局用的行号）
    let pool: Vec<usize> = (0..n.orders.len()).filter(|&oi| n.orders[oi].state == OrderState::Wait).collect();
    if pool.is_empty() {
        return;
    }

    // 可行边：(池内序号, free 内序号, 费用分钟)
    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    for (pi, &oi) in pool.iter().enumerate() {
        let o = &n.orders[oi];
        let lot = &c.lots[o.v];
        let (ox, oy) = (lot.ex as i32, lot.ey as i32);
        let f = n.paths.field(lot.ent).clone();
        let (bx0, bx1) = ((ox - radius).max(0) / cell, (ox + radius) / cell);
        let (by0, by1) = ((oy - radius).max(0) / cell, (oy + radius) / cell);
        for (&(bx, by), list) in buckets.range((bx0, by0)..=(bx1, by1)) {
            if by < by0 || by > by1 {
                continue; // BTreeMap 按 (bx, by) 排序，range 会带出同 bx 下越界的 by
            }
            let _ = bx;
            for &di in list {
                let Some(eta) = feasible_eta(n, di, &n.orders[oi], &f, cap, fat_cap) else {
                    continue;
                };
                let m = &n.st.drivers[n.drivers[di].idx];
                let d = &n.drivers[di];
                let tier = m.tier();
                let bonus = tier_def(tier).dispatch_bonus + strategy_bonus(&strategy, m.stars, n.t - d.idle_since);
                let fi = free.iter().position(|&x| x == di).expect("di 在 free 里");
                edges.push((pi, fi, base_cost(&strategy, eta, cap) - bonus));
            }
        }
    }
    if edges.is_empty() {
        return;
    }

    // 整数费用矩阵：行 = 较少的一边。
    let (np, nf) = (pool.len(), free.len());
    let rows_are_orders = np <= nf;
    let (r, cnum) = if rows_are_orders { (np, nf) } else { (nf, np) };
    let tb = (np * nf) as i64; // 平局序号的进位
    // BIG：比任何一组真实费用的差都大，保证多派一单永远更优。
    let max_abs = edges.iter().map(|e| e.2.abs()).fold(0.0f64, f64::max);
    let big = ((max_abs * SCALE).ceil() as i64 + 1) * tb * (r as i64 + 1) * 2;
    let mut mat = vec![vec![0i64; cnum]; r];
    let mut feasible = vec![vec![false; cnum]; r];
    for &(pi, fi, cost) in &edges {
        let tie = (pi * nf + fi) as i64;
        let v = (cost * SCALE).round() as i64 * tb + tie - big;
        let (i, j) = if rows_are_orders { (pi, fi) } else { (fi, pi) };
        mat[i][j] = v;
        feasible[i][j] = true;
    }
    let assign = km::solve_min(&mat);

    // 逐对派单（按订单 id 升序，保证调用顺序确定）
    let mut pairs: Vec<(u32, usize)> = Vec::new();
    for (i, &j) in assign.iter().enumerate() {
        if !feasible[i][j] {
            continue;
        }
        let (pi, fi) = if rows_are_orders { (i, j) } else { (j, i) };
        pairs.push((n.orders[pool[pi]].id, free[fi]));
    }
    pairs.sort_unstable();
    for (oid, di) in pairs {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("SIM_EV_LOG").is_some() {
            eprintln!("ev t={} batch order={} di={}", n.t, oid, di);
        }
        driver::assign(n, oid, di);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_and_fatigue_helpers() {
        assert!(is_remote(OrderKind::Long, 3.0));
        assert!(is_remote(OrderKind::Normal, cfg().dispatch.remote_km));
        assert!(!is_remote(OrderKind::Vip, cfg().dispatch.remote_km - 0.1));
        // 期望值按配置现算：接驾 10 分钟骑车 + 开车 60 km（60 / (3 × 0.25) = 80 分钟）
        let d = &cfg().drivers;
        let drive_min = 60.0 / (driver::spd_car(1.0) * city::config::cfg().map.km_per_tile);
        let expect = d.fat_to_pickup * 10.0 + d.fat_driving * drive_min;
        let f = est_fatigue(10.0, 60.0, 1.0);
        assert!((f - expect).abs() < 1e-9, "{f} vs {expect}");
    }

    #[test]
    fn global_strategy_runs_every_tick_only_when_bursting() {
        let d = &cfg().dispatch;
        let burst = d.global_burst_pool as usize;
        assert_eq!(batch_window("global", burst), d.global_burst_win, "爆单：加速");
        assert_eq!(batch_window("global", burst - 1), d.batch_win, "单子少：按常规窗");
        assert_eq!(batch_window("nearest", burst * 10), d.batch_win, "别的策略不加速");
        assert!(d.global_burst_win < d.batch_win);
    }

    #[test]
    fn global_cost_penalizes_spread_but_keeps_scale() {
        let cap = 10.0;
        // 一近一远（1 + 8）总时间 9，两单各 5 总时间 10：就近效率选前者，全局均衡选后者
        let near = |a: f64, b: f64| base_cost("nearest", a, cap) + base_cost("nearest", b, cap);
        let glob = |a: f64, b: f64| base_cost("global", a, cap) + base_cost("global", b, cap);
        assert!(near(1.0, 8.0) < near(5.0, 5.0));
        assert!(glob(5.0, 5.0) < glob(1.0, 8.0));
        // 上限处和线性费用相等，单位仍是分钟
        assert!((base_cost("global", cap, cap) - cap).abs() < 1e-9);
        assert_eq!(base_cost("nearest", 3.0, cap), 3.0);
    }

    /// 用真实的匹配求解器验证：费用矩阵 [[1,5],[5,8]]（司机 × 单）。
    /// 就近效率选 (0→0, 1→1) 总 9 但一近一远；全局均衡选 (0→1, 1→0) 两边都是 5。
    #[test]
    fn global_strategy_picks_balanced_matching() {
        let cap = 10.0;
        let m = |strategy: &str| -> Vec<Vec<i64>> {
            [[1.0, 5.0], [5.0, 8.0]]
                .iter()
                .map(|r| r.iter().map(|&e| (base_cost(strategy, e, cap) * SCALE).round() as i64).collect())
                .collect()
        };
        assert_eq!(km::solve_min(&m("nearest")), vec![0, 1]);
        assert_eq!(km::solve_min(&m("global")), vec![1, 0]);
    }

    #[test]
    fn strategy_bonus_is_capped() {
        assert_eq!(strategy_bonus("nearest", 5.0, 99.0), 0.0);
        assert!((strategy_bonus("quality", 5.0, 0.0) - cfg().dispatch.quality_k).abs() < 1e-9);
        assert_eq!(strategy_bonus("quality", 4.4, 0.0), 0.0);
        let cap = cfg().dispatch.idle_k * cfg().dispatch.idle_cap;
        assert!((strategy_bonus("idle", 4.6, 999.0) - cap).abs() < 1e-9);
    }
}

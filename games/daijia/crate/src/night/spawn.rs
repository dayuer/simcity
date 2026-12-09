//! 订单生成：每游戏分钟按需求曲线抽 lam，再逐单抽场所、类型、目的地和车费。
//! 从原型 spawnOrder/step 的 spawn 段逐行移植，随机数消耗顺序保持一致。

use crate::config::cfg;
use serde::Serialize;

use city::Zone;

use crate::rules::{constants, demand};

use super::{Night, Order, OrderKind, OrderState};

/// 一条订单生成记录（比对测试用）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpawnRec {
    /// 生成时刻（游戏分钟，整数）。
    pub t0: f64,
    /// 场所地块下标。
    pub v: usize,
    /// 场所出入口格子。
    pub v_ent: u32,
    pub kind: &'static str,
    pub dest_ent: u32,
    pub km: f64,
    pub fare: i64,
    /// 车颜色下标（原型的 pick(CAR_COLS)，纯视觉但消耗随机数）。
    pub car: u32,
    /// 是否来自爆单（散场/节日），不属于需求曲线。
    pub burst: bool,
}

pub fn clampf(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

/// 今晚的总单量期望（原型 demandN）。乘法顺序与原型一致，不能重排。
/// 日历部分：星期用需求星期（D8），节日和天气的倍率已合并进 `react.dem`。
pub fn demand_n(n: &Night) -> f64 {
    let st = &n.st;
    let dm = &cfg().demand;
    let ef = &cfg().ops.effects;
    let p = st.effective_fare_plan();
    let rm = clampf(dm.rating_base + (st.rating as f64 / 10.0 - dm.rating_pivot) * dm.rating_slope, dm.rating_min, dm.rating_max);
    let growth = clampf(dm.growth_base + st.users as f64 / dm.growth_users, dm.growth_min, dm.growth_max)
        // 服务商合同的导流倍率（取代原「接入万象出行入口」，历史线 D7）；
        // 免单周三（任务 16）：全城需求 ×dem、自家电话单被分流 ×walkin
        * crate::rules::contract::traffic_mult(st)
        * crate::rules::platform::event_dem_mult(st)
        * crate::rules::platform::event_walkin_mult(st)
        * (if n.ops_on("member") { ef.member_demand } else { 1.0 })
        * crate::rules::rivals::rival_price_walkin_mult(st)
        * crate::rules::platform::platform_walkin_mult_with_state(st)
        * crate::rules::alliance::channel_demand_mult(st)
        * (if n.ops_on("surge") && n.bad_wx { ef.surge_bad_wx_demand } else { 1.0 });
    dm.base_orders
        * cfg().economy.dow_mult[crate::calendar::demand_dow(&n.info)]
        * demand::penetration_mult(st.day)
        * n.react.dem
        * rm
        * p.dem
        * (if st.ads_left > 0 { dm.ads_mult } else { 1.0 })
        * growth
}

/// 签约商户等运营手段对某商圈的加成（原型 opsZone）。
fn ops_zone(n: &Night, z: Zone) -> f64 {
    let ef = &cfg().ops.effects;
    (if n.ops_on("ground") && (z == Zone::Food || z == Zone::Night) { ef.ground_zone } else { 1.0 })
        * (if partner_of(n, z) { n.st.partner_rebate_mult(z) } else { 1.0 })
        * (if z == Zone::Cbd && n.ops_on("enterprise") { ef.enterprise_cbd } else { 1.0 })
        * crate::rules::alliance::channel_zone_mult(&n.st, z)
        * crate::rules::alliance::acquired_zone_mult(&n.st, z)
}

fn partner_of(n: &Night, z: Zone) -> bool {
    (z == Zone::Food && n.ops_on("partner_food")) || (z == Zone::Night && n.ops_on("partner_night"))
}

/// 当晚叠好的商圈倍率（季节 × 天气 × 节日 × 腊月上班日 × 赛事夜 × 政策冲击，
/// 合并规则见 `crate::calendar::react`）。
pub(super) fn biz_k(n: &Night, z: Zone) -> f64 {
    crate::calendar::zone_mult(&n.react, z)
}

/// 某商圈在某分钟的新单期望 lam（原型 step 里的 spawn 段，乘法顺序一致）。
pub fn zone_lambda(n: &Night, z: Zone, last_min: f64) -> f64 {
    let dow = crate::calendar::demand_dow(&n.info);
    let is_summer = n.info.season == city::calendar::Season::Summer;
    let is_hol = n.react.is_hol;
    let g = demand::g_for_context(z, last_min, dow, is_summer, is_hol);
    let gz = demand::gz_for_context(dow, is_summer, is_hol);
    let boost = n.boost.filter(|b| last_min < b.until).map(|b| b.mult).unwrap_or(1.0);
    n.n_demand
        * g
        / gz
        * biz_k(n, z)
        * ops_zone(n, z)
        * n.compete
        * boost
        * owl_mult(n, last_min)
        * crate::rules::rivals::rival_zone_mult(&n.st, z)
        * crate::rules::rivals::price_war_zone_service_mult(&n.st, z)
        * crate::rules::reputation::zone_mult(&n.st, z)
}

/// 夜猫子时段（`cfg().demand.owl_from..owl_to`）的加成。
pub fn owl_mult(n: &Night, t: f64) -> f64 {
    let dm = &cfg().demand;
    if (f64::from(dm.owl_from)..f64::from(dm.owl_to)).contains(&t) {
        1.0 + dm.owl_per_buff * n.buff_n("owl")
    } else {
        1.0
    }
}

/// `z` 类型每个场所地块的抽单权重（`demand.block_weights`）。
/// 一个街区的单量份额正比于它的权重，和它有几个场所地块无关（总部占了一个地块的街区不吃亏）：
/// 每个地块的权重 = 街区权重 ÷ 该街区里这类场所的地块数。订单抽场所和司机挑热区共用这一份，
/// 所以司机聚集的地方就是出单多的地方（中心街区），不会散在没单的外圈。
pub fn venue_weights(n: &Night, z: Zone) -> Vec<(usize, f64)> {
    let lots = n.lots_by_zone(z);
    let c = &n.city;
    let cell_of = |v: usize| c.lot_cell.get(v).copied().unwrap_or(-1);
    lots.iter()
        .map(|&v| {
            let w = match cell_of(v) {
                cell if cell >= 0 => {
                    let in_cell = lots.iter().filter(|&&u| cell_of(u) == cell).count() as f64;
                    n.block_w[cell as usize] / in_cell
                }
                _ => 1.0,
            };
            (v, w)
        })
        .collect()
}

/// 在 `z` 类型的场所里按街区权重抽一个地块。
/// 只决定「类型内抽哪个场所」：类型份额由 `zone_lambda` 决定，和权重无关。没有这类场所返回 None。
pub fn pick_venue(n: &mut Night, z: Zone) -> Option<usize> {
    let weights = venue_weights(n, z);
    if weights.is_empty() {
        return None;
    }
    let total: f64 = weights.iter().map(|&(_, w)| w).sum();
    let r = n.rng.frac() * total;
    let mut acc = 0.0;
    for &(v, w) in &weights {
        acc += w;
        if r < acc {
            return Some(v);
        }
    }
    weights.last().map(|&(v, _)| v)
}

/// 抽一张订单。`burst` 为 true 表示来自散场/节日爆单，不算需求曲线。
pub fn spawn_order(n: &mut Night, z: Zone, burst: bool) {
    let c = std::sync::Arc::clone(&n.city);
    let Some(v) = pick_venue(n, z) else {
        return;
    };

    // 类型：先抽 VIP（只有 vip_zones 抽得到），再抽长途（只有 long_zones）——短路求值决定抽不抽
    let oc = &cfg().orders;
    let in_list = |list: &[String]| list.iter().any(|k| k == z.as_str());
    let vip_p = oc.vip_p * (1.0 + oc.vip_per_buff * n.buff_n("vip"));
    let kind = if in_list(&oc.vip_zones) && n.rng.frac() < vip_p {
        OrderKind::Vip
    } else if in_list(&oc.long_zones) && n.rng.frac() < oc.long_p {
        OrderKind::Long
    } else {
        OrderKind::Normal
    };

    let (dest_name, dest_ent, km) = match kind {
        OrderKind::Long => {
            let name = city::EXIT_NAMES[n.rng.js_below(city::EXIT_NAMES.len() as u32) as usize];
            let ent = c.exits[n.rng.js_below(c.exits.len() as u32) as usize];
            (name.to_string(), ent, oc.long_km_min + n.rng.frac() * oc.long_km_span)
        }
        _ => {
            let a = &c.areas[n.rng.js_below(c.areas.len() as u32) as usize];
            let km = oc.city_km_min + libm::pow(n.rng.frac(), oc.city_km_pow) * oc.city_km_span;
            (a.name.clone(), a.ent, km)
        }
    };

    // 在线版的片区玩法加在整数车费上：先车费加成，再地盘 +15%（与 a2b 占位的顺序一致）
    let slot = super::turf_slot_of_lot_in(&c, v) as u32;
    let zone_m = super::surge::mult_of_slot(n, slot as usize);
    let weather_m = if n.ops_on("surge") && n.bad_wx { cfg().ops.effects.surge_bad_wx_fare } else { 1.0 };
    let surge_m = super::surge::total_mult(weather_m, zone_m);

    // 车费（参考 e代驾 阶梯计价）：按下单时段的起步价（含 10km）+ 超程每段加价 + 长途返程费；
    // 等候费在接驾完成时按实际等候加收
    let plan = n.st.effective_fare_plan();
    let base_bd = constants::compute_fare(plan, km, n.last_min, kind == OrderKind::Long, 0.0);
    let fare_f = base_bd.total
        * (1.0 + oc.brand_per_buff * n.buff_n("brand"))
        * (if kind == OrderKind::Vip { oc.vip_fare_mult } else { 1.0 })
        * crate::rules::rivals::price_war_fare_mult(&n.st)
        * surge_m;
    let mut fare = fare_f.round() as i64 * (100 + n.ctx.fare_bonus_pct) / 100;
    if n.ctx.owned_slots.contains(&slot) {
        fare = fare * cfg().incident.owned_bonus_pct / 100;
    }

    let v_ent = c.lots[v].ent;
    let path = n.paths.path_to(v_ent, dest_ent);
    let pat = cfg().night.patience as f64 + if partner_of(n, z) { oc.partner_patience_bonus } else { 0.0 };
    let car = n.rng.js_below(9);

    n.trace.push(SpawnRec {
        t0: n.last_min,
        v,
        v_ent,
        kind: kind.as_str(),
        dest_ent,
        km,
        fare,
        car,
        burst,
    });

    // 商圈溢价的劝退（规格 §5.5）：只有溢价的槽才抽随机数，平常夜晚的随机流不变。
    n.surge.recent[slot as usize].push(n.last_min);
    if zone_m > 1.0 {
        let p = super::surge::quit_p(kind, zone_m);
        if n.rng.frac() < p {
            n.stats.surge_quit += 1;
            super::driver::rate(n, cfg().dispatch.surge_quit_score, 0.03);
            n.nid += 1;
            return;
        }
    }

    // 平台导流单打标：导流需求的「多余占比」抽签（历史线任务 11；无合同导流时零随机数）
    let platform = crate::rules::contract::roll_platform_order(&n.st, &mut n.rng);

    n.orders.push(Order {
        id: n.nid,
        kind,
        v,
        dest_name,
        dest_ent,
        path,
        km,
        fare,
        pat,
        t0: n.last_min,
        state: OrderState::Wait,
        d: None,
        car,
        t_p: None,
        care: false,
        surge: zone_m,
        platform,
    });
    n.nid += 1;
    if let Some(&cell) = c.lot_cell.get(v).filter(|&&x| x >= 0) {
        n.stats.block_orders[cell as usize] += 1;
    }
    n.ledger.on_order(n.last_min, c.lots[v].z);
}

impl Night {
    /// 开着的运营手段。
    pub fn ops_on(&self, k: &str) -> bool {
        *self.st.ops.get(k).unwrap_or(&false)
    }

    /// BUFF 层数。
    pub fn buff_n(&self, k: &str) -> f64 {
        f64::from(*self.st.buffs.get(k).unwrap_or(&0))
    }
}

impl OrderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            OrderKind::Normal => "normal",
            OrderKind::Vip => "vip",
            OrderKind::Long => "long",
        }
    }
}

impl OrderState {
    pub const fn as_str(self) -> &'static str {
        match self {
            OrderState::Wait => "wait",
            OrderState::Pick => "pick",
            OrderState::Ride => "ride",
        }
    }
}

#[cfg(test)]
mod block_weight_tests {
    use super::*;
    use city::{city, BIG_CELLS};
    use crate::types::{new_state, NightCtx};

    fn night() -> Night {
        let mut s = new_state();
        crate::night::tests_support::set_night(&mut s, 2);
        Night::new(s, NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }, 7)
    }

    fn cell_of(v: usize) -> usize {
        city().lot_cell[v] as usize
    }

    #[test]
    fn every_big_block_can_get_orders_with_default_weights() {
        let mut n = night();
        assert_eq!(n.block_w.len(), BIG_CELLS);
        assert!(n.block_w.iter().all(|&w| w > 0.0), "每格权重都大于 0");
        let mut hit = [0u32; BIG_CELLS];
        for _ in 0..40_000 {
            for z in city::VENUE_Z {
                let v = pick_venue(&mut n, z).expect("每类场所都有");
                assert_eq!(city().lots[v].z, z, "抽到的场所类型要和要的类型一致");
                hit[cell_of(v)] += 1;
            }
        }
        for (cell, &h) in hit.iter().enumerate() {
            assert!(h > 0, "大街区 {cell} 一单也没抽到");
        }
    }

    #[test]
    fn weights_shift_picks_within_a_type_but_not_the_type_share() {
        // 类型份额由 zone_lambda 决定：改权重前后逐类型相等
        let mut n = night();
        let before: Vec<f64> = city::VENUE_Z.iter().map(|&z| zone_lambda(&n, z, 1300.0)).collect();
        n.block_w = vec![1.0; BIG_CELLS];
        n.block_w[12] = 100.0; // 中心街区（night）权重放大 100 倍
        let after: Vec<f64> = city::VENUE_Z.iter().map(|&z| zone_lambda(&n, z, 1300.0)).collect();
        assert_eq!(before, after, "权重只改类型内怎么抽，不改各类型的单量份额");

        // 类型内：night 一共 4 个街区 → 中心格占 100/103
        let (mut center, total) = (0u32, 20_000u32);
        for _ in 0..total {
            let v = pick_venue(&mut n, Zone::Night).unwrap();
            if cell_of(v) == 12 {
                center += 1;
            }
        }
        let share = f64::from(center) / f64::from(total);
        assert!((share - 100.0 / 103.0).abs() < 0.01, "中心街区占 night 单的比例应约 100/103，实际 {share}");

        // 总部占了一个地块的街区（东北角 hotel 格，只剩 3 个场所）和别的 hotel 格权重相同 → 份额也相同
        n.block_w = vec![1.0; BIG_CELLS];
        let mut hotel = [0u32; BIG_CELLS];
        for _ in 0..40_000 {
            hotel[cell_of(pick_venue(&mut n, Zone::Hotel).unwrap())] += 1;
        }
        let hq_cell = city().lot_cell[city().hq] as usize;
        assert!(hotel[hq_cell] > 0);
        let others: Vec<u32> = hotel.iter().enumerate().filter(|&(i, &c)| c > 0 && i != hq_cell).map(|(_, &c)| c).collect();
        assert_eq!(others.len(), 3);
        for o in &others {
            let ratio = f64::from(hotel[hq_cell]) / f64::from(*o);
            assert!((0.9..1.1).contains(&ratio), "总部所在街区份额应和别的 hotel 街区一样：{hotel:?}");
        }

        // 别的类型不受影响：food 的 8 个街区权重都是 1 → 各格大致均匀
        let mut by_cell = [0u32; BIG_CELLS];
        for _ in 0..40_000 {
            by_cell[cell_of(pick_venue(&mut n, Zone::Food).unwrap())] += 1;
        }
        let food_cells: Vec<u32> = by_cell.iter().copied().filter(|&c| c > 0).collect();
        assert_eq!(food_cells.len(), 8, "food 恰好落在 8 个街区");
        let (lo, hi) = (food_cells.iter().min().unwrap(), food_cells.iter().max().unwrap());
        assert!(f64::from(*hi) / f64::from(*lo) < 1.25, "权重相同的街区抽到的次数应接近：{food_cells:?}");
    }
}

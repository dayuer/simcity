//! 司机状态机：去热区、等单、赶去接人、代驾出城、回城、休息、收工。
//! 从原型 step() 的 drivers 段和 assign/finish/awayMin 逐行移植。
//! 位移是沿路径的连续小数（frac），每 tick 挪 spd*0.25 格，浮点运算顺序与原型一致。

use crate::config::cfg;
use serde::Serialize;

use city::Zone;
use city::MAP_W;

use crate::rules::demand;
use crate::rules::tiers::DriverTier;

use city::path::FREE;
use super::{Night, OrderState};
use super::spawn::clampf;


/// 一个在路上的人（司机或路口的民用车辆）。
#[derive(Debug, Clone)]
pub struct Agent {
    pub path: Vec<u32>,
    pub seg: usize,
    pub frac: f64,
}

impl Agent {
    pub fn at(tile: u32) -> Self {
        Agent { path: vec![tile], seg: 0, frac: 0.0 }
    }

    /// 现在算站在哪一格（走过半格算下一格）。
    pub fn cur_tile(&self) -> u32 {
        let extra = if self.frac > 0.5 { 1 } else { 0 };
        self.path[(self.seg + extra).min(self.path.len() - 1)]
    }

    /// 沿路径走 dist 格；返回是否已到终点。
    pub fn advance(&mut self, mut dist: f64) -> bool {
        while dist > 0.0 && self.seg < self.path.len() - 1 {
            let rem = 1.0 - self.frac;
            if dist >= rem {
                dist -= rem;
                self.seg += 1;
                self.frac = 0.0;
            } else {
                self.frac += dist;
                dist = 0.0;
            }
        }
        self.seg >= self.path.len() - 1
    }

    /// 按路况走：`dist` 是畅通路面上能走的格数，驶入成本为 c 的格子时每格要花 c / FREE 格的预算。
    /// 驶入的格子畅通时，运算和 [`Agent::advance`] 逐步相同（浮点结果逐位一致）。
    pub fn advance_cost(&mut self, mut dist: f64, cost: &[u8]) -> bool {
        while dist > 0.0 && self.seg < self.path.len() - 1 {
            let c = cost[self.path[self.seg + 1] as usize];
            if c == FREE {
                let rem = 1.0 - self.frac;
                if dist >= rem {
                    dist -= rem;
                    self.seg += 1;
                    self.frac = 0.0;
                } else {
                    self.frac += dist;
                    dist = 0.0;
                }
            } else {
                let k = f64::from(c) / f64::from(FREE);
                let rem = (1.0 - self.frac) * k;
                if dist >= rem {
                    dist -= rem;
                    self.seg += 1;
                    self.frac = 0.0;
                } else {
                    self.frac += dist / k;
                    dist = 0.0;
                }
            }
        }
        self.seg >= self.path.len() - 1
    }
}

/// 司机的夜内状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DrState {
    Returning,
    Idle,
    ToPickup,
    Driving,
    Away,
    Rest,
    Off,
}

impl DrState {
    pub const fn as_str(self) -> &'static str {
        match self {
            DrState::Returning => "returning",
            DrState::Idle => "idle",
            DrState::ToPickup => "toPickup",
            DrState::Driving => "driving",
            DrState::Away => "away",
            DrState::Rest => "rest",
            DrState::Off => "off",
        }
    }
}

/// 一个司机的一晚。
#[derive(Debug, Clone)]
pub struct DriverRun {
    /// st.drivers 里的下标。
    pub idx: usize,
    pub state: DrState,
    pub agent: Agent,
    pub fat: f64,
    pub earn: f64,
    pub trips: u32,
    pub order: Option<u32>,
    /// 距上线还要等多久（游戏分钟，夜里每 tick 减；见 night.ramp_up_min）。
    pub wait: f64,
    /// 上线时刻和计划收工时刻（绝对游戏分钟；收工时刻 = 上线 + night.shift_min，封顶 night_end）。
    pub start_at: f64,
    pub leave_at: f64,
    pub rest_until: f64,
    pub away_until: f64,
    pub away_to: String,
    pub ret_tile: Option<u32>,
    pub home: Option<usize>,
    /// 请假获批：送完这单就收工回家。
    pub leave_after: bool,
    /// 今晚在线 / 空驶 / 载客分钟（经营账本 tick 采样，留存模型用，v46）。
    pub on_min: f64,
    pub idle_min: f64,
    pub busy_min: f64,
    /// 返程难之后今晚拒接偏远单（cfg.return_trip）。
    pub refuse_remote: bool,
    /// 上次送完单（或开工）的时刻，「久未接单优先」策略用（规格 §4.2）。
    pub idle_since: f64,
}

/// 骑车速度（原型 spdBike）：城市基础速度（`city::config` travel）× 折叠车 × 技能 × 天气 × 疲劳减速（`cfg().drivers`）。
/// DS-170：折叠车按司机个人是否拥有（`ebike`）计算，不再是全队升级。
pub fn spd_bike(ebike: bool, wxd_bike: f64, skill: f64, fat: f64) -> f64 {
    let dr = &cfg().drivers;
    city::config::cfg().travel.bike_speed
        * (if ebike { dr.ebike_mult } else { 1.0 })
        * skill
        * wxd_bike
        * (1.0 - dr.fat_slow_k * (fat - dr.fat_slow_from).max(0.0))
}

/// 代驾开车速度（原型 spdCar）。
pub fn spd_car(wxd_car: f64) -> f64 {
    city::config::cfg().travel.car_speed * wxd_car
}

/// 铁人 BUFF 让疲劳增长打的折。
pub fn fat_k(n: &Night) -> f64 {
    1.0 - cfg().drivers.fat_iron_per_buff * n.buff_n("iron")
}

/// 空闲可派单（原型 avail）。
pub fn avail(d: &DriverRun) -> bool {
    matches!(d.state, DrState::Idle | DrState::Returning) && d.wait <= 0.0 && d.fat < 1.0
}

/// 去最划算的热区蹲单（原型 sendToHot）。每个场所抽一次随机抖动，顺序不能变。
/// 拥挤扣分只算超出本商圈「按需求应得份额」的那部分：热点商圈能聚满应得的司机，
/// 聚满了再往别处分；不再把司机平均摊到所有商圈（包括没单的城边）。
/// 重点商圈（st.focus，rw-spec §3.1）的场所地块打分 + focus_bonus（`cfg().drivers`）。
/// 需求曲线和出单同源（DS-248）：按周几/夏季夜宵季/节日用 g_for_context，
/// 归一化分母也换成按周几的峰值，不再用基准曲线 g/gmax。
pub fn send_to_hot(n: &mut Night, di: usize) {
    let c = std::sync::Arc::clone(&n.city);
    let ct = n.drivers[di].agent.cur_tile();
    let cx = ct % MAP_W;
    let cy = ct / MAP_W;
    let t = n.t;
    let heat = n.st.up.heat;
    let dow = crate::calendar::demand_dow(&n.info);
    let is_summer = n.info.season == city::calendar::Season::Summer;
    let is_hol = n.react.is_hol;
    let gmax = demand::gmax_for_context(dow, is_summer, is_hol);
    let idleish: Vec<bool> = n
        .drivers
        .iter()
        .map(|d| matches!(d.state, DrState::Idle | DrState::Returning))
        .collect();
    // 每个场所的预期单量 = 所在类型的需求 × 它在类型内的抽单份额（和订单抽场所同一份街区权重）。
    // 司机按它分名额：中心街区出单多就多聚，外圈街区出单少就少去；拥挤只扣超出本场所应得名额的部分。
    let look = if heat { cfg().drivers.hot_lookahead } else { 0.0 };
    // (场所, 预期单量, 相对该类型平均场所的倍数)
    let mut venue_d: Vec<(usize, f64, f64)> = Vec::with_capacity(c.venues.len());
    type ZoneVenues = (Zone, f64, Vec<(usize, f64)>);
    let mut zone_cache: Vec<ZoneVenues> = Vec::new();
    for &v in c.venues.iter() {
        let z = c.lots[v].z;
        if !zone_cache.iter().any(|(zz, _, _)| *zz == z) {
            let g = demand::g_for_context(z, t + look, dow, is_summer, is_hol);
            zone_cache.push((z, g, super::spawn::venue_weights(n, z)));
        }
        let (_, g, ws) = zone_cache.iter().find(|(zz, _, _)| *zz == z).expect("刚放进去");
        let total_w: f64 = ws.iter().map(|&(_, w)| w).sum();
        let w_v = ws.iter().find(|&&(u, _)| u == v).map_or(1.0, |&(_, w)| w);
        let share = if total_w > 0.0 { w_v / total_w } else { 1.0 / ws.len().max(1) as f64 };
        venue_d.push((v, g * share, share * ws.len() as f64));
    }
    let total_d: f64 = venue_d.iter().map(|e| e.1).sum();
    let n_idle = idleish.iter().filter(|&&b| b).count() as f64 + 1.0; // +1：本司机自己
    let homes_v: Vec<Option<usize>> = n.drivers.iter().map(|d| d.home).collect();
    let mut best: Option<usize> = None;
    let mut bs = -1e9f64;
    for &v in c.venues.iter() {
        let lot = &c.lots[v];
        let dist = (lot.ex as i32 - cx as i32).abs() + (lot.ey as i32 - cy as i32).abs();
        let crowd = (0..n.drivers.len()).filter(|&i| i != di && homes_v[i] == Some(v) && idleish[i]).count();
        let (_, d_v, _) = *venue_d.iter().find(|e| e.0 == v).expect("每个场所都算过");
        let quota = if total_d > 0.0 { n_idle * d_v / total_d } else { 0.0 };
        // 车队比场所还少时，名额都不到 1：让每个场所至少允许 1 个司机不扣分，否则每个场所都白吃一笔扣分、盖过重点商圈的加分；
        // 车队够大时按名额算，冷门场所就不会白得名额
        let floor = if n_idle < c.venues.len() as f64 { 1.0 } else { 0.0 };
        let over = (crowd as f64 + 1.0 - quota.max(floor)).max(0.0);
        let focused = n
            .st
            .focus
            .contains(&(super::turf_slot_of_lot_in(&c, v) as u32));
        let dr = &cfg().drivers;
        let focus_k = if focused { dr.focus_bonus } else { 0.0 };
        // 商圈溢价的热力（规格 2026-11-21 §5.5）：溢价的槽把 Idle 司机吸过去。
        // surge 关（全槽 1.0）时 surge_k = 0，打分和随机流都不变。
        let surge_m = super::surge::mult_of_slot(n, super::turf_slot_of_lot_in(&c, v));
        let surge_k = cfg().dispatch.surge_pull * (surge_m - 1.0) * 10.0;
        let r = n.rng.frac();
        let s = if heat {
            demand::g_for_context(lot.z, t + dr.hot_lookahead, dow, is_summer, is_hol) / gmax * dr.heat_demand
                - f64::from(dist) * dr.heat_dist
                - over * dr.heat_crowd
                + focus_k
                + surge_k
                + r * dr.heat_jitter
        } else {
            demand::g_for_context(lot.z, t, dow, is_summer, is_hol) / gmax * dr.plain_demand
                - f64::from(dist) * dr.plain_dist
                - over * dr.plain_crowd
                + focus_k
                + surge_k
                + r * dr.plain_jitter
        };
        if s > bs {
            bs = s;
            best = Some(v);
        }
    }
    let v = best.unwrap_or(c.venues[0]);
    let ent = c.lots[v].ent;
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("SIM_EV_LOG").is_some() {
        eprintln!("ev t={} hot di={} v={}", n.t, di, v);
    }
    let d = &mut n.drivers[di];
    d.state = DrState::Returning;
    d.home = Some(v);
    let p = n.paths.path_to(ct, ent);
    d.agent = Agent { path: p, seg: 0, frac: 0.0 };
}

/// 夜里点名调人（rw-spec 2026-11-20 §3.2）：距离 lot 场所入口最近的至多 3 名空闲
/// 司机改道过去蹲守；所属商圈槽进入 15 游戏分钟冷却。
/// lot 不是场所地块或槽在冷却中返回 false；没有可调的司机也算执行成功（返回 true）。
/// 只做路径重算（path_to 不消耗随机数），保持确定性。
pub fn call_zone(n: &mut Night, lot: u32) -> bool {
    let c = std::sync::Arc::clone(&n.city);
    let Some(&v) = c.venues.iter().find(|&&v| v == lot as usize) else {
        return false; // 不是场所之一
    };
    let slot = super::turf_slot_of_lot_in(&c, v);
    if n.t < n.call_cd[slot] {
        return false; // 同商圈槽 15 游戏分钟冷却
    }
    n.call_cd[slot] = n.t + cfg().night.call_cd;
    let ent = c.lots[v].ent;
    let ex = c.lots[v].ex;
    let ey = c.lots[v].ey;
    let mut picked: Vec<(i32, usize)> = n
        .drivers
        .iter()
        .enumerate()
        .filter(|(_, d)| avail(d))
        .map(|(di, d)| {
            let ct = d.agent.cur_tile();
            let dist = (ex as i32 - (ct % MAP_W) as i32).abs() + (ey as i32 - (ct / MAP_W) as i32).abs();
            (dist, di)
        })
        .collect();
    picked.sort_unstable();
    for (_, di) in picked.into_iter().take(cfg().night.call_zone_movers) {
        let ct = n.drivers[di].agent.cur_tile();
        let p = n.paths.path_to(ct, ent);
        let d = &mut n.drivers[di];
        d.state = DrState::Returning;
        d.home = Some(v);
        d.agent = Agent { path: p, seg: 0, frac: 0.0 };
    }
    true
}

/// 安排司机休息（原型 startRest）。
pub fn start_rest(n: &mut Night, di: usize) {
    let rm = if n.st.up.station { cfg().drivers.rest_min_station } else { cfg().drivers.rest_min };
    let d = &mut n.drivers[di];
    d.state = DrState::Rest;
    d.rest_until = n.t + rm;
    d.agent = Agent::at(d.agent.cur_tile());
}

/// 派单（原型 assign）：自动派单专用（改版后玩家不再手动派单）。
/// 成功返回 true；条件不满足（含 VIP/长途等级不足黄金）返回 false。
pub fn assign(n: &mut Night, order_id: u32, di: usize) -> bool {
    let tier = n.st.drivers[n.drivers[di].idx].tier();
    let oi = match n.orders.iter().position(|o| o.id == order_id) {
        Some(i) => i,
        None => return false,
    };
    if n.orders[oi].state != OrderState::Wait || !avail(&n.drivers[di]) {
        return false;
    }
    if matches!(n.orders[oi].kind, super::OrderKind::Vip | super::OrderKind::Long)
        && tier < DriverTier::Gold
    {
        return false;
    }
    if n.drivers[di].refuse_remote && cfg().return_trip.is_remote(n.orders[oi].km) {
        return false;
    }
    let v_ent = n.city.lots[n.orders[oi].v].ent;
    n.orders[oi].state = OrderState::Pick;
    n.orders[oi].d = Some(di);
    let ct = n.drivers[di].agent.cur_tile();
    let p = n.paths.path_to(ct, v_ent);
    let d = &mut n.drivers[di];
    d.order = Some(order_id);
    d.state = DrState::ToPickup;
    d.agent = Agent { path: p, seg: 0, frac: 0.0 };
    true
}

/// 送完一单出城结账（原型 finish）：公司/司机分成、运营成本、口碑、疲劳和回程。
pub fn finish(n: &mut Night, di: usize) {
    let order_id = match n.drivers[di].order {
        Some(id) => id,
        None => return,
    };
    let oi = match n.orders.iter().position(|o| o.id == order_id) {
        Some(i) => i,
        None => return,
    };
    let o = n.orders[oi].clone();
    let tier = n.st.drivers[n.drivers[di].idx].tier();
    let take_idx = n.st.effective_take(tier);
    let take = cfg().fare.takes[take_idx as usize].v;
    let info_fee = if take_idx == 0 { cfg().economy.free_info_fee } else { cfg().economy.info_fee } as f64;
    let tp = o.t_p.unwrap_or(n.t);
    let wait = (tp - o.t0).max(0.0);
    let plan = n.st.effective_fare_plan();
    let slot = super::turf_slot_of_lot_in(&n.city, o.v);
    let mut wait_fee = ((wait - plan.wait_free_min).max(0.0) * plan.wait_per_min).round() as i64;
    if wait_fee > 0 {
        wait_fee = wait_fee * (100 + n.ctx.fare_bonus_pct) / 100;
        if n.ctx.owned_slots.contains(&(slot as u32)) {
            wait_fee = wait_fee * cfg().incident.owned_bonus_pct / 100;
        }
    }
    let total_fare = o.fare + wait_fee;
    let fare = total_fare as f64;
    let zone = n.city.lots[o.v].z;
    // 平台导流单（历史线任务 12）：按合同分账先扣——附加费、平台抽成、系统费平台拿走，
    // 佣金进应收（快马 T+1，万象按合同账期 ar_nights，历史线任务 19），司机拿剩下的。
    // 平台的单不走自家抽成、商户返佣和补贴。附加费按补贴账户充值换的服务费折扣调减。
    let platform_contract = o.platform.and_then(|pi| {
        n.st
            .contracts
            .get(pi as usize)
            .and_then(|c| {
                crate::rules::contract::def(&c.key).map(|d| (pi, c.tier, crate::rules::contract::attach_rate_of(d, c), d))
            })
    });
    let commission;
    let driver_net;
    let co;
    let oc;
    let driver_subsidy;
    let promo_subsidy;
    let reserve;
    if let Some((pi, tier, attach_rate, d)) = platform_contract {
        let w = crate::rules::contract::waterfall(d, tier, fare, attach_rate);
        commission = w.commission.round() as i64;
        driver_net = w.driver.round() as i64;
        // 平台拿走的取残差（附加费 + 抽成 + 系统费），订单总额严格守恒
        n.stats.platform_taken += total_fare - commission - driver_net;
        // 佣金进应收：快马 T+1；配了账期的（万象）按 ar_nights 到期、带坏账核销比例
        let due = n.st.day + d.ar_nights.unwrap_or(1);
        n.st.add_receivable_with_rate(due, commission, crate::types::ReceivableSource::Platform, d.bad_debt_rate);
        // 补贴单烧账户（历史线任务 19）：导流的一半算补贴单，按单从余额扣，见底停发
        crate::rules::contract::subsidy_burn(&mut n.st, pi, tier);
        oc = 0;
        driver_subsidy = 0;
        promo_subsidy = 0;
        reserve = 0;
        co = 0;
    } else {
        // 账本口径：抽佣 = round(车费 × 抽成 + 信息费)
        commission = (fare * take + info_fee).round() as i64;
        let mut oc_v = 0i64;
        if (zone == Zone::Food && n.ops_on("partner_food")) || (zone == Zone::Night && n.ops_on("partner_night")) {
            oc_v += n.st.partner_rebate_yen(zone); // 商户返佣（餐饮、酒吧各按各的档位）
        }
        oc = oc_v;
        let ef = &cfg().ops.effects;
        driver_subsidy = if n.ops_on("peak") && (f64::from(ef.peak_from)..f64::from(ef.peak_to)).contains(&tp) {
            ef.peak_bonus.round() as i64
        } else {
            0
        };
        // 价格战「补贴老客」应对：每单补贴 loyal_sub 元（公司营销费用，不给司机、不混入司机补贴）
        promo_subsidy = if n.st.price_war_strategy == Some(2) && (n.ops_on("member") || n.ops_on("recall")) {
            cfg().rivals.loyal_sub
        } else {
            0
        };
        // 每单保险从司机这一单的收入里扣（行业做法：平台代扣司机的单次代驾险），公司不出。
        // W4/历史线任务 18：计费在 insurance 配置；没按单买、解约或这个司机出险满
        // max_strikes 时不扣（不参保就不收钱），事故赔付里也没有这一层。
        let driver_id = n.st.drivers[n.drivers[di].idx].id;
        reserve = crate::rules::insurance::per_order_premium(&n.st, driver_id);
        if reserve > 0 {
            n.st.ins_premium_month += reserve;
        }
        // 订单总额严格守恒：gross == commission + driver_net + reserve - driver_subsidy
        driver_net = total_fare - commission + driver_subsidy - reserve;
        // 公司本单净分成：抽佣 - 司机补贴 - 老客补贴 - 渠道成本
        co = commission - driver_subsidy - promo_subsidy - oc;
    }
    n.stats.commission += commission;
    n.stats.subsidy += driver_subsidy;
    n.stats.promo_subsidy += promo_subsidy;
    n.stats.reserve += reserve;
    n.stats.channel += oc;
    n.ledger.on_done(n.t, zone);
    n.stats.done += 1;
    if o.platform.is_some() {
        n.stats.platform_done += 1; // 平台导流单：进渠道单量，不进自有单量（历史线任务 11）
    }
    n.stats.gross += total_fare;
    n.stats.company += co;
    n.stats.pay += driver_net;
    if zone == Zone::Cbd && n.ops_on("enterprise") {
        if co > 0 {
            n.stats.ar_added += co;
            let due_day = n.st.day + cfg().economy.receivable_days;
            n.st.add_receivable(due_day, co, crate::types::ReceivableSource::Enterprise);
        } else {
            n.record_night_cash(crate::ledger::CashCat::OrderCash, co);
        }
    } else {
        n.record_night_cash(crate::ledger::CashCat::OrderCash, co);
    }
    n.stats.slot_fares[slot] += total_fare;
    // 今晚最后一单长途的接单司机（damage/accident 的当事司机，rw-spec §5.1）
    if o.kind == super::OrderKind::Long {
        n.last_long = Some(di);
    }

    let d = &mut n.drivers[di];
    d.earn += driver_net as f64;
    d.trips += 1;
    let wait = tp - o.t0;
    let stars = n.st.drivers[d.idx].stars;
    n.ledger.on_pickup(zone, wait, stars);
    let late = wait > cfg().night.patience as f64;
    n.stats.wait_sum += wait;
    n.stats.wait_n += 1;
    if late {
        n.stats.late += 1;
    }
    let fat_before = n.drivers[di].fat;
    let oc = &cfg().orders;
    if o.kind == super::OrderKind::Vip {
        rate(n, if late || fat_before > oc.vip_tired_fat { oc.vip_bad } else { oc.vip_good }, oc.vip_w);
    } else {
        rate(
            n,
            if late {
                if wait > oc.very_late_min { oc.very_late } else { oc.late }
            } else if n.ops_on("surge") && n.bad_wx {
                oc.surge_bad_wx
            } else {
                oc.on_time
            },
            oc.normal_w,
        );
    }

    // W4 事故（江城第一 §3.3）：真正开过客人的车（接过客人）每完成一单摇一次，
    // 概率随疲劳、雨雪、夜深、司机等级浮动。轻事故当场定责耽误回程；重事故
    // 司机陪伤者送医，送完这单就收工。第 4 章起（江城第一的故事后段）才出事故：
    // 前几章是攒车队、抢地盘的阶段，不该被天价赔款一夜打死（平衡回归）。
    let acc = if o.t_p.is_some() && n.st.ch >= 3 {
        super::fire_accident(n, di, fat_before, tier)
    } else {
        None
    };

    // 回程时间（原型 awayMin）：送客 + 骑折叠车回来（按司机个人是否拥有电动车）
    let dr = &cfg().drivers;
    let has_ebike = n.st.drivers[n.drivers[di].idx].ebike;
    let has_shuttle = n.ops_on("shuttle");
    let ebike = if has_ebike { dr.ebike_mult } else { 1.0 };
    let shuttle = if has_shuttle { cfg().ops.effects.shuttle_away } else { 1.0 };
    let mut away = (dr.away_base_min + o.km * (dr.away_drive_per_km + dr.away_bike_per_km / ebike * shuttle)).round();
    if let Some(false) = acc {
        away += cfg().accident.light_delay_min; // 轻事故：现场定责耽搁
    }
    // 复盘卡的 idleRide：出城这段算在岗，回程骑车时间按原型公式折算
    n.stats.work_t += away;
    n.stats.bike_t += o.km * dr.away_bike_per_km / ebike * shuttle;
    let fat_k = fat_k(n);
    let d = &mut n.drivers[di];
    d.order = None;
    // 按 12 小时夜班折算（原型口径 10/12）
    d.fat = clampf(d.fat + away * (dr.fat_away * 10.0 / 12.0) * fat_k, 0.0, 1.0);
    d.idle_since = n.t;
    if d.leave_after {
        d.state = DrState::Off;
        d.leave_after = false;
        n.orders.remove(oi);
        return;
    }
    if let Some(true) = acc {
        // 重事故（伤人）：司机陪伤者送医，今晚收工
        d.state = DrState::Off;
        n.orders.remove(oi);
        return;
    }
    // 返程难：送到偏远郊区后摇一次。只在偏远单上抽随机数，市内单的随机流不变。
    let rt = &cfg().return_trip;
    if rt.is_remote(o.km) {
        let p = rt.stranded_p(n.t, n.bad_wx, n.drivers[di].fat, has_ebike, has_shuttle);
        if n.rng.frac() < p {
            let offline = n.rng.frac() < rt.offline_share;
            let m = &mut n.st.drivers[n.drivers[di].idx];
            m.morale = (m.morale - rt.morale_hit).clamp(0, 100);
            if offline {
                // 半夜叫不到车，司机就近回家，今晚收工
                n.stats.stranded_off += 1;
                n.drivers[di].state = DrState::Off;
                n.orders.remove(oi);
                return;
            }
            // 在郊区干等了一阵才回来，今晚不肯再接远单
            n.stats.stranded_refuse += 1;
            away += rt.stuck_delay_min;
            n.stats.work_t += rt.stuck_delay_min;
            n.drivers[di].refuse_remote = true;
        }
    }
    let d = &mut n.drivers[di];
    d.state = DrState::Away;
    d.away_until = n.t + away;
    d.away_to = o.dest_name.clone();
    d.ret_tile = Some(o.dest_ent);
    d.agent = Agent::at(o.dest_ent);

    n.orders.remove(oi);
}

/// 口碑向当日均分靠拢（原型 rate）。
pub fn rate(n: &mut Night, score: f64, w: f64) {
    n.rating_r = clampf(n.rating_r + (score - n.rating_r) * w, 1.0, 5.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use city::city;
    use city::MAP_H;

    fn agent(n: usize) -> Agent {
        let c = city();
        Agent { path: c.road_tiles[..n].to_vec(), seg: 0, frac: 0.0 }
    }

    #[test]
    fn advance_cost_on_free_road_is_bit_identical_to_advance() {
        let free = vec![FREE; (MAP_W * MAP_H) as usize];
        let mut a = agent(30);
        let mut b = agent(30);
        // 和夜班里一样的步长：速度 × 0.25 分钟，含不能整除的小数
        for k in 0..200 {
            let dist = (1.8 * 1.35 * 0.93 * (1.0 - 0.5 * (0.5 + k as f64 * 0.003 - 0.5f64).max(0.0))) * 0.25;
            let da = a.advance(dist);
            let db = b.advance_cost(dist, &free);
            assert_eq!(da, db);
            assert_eq!((a.seg, a.frac.to_bits()), (b.seg, b.frac.to_bits()), "第 {k} 步");
        }
    }

    #[test]
    fn advance_cost_double_cost_takes_twice_as_long() {
        let mut cost = vec![FREE; (MAP_W * MAP_H) as usize];
        let mut a = agent(5);
        for &t in &a.path[1..] {
            cost[t as usize] = 20;
        }
        // 同样 2 格的预算，成本翻倍的路只走 1 格
        assert!(!a.advance_cost(2.0, &cost));
        assert_eq!((a.seg, a.frac), (1, 0.0));
        // 半格预算在成本 20 的格子上只走四分之一格
        a.advance_cost(0.5, &cost);
        assert_eq!((a.seg, a.frac), (1, 0.25));
        // 剩下 3.75 格 × 2 = 7.5 的预算刚好走到终点
        assert!(a.advance_cost(7.5, &cost));
        assert_eq!(a.seg, 4);
    }
}

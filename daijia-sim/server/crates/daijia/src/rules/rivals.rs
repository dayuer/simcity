//! 同城小代驾公司对手模型与全城份额计算（W5 / DS-220，江城第一 §3.4）。
//! 3 家同规模对手（含「江北快跑」），各有性格：价格屠夫、商户关系户、服务口碑派。
//! 单机版用确定性 AI，全城单量份额排名每周更新（份额加总 = 100%）。

use crate::config::cfg;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use simcore::rng::Rng;
use city::Zone;
use crate::types::{Driver, State};

/// 对手公司性格类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum RivalStyle {
    /// 价格屠夫：频繁降价促销抢散客单。
    Price,
    /// 商户关系户：热衷抢签餐饮/酒吧商户和商圈蹲点。
    Merchant,
    /// 服务口碑派：高评分、爱挖高星司机、抢写字楼/酒店单。
    Service,
}

/// 一家同城小代驾对手公司。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RivalCompany {
    pub id: String,
    pub name: String,
    pub style: RivalStyle,
    /// 价格方案（0 实惠 / 1 标准 / 2 尊享）。
    pub fare_plan: u32,
    /// 临时降价促销剩余晚数（>0 时对玩家散客单产生压制）。
    pub price_cut_days: u32,
    /// 是否正在向玩家发起价格战（DS-293）。
    #[serde(default)]
    pub in_price_war: bool,
    /// 价格战已持续晚数（DS-293）。
    #[serde(default)]
    pub price_war_days: u32,
    /// 价格战休战冷却剩余晚数（DS-293）。
    #[serde(default)]
    pub price_war_cooldown: u32,
    /// 口碑评分（十分之一分，如 45 = 4.5 分）。
    pub rating: i64,
    /// 虚拟司机规模（用于算力、订单估算与挖角对抗）。
    pub drivers: u32,
    /// 已抢签商户的商圈 key（如 "food", "night"）。
    pub signed_zones: Vec<String>,
    /// 正在蹲点的商圈 key（"food", "night", "snack", "cbd", "hotel"）。
    pub squat_zones: Vec<String>,
    /// 本周累计完成单量（周日收工后结算份额并清零）。
    pub week_orders: u32,
    /// 当前全城单量份额（0.0..=1.0，玩家与所有对手加总 = 1.0）。
    pub share: f64,
    /// 上周全城单量份额（0.0..=1.0，用于展示排名/份额变化）。
    pub prev_share: f64,
    /// 对手现金储备（元，现金流断裂时可被收购）。
    pub cash: i64,
    /// 是否已与玩家结盟（合纵：共享溢出订单、统一价格不抢单）。
    #[serde(default)]
    pub allied: bool,
    /// 是否已被玩家收购吞并。
    #[serde(default)]
    pub acquired: bool,
    /// 是否已退出市场（如现金归零打崩退出，DS-296）。
    #[serde(default)]
    pub retired: bool,
    /// 和我司的合纵合作账（结过盟才有数，解约后保留历史）。
    #[serde(default)]
    pub ally: AllyLedger,
}

/// 和一家盟友的合作账（v44）：累计数 + 最近一晚的数，经营面板「盟友」页签展示。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct AllyLedger {
    /// 最近一次结盟是第几天（0 = 没结过盟）。
    pub since: u32,
    /// 累计付出的结盟费。
    pub fees: i64,
    /// 累计转给它的溢出单 / 跑成 / 失约 / 被投诉。
    pub sent: u32,
    pub done: u32,
    pub failed: u32,
    pub complaints: u32,
    /// 累计分账进账（我司从它跑成的单里抽的那部分）。
    pub income: i64,
    /// 最近一晚（有它参与的那晚）的转单 / 跑成 / 分账。
    pub last_day: u32,
    pub last_sent: u32,
    pub last_done: u32,
    pub last_income: i64,
}


/// 生成江城同规模小代驾对手（默认 3 家，含「江北快跑」；名单与初始份额、现金在配置 rivals.initial）。
/// 默认初始份额：玩家 22% + 江北快跑 28% + 极速代驾 26% + 星途代驾 24% = 100%。
pub fn initial_rivals() -> Vec<RivalCompany> {
    cfg()
        .rivals
        .initial
        .iter()
        .map(|r| RivalCompany {
            id: r.id.clone(),
            name: r.name.clone(),
            style: r.style,
            fare_plan: r.fare_plan,
            price_cut_days: 0,
            in_price_war: false,
            price_war_days: 0,
            price_war_cooldown: 0,
            rating: r.rating,
            drivers: r.drivers,
            signed_zones: Vec::new(),
            squat_zones: Vec::new(),
            week_orders: 0,
            share: r.share,
            prev_share: r.share,
            cash: r.cash,
            allied: false,
            acquired: false,
            retired: false,
            ally: AllyLedger::default(),
        })
        .collect()
}

/// 按累计概率阈值挑动作：roll 落在第几档就取 order 里对应的动作；超过最后一个阈值取 order 的最后一项。
fn pick_action(roll: f64, cum: &[f64; 3], order: [u32; 4]) -> u32 {
    if roll < cum[0] {
        order[0]
    } else if roll < cum[1] {
        order[1]
    } else if roll < cum[2] {
        order[2]
    } else {
        order[3]
    }
}

/// 价格战期间的车费倍率（DS-293）。
/// 若有对手处于价格战中且玩家选择「跟降」（strategy == Some(0)），车费打折 follow_fare；其余应对不打折。
pub fn price_war_fare_mult(st: &State) -> f64 {
    let c = &cfg().rivals;
    let has_war = st.rivals.iter().any(|r| !r.allied && !r.acquired && !r.retired && r.in_price_war);
    if has_war && st.price_war_strategy == Some(0) {
        c.follow_fare
    } else {
        1.0
    }
}

/// 价格战中某商圈散客单量的综合倍率（DS-293，供单测与界面查询）。
/// - 无价格战：1.0
/// - 跟降（0）：散客不掉，1.0
/// - 不跟，拼服务（1）：口碑 >= service_rate 的商圈 0.94，其余 0.88
/// - 补贴老客（2）：散客掉单 0.88（老客/会员不掉单）
pub fn price_war_walkin_mult(st: &State, z: Option<Zone>) -> f64 {
    let c = &cfg().rivals;
    let has_war = st.rivals.iter().any(|r| !r.allied && !r.acquired && !r.retired && r.in_price_war);
    if !has_war {
        return 1.0;
    }
    match st.price_war_strategy.unwrap_or(1) {
        0 => 1.0,
        1 => {
            if let Some(zone) = z {
                let rep = crate::rules::reputation::zone_rep(st, zone);
                if rep >= c.service_rate {
                    0.94
                } else {
                    c.price_cut_mult
                }
            } else {
                c.price_cut_mult
            }
        }
        2 => c.price_cut_mult,
        _ => c.price_cut_mult,
    }
}

/// 价格战中「拼服务」在商圈层面的散客单量补正倍率（DS-293）。
/// 当商圈口碑达到 service_rate 时，将基础散客跌幅（0.88）补正为 0.94（0.94 / 0.88）。
pub fn price_war_zone_service_mult(st: &State, z: Zone) -> f64 {
    let c = &cfg().rivals;
    let has_war = st.rivals.iter().any(|r| !r.allied && !r.acquired && !r.retired && r.in_price_war);
    if has_war && st.price_war_strategy.unwrap_or(1) == 1 {
        let rep = crate::rules::reputation::zone_rep(st, z);
        if rep >= c.service_rate {
            return 0.94 / c.price_cut_mult;
        }
    }
    1.0
}

/// 对手降价对玩家散客单量的倍率（<= 1.0）。
/// - 价格战接管：若处于价格战中，跟降（0）时不打折（1.0）；拼服务（1）或补贴老客（2）时打折 price_cut_mult（0.88）；
/// - 普通降价（price_cut_days > 0 且非价格战）：每家乘 price_cut_mult；
/// - 若对手常规价低于玩家当前价格方案，每家乘 cheaper_plan_mult。下限 walkin_floor（均见配置 rivals）。
pub fn rival_price_walkin_mult(st: &State) -> f64 {
    let player_plan = st.fare_plan.min(2);
    let c = &cfg().rivals;
    let mut m = 1.0_f64;
    for r in &st.rivals {
        if r.allied || r.acquired || r.retired {
            continue;
        }
        if r.in_price_war {
            // 接管价格战逻辑
            if st.price_war_strategy == Some(0) {
                // 跟降：散客不掉
            } else {
                // 默认 / 拼服务 / 补贴老客：散客基础跌幅
                m *= c.price_cut_mult;
            }
        } else if r.price_cut_days > 0 {
            m *= c.price_cut_mult;
        } else if r.fare_plan < player_plan {
            m *= c.cheaper_plan_mult;
        }
    }
    m.clamp(c.walkin_floor, 1.0)
}

/// 对手在某商圈抢签商户或蹲点对玩家该商圈单量的倍率（<= 1.0）。
/// 每家在该商圈抢签成功的对手 * 0.82；在该商圈蹲点的对手 * 0.92。下限 0.45。
pub fn rival_zone_mult(st: &State, z: Zone) -> f64 {
    let zk = z.as_str();
    let c = &cfg().rivals;
    let mut m = 1.0_f64;
    for r in &st.rivals {
        if r.allied || r.acquired || r.retired {
            continue;
        }
        if r.signed_zones.iter().any(|s| s == zk) {
            m *= c.signed_zone_mult;
        }
        if r.squat_zones.iter().any(|s| s == zk) {
            m *= c.squat_zone_mult;
        }
    }
    m.clamp(c.zone_floor, 1.0)
}

/// 确定性估算某家对手当晚完成的单量（用于每周份额结算）。
pub fn estimate_rival_night_orders(r: &RivalCompany, n_demand: f64, jitter: f64) -> u32 {
    if r.acquired || r.retired {
        return 0;
    }
    let c = &cfg().rivals;
    let base = (n_demand * c.demand_share).max(c.min_base_orders);
    let driver_k = (f64::from(r.drivers) / c.drivers_per_unit).clamp(c.driver_k_range[0], c.driver_k_range[1]);
    let rating_k = (r.rating as f64 / c.rating_base).clamp(c.rating_k_range[0], c.rating_k_range[1]);
    let plan_k = c.plan_k.get(r.fare_plan as usize).copied().unwrap_or(1.0);
    let cut_k = if r.price_cut_days > 0 { c.price_cut_k } else { 1.0 };
    let sign_k = 1.0 + c.signed_zone_k * r.signed_zones.len() as f64;
    let squat_k = 1.0 + c.squat_zone_k * r.squat_zones.len() as f64;
    let est = base * driver_k * rating_k * plan_k * cut_k * sign_k * squat_k * jitter;
    (est.round() as u32).max(1)
}

/// 每周结束（周日收工后）结算全城单量份额，保证玩家与所有对手份额之和 = 1.0。
pub fn update_weekly_shares(st: &mut State) {
    let total: u32 = st.player_week_orders
        + st.rivals.iter().filter(|r| !r.acquired && !r.retired).map(|r| r.week_orders).sum::<u32>();
    if total > 0 {
        let tot = f64::from(total);
        st.player_prev_share = st.player_share;
        st.player_share = f64::from(st.player_week_orders) / tot;
        for r in &mut st.rivals {
            r.prev_share = r.share;
            if r.acquired || r.retired {
                r.share = 0.0;
            } else {
                r.share = f64::from(r.week_orders) / tot;
            }
        }
        // 归一化消除浮点误差，确保加总精确等于 1.0
        let sum = st.player_share + st.rivals.iter().filter(|r| !r.acquired && !r.retired).map(|r| r.share).sum::<f64>();
        if sum > 0.0 {
            st.player_share /= sum;
            for r in &mut st.rivals {
                if !r.acquired && !r.retired {
                    r.share /= sum;
                }
            }
        }
    }
    st.player_week_orders = 0;
    for r in &mut st.rivals {
        r.week_orders = 0;
    }
}

/// 商圈中文名（用于对手动态文案）。
pub fn zone_cn(k: &str) -> &'static str {
    match k {
        "food" => "餐饮街",
        "night" => "酒吧街",
        "snack" => "夜宵街",
        "cbd" => "商务区",
        "hotel" => "酒店区",
        _ => "城区",
    }
}

/// 是否有对手正在指定商圈蹲点。
pub fn any_rival_squatting(st: &State, z: Zone) -> bool {
    let zk = z.as_str();
    st.rivals
        .iter()
        .any(|r| !r.allied && !r.acquired && !r.retired && r.squat_zones.iter().any(|s| s == zk))
}

const TARGET_ZONES: [&str; 5] = ["food", "night", "snack", "cbd", "hotel"];

/// 计算某位司机在挖角潮中的离开概率（DS-294）。
/// poach_leave_p = clamp(0.5 − (士气 − 50) × 0.01 − 黄金以上 0.1, 0.1, 0.8)
/// 若收了押金，再乘 economy.deposit_quit_mult。
pub fn calc_poach_leave_prob(_st: &State, d: &Driver) -> f64 {
    let c = &cfg().rivals;
    let is_gold = crate::rules::tiers::driver_tier(d.stars, d.orders) >= crate::rules::tiers::DriverTier::Gold;
    let deposit_mult = if d.deposit > 0 { cfg().economy.deposit_quit_mult } else { 1.0 };
    c.calc_poach_leave_p(d.morale, is_gold, deposit_mult)
}

/// 挑出玩家上一晚车费最高的两个商圈（通过 slot_fares / ledger.zones 统计）。
pub fn top_profitable_zones(st: &State) -> Vec<&'static str> {
    let mut zone_fares: [(&'static str, i64); 5] = [
        ("food", 0),
        ("night", 0),
        ("snack", 0),
        ("cbd", 0),
        ("hotel", 0),
    ];

    // 1. 如果有 slot_fares（12 槽），汇总到 5 个主要商圈
    if st.slot_fares.len() == 12 {
        zone_fares[0].1 += st.slot_fares[0] + st.slot_fares[1] + st.slot_fares[2];
        zone_fares[1].1 += st.slot_fares[3] + st.slot_fares[4] + st.slot_fares[5];
        zone_fares[2].1 += st.slot_fares[6] + st.slot_fares[7];
        zone_fares[3].1 += st.slot_fares[8] + st.slot_fares[9];
        zone_fares[4].1 += st.slot_fares[10] + st.slot_fares[11];
    }

    // 2. 如果 ledger.zones 有记录，汇总车费（或完成单量兜底）
    for z in &st.ledger.zones {
        if let Some(entry) = zone_fares.iter_mut().find(|(k, _)| *k == z.zone.as_str()) {
            if z.fares > 0 {
                entry.1 += z.fares;
            } else if st.slot_fares.is_empty() && z.done > 0 {
                entry.1 += z.done as i64 * 100;
            }
        }
    }

    zone_fares.sort_by(|a, b| b.1.cmp(&a.1));
    vec![zone_fares[0].0, zone_fares[1].0]
}

fn push_rival_news(st: &mut State, events: &mut Vec<String>, msg: String) {
    events.push(msg.clone());
    st.rival_news.insert(0, format!("第{}晚：{}", st.day, msg));
    if st.rival_news.len() > cfg().rivals.rival_news_max {
        st.rival_news.truncate(cfg().rivals.rival_news_max);
    }
}

/// 检查现金归零的对手退出市场（DS-296）。
pub fn step_rival_retirements(st: &mut State, events: &mut Vec<String>) {
    let mut retired_names = Vec::new();
    for r in &mut st.rivals {
        if !r.acquired && !r.retired && r.cash <= 0 {
            r.retired = true;
            r.cash = 0;
            r.in_price_war = false;
            r.price_cut_days = 0;
            r.price_war_cooldown = 0;
            r.share = 0.0;
            r.signed_zones.clear();
            r.squat_zones.clear();
            r.allied = false;
            retired_names.push(r.name.clone());
        }
    }
    for rname in retired_names {
        push_rival_news(
            st,
            events,
            format!("【江城晚报】「{rname}」因资金链断裂正式宣布退出江城代驾市场！"),
        );
    }
    if !st.rivals.iter().any(|r| r.in_price_war) {
        st.price_war_strategy = None;
        st.price_war_rival_id = None;
    }
}

/// 检查并调度新对手进城（DS-296）。
/// - 被吞并或退出后 entrant_gap_weeks（6 周 = 42 天）进一家新公司；
/// - 在场独立对手 < independent_rivals_range[0]（2 家）时间隔减半（21 天）；
/// - 在场独立对手 >= independent_rivals_range[1]（4 家）不进；
/// - 开局 4 晚开业大促（等同价格战），晨间拍板卡入列。
pub fn step_new_entrants(st: &mut State, rng: &mut Rng, events: &mut Vec<String>) {
    let c = &cfg().rivals;
    let active_count = st.rivals.iter().filter(|r| !r.acquired && !r.retired).count();

    // 如果多于或等于上限 4 家，不进城并取消排期
    if active_count >= c.independent_rivals_range[1] {
        st.next_entrant_day = None;
        return;
    }

    // 只有在曾经发生过吞并或退出，或者在场独立对手不足初始数量时，才触发新进城排期
    let has_vacancy = st.rivals.iter().any(|r| r.acquired || r.retired) || active_count < 3;
    if !has_vacancy {
        return;
    }

    let gap_days = if active_count < c.independent_rivals_range[0] {
        (c.entrant_gap_weeks * 7) / 2
    } else {
        c.entrant_gap_weeks * 7
    };

    // 若无排期，设定排期
    if st.next_entrant_day.is_none() {
        st.next_entrant_day = Some(st.day + gap_days);
    } else if active_count < c.independent_rivals_range[0] {
        // 若在场少于 2 家，确保倒计时不超过 21 天
        if let Some(target) = st.next_entrant_day {
            if target > st.day + gap_days {
                st.next_entrant_day = Some(st.day + gap_days);
            }
        }
    }

    // 检查是否到达进城日
    if let Some(target_day) = st.next_entrant_day {
        if st.day >= target_day && active_count < c.independent_rivals_range[1] {
            // 生成新对手
            // 名字从 entrant_names 选未出现过的
            let name = c
                .entrant_names
                .iter()
                .find(|n| !st.rivals.iter().any(|r| r.name == **n))
                .cloned()
                .unwrap_or_else(|| format!("新星代驾{}", st.day));

            let style = match rng.js_below(3) {
                0 => RivalStyle::Price,
                1 => RivalStyle::Merchant,
                _ => RivalStyle::Service,
            };

            let min_c = c.entrant_cash[0];
            let max_c = c.entrant_cash[1];
            let cash = min_c + (rng.frac() * (max_c - min_c) as f64).round() as i64;
            let entrant_id = format!("entrant_{}", st.day);

            let new_rival = RivalCompany {
                id: entrant_id.clone(),
                name: name.clone(),
                style,
                fare_plan: 1,
                price_cut_days: c.entrant_promo_nights,
                in_price_war: true,
                price_war_days: 0,
                price_war_cooldown: 0,
                rating: 42,
                drivers: 12,
                signed_zones: Vec::new(),
                squat_zones: Vec::new(),
                week_orders: 0,
                share: 0.05,
                prev_share: 0.05,
                cash,
                allied: false,
                acquired: false,
                retired: false,
                ally: AllyLedger::default(),
            };

            st.rivals.push(new_rival);

            // 价格战接管与晨间拍板卡
            st.price_war_rival_id = Some(entrant_id.clone());
            st.morning_q.insert(
                0,
                crate::types::MorningCard::PriceWar {
                    rival_id: entrant_id,
                    rival_name: name.clone(),
                },
            );

            push_rival_news(
                st,
                events,
                format!(
                    "【江城晚报】新对手「{name}」携带 ¥{cash} 进驻江城代驾市场，掀起 {} 晚开业大促！",
                    c.entrant_promo_nights
                ),
            );

            // 进城后重置或排定下一家
            let new_active = st.rivals.iter().filter(|r| !r.acquired && !r.retired).count();
            if new_active < c.independent_rivals_range[1] {
                let next_gap = if new_active < c.independent_rivals_range[0] {
                    (c.entrant_gap_weeks * 7) / 2
                } else {
                    c.entrant_gap_weeks * 7
                };
                st.next_entrant_day = Some(st.day + next_gap);
            } else {
                st.next_entrant_day = None;
            }
        }
    }
}

/// 每晚收工时，按各对手性格确定性执行对手动作（降价、挖人、抢商户、蹲点）。
/// 前 3 晚为新手保护期，对手暂不主动出招；第 4 晚起每晚最多触发 1 家对手的主动动作。
pub fn step_rivals_night(st: &mut State, rng: &mut Rng) -> Vec<String> {
    let mut events = Vec::new();
    let c = &cfg().rivals;

    // 检查是否有对手现金归零退出（DS-296）
    step_rival_retirements(st, &mut events);
    // 检查并调度新对手进城（DS-296）
    step_new_entrants(st, rng, &mut events);

    // 每晚更新威胁度（存进 State 供界面读取，DS-292；份额领先 = 压力小）
    let player_first = st.rivals.iter().all(|r| r.acquired || r.retired || st.player_share > r.share);
    st.threat = c.calc_threat(st.player_share, player_first);

    if st.day < c.protection_until_day || st.rivals.is_empty() {
        return events;
    }

    // 补贴期（含第 2–4 轮补贴战）同城小公司也受冲击，现金流持续消耗，为后续吞并创造窗口
    if crate::rules::platform::effective_platform_phase(st) == crate::rules::platform::PlatformPhase::Subsidy {
        for r in &mut st.rivals {
            if !r.acquired && !r.retired {
                let burn = if r.allied { c.subsidy_burn_allied } else { c.subsidy_burn };
                r.cash = (r.cash - burn).max(0);
            }
        }
    }

    let active: Vec<usize> = st
        .rivals
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.acquired && !r.retired)
        .map(|(i, _)| i)
        .collect();
    if active.is_empty() {
        return events;
    }

    // 出招概率随威胁度增强（封顶 act_p_cap，DS-292）
    let act_p = c.calc_act_p(st.threat);
    if rng.frac() >= act_p {
        return events;
    }

    let ri = active[rng.js_below(active.len() as u32) as usize];
    let style = st.rivals[ri].style;
    let rname = st.rivals[ri].name.clone();

    if st.rivals[ri].allied {
        // 盟友不再主动抢单，但有小概率背叛（价格屠夫或现金告急时略高）
        let betray_p = if style == RivalStyle::Price || st.rivals[ri].cash < c.betray_low_cash {
            c.betray_p_high
        } else {
            c.betray_p
        };
        if rng.frac() < betray_p {
            st.rivals[ri].allied = false;
            st.rivals[ri].price_cut_days = c.betray_cut_days;
            push_rival_news(
                st,
                &mut events,
                format!("【盟友背叛】「{rname}」撕毁合纵协议，突然降价抢单！"),
            );
        }
        return events;
    }

    // 按性格加权选动作：0 降价 / 1 挖人 / 2 抢商户 / 3 蹲点
    let roll = rng.frac();
    let action = match style {
        RivalStyle::Price => pick_action(roll, &c.action_cum_price, [0, 3, 2, 1]),
        RivalStyle::Merchant => pick_action(roll, &c.action_cum_merchant, [2, 3, 0, 1]),
        RivalStyle::Service => pick_action(roll, &c.action_cum_service, [1, 3, 2, 0]),
    };

    match action {
        0 => {
            // 价格战事件（规格 §3，DS-293）
            let has_ongoing_war = st.rivals.iter().any(|r| r.in_price_war);
            let r = &mut st.rivals[ri];
            if !has_ongoing_war && !r.in_price_war && r.price_war_cooldown == 0 && r.cash >= c.war_exit_cash {
                r.in_price_war = true;
                r.price_war_days = 0;
                r.price_cut_days = c.war_max_nights;
                st.price_war_rival_id = Some(r.id.clone());
                // 晨间拍板卡入列（置于首位）
                st.morning_q.insert(0, crate::types::MorningCard::PriceWar {
                    rival_id: r.id.clone(),
                    rival_name: rname.clone(),
                });
                let zhe = (c.price_cut_mult * 100.0).round() as i64;
                push_rival_news(
                    st,
                    &mut events,
                    format!("【价格战】「{rname}」掀起全城价格战（{zhe}折抢单），请在明早拍板应对策略！"),
                );
            }
        }
        1 => {
            // 挖人：
            // threat >= target_threat 时触发「挖角潮」（规格 §4，DS-294）：
            // 目标是时薪（last_earn）或星级（stars）排前 poach_targets（3）名；
            // 仅当车队人数 > poach_min_drivers 时触发；
            // 晨间弹拍板卡 MorningCard::PoachWave。
            // threat < target_threat 时保留原逻辑：挑士气最低的司机；仅当车队 > 4 人且士气 < 35 时真挖走，否则动摇士气
            if st.threat >= c.target_threat && st.drivers.len() > c.poach_min_drivers {
                let mut driver_indices: Vec<usize> = (0..st.drivers.len()).collect();
                driver_indices.sort_by(|&i, &j| {
                    let a = &st.drivers[i];
                    let b = &st.drivers[j];
                    b.last_earn
                        .cmp(&a.last_earn)
                        .then_with(|| b.stars.partial_cmp(&a.stars).unwrap_or(std::cmp::Ordering::Equal))
                        .then_with(|| a.id.cmp(&b.id))
                });
                let n_targets = c.poach_targets.min(driver_indices.len());
                let target_ids: Vec<u32> = driver_indices[..n_targets]
                    .iter()
                    .map(|&i| st.drivers[i].id)
                    .collect();

                st.morning_q.insert(0, crate::types::MorningCard::PoachWave {
                    rival_id: st.rivals[ri].id.clone(),
                    rival_name: rname.clone(),
                    targets: target_ids,
                });
                push_rival_news(
                    st,
                    &mut events,
                    format!("【挖角潮】「{rname}」开出高薪挖你车队的顶梁柱，请在明早拍板留人对策！"),
                );
            } else {
                let target_di = st.drivers
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, d)| d.morale)
                    .map(|(i, _)| i);
                if let Some(di) = target_di {
                    let min_morale = st.drivers[di].morale;
                    let dname = st.drivers[di].name.clone();
                    if st.drivers.len() > c.poach_min_drivers && min_morale < c.poach_morale_below {
                        let departed = st.drivers.remove(di);
                        st.rivals[ri].drivers += 1;
                        st.rivals[ri].rating = (st.rivals[ri].rating + 1).min(50);
                        crate::rules::characters::record_departed_driver(
                            st,
                            &departed,
                            crate::rules::characters::DepartureReason::Poached,
                        );
                        if let Some(last) = st.departed_drivers.last_mut() {
                            last.rival_id = Some(st.rivals[ri].id.clone());
                            last.joined_rival_day = Some(st.day);
                        }
                        push_rival_news(
                            st,
                            &mut events,
                            format!("{rname}高薪挖走了你的司机「{dname}」！"),
                        );
                    } else {
                        st.drivers[di].morale = (st.drivers[di].morale - c.poach_wobble_morale).max(0);
                        st.drivers[di].discontent = st.drivers[di].discontent.saturating_add(1);
                        push_rival_news(
                            st,
                            &mut events,
                            format!("{rname}开高薪接触「{dname}」，司机有些动心（士气 -{}）。", c.poach_wobble_morale),
                        );
                    }
                }
            }
        }
        2 => {
            // 抢商户：在商圈签下商户（每家最多同时保持 2 个签约商圈，超出挤掉最早的）
            // threat >= target_threat 时挑玩家上一晚车费最高的两个商圈
            let z = if st.threat >= c.target_threat {
                let top = top_profitable_zones(st);
                let pool: Vec<&str> = top
                    .iter()
                    .filter(|&&zk| !st.rivals[ri].signed_zones.iter().any(|s| s == zk))
                    .copied()
                    .collect();
                if !pool.is_empty() {
                    pool[0]
                } else {
                    top[rng.js_below(top.len() as u32) as usize]
                }
            } else {
                let zi = rng.js_below(TARGET_ZONES.len() as u32) as usize;
                TARGET_ZONES[zi]
            };
            let r = &mut st.rivals[ri];
            if !r.signed_zones.iter().any(|s| s == z) {
                if r.signed_zones.len() >= c.max_signed_zones {
                    r.signed_zones.remove(0);
                }
                r.signed_zones.push(z.into());
                push_rival_news(
                    st,
                    &mut events,
                    format!("{rname}抢签了「{}」多家商户，该商圈单量承压。", zone_cn(z)),
                );
            }
        }
        _ => {
            // 蹲点：夜间派人蹲守热门商圈（每家最多蹲 2 个商圈）
            // threat >= target_threat 时挑玩家上一晚车费最高的两个商圈
            let z = if st.threat >= c.target_threat {
                let top = top_profitable_zones(st);
                let pool: Vec<&str> = top
                    .iter()
                    .filter(|&&zk| !st.rivals[ri].squat_zones.iter().any(|s| s == zk))
                    .copied()
                    .collect();
                if !pool.is_empty() {
                    pool[0]
                } else {
                    top[rng.js_below(top.len() as u32) as usize]
                }
            } else {
                let zi = rng.js_below(TARGET_ZONES.len() as u32) as usize;
                TARGET_ZONES[zi]
            };
            let r = &mut st.rivals[ri];
            if !r.squat_zones.iter().any(|s| s == z) {
                if r.squat_zones.len() >= c.max_squat_zones {
                    r.squat_zones.remove(0);
                }
                r.squat_zones.push(z.into());
                push_rival_news(
                    st,
                    &mut events,
                    format!("{rname}今晚在「{}」集中蹲点抢单。", zone_cn(z)),
                );
            }
        }
    }

    events
}

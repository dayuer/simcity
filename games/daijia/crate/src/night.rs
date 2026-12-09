//! 夜间模拟（DS-38 起为真实玩法）：整数 tick（一晚 2880 tick，1 tick = 0.25 游戏分钟），
//! 订单生成、寻路、司机状态机和自动派单都从原型 index.html 逐行移植；
//! 自动派单改版（2026-11-20）后派单从第 1 晚起常开，玩家不再手动派单。
//!
//! 接口约定（a2b 留下的，前后端和后台都依赖）：
//! - 同输入同输出（同种子、同操作日志、同存档、同上下文）；
//! - 按 tick 应用操作；乱序和非法操作计入 `ignored`；
//! - 持有商圈的单车费 +15%（车费加成之后，整数运算）；
//! - 现金为负时救济一次，7 晚内再负则破产；
//! - 累计净赚跨过里程碑时抽 BUFF；
//! - `can_batch` 判断存档能否跑批。
//!
//! DS-38 尚未移植（在 DS-39）：自动派单、司管、调度中心、突发事件触发、拍板事件、
//! 用户增长/流失和完整的收工结算。视觉相关的随机消耗（雨雪粒子、路口车辆）已按
//! 原型的顺序消耗掉，保证随机流一致。

pub mod dispatch;
pub mod driver;
pub mod roads;
pub mod spawn;
pub mod surge;

use crate::config::cfg;
use serde::Serialize;

use simcore::rng::Rng;
use crate::rules::buffs::{milestone_at as rules_milestone_at, BUFFS};

use city::{city, city_for_seed, City, Zone};

use crate::rules::events::NIGHT_EVENTS;
use crate::rules::tiers::DriverTier;
use crate::types::{Input, NightCtx, NightEnd, NightResult, State};

use city::path;
pub use city::path::PathGrid;
pub use spawn::SpawnRec;

/// 一晚的 tick 数（720 游戏分钟 × 4，18:00–06:00 共 12 小时）。
pub const TICKS: u32 = 2880;
/// 商圈（片区内的格子）数量。
pub const SLOTS: u32 = 12;

/// 把指定城市里的地块下标映射到 0..12 商圈槽位（按所属 Zone 与 TURF_SLOTS 一一对应）。
pub fn turf_slot_of_lot_in(c: &City, v: usize) -> usize {
    let Some(lot) = c.lots.get(v) else {
        return v % (SLOTS as usize);
    };
    let idx = c
        .venues
        .iter()
        .filter(|&&x| c.lots[x].z == lot.z)
        .position(|&x| x == v)
        .unwrap_or(0);
    match lot.z {
        Zone::Food => idx % 3,
        Zone::Night => 3 + (idx % 3),
        Zone::Snack => 6 + (idx % 2),
        Zone::Cbd => 8 + (idx % 2),
        Zone::Hotel => 10 + (idx % 2),
        _ => v % (SLOTS as usize),
    }
}

/// 把默认城市地块下标映射到 0..12 商圈槽位。
pub fn turf_slot_of_lot(v: usize) -> usize {
    turf_slot_of_lot_in(city(), v)
}

/// 第 `idx` 个里程碑的累计净赚门槛（原型 MILESTONES）。
pub fn milestone_at(idx: u32) -> i64 {
    rules_milestone_at(idx)
}

/// 订单类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OrderKind {
    Normal,
    Vip,
    Long,
}

/// 订单状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OrderState {
    Wait,
    Pick,
    Ride,
}

/// 一张订单。
#[derive(Debug, Clone, Serialize)]
pub struct Order {
    pub id: u32,
    pub kind: OrderKind,
    /// 场所地块下标。
    pub v: usize,
    pub dest_name: String,
    pub dest_ent: u32,
    /// 客人车辆出城的路线。
    pub path: Vec<u32>,
    pub km: f64,
    pub fare: i64,
    /// 客人肯等的时间（分钟）。
    pub pat: f64,
    pub t0: f64,
    pub state: OrderState,
    /// 接单司机（drivers 下标）。
    pub d: Option<usize>,
    pub car: u32,
    /// 接到客人的时刻。
    pub t_p: Option<f64>,
    /// 迟到安抚已处理过（每单至多 1 次，rw-spec §5.1 lateCare）。
    pub care: bool,
    /// 生成时的商圈溢价倍数（1.0 = 没溢价；规格 §5.4）。
    pub surge: f64,
    /// 平台导流单：Some(合同下标) = 服务商合同导来的单（历史线任务 11）。None = 自有渠道单。
    pub platform: Option<u8>,
}

/// 单量加成事件（酒驾夜查）。
#[derive(Debug, Clone, Copy)]
pub struct Boost {
    pub until: f64,
    pub mult: f64,
}

/// 夜内统计。
#[derive(Debug, Clone, Default)]
pub struct NightStats {
    pub done: u32,
    pub lost: u32,
    pub late: u32,
    pub snatched: u32,
    pub gross: i64,
    pub company: i64,
    pub pay: i64,
    /// 平台抽佣（车费 × 抽成 + 信息费，账本 v45）。
    pub commission: i64,
    /// 公司贴给司机的补贴（账本 v45）。
    pub subsidy: i64,
    /// 公司承担的乘客/老客补贴（v57：不再混入司机补贴）。
    pub promo_subsidy: i64,
    /// 每单保险（风险准备金，账本 v45）。
    pub reserve: i64,
    /// 渠道成本：商户返佣、导流抽成（账本 v45）。
    pub channel: i64,
    /// 今晚完单里的平台导流单数（服务商合同导来的；历史线任务 11）。
    pub platform_done: u32,
    /// 今晚平台单上被平台先扣走的钱（附加费 + 抽成 + 系统费；历史线任务 12）。
    pub platform_taken: i64,
    /// 今晚从到账平台分账里扣回的先赔追偿（含 markup；历史线任务 19）。
    pub recoup_take: i64,
    /// 当晚固定运营成本 + 夜间拍板事件支出（v57：不再混入渠道成本）。
    pub ops_cost: i64,
    /// 人工工资（司管 + 客服每晚固定工资）。
    pub labor_cost: i64,
    /// 系统服务费（DS-286）。
    pub system_fee: i64,
    /// 当晚事故中司机分摊赔款（v57：与 `pay` 解耦，保持订单账守恒）。
    pub driver_accident_paid: i64,
    /// 今晚全盘现金流流水（v57）。
    pub cash_flow: crate::ledger::CashFlow,
    pub wait_sum: f64,
    pub wait_n: u32,
    pub slot_fares: Vec<i64>,
    /// 今晚每个大街区（排 × 5 + 列）出的单数（只统计，不进状态哈希）。
    pub block_orders: Vec<u32>,
    /// 骑车赶路时间（复盘卡的 idleRide 用）。
    pub bike_t: f64,
    /// 在岗时间。
    pub work_t: f64,
    /// 今晚挂起过几次拍板（改版后的判断密度，复盘/平衡用）。
    pub decs: u32,
    /// 今晚新增的客人投诉数（W3）。
    pub complaints: u32,
    /// 今晚新增的企业月结应收账款（DS-181）。
    pub ar_added: i64,
    /// 今晚的事故（W4/DS-216，收工时统一结算公司自掏部分）。
    pub accidents: Vec<AccidentRec>,
    /// 今晚新立的官司数（W4/DS-217）。
    pub suits: u32,
    /// 今晚转给盟友的溢出订单数（W6/DS-226）。
    pub overflow_orders: u32,
    /// 今晚溢出订单分账收入（W6/DS-226）。
    pub overflow_income: i64,
    /// 转给盟友后盟友没跑成（失约，算丢单）的单数（v44）。
    pub overflow_failed: u32,
    /// 盟友跑完、客人投诉的单数（v44，算在我司客诉里）。
    pub overflow_complaints: u32,
    /// 盟友都接满了、没转出去的溢出单数（v44，算丢单）。
    pub overflow_full: u32,
    /// 返程难：送完偏远单直接下线的次数（v45）。
    pub stranded_off: u32,
    /// 返程难：回城后今晚拒接偏远单的次数（v45）。
    pub stranded_refuse: u32,
    /// 今晚每家对手接了几张溢出单（下标同 rivals；接单上限用）。
    pub overflow_by_ally: Vec<u32>,
    /// 今晚每家对手跑成几单、给我司分账多少（下标同 rivals）。
    pub overflow_income_by_ally: Vec<(u32, i64)>,
    /// 被商圈溢价劝退的单数（规格 §5.5）。
    pub surge_quit: u32,
}

/// 今晚的一笔事故（W4/DS-216）：当场报案定责定损，赔付收工时结算。
#[derive(Debug, Clone, Copy)]
pub struct AccidentRec {
    /// 当事司机（drivers 下标）。
    pub di: usize,
    /// 事发时刻（游戏分钟）。
    pub t: f64,
    /// 重事故（伤人）。
    pub heavy: bool,
    /// 定损总额（元）。
    pub claim: i64,
    /// 车主交强险出。
    pub jqx: i64,
    /// 车主商业三者险出。
    pub biz: i64,
    /// 代驾责任险出。
    pub chauffeur: i64,
    /// 车主是否买了商业三者险（没买的缺口由代驾责任险补）。
    pub owner_biz: bool,
    /// 公司自掏。
    pub company: i64,
    /// 司机摊（当场从今晚收入里扣）。
    pub driver_paid: i64,
    /// 事发格子（快照标记用）。
    pub tile: u32,
}

/// 抽好的突发事件（散场爆单 / 酒驾夜查加成 / 封桥）。
#[derive(Debug, Clone)]
pub struct EventRun {
    pub kind: EvKind,
    pub at: f64,
    pub fired: bool,
    /// 节日爆单带上日子名（文案用）。
    pub hol: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EvKind {
    /// 散场/节日爆单：在候选商圈里抽 n 次。
    Burst { z: Vec<String>, n: u32, msg: String },
    Boost { dur: i32, mult: f64, msg: &'static str },
    Close { dur: i32 },
}

#[derive(Debug, Clone)]
pub struct DecRun {
    pub idx: usize,
    pub at: f64,
}

/// 等玩家拍板的事件（15 分钟不决定走默认）。
#[derive(Debug, Clone)]
pub struct PendingDec {
    pub def_idx: usize,
    /// 主角司机（drivers 下标）。
    pub dr: Option<usize>,
    /// 当事订单（lateCare 等事件用；orders 里的 id）。
    pub ord: Option<u32>,
    pub t0: f64,
}

/// 一晚的完整状态（拥有存档和上下文，逐 tick 推进时可以长期持有）。
pub struct Night {
    pub st: State,
    pub ctx: NightCtx,
    pub city: std::sync::Arc<City>,
    pub rng: Rng,
    /// 今晚的城市事实（日期、星期、农历、假期、天气、城市事件）。
    pub info: city::calendar::DayInfo,
    /// 代驾对今晚的反应（倍率、提示、爆单）。
    pub react: crate::calendar::React,
    /// 今晚天气的物理参数（车速、夜色；city.jsonc 的 weather 表）。
    pub wx: &'static city::config::WeatherCfg,
    /// 气温区间 [低, 高]。
    pub temp: (i32, i32),
    /// 雨雪暴雨夜（开车上线率下降、摔伤风险开启、回城难）。
    pub bad_wx: bool,
    pub t: f64,
    pub last_min: f64,
    pub n_demand: f64,
    pub orders: Vec<Order>,
    pub nid: u32,
    pub drivers: Vec<driver::DriverRun>,
    pub traffic: Vec<(driver::Agent, f64)>,
    pub stats: NightStats,
    /// 收工结算面板的数字（end_night 里填）。
    pub summary: crate::types::NightSummary,
    pub rating_r: f64,
    pub cash0: i64,
    pub compete: f64,
    pub boost: Option<Boost>,
    /// 封桥到几点（0 = 没封）。
    pub close_until: f64,
    pub trace: Vec<SpawnRec>,
    pub events: Vec<EventRun>,
    pub decs: Vec<DecRun>,
    pub dec: Option<PendingDec>,
    pub paths: PathGrid,
    /// 路况：按时段和事件重算的路格通行成本（weighted-roads 设计稿）；状态和换算在 city::roads。
    pub roads: city::roads::RoadState,
    /// 每个商圈的场所地下标（按 VENUE_Z）。
    pub lots_by: Vec<(Zone, Vec<usize>)>,
    /// 25 个大街区抽场所的权重（`demand.block_weights` 按行展开；只改类型内怎么抽，不改类型份额）。
    pub block_w: Vec<f64>,
    /// 点名调人的商圈槽冷却到几点（游戏分钟；rw-spec §3.2）。
    pub call_cd: Vec<f64>,
    /// 下一个批处理派单的时刻（游戏分钟；规格 §2）。
    pub next_batch: f64,
    /// 商圈溢价状态（12 个槽的档位与生成记录；规格 §5）。
    pub surge: surge::SurgeState,
    /// 今晚最后一单长途的接单司机（drivers 下标；damage/accident 的当事司机）。
    pub last_long: Option<usize>,
    pub hq_ent: u32,
    /// 经营账本的夜内累加器（v45，只统计、不影响模拟）。
    pub ledger: crate::ledger::NightLedger,
}

impl Night {
    #[doc(hidden)]
    pub fn new(mut st: State, ctx: NightCtx, seed: u32) -> Night {
        // 旧档迁移（DS-284 的司管岗位）在这一层做：run_night（一次跑完）和 Stepper（逐 tick）
        // 都从这里进，两条路必须看到同一份迁移后的存档（DS-289 修的确定性不一致）。
        st.migrate_legacy();

        // 战役拍板卡超时/批量跑自动走默认项（价格战默认拼服务，DS-293；挖角潮默认不留，DS-294；平台补贴战默认守大客户，DS-295）
        if let Some(pos) = st.morning_q.iter().position(|c| matches!(c, crate::types::MorningCard::PriceWar { .. })) {
            let card = st.morning_q.remove(pos);
            let _ = crate::command::apply_card(&mut st, &card, 1);
        }
        if let Some(pos) = st.morning_q.iter().position(|c| matches!(c, crate::types::MorningCard::PoachWave { .. })) {
            let card = st.morning_q.remove(pos);
            let _ = crate::command::apply_card(&mut st, &card, 2);
        }
        if let Some(pos) = st.morning_q.iter().position(|c| matches!(c, crate::types::MorningCard::PlatformWar { .. })) {
            let card = st.morning_q.remove(pos);
            let _ = crate::command::apply_card(&mut st, &card, 1);
        }

        let rng = Rng::new(seed);
        let c = city_for_seed(st.map_seed);

        // 今晚的城市事实和代驾反应：天气和城市事件由地图种子 + 日期决定（D5），
        // 不再用夜晚种子抽，随机流里少了原来预报占用的两次抽取。
        let info = crate::calendar::day_info(&st);
        let react = crate::calendar::react(&info);
        let wx = city::config::cfg()
            .weather
            .iter()
            .find(|w| w.key == info.weather)
            .expect("city.jsonc 的 weather 表里有今晚的天气 key");
        let bad_wx = matches!(info.weather, "rain" | "storm" | "snow");
        let temp = info.temp;

        let mut n = Night {
            st,
            ctx,
            city: std::sync::Arc::clone(&c),
            rng,
            info,
            react,
            wx,
            temp,
            bad_wx,
            t: cfg().night.night_start as f64,
            last_min: cfg().night.night_start as f64,
            n_demand: 0.0,
            orders: Vec::new(),
            nid: 1,
            drivers: Vec::new(),
            traffic: Vec::new(),
            stats: NightStats {
                slot_fares: vec![0; SLOTS as usize],
                block_orders: vec![0; city::BIG_CELLS],
                ..NightStats::default()
            },
            summary: crate::types::NightSummary {
                end: NightEnd::Normal,
                ..Default::default()
            },
            rating_r: 0.0,
            cash0: 0,
            compete: 1.0,
            boost: None,
            close_until: 0.0,
            trace: Vec::new(),
            events: Vec::new(),
            decs: Vec::new(),
            dec: None,
            paths: PathGrid::for_city(std::sync::Arc::clone(&c)),
            roads: city::roads::RoadState::for_city(&c, cfg().roads.zone_radius),
            lots_by: Vec::new(),
            block_w: cfg().demand.block_weights.iter().flatten().copied().collect(),
            call_cd: vec![0.0; SLOTS as usize],
            next_batch: cfg().night.night_start as f64 + cfg().dispatch.batch_win,
            surge: surge::SurgeState::new(),
            last_long: None,
            hq_ent: c.lots[c.hq].ent,
            ledger: crate::ledger::NightLedger::new(),
        };

        // 突发事件：抽 0–2 个（触发在分钟推进里）
        let nev = if n.rng.frac() < 0.3 {
            0
        } else if n.rng.frac() < 0.7 {
            1
        } else {
            2
        };
        let mut pool: Vec<usize> = (0..NIGHT_EVENTS.len()).collect();
        for _ in 0..nev {
            let i = n.rng.js_below(pool.len() as u32) as usize;
            let idx = pool.remove(i);
            let ev = &NIGHT_EVENTS[idx];
            let at = ev.at[0] + n.rng.frac() * (ev.at[1] - ev.at[0]);
            n.events.push(EventRun {
                kind: event_kind_of(idx),
                at,
                fired: false,
                hol: None,
            });
        }
        // 节日和赛事夜的固定爆单（react 里已合并好）
        let label = n.react.name.clone();
        for b in &n.react.bursts {
            n.events.push(EventRun {
                kind: EvKind::Burst { z: b.z.clone(), n: b.n, msg: b.msg.clone() },
                at: b.at as f64,
                fired: false,
                hol: label.clone().or(Some("赛事夜".to_string())),
            });
        }

        // 拍板事件：3–5 个（rw-spec §5：均值 3.85；对手相关的在有对手时才进池，
        // 阶段 D 之前都过滤掉；新事件按 min_ch 解锁，与原有 7 个共用名额）
        let ndec = 3 + u32::from(n.rng.frac() < 0.5) + u32::from(n.rng.frac() < 0.35);
        let mut dpool: Vec<usize> = (0..crate::rules::decisions::DECISIONS.len())
            .filter(|&i| {
                let d = &crate::rules::decisions::DECISIONS[i];
                !matches!(d.k, "subsidy" | "poach") && n.st.ch >= d.min_ch
            })
            .collect();
        for _ in 0..ndec {
            // 原型 push({at: ..., def: splice(...)})：对象字面量先算 at 再算 splice
            let at = 19.5 * 60.0 + n.rng.frac() * 420.0;
            let i = n.rng.js_below(dpool.len() as u32) as usize;
            let idx = dpool.remove(i);
            n.decs.push(DecRun { idx, at });
        }
        n.decs.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap());

        // 商圈场所分桶
        for &z in city::VENUE_Z.iter() {
            n.lots_by.push((z, c.venues.iter().copied().filter(|&v| c.lots[v].z == z).collect()));
        }

        // 司机：从城市四边的路口开进城（不再都从总部一个口出来），错峰上岗，各自去热区。
        // 第 seq 个出工的司机用 exits[(seq * EXIT_STRIDE) % len]：边缘路口按步长 EXIT_STRIDE 轮转，
        // 前几个司机就分在上下左右不同的边上。轮休的司机不出工（rw-spec §3 排班）：
        // 不进夜内状态、不交保险、没有收入；idx 仍是 st.drivers 的下标。
        let exits = &c.exits;
        // DS-252：罢工风险没人答（白天对话框没处理）→ 当晚自动停工。
        // 白天处理过的三条路都会动状态：谈/分化清了不满（risk 消失），硬来直接置
        // strike_days = 1——所以夜里开始时 risk 还在，就说明对话框没人回答。
        if n.st.strike_days == 0 && n.st.is_strike_risk() {
            n.st.strike_days = 1;
        }
        if n.st.strike_days == 0 {
            // 先定今晚谁出工（随机流的消耗和之前一样：每个没轮休的司机一次），再按人数排上线曲线
            let mut on_idx: Vec<usize> = Vec::new();
            for idx in 0..n.st.drivers.len() {
                if n.st.drivers[idx].shift_off || n.st.drivers[idx].training {
                    continue;
                }
                let hourly = crate::rules::constants::driver_hourly_yuan(&n.st, &n.st.drivers[idx]);
                let prob = crate::rules::constants::driver_online_prob(hourly, n.bad_wx);
                if n.rng.frac() >= prob {
                    continue;
                }
                on_idx.push(idx);
            }
            let count = on_idx.len().max(1) as f64;
            let night_start = cfg().night.night_start as f64;
            for (seq, idx) in on_idx.into_iter().enumerate() {
                // 第一个 18:00 整上线，其余在 ramp_up_min 内均匀错开；先上线的先下线
                let offset = cfg().night.ramp_up_min * seq as f64 / count;
                let start_at = night_start + offset;
                n.drivers.push(driver::DriverRun {
                    idx,
                    state: driver::DrState::Returning,
                    agent: driver::Agent::at(if exits.is_empty() { n.hq_ent } else { exits[(seq * city::EXIT_STRIDE) % exits.len()] }),
                    fat: 0.0,
                    earn: 0.0,
                    trips: 0,
                    order: None,
                    wait: offset,
                    start_at,
                    leave_at: (start_at + cfg().night.shift_min).min(cfg().night.night_end as f64),
                    rest_until: 0.0,
                    away_until: 0.0,
                    away_to: String::new(),
                    ret_tile: None,
                    home: None,
                    leave_after: false,
                    on_min: 0.0,
                    idle_min: 0.0,
                    busy_min: 0.0,
                    refuse_remote: false,
                    idle_since: start_at,
                });
            }
        }
        n.cash0 = n.st.cash;
        n.rating_r = n.st.rating as f64 / 10.0;
        n.n_demand = spawn::demand_n(&n);
        // 开夜的路况要在司机第一次找路之前算好
        roads::refresh(&mut n);
        for di in 0..n.drivers.len() {
            driver::send_to_hot(&mut n, di);
        }

        // 路口的民用车辆：纯视觉，但随机消耗必须和原型一致
        for _ in 0..9 {
            let start = c.road_tiles[n.rng.js_below(c.road_tiles.len() as u32) as usize];
            let _col = n.rng.js_below(9);
            let sp = 2.4 + n.rng.frac() * 0.9;
            let mut a = driver::Agent::at(start);
            retarget(&mut n, &mut a);
            a.seg = n.rng.js_below((a.path.len() - 1) as u32) as usize;
            n.traffic.push((a, sp));
        }

        // 雨雪/花瓣粒子：同样只消耗随机数
        let fx_n = match n.info.weather {
            "rain" => 110,
            "storm" => 220,
            "snow" => 150,
            "sun" | "cloud" => match n.info.season {
                city::calendar::Season::Spring => 26,
                city::calendar::Season::Autumn => 30,
                _ => 0,
            },
            _ => 0,
        };
        for _ in 0..fx_n {
            for _ in 0..5 {
                n.rng.frac();
            }
        }

        n
    }
}

/// 民用车辆到达后换个目的地（原型 retarget + openRoad：封着的格重抽）。
fn retarget(n: &mut Night, a: &mut driver::Agent) {
    let c = std::sync::Arc::clone(&n.city);
    let cur = a.cur_tile();
    let mut t = c.road_tiles[n.rng.js_below(c.road_tiles.len() as u32) as usize];
    let mut guard = 0;
    while n.paths.is_closed(t) && guard < 100 {
        t = c.road_tiles[n.rng.js_below(c.road_tiles.len() as u32) as usize];
        guard += 1;
    }
    a.path = n.paths.path_to(cur, t);
    a.seg = 0;
    a.frac = 0.0;
}

/// 突发事件表条目 → 运行时的种类。
fn event_kind_of(idx: usize) -> EvKind {
    let ev = &NIGHT_EVENTS[idx];
    match (ev.kind, ev.z, ev.n, ev.dur, ev.mult) {
        (Some("boost"), _, _, Some(dur), Some(mult)) => EvKind::Boost { dur, mult, msg: ev.msg },
        (Some("close"), _, _, Some(dur), _) => EvKind::Close { dur },
        _ => EvKind::Burst { z: ev.z.unwrap_or(&[]).iter().map(|z| z.to_string()).collect(), n: ev.n.unwrap_or(0), msg: ev.msg.to_string() },
    }
}

impl Night {
    /// 拿回存档（收工后用）。
    pub fn into_state(self) -> State {
        self.st
    }

    /// 夜间统一现金流水入账入口（v57）：同步更新 `st.cash`、`stats.cash_flow` 与 `ledger.total_cash`。
    pub(crate) fn record_night_cash(&mut self, cat: crate::ledger::CashCat, delta: i64) {
        if delta == 0 {
            return;
        }
        self.st.cash += delta;
        self.stats.cash_flow.add_cat(cat, delta);
        self.st.ledger.total_cash.add_cat(cat, delta);
    }

    fn lots_by_zone(&self, z: Zone) -> &[usize] {
        self.lots_by.iter().find(|(k, _)| *k == z).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }
}

/// 推进一个 tick（原型 step(0.25)）。
pub(crate) fn step(n: &mut Night) {
    let dt = 0.25;
    n.t += dt;

    // 整分钟：按需求曲线抽新单
    while n.last_min + 1.0 <= n.t {
        n.last_min += 1.0;
        if n.last_min < cfg().night.spawn_end as f64 {
            let zones: Vec<Zone> = n.lots_by.iter().map(|(z, _)| *z).collect();
            for z in zones {
                let mut lam = spawn::zone_lambda(n, z, n.last_min);
                while lam > 0.0 {
                    let r = n.rng.frac();
                    if r < lam.min(1.0) {
                        spawn::spawn_order(n, z, false);
                    }
                    lam -= 1.0;
                }
            }
        }
        // 突发事件触发（散场爆单 / 夜查加成 / 封桥）
        for ei in 0..n.events.len() {
            let (at, fired) = (n.events[ei].at, n.events[ei].fired);
            if fired || n.last_min < at {
                continue;
            }
            n.events[ei].fired = true;
            let ev = n.events[ei].kind.clone();
            match ev {
                EvKind::Boost { dur, mult, .. } => {
                    n.boost = Some(Boost { until: at + dur as f64, mult });
                }
                EvKind::Close { dur } => {
                    let bi = n.rng.js_below(3) as usize;
                    n.roads.set_bridge(Some(bi));
                    let b = &city::BRIDGES[bi];
                    for &col in b.cols {
                        for r in city::RIVER {
                            n.paths.close(r * city::MAP_W + col);
                        }
                    }
                    n.close_until = at + dur as f64;
                }
                EvKind::Burst { z, n: cnt, .. } => {
                    let zs: Vec<&str> = z.iter().map(|x| x.as_str()).collect();
                    n.roads.on_burst(&zs, at, cfg().roads.burst_dur);
                    for _ in 0..cnt {
                        let zi = n.rng.js_below(z.len() as u32) as usize;
                        let zone = Zone::from_key(z[zi].as_str()).expect("事件商圈 key 合法");
                        spawn::spawn_order(n, zone, true);
                    }
                }
            }
        }
        // 桥解封
        if n.close_until > 0.0 && n.last_min >= n.close_until {
            n.close_until = 0.0;
            n.paths.clear_closed();
            n.roads.set_bridge(None);
        }
        // 路况：跨进新时段、或者上面的事件有变化时重算成本表
        roads::refresh(n);
        // 拍板：到点触发（可能因条件不满足被丢弃）
        if n.dec.is_none() && !n.decs.is_empty() && n.last_min >= n.decs[0].at {
            let d = n.decs.remove(0);
            trigger_decision(n, d.idx);
        }
        // 拍板超时：超过 15 分钟没决定，走默认（改版后每个事件自带 def）
        if let Some(dec) = n.dec.clone() {
            if n.last_min - dec.t0 > 15.0 {
                let def = crate::rules::decisions::DECISIONS[dec.def_idx].def;
                apply_decision(n, def);
            }
        }
    }

    // 过期
    let mut i = 0;
    while i < n.orders.len() {
        let o = &n.orders[i];
        let expired = o.state == OrderState::Wait && n.t - o.t0 > o.pat;
        if expired {
            let fare = o.fare;
            let z = n.city.lots[o.v].z;
            if overflow_to_ally(n, fare) {
                n.ledger.on_lost(z);
            }
            n.orders.remove(i);
        } else {
            i += 1;
        }
    }
    // 对手抢单（历史线 D6）：补贴波期间等得久的单子有 snatch_p 概率被抢走；
    // 第 4 晚起，若有同城对手在某商圈蹲点，该商圈等得久的单子也有概率被抢走。
    {
        let p_wave = crate::rules::platform::snatch_p(&n.st);
        let p_wave_squat = crate::rules::platform::snatch_p_squat(&n.st);
        let check_squat = n.st.day >= 4;
        if p_wave > 0.0 || check_squat {
            let mut i = 0;
            while i < n.orders.len() {
                let o = &n.orders[i];
                let can_snatch = o.state == OrderState::Wait && n.t - o.t0 > o.pat * 0.78;
                let z = n.city.lots[o.v].z;
                let squat_hit =
                    check_squat && crate::rules::rivals::any_rival_squatting(&n.st, z);
                let p = if p_wave > 0.0 {
                    if squat_hit { p_wave_squat } else { p_wave }
                } else if squat_hit {
                    0.008
                } else {
                    0.0
                };
                if can_snatch && p > 0.0 && n.rng.frac() < p {
                    n.stats.snatched += 1;
                    n.ledger.on_lost(z);
                    n.orders.remove(i);
                } else {
                    i += 1;
                }
            }
        }
    }

    // 司机状态机
    let car_k = n.wx.car;
    let bike_k = n.wx.bike;
    let manager_cover = n.st.manager_cover();
    for di in 0..n.drivers.len() {
        // 复盘卡的 idleRide 原材料：骑车赶路 / 在岗时间（纯记账，不动随机流）
        if matches!(n.drivers[di].state, driver::DrState::Returning | driver::DrState::ToPickup) {
            n.stats.bike_t += dt;
        }
        if !matches!(n.drivers[di].state, driver::DrState::Off | driver::DrState::Away) {
            n.stats.work_t += dt;
        }
        if n.drivers[di].wait > 0.0 {
            n.drivers[di].wait -= dt;
            continue;
        }
        // 到点收工：在路上载客的送完这单再走，其余当场下线（先上线的先下线，在线人数逐步回落）
        if n.t >= n.drivers[di].leave_at {
            match n.drivers[di].state {
                driver::DrState::Off => {}
                driver::DrState::ToPickup | driver::DrState::Driving => n.drivers[di].leave_after = true,
                _ => n.drivers[di].state = driver::DrState::Off,
            }
        }
        // 司管：覆盖名单里的司机（按入职先后取前 managers×manager_span 名），疲劳到线自动去歇（DS-284）
        if n.drivers[di].idx < manager_cover
            && n.drivers[di].fat >= cfg().night.manager_rest
            && driver::avail(&n.drivers[di])
        {
            driver::start_rest(n, di);
        }
        let skill = n.st.drivers[n.drivers[di].idx].skill;
        let has_ebike = n.st.drivers[n.drivers[di].idx].ebike;
        let emo_speed = n.st.drivers[n.drivers[di].idx].speed_mult();
        let fat_k = driver::fat_k(n);
        let shuttle_mult = if n.ops_on("shuttle") { cfg().ops.effects.shuttle_return_speed } else { 1.0 };
        let dr = &cfg().drivers;
        let station = n.st.up.station;
        match n.drivers[di].state {
            driver::DrState::Idle => {
                n.drivers[di].fat -= dr.fat_idle * dt;
            }
            driver::DrState::Returning => {
                let d = &mut n.drivers[di];
                // 原型先加疲劳、再用新疲劳算骑车速度（按 12 小时夜班折算）
                d.fat += dr.fat_returning * fat_k * dt;
                let sp = driver::spd_bike(has_ebike, bike_k, skill, d.fat) * emo_speed;
                if d.agent.advance_cost(sp * shuttle_mult * dt, n.paths.costs()) {
                    d.state = driver::DrState::Idle;
                }
            }
            driver::DrState::ToPickup => {
                let arrived = {
                    let d = &mut n.drivers[di];
                    d.fat += dr.fat_to_pickup * fat_k * dt;
                    let sp = driver::spd_bike(has_ebike, bike_k, skill, d.fat) * emo_speed;
                    d.agent.advance_cost(sp * dt, n.paths.costs())
                };
                if arrived {
                    let order_id = n.drivers[di].order;
                    let oi = order_id.and_then(|id| n.orders.iter().position(|o| o.id == id));
                    match oi {
                        Some(oi) => {
                            // 上客：从此开客人的车走订单路线。开着路况时按此刻的路况重新找路
                            // （订单路线是下单时算的，可能已经过时）。
                            if city::config::cfg().roads.enabled {
                                let (from, to) = (n.orders[oi].path[0], n.orders[oi].dest_ent);
                                n.orders[oi].path = n.paths.path_to(from, to);
                            }
                            let path = n.orders[oi].path.clone();
                            n.orders[oi].state = OrderState::Ride;
                            n.orders[oi].t_p = Some(n.t);
                            let d = &mut n.drivers[di];
                            d.state = driver::DrState::Driving;
                            d.agent = driver::Agent { path, seg: 0, frac: 0.0 };
                        }
                        None => driver::send_to_hot(n, di),
                    }
                }
            }
            driver::DrState::Driving => {
                let arrived = {
                    let d = &mut n.drivers[di];
                    d.fat += dr.fat_driving * fat_k * dt;
                    d.agent.advance_cost(driver::spd_car(car_k) * dt, n.paths.costs())
                };
                if arrived {
                    if n.drivers[di].order.is_some() {
                        driver::finish(n, di);
                    } else {
                        driver::send_to_hot(n, di);
                    }
                    if n.drivers[di].leave_after
                        && n.drivers[di].state != driver::DrState::Away
                        && n.drivers[di].state != driver::DrState::Off
                    {
                        n.drivers[di].state = driver::DrState::Off;
                        n.drivers[di].leave_after = false;
                    }
                }
            }
            driver::DrState::Away => {
                if n.t >= n.drivers[di].away_until {
                    let ret = n.drivers[di].ret_tile.unwrap_or(n.hq_ent);
                    let fat = n.drivers[di].fat;
                    {
                        let d = &mut n.drivers[di];
                        d.agent = driver::Agent::at(ret);
                    }
                    if fat >= 1.0 {
                        n.drivers[di].state = driver::DrState::Off;
                    } else {
                        driver::send_to_hot(n, di);
                    }
                }
            }
            driver::DrState::Rest => {
                let done = {
                    let d = &mut n.drivers[di];
                    d.fat -= (if station { dr.rest_recover_station } else { dr.rest_recover }) * dt;
                    n.t >= d.rest_until
                };
                if done {
                    driver::send_to_hot(n, di);
                }
            }
            driver::DrState::Off => {}
        }
        let d = &mut n.drivers[di];
        d.fat = spawn::clampf(d.fat, 0.0, 1.0);
        if d.fat >= 1.0 && matches!(d.state, driver::DrState::Idle | driver::DrState::Returning) {
            d.state = driver::DrState::Off;
        }
    }

    // 民用车辆（只对齐随机流）：到达后换个目的地
    for i in 0..n.traffic.len() {
        let sp = n.traffic[i].1;
        if n.traffic[i].0.advance_cost(sp * car_k * dt, n.paths.costs()) {
            let cur = n.traffic[i].0.cur_tile();
            let dst = n.city.road_tiles[n.rng.js_below(n.city.road_tiles.len() as u32) as usize];
            let p = n.paths.path_to(cur, dst);
            let a = &mut n.traffic[i].0;
            a.path = p;
            a.seg = 0;
            a.frac = 0.0;
        }
    }

    // 商圈溢价扫描（规格 §5）：先定档位，再派单。
    surge::maybe_scan(n);
    // 自动派单（小周）：每个批处理窗把等着的单一起派（规格 2026-11-21 §2–§4）。
    // 放在 tick 末尾（司机状态机之后）：窗边界的这一 tick 先让司机走完自己的状态，
    // 派出去的司机从下一 tick 才开始接驾，订单在本 tick 结束时停在 Pick。
    dispatch::maybe_run(n);
    // 经营账本：本 tick 的流水增量和司机时间记进当前小时（只读，不摇随机数）
    crate::ledger::sample(n, dt);
}

/// 到点的拍板事件立起来等玩家（原型 triggerDecision）。
/// 条件不满足（没有在岗司机 / 空闲司机不够 / 新事件各自的门槛）就整张丢弃；
/// 抽签型事件（rw-spec §5.2）在到点时用夜种子现摇一次，摇不中也整张丢弃——
/// 消耗点固定在这里：先查静态条件（不耗随机数），过了才摇骰。
fn trigger_decision(n: &mut Night, def_idx: usize) {
    let def = &crate::rules::decisions::DECISIONS[def_idx];
    let active: Vec<usize> = (0..n.drivers.len())
        .filter(|&i| {
            let d = &n.drivers[i];
            !matches!(d.state, driver::DrState::Off | driver::DrState::Away) && d.wait <= 0.0
        })
        .collect();
    if def.need_d && active.is_empty() {
        return;
    }
    if def.need_free > 0 && n.drivers.iter().filter(|d| driver::avail(d)).count() < def.need_free as usize {
        return;
    }

    // 新事件的静态条件与主角/当事单的挑选（顺序固定，写进测试）。
    let mut dr: Option<usize> = None;
    let mut ord: Option<u32> = None;
    match def.k {
        // 迟到安抚：等得最久且已等 ≥10 分钟、还没安抚过的单
        "lateCare" => {
            let Some(id) = n
                .orders
                .iter()
                .filter(|o| o.state == OrderState::Wait && !o.care && n.t - o.t0 >= 10.0)
                .min_by(|a, b| a.t0.partial_cmp(&b.t0).unwrap())
                .map(|o| o.id)
            else {
                return;
            };
            ord = Some(id);
        }
        // 司机摔伤：恶劣天气（need_d 已保证有在岗司机），到点摇 20%
        "hurt" => {
            if !n.bad_wx || n.rng.frac() >= 0.20 {
                return;
            }
        }
        // 半路抛锚：有行程中的单，到点摇 3%；当事单 = 已行驶时间最长的一单
        "breakdown" => {
            if !n.orders.iter().any(|o| o.state == OrderState::Ride) || n.rng.frac() >= 0.03 {
                return;
            }
            let id = n
                .orders
                .iter()
                .filter(|o| o.state == OrderState::Ride)
                .max_by(|a, b| {
                    let da = n.t - a.t_p.unwrap_or(n.t);
                    let db = n.t - b.t_p.unwrap_or(n.t);
                    da.partial_cmp(&db).unwrap().then(b.id.cmp(&a.id))
                })
                .expect("上面查过有行程中的单")
                .id;
            ord = Some(id);
        }
        // 服务态度投诉：今晚 ≥3 单且有 ★<4.75 的在岗司机
        "rude" => {
            if n.stats.done < 3 {
                return;
            }
            let low: Vec<usize> = active
                .iter()
                .copied()
                .filter(|&i| n.st.drivers[n.drivers[i].idx].stars < cfg().incident.rude_stars)
                .collect();
            if low.is_empty() {
                return;
            }
            dr = Some(low[n.rng.js_below(low.len() as u32) as usize]);
        }
        // 车损索赔 / 交通事故：今晚已有长途单完成，摇 8% / 0.8%
        "damage" | "accident" => {
            let Some(di) = n.last_long else {
                return;
            };
            let p = if def.k == "damage" { 0.08 } else { 0.008 };
            if n.rng.frac() >= p {
                return;
            }
            dr = Some(di);
        }
        // —— W3 难缠客人（§3.2）——拒付/诬赖是抽签型（默认项要花钱，火率太高会拖垮
        // 纯自动玩家，见 sim_balance）：到点摇 FAREDODGE_FIRE_P / SCRATCH_FIRE_P。
        // 违规要求不花钱、大客户挑剔看企业月结开没开，仍走静态门槛。
        "fareDodge" => {
            if n.rng.frac() >= cfg().incident.faredodge_fire_p {
                return;
            }
        }
        "scratch" => {
            if n.rng.frac() >= cfg().incident.scratch_fire_p {
                return;
            }
        }
        "vipPicky" => {
            if !n.ops_on("enterprise") {
                return;
            }
        }
        _ => {}
    }

    // 原有事件的主角挑选（need_d 时随机挑一名在岗的，prefer 优先）
    if dr.is_none() && def.need_d {
        let prefer: Vec<usize> = active
            .iter()
            .copied()
            .filter(|&i| {
                def.prefer
                    .map(|p| p.contains(&n.drivers[i].state.as_str()))
                    .unwrap_or(false)
            })
            .collect();
        let src = if !prefer.is_empty() { prefer } else { active };
        dr = Some(src[n.rng.js_below(src.len() as u32) as usize]);
    }
    n.stats.decs += 1;
    n.dec = Some(PendingDec { def_idx, dr, ord, t0: n.t });
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("SIM_DEC_LOG").is_some() {
        eprintln!("dec+ t={} k={} dr={:?} ord={:?}", n.t, crate::rules::decisions::DECISIONS[def_idx].k, dr, ord);
    }
}

/// rw-spec §5.1 的「口碑 ±X」换算：正数向好分（5.0）靠 X，负数向差分（2.5）靠 |X|。
fn rate_w(n: &mut Night, x: f64) {
    if x >= 0.0 {
        driver::rate(n, 5.0, x);
    } else {
        driver::rate(n, 2.5, -x);
    }
}

/// 事件的钱进当晚运营开销（rw-spec §5.2：券/赔偿/安慰金计入 ops_cost，归入现金流 events 科目）。
fn spend(n: &mut Night, x: i64) {
    n.record_night_cash(crate::ledger::CashCat::Events, -x);
    n.stats.ops_cost += x;
}

/// 全员士气增减。
fn morale_all(n: &mut Night, dx: i64) {
    for m in n.st.drivers.iter_mut() {
        m.morale = (m.morale + dx).clamp(0, 100);
    }
}

/// 一张等太久没人接的单子：有盟友就轮流转给盟友（v44），否则算丢单。
/// - 每家盟友一晚最多接 司机数 × overflow_cap_per_driver 张；轮到的接满了就看下一家，都满了算丢单；
/// - 盟友按自己的口碑决定能不能跑成（完单率），没跑成算我司丢单（客人是我们的）；
/// - 跑成了按口碑有概率被投诉，投诉记在我司头上；我司从跑成的单里抽 overflow_split_rate 分账。
///
/// 返回 true 表示这单最后丢了（区域口碑记一次取消）。
fn overflow_to_ally(n: &mut Night, fare: i64) -> bool {
    let a = &cfg().alliance;
    let allies: Vec<usize> = n
        .st
        .rivals
        .iter()
        .enumerate()
        .filter(|(_, r)| r.allied && !r.acquired && !r.retired)
        .map(|(i, _)| i)
        .collect();
    if allies.is_empty() {
        n.stats.lost += 1;
        driver::rate(n, cfg().orders.lost_score, cfg().orders.lost_w);
        return true;
    }
    if n.stats.overflow_by_ally.len() < n.st.rivals.len() {
        n.stats.overflow_by_ally.resize(n.st.rivals.len(), 0);
    }
    // 从「今晚第几张溢出单」那家开始轮，跳过接满的
    let start = (n.stats.overflow_orders + n.stats.overflow_full) as usize;
    let pick = (0..allies.len()).map(|k| allies[(start + k) % allies.len()]).find(|&ri| {
        n.stats.overflow_by_ally[ri] < n.st.rivals[ri].drivers * a.overflow_cap_per_driver
    });
    let Some(ri) = pick else {
        n.stats.overflow_full += 1;
        n.stats.lost += 1;
        driver::rate(n, cfg().orders.lost_score, cfg().orders.lost_w);
        return true;
    };
    n.stats.overflow_by_ally[ri] += 1;
    n.stats.overflow_orders += 1;
    n.st.rivals[ri].ally.sent += 1;
    let rating_off = (n.st.rivals[ri].rating - 45) as f64; // 十分之一星
    let p_done = (a.ally_done_base + rating_off * a.ally_done_per_tenth).clamp(a.ally_done_min, a.ally_done_max);
    if n.rng.frac() >= p_done {
        // 盟友失约：客人没等到车，算我司丢单
        n.stats.overflow_failed += 1;
        n.st.rivals[ri].ally.failed += 1;
        n.stats.lost += 1;
        driver::rate(n, cfg().orders.lost_score, cfg().orders.lost_w);
        return true;
    }
    let cut = (fare as f64 * a.overflow_split_rate).round() as i64;
    n.record_night_cash(crate::ledger::CashCat::AllyIncome, cut);
    n.stats.company += cut;
    n.stats.overflow_income += cut;
    if n.stats.overflow_income_by_ally.len() < n.st.rivals.len() {
        n.stats.overflow_income_by_ally.resize(n.st.rivals.len(), (0, 0));
    }
    n.stats.overflow_income_by_ally[ri].0 += 1;
    n.stats.overflow_income_by_ally[ri].1 += cut;
    let ally = &mut n.st.rivals[ri];
    ally.week_orders += 1;
    ally.cash += (fare - cut).max(0);
    ally.ally.done += 1;
    ally.ally.income += cut;
    let p_cmp = (a.ally_complaint_base - rating_off * a.ally_complaint_per_tenth).clamp(0.0, a.ally_complaint_max);
    if n.rng.frac() < p_cmp {
        n.stats.overflow_complaints += 1;
        n.st.rivals[ri].ally.complaints += 1;
        complain(n);
        driver::rate(n, 2.5, 0.01);
    }
    false
}

/// 记一笔客人投诉（W3）：今晚/本周/累计三处一起加，看板客诉率与 W4 官司从这儿接。
fn complain(n: &mut Night) {
    n.stats.complaints += 1;
    n.st.weekly_complaints += 1;
    n.st.total_complaints += 1;
    add_case(n, crate::types::CaseKind::Complaint, cfg().staff.case_weight.complaint, None, 0, false);
}

/// 投诉发生在平台导流单上时，计入那份合同的月度考核客诉项（历史线任务 13）。
fn complain_platform_month(n: &mut Night, di: Option<usize>) {
    let Some(di) = di else { return };
    let Some(oid) = n.drivers[di].order else { return };
    let Some(pi) = n.orders.iter().find(|o| o.id == oid).and_then(|o| o.platform) else {
        return;
    };
    crate::rules::contract::month_complaint(&mut n.st, pi);
}

/// 记一件等客服处理的事项（DS-285）。件事按产生先后排，收工时先到先办。
fn add_case(
    n: &mut Night,
    kind: crate::types::CaseKind,
    weight: u32,
    driver_id: Option<u32>,
    claim: i64,
    sued: bool,
) {
    n.st.cases.push(crate::types::Case {
        kind,
        weight,
        day: n.st.day,
        driver_id,
        claim,
        sued,
        escalated: false,
    });
}

/// 收工时的系统服务费结算（DS-286）：近 N 晚完成单数定档、按当晚单数收费，
/// 有热区预测再加每单算力费；换档当晚在夜报里提示。
fn settle_system_fee(n: &mut Night) {
    use crate::rules::system;
    let win = cfg().system.fee_window_nights as usize;
    let prev_total: u32 = n.st.orders_30.iter().sum();
    let prev_tier = n.st.orders_30.last().map(|_| system::tier_of(prev_total));
    n.st.orders_30.push(n.stats.done);
    while n.st.orders_30.len() > win {
        n.st.orders_30.remove(0);
    }
    let total: u32 = n.st.orders_30.iter().sum();
    let tier = system::tier_of(total);
    let fee = system::night_fee(n.stats.done, n.st.up.heat, total).round() as i64;
    if fee > 0 {
        n.record_night_cash(crate::ledger::CashCat::SystemFee, -fee);
        n.stats.system_fee += fee;
    }
    n.summary.system_fee = n.stats.system_fee;
    if let Some(pt) = prev_tier {
        if pt != tier {
            n.summary.notes.push(format!(
                "近{}晚完成 {} 单，系统{}到{}，每单 ¥{}。",
                cfg().system.fee_window_nights,
                total,
                if tier > pt { "升" } else { "回" },
                system::tier_name(tier),
                system::rate_for(total),
            ));
        }
    }
}

/// 收工时的客服结算（DS-285）：先办积压再办当晚新增，先到先办（按件数，可拆到下一晚）；
/// 办不完的每件每晚让全局口碑向 3.0 靠一次，积压满 escalate_nights 晚升级一次。
fn settle_cases(n: &mut Night) {
    use crate::types::CaseKind;
    let st = &cfg().staff;
    let new_units: u32 = n.st.cases.iter().filter(|c| c.day == n.st.day).map(|c| c.weight).sum();
    n.st.case_history.push(new_units);
    if n.st.case_history.len() > 7 {
        let drop = n.st.case_history.len() - 7;
        n.st.case_history.drain(0..drop);
    }
    n.summary.cases_new = new_units;
    let hist = &n.st.case_history;
    n.summary.cases_avg7 =
        hist.iter().map(|&v| f64::from(v)).sum::<f64>() / hist.len().max(1) as f64;

    // 处理能力：老板 + 客服。按件数排队，一件没办完的留到下一晚。
    let mut left = st.boss_cases + n.st.staff.cs * st.cs_cases;
    let mut handled = 0u32;
    let mut kept = Vec::with_capacity(n.st.cases.len());
    for mut c in n.st.cases.drain(..) {
        let take = c.weight.min(left);
        c.weight -= take;
        left -= take;
        handled += take;
        if c.weight > 0 {
            kept.push(c);
        }
    }
    n.st.cases = kept;
    n.summary.cases_handled = handled;
    n.summary.cases_backlog = n.st.cases.iter().map(|c| c.weight).sum();

    // 积压后果：每件未办事项每晚让全局口碑向 3.0 靠一次（权重沿用 orders.lost_w）。
    let lost_w = cfg().orders.lost_w;
    for _ in 0..n.st.cases.len() {
        driver::rate(n, 3.0, lost_w);
    }

    // 超期升级：只升一次。投诉再扣一次口碑；事故当事司机扣士气；
    // 重事故还没起诉的，伤者起诉概率 × escalate_sue_mult。
    let to_escalate: Vec<usize> = n
        .st
        .cases
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.escalated && n.st.day.saturating_sub(c.day) >= st.escalate_nights)
        .map(|(i, _)| i)
        .collect();
    for i in to_escalate {
        n.st.cases[i].escalated = true;
        let kind = n.st.cases[i].kind;
        let driver_id = n.st.cases[i].driver_id;
        let claim = n.st.cases[i].claim;
        let sued = n.st.cases[i].sued;
        match kind {
            CaseKind::Complaint => driver::rate(n, 3.0, lost_w),
            CaseKind::Incident => {}
            CaseKind::LightAccident | CaseKind::HeavyAccident => {
                if let Some(id) = driver_id {
                    if let Some(d) = n.st.drivers.iter_mut().find(|d| d.id == id) {
                        d.morale = (d.morale + st.escalate_morale).clamp(0, 100);
                    }
                }
                if kind == CaseKind::HeavyAccident && !sued {
                    let p = (cfg().lawsuit.sue_after_heavy_p * st.escalate_sue_mult).min(1.0);
                    if n.rng.frac() < p {
                        if let Some(idx) = n.st.drivers.iter().position(|d| Some(d.id) == driver_id) {
                            file_lawsuit(n, idx, claim);
                        }
                    }
                }
            }
        }
    }
}

/// 执行拍板选择（原型 applyDecision）。超时/「跑完今晚」/批量跑走 def（改版后每个事件自带默认项）。
fn apply_decision(n: &mut Night, i: u32) {
    let Some(dec) = n.dec.clone() else { return };
    let def = &crate::rules::decisions::DECISIONS[dec.def_idx];
    let k = def.k;
    let di = dec.dr;
    match (k, i) {
        ("leave", 0) => {
            if let Some(di) = di {
                let d = &mut n.drivers[di];
                if !matches!(d.state, driver::DrState::ToPickup | driver::DrState::Driving) {
                    d.state = driver::DrState::Off;
                } else {
                    d.leave_after = true;
                }
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale + 8).clamp(0, 100);
            }
        }
        ("leave", _) => {
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale - 20).clamp(0, 100);
            }
        }
        ("subsidy", 0) => {
            n.record_night_cash(crate::ledger::CashCat::Events, -300);
        }
        ("subsidy", _) => {
            n.compete = 0.72;
        }
        ("charter", 0) => {
            // 酒店包车：两个空闲司机出门 90 分钟
            let two: Vec<usize> = (0..n.drivers.len())
                .filter(|&i| driver::avail(&n.drivers[i]))
                .take(2)
                .collect();
            for di in two {
                let d = &mut n.drivers[di];
                d.state = driver::DrState::Away;
                d.away_until = n.t + 90.0;
                d.away_to = "酒店包车".into();
                d.ret_tile = Some(n.hq_ent);
                d.earn += 130.0;
                d.agent = driver::Agent::at(n.hq_ent);
            }
            n.record_night_cash(crate::ledger::CashCat::Events, 260);
        }
        ("complain", 0) => {
            n.record_night_cash(crate::ledger::CashCat::Events, -30);
            driver::rate(n, 5.0, 0.02);
        }
        ("complain", _) => {
            driver::rate(n, 2.5, 0.05);
        }
        ("live", 0) => {
            n.record_night_cash(crate::ledger::CashCat::Events, -300);
            n.boost = Some(Boost { until: n.t + 240.0, mult: 1.2 });
            driver::rate(n, 5.0, 0.03);
        }
        ("live", _) => {}
        ("poach", 0) => {
            n.record_night_cash(crate::ledger::CashCat::Events, -200);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale + 20).clamp(0, 100);
            }
        }
        ("poach", _) => {
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = m.morale.min(15);
            }
        }
        // —— 客户问题（rw-spec §5.1）——
        // 迟到安抚：A 送 ¥15 券（该单耐心 +6）；B 不送
        ("lateCare", 0) => {
            spend(n, 15);
            if let Some(id) = dec.ord {
                if let Some(o) = n.orders.iter_mut().find(|o| o.id == id) {
                    o.pat += 6.0;
                    o.care = true;
                }
            }
            rate_w(n, 0.02);
        }
        ("lateCare", _) => {
            if let Some(id) = dec.ord {
                if let Some(o) = n.orders.iter_mut().find(|o| o.id == id) {
                    o.care = true;
                }
            }
            rate_w(n, -0.04);
        }
        // 车损索赔：A 走保险；B 私了；C 拒赔
        ("damage", 0) => spend(n, 200),
        ("damage", 1) => {
            spend(n, 120);
            rate_w(n, -0.05);
        }
        ("damage", _) => {
            rate_w(n, -0.30);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale - 10).clamp(0, 100);
            }
        }
        // 服务态度投诉：A 道歉送 ¥20 券；B 批评；C 送培训（★+0.15）
        ("rude", 0) => {
            spend(n, 20);
            rate_w(n, 0.02);
        }
        ("rude", 1) => {
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale - 12).clamp(0, 100);
            }
        }
        ("rude", _) => {
            spend(n, 300);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.stars = (m.stars + 0.15).min(5.0);
            }
        }
        // 交通事故：A 私了；B 走流程
        ("accident", 0) => {
            spend(n, 400);
            rate_w(n, -0.05);
        }
        ("accident", _) => {
            spend(n, 150);
            rate_w(n, -0.20);
        }
        // —— W3 难缠客人（江城第一 §3.2）——
        // 拒付逃单：A 息事宁人免单（公司补司机的份）；B 据理力争拦着要钱；C 拉黑记车牌
        ("fareDodge", 0) => {
            spend(n, cfg().incident.faredodge_comp);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale + 3).clamp(0, 100);
            }
            rate_w(n, 0.02);
            if n.ops_on("partner_food") || n.ops_on("partner_night") {
                n.st.merchant_helped += 1;
                let day = n.st.day;
                crate::rules::characters::record_memory(
                    &mut n.st,
                    "merchant:jufu",
                    crate::rules::characters::MERCHANT_BOSS_NAME,
                    "合作商户",
                    10,
                    format!("第{day}天帮饭店兜底醉客"),
                    "「那桌醉客闹起来多亏你们自己垫钱压住，没让店里丢面子！」",
                );
            }
        }
        ("fareDodge", 1) => {
            if n.rng.frac() < cfg().incident.faredodge_collect_p {
                n.record_night_cash(crate::ledger::CashCat::Events, cfg().incident.faredodge_fare);
                if let Some(di) = di {
                    let m = &mut n.st.drivers[n.drivers[di].idx];
                    m.morale = (m.morale + 4).clamp(0, 100);
                }
                rate_w(n, -0.02);
            } else {
                // 没要到钱还吵起来，客人反咬一口去平台投诉
                rate_w(n, -0.08);
                complain(n);
                complain_platform_month(n, di);
                if let Some(di) = di {
                    let m = &mut n.st.drivers[n.drivers[di].idx];
                    m.morale = (m.morale - 5).clamp(0, 100);
                }
            }
        }
        ("fareDodge", _) => {
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale - 4).clamp(0, 100);
            }
        }
        // 诬赖剐蹭：A 息事宁人赔钱了事；B 据理力争（胜率看行车记录仪）；C 拒赔拉黑
        ("scratch", 0) => {
            spend(n, cfg().incident.scratch_hush);
            rate_w(n, -0.02);
        }
        ("scratch", 1) => {
            let p = crate::rules::decisions::scratch_win_p(n.st.up.dashcam);
            if n.rng.frac() < p {
                if let Some(di) = di {
                    let m = &mut n.st.drivers[n.drivers[di].idx];
                    m.morale = (m.morale + 5).clamp(0, 100);
                }
                rate_w(n, 0.03);
            } else {
                spend(n, cfg().incident.scratch_claim);
                rate_w(n, -0.05);
                if let Some(di) = di {
                    let m = &mut n.st.drivers[n.drivers[di].idx];
                    m.morale = (m.morale - 5).clamp(0, 100);
                }
            }
        }
        ("scratch", _) => {
            rate_w(n, -0.10);
            complain(n);
            complain_platform_month(n, di);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale + 3).clamp(0, 100);
            }
        }
        // 违规要求：A 息事宁人照做（赌不被查）；B 据理力争按规矩开
        ("illegalAsk", 0) => {
            if n.rng.frac() < cfg().incident.illegal_caught_p {
                spend(n, cfg().incident.illegal_fine);
                rate_w(n, -0.06);
            } else {
                rate_w(n, 0.03);
            }
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale - 3).clamp(0, 100);
            }
        }
        ("illegalAsk", _) => {
            rate_w(n, -0.03);
            if let Some(di) = di {
                let m = &mut n.st.drivers[n.drivers[di].idx];
                m.morale = (m.morale + 4).clamp(0, 100);
            }
        }
        // 大客户挑剔：A 息事宁人免单赔不是；B 据理力争解释（可能要付违约金）；C 解约不伺候
        ("vipPicky", 0) => {
            spend(n, cfg().incident.vip_placate);
            rate_w(n, 0.02);
            if n.ops_on("partner_food") || n.ops_on("partner_night") {
                n.st.merchant_helped += 1;
                let day = n.st.day;
                crate::rules::characters::record_memory(
                    &mut n.st,
                    "merchant:jufu",
                    crate::rules::characters::MERCHANT_BOSS_NAME,
                    "合作商户",
                    10,
                    format!("第{day}天登门赔礼稳住大客"),
                    "「老板亲自来赔不是，大客户气消了，下回续约好说！」",
                );
            }
        }
        ("vipPicky", 1) => {
            if n.rng.frac() < cfg().incident.vip_keep_p {
                rate_w(n, 0.02);
            } else {
                spend(n, cfg().incident.vip_penalty);
                rate_w(n, -0.04);
            }
        }
        ("vipPicky", _) => {
            n.st.ops.insert("enterprise".into(), false);
            morale_all(n, 2);
        }
        // —— 服务问题 ——
        // 司机摔伤：A 送他收工 + ¥100 安慰金；B 让他撑着
        ("hurt", 0) => {
            if let Some(di) = di {
                n.drivers[di].state = driver::DrState::Off;
                n.drivers[di].order = None;
            }
            morale_all(n, 6);
            spend(n, 100);
        }
        ("hurt", _) => {
            if let Some(di) = di {
                let d = &mut n.drivers[di];
                d.fat = spawn::clampf(d.fat + 0.15, 0.0, 1.0);
            }
            morale_all(n, -8);
        }
        // 半路抛锚：A 就近改派给 ETA 最小的空闲司机；B 退单赔 ¥30
        ("breakdown", 0) => {
            if let Some(id) = dec.ord {
                let oi = match n.orders.iter().position(|o| o.id == id) {
                    Some(i) => i,
                    None => {
                        n.dec = None;
                        return;
                    }
                };
                let dst = n.orders[oi].d.map(|old| n.drivers[old].agent.cur_tile());
                let old = n.orders[oi].d;
                // 当事司机停在原地变空闲
                if let Some(old) = old {
                    let ct = n.drivers[old].agent.cur_tile();
                    n.drivers[old].order = None;
                    n.drivers[old].state = driver::DrState::Idle;
                    n.drivers[old].agent = driver::Agent::at(ct);
                }
                // 接驾 ETA 最小的空闲司机接手（改道去当事单的当前位置；当事司机不算）
                let mut best: Option<(f64, usize)> = None;
                if let Some(dst) = dst {
                    let f = n.paths.field(dst).clone();
                    for di in 0..n.drivers.len() {
                        if Some(di) == old || !driver::avail(&n.drivers[di]) {
                            continue;
                        }
                        let skill = n.st.drivers[n.drivers[di].idx].skill;
                        let ct = n.drivers[di].agent.cur_tile();
                        let tiles = f[ct as usize];
                        let e = if tiles < 0 {
                            99.0
                        } else {
                            f64::from(tiles) / f64::from(path::FREE)
                                / driver::spd_bike(
                                    n.st.drivers[n.drivers[di].idx].ebike,
                                    n.wx.bike,
                                    skill,
                                    n.drivers[di].fat,
                                )
                        };
                        if best.is_none_or(|(be, _)| e < be) {
                            best = Some((e, di));
                        }
                    }
                }
                match (best, dst) {
                    (Some((_, di)), Some(dst)) => {
                        let p = n.paths.path_to(n.drivers[di].agent.cur_tile(), dst);
                        n.orders[oi].d = Some(di);
                        n.orders[oi].state = OrderState::Pick;
                        let d = &mut n.drivers[di];
                        d.order = Some(id);
                        d.state = driver::DrState::ToPickup;
                        d.agent = driver::Agent { path: p, seg: 0, frac: 0.0 };
                    }
                    _ => {
                        // 没人可派：只能退单
                        n.stats.lost += 1;
                        n.ledger.on_lost(n.city.lots[n.orders[oi].v].z);
                        n.orders.remove(oi);
                    }
                }
                rate_w(n, -0.05);
            }
        }
        ("breakdown", _) => {
            if let Some(id) = dec.ord {
                if let Some(oi) = n.orders.iter().position(|o| o.id == id) {
                    if let Some(old) = n.orders[oi].d {
                        let ct = n.drivers[old].agent.cur_tile();
                        n.drivers[old].order = None;
                        n.drivers[old].state = driver::DrState::Idle;
                        n.drivers[old].agent = driver::Agent::at(ct);
                    }
                    n.stats.lost += 1;
                    n.ledger.on_lost(n.city.lots[n.orders[oi].v].z);
                    n.orders.remove(oi);
                }
            }
            spend(n, 30);
            rate_w(n, -0.15);
        }
        _ => {}
    }
    // 难缠客人拍板每起算一件客服事项（DS-285）
    if matches!(k, "fareDodge" | "scratch" | "illegalAsk" | "vipPicky") {
        add_case(
            n,
            crate::types::CaseKind::Incident,
            cfg().staff.case_weight.incident,
            None,
            0,
            false,
        );
    }
    n.dec = None;
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("SIM_DEC_LOG").is_some() {
        eprintln!("dec= t={} k={} i={} def={}", n.t, k, i, def.def);
    }
}

/// 收工结算（DS-38 简化版：在途单结账、保险、运营固定成本、士气；用户和章节在 DS-39）。
/// 返回这一晚怎么结束、净赚多少。
pub(crate) fn end_night(n: &mut Night) -> (NightEnd, i64) {
    // 还挂着的拍板走默认项（「跑完今晚」/批量跑的口径，rw-spec §5）
    if let Some(dec) = n.dec.clone() {
        let def = crate::rules::decisions::DECISIONS[dec.def_idx].def;
        apply_decision(n, def);
    }
    // 在途的订单按现在时间结账
    let ids: Vec<(usize, u32)> = n
        .orders
        .iter()
        .filter(|o| matches!(o.state, OrderState::Pick | OrderState::Ride))
        .filter_map(|o| o.d.map(|di| (di, o.id)))
        .collect();
    for &(di, id) in &ids {
        if n.drivers[di].order == Some(id) && o_t_p_missing(n, id) {
            if let Some(oi) = n.orders.iter().position(|o| o.id == id) {
                n.orders[oi].t_p = Some(n.t);
            }
        }
        driver::finish(n, di);
    }
    n.orders.clear();

    // 保险的按单保费已经在每单结算时从司机收入里扣了（司机不在保的不扣），
    // 公司现金不再扣；包月计划下司机不按单交（保费月结时公司付），结算行记 0。
    // 这里只记总数给结算页看（历史线任务 18）
    let driver_count = n.drivers.len() as i64;
    let ins = n.stats.reserve;
    n.summary.ins = ins;
    n.summary.decs = n.stats.decs;
    n.summary.complaints = n.stats.complaints;
    n.summary.day = n.st.day;
    n.summary.done = n.stats.done;
    n.summary.lost = n.stats.lost;
    n.summary.late = n.stats.late;
    n.summary.snatched = n.stats.snatched;
    n.summary.cash0 = n.cash0;
    n.summary.rating0 = n.st.rating as f64 / 10.0;

    // W4 事故赔款（DS-216）：车主的交强险/三者险和代驾责任险都不经过公司账，
    // 公司自掏的部分收工一次性扣（司机摊的份当晚已经从司机收入里扣过）。
    let acc_heavy = n.stats.accidents.iter().filter(|a| a.heavy).count() as u32;
    let acc_company: i64 = n.stats.accidents.iter().map(|a| a.company).sum();
    n.summary.accidents = n.stats.accidents.len() as u32;
    n.summary.accident_heavy = acc_heavy;
    n.summary.accident_paid = acc_company;
    n.summary.accident_list = n
        .stats
        .accidents
        .iter()
        .map(|a| crate::types::SumAccident {
            driver: n.st.drivers[n.drivers[a.di].idx].name.clone(),
            heavy: a.heavy,
            claim: a.claim,
            jqx: a.jqx,
            biz: a.biz,
            chauffeur: a.chauffeur,
            owner_biz: a.owner_biz,
            company: a.company,
            driver_paid: a.driver_paid,
        })
        .collect();
    // W4/DS-217 官司结算：到期的开庭，按玩家选的策略（没选按硬扛）判。
    resolve_lawsuits(n);
    if !n.stats.accidents.is_empty() {
        n.record_night_cash(crate::ledger::CashCat::Accident, -acc_company);
        n.st.total_accidents += n.stats.accidents.len() as u32;
        n.st.heavy_accidents += acc_heavy;
        n.st.accident_paid_total += acc_company;
        n.st.stat.accident_paid += acc_company; // 复盘指标 accidentPaid：只算公司自掏部分（历史线任务 3）
        for a in &n.summary.accident_list {
            let mut parts: Vec<String> = vec![format!("车主保险 ¥{}", a.jqx + a.biz)];
            if a.chauffeur > 0 {
                parts.push(format!("代驾责任险 ¥{}", a.chauffeur));
            }
            if a.company > 0 || a.driver_paid > 0 {
                parts.push(format!("公司自掏 ¥{}", a.company));
                if a.driver_paid > 0 {
                    parts.push(format!("{} 摊 ¥{}", a.driver, a.driver_paid));
                }
            }
            let what = if a.heavy { "出了事故伤了人" } else { "送客路上剐蹭" };
            n.summary
                .notes
                .push(format!("{}{}，定损 ¥{}：{}。", a.driver, what, a.claim, parts.join("，")));
        }
    }
    for l in &n.st.lawsuits {
        if l.filed_day == n.st.day {
            n.summary.notes.push(format!(
                "{} 那起伤人事故，伤者把公司告了：索赔 ¥{}，{} 天后开庭。",
                l.driver,
                l.claim,
                l.verdict_day - l.filed_day
            ));
        }
    }

    // 运营固定成本
    let mut fixed = 0i64;
    for (k, on) in n.st.ops.iter() {
        if *on {
            if let Some(f) = crate::rules::ops::op_fixed(k) {
                fixed += f;
            }
        }
    }
    if n.ops_on("coupon") {
        fixed += cfg().economy.coupon_night;
    }
    // 服务商合同的每晚固定费（取代原「接入万象出行入口」的每晚 +20 新用户，历史线 D7）
    fixed += crate::rules::contract::fixed_per_night(&n.st);
    // 用户：拉新 + 流失（原型 endNight 的 users 段）
    let u0 = n.st.users;
    let rk = spawn::clampf((n.rating_r - 3.5) / 1.5, 0.0, 1.2);
    let mut nu = 8.0
        + n.stats.done as f64 * 0.15 * rk
        + if n.ops_on("coupon") { 25.0 } else { 0.0 }
        + if n.ops_on("ground") { 30.0 } else { 0.0 }
        + if n.ops_on("enterprise") { 10.0 } else { 0.0 }
        + 30.0 * n.buff_n("word");
    let ref_u = if n.ops_on("referral") { u0 as f64 * 0.02 } else { 0.0 };
    nu += ref_u;
    if n.ops_on("referral") {
        fixed += (ref_u * 12.0).round() as i64;
    }
    let lost_rate = n.stats.lost as f64 / (n.stats.done + n.stats.lost).max(1) as f64;
    let churn = (0.03
        + lost_rate * 0.1
        - if n.ops_on("member") { 0.012 } else { 0.0 }
        - if n.ops_on("recall") { 0.01 } else { 0.0 }
        - 0.004 * n.buff_n("loyal"))
        .max(0.008);
    let gone = u0 as f64 * churn;
    n.st.users = (u0 as f64 + nu - gone).round().max(50.0) as i64;

    // 平台补贴战：散客叛逃与预算扣减（DS-295）
    if n.st.platform_phase == crate::rules::platform::PlatformPhase::Subsidy {
        let p = &cfg().platform;
        // 计算护城河用户（会员、企业月结、签约商户、连横渠道）
        let mut moat_ratio = 0.0_f64;
        if n.ops_on("member") { moat_ratio += 0.20; }
        if n.ops_on("enterprise") { moat_ratio += 0.25; }
        if n.st.partner_rebate > 0 || !n.st.acquired_zones.is_empty() { moat_ratio += 0.15; }
        moat_ratio += n.st.channel_partners.len() as f64 * 0.05;
        let moat_users = (n.st.users as f64 * moat_ratio.min(0.85)).round() as i64;
        n.st.moat_users = moat_users;
        let walkin_users = (n.st.users - moat_users).max(0);

        // 历史线 D6：每个波只有一轮，没有逐轮加码
        let base_defect = p.defect_rate;
        let diff = n.rating_r - p.rating_wanxiang;
        let relief = (diff / 0.1 * p.defect_rating_relief).clamp(-0.5, 0.8);
        let mut actual_defect_rate = (base_defect * (1.0 - relief)).max(0.002);

        if n.st.platform_strategy == Some(0) {
            // 跟着烧：叛逃率减半
            actual_defect_rate *= 0.5;
        } else if n.st.platform_strategy == Some(3) {
            // 合纵抱团：叛逃率 -1/3
            actual_defect_rate *= 2.0 / 3.0;
        }

        let defected = (walkin_users as f64 * actual_defect_rate).round() as i64;
        n.st.users = (n.st.users - defected).max(50);
        n.st.wanxiang_users += defected;

        // 跟着烧扣除公司现金：每单 burn_per_order 的补贴让利（多轮加码已删，历史线 D6）
        if n.st.platform_strategy == Some(0) {
            let cost_per_order = p.burn_per_order;
            let company_take_per_order = if n.stats.done > 0 {
                (n.stats.company as f64 / n.stats.done as f64).round() as i64
            } else {
                0
            };
            let total_burn = n.stats.done as i64 * (cost_per_order + company_take_per_order);
            n.record_night_cash(crate::ledger::CashCat::WarBurn, -total_burn);
        }

    }

    // 结算面板的用户变化
    n.summary.users0 = u0;
    n.summary.users_new = nu.round() as i64;
    n.summary.users_gone = gone.round() as i64;
    n.summary.users1 = n.st.users;
    n.summary.keep = 1.0 - churn;

    // 章节累计统计（复盘卡的原材料）
    let all = n.stats.done + n.stats.lost;
    {
        let (coupon_on, ground_on, referral_on) =
            (n.ops_on("coupon"), n.ops_on("ground"), n.ops_on("referral"));
        let ground_fixed = crate::rules::ops::op_fixed("ground").unwrap_or(0);
        let referral_cost = (ref_u * 12.0).round() as i64;
        let (ops_lost, wait_sum, wait_n, bike_t, work_t) = (
            n.stats.lost,
            n.stats.wait_sum,
            n.stats.wait_n,
            n.stats.bike_t,
            n.stats.work_t,
        );
        let st = &mut n.st.stat;
        st.nights += 1;
        st.orders += all;
        st.lost += ops_lost;
        st.new_users += nu.round() as i64;
        st.keep_sum += 1.0 - churn;
        st.wait_sum += wait_sum;
        st.wait_n += wait_n;
        st.bike_t += bike_t;
        st.work_t += work_t;
        st.acq_spend += i64::from(coupon_on) * cfg().economy.coupon_night
            + i64::from(ground_on) * ground_fixed
            + i64::from(referral_on) * referral_cost;
    }

    // 结算已到期的应收账款：企业月结满 30 晚回款（DS-181）；平台单佣金 T+1（历史线任务 12）。
    // 万象账期单（任务 19）到期按比例核销坏账，只收回实收
    let (ar_collected, platform_gross, bad_debt) = n.st.collect_receivables_by_source(n.st.day + 1, n.st.day);
    if ar_collected > 0 {
        n.record_night_cash(crate::ledger::CashCat::ArCollected, ar_collected);
        n.summary
            .notes
            .push(format!("收到 30 晚前企业月结回款 ¥{ar_collected}。"));
    }
    // 万象先赔追偿（任务 19 / D8 #9）：平台先赔的事故款（含 markup）从到账佣金里扣，
    // 扣不够的留在合同上等下一次分账
    let recoup = crate::rules::contract::advance_recoup(&mut n.st, platform_gross);
    let platform_collected = platform_gross - recoup;
    if bad_debt > 0 {
        n.st.stat.bad_debt += bad_debt;
        n.summary
            .notes
            .push(format!("平台佣金到账，按约核销坏账 ¥{bad_debt}（账期内的账，收不回的部分）。"));
    }
    if recoup > 0 {
        n.stats.recoup_take += recoup;
        // 复盘的「事故赔款」按追偿扣款算——这才是公司的真实成本（历史线任务 19）
        n.st.stat.accident_paid += recoup;
        n.summary
            .notes
            .push(format!("平台先赔的事故款从分账里扣回 ¥{recoup}（含追偿加成）。"));
    }
    if platform_collected > 0 {
        n.record_night_cash(crate::ledger::CashCat::PlatformPayout, platform_collected);
        n.summary
            .notes
            .push(format!("收到平台单分账回款 ¥{platform_collected}。"));
    }
    n.summary.ar_added = n.stats.ar_added;
    n.summary.ar_collected = ar_collected;
    if n.stats.ar_added > 0 {
        n.summary.notes.push(format!(
            "企业月结记入应收 ¥{}（30 晚后回款）。",
            n.stats.ar_added
        ));
    }

    // W5/DS-220 对手公司每晚单量累计与每周份额结算
    n.st.player_week_orders += n.stats.done;
    let rc = &cfg().rivals;
    let mut war_ended_rivals: Vec<String> = Vec::new();
    for r in &mut n.st.rivals {
        if r.acquired || r.retired {
            continue;
        }
        let jitter = 0.90 + n.rng.frac() * 0.20;
        let orders = crate::rules::rivals::estimate_rival_night_orders(r, n.n_demand, jitter);
        r.week_orders += orders;

        // 对手每晚按 estimate_rival_night_orders 回血（价格战薄利每单约 ¥8，平时约 ¥15）
        let rival_order_margin = if r.in_price_war { 8 } else { 15 };
        r.cash += orders as i64 * rival_order_margin;

        if r.in_price_war {
            // 价格战期间每晚烧 war_burn（元）
            r.cash -= rc.war_burn;
            r.price_war_days += 1;
            if r.price_cut_days > 0 {
                r.price_cut_days -= 1;
            }
            // 现金低于 war_exit_cash 或满 war_max_nights 结束，或大促到期（price_cut_days == 0）结束
            if r.cash < rc.war_exit_cash || r.price_war_days >= rc.war_max_nights || r.price_cut_days == 0 {
                r.in_price_war = false;
                r.price_cut_days = 0;
                r.price_war_cooldown = rc.war_cooldown;
                war_ended_rivals.push(r.name.clone());
            }
        } else if r.price_war_cooldown > 0 {
            r.price_war_cooldown -= 1;
        } else if r.price_cut_days > 0 {
            r.price_cut_days -= 1;
        }
    }
    for rname in war_ended_rivals {
        let msg = format!("【价格战结束】「{rname}」价格战结束，进入休战冷却。");
        n.summary.rival_events.push(msg.clone());
        n.summary.notes.push(msg.clone());
        n.st.rival_news.insert(0, format!("第{}晚：{}", n.st.day, msg));
    }
    if !n.st.rivals.iter().any(|r| r.in_price_war) {
        n.st.price_war_strategy = None;
        n.st.price_war_rival_id = None;
    }
    // 周结算按真实星期：当晚是周日（DayInfo.weekday == 6）就结（D8）
    if n.st.day > 0 && crate::calendar::day_info(&n.st).weekday == 6 {
        crate::rules::rivals::update_weekly_shares(&mut n.st);
    }

    // 平均接驾 EMA（看板用）。章节目标判定已随历史线改造移除：换章由日期驱动（任务 2），
    // 目标只在章末复盘评级（任务 3），不再逐晚判达标。
    let tonight_pickup = if n.stats.done > 0 {
        n.stats.wait_sum / n.stats.done as f64
    } else {
        0.0
    };
    if tonight_pickup > 0.0 {
        if n.st.avg_pickup <= 0.0 {
            n.st.avg_pickup = tonight_pickup;
        } else {
            n.st.avg_pickup = n.st.avg_pickup * 0.9 + tonight_pickup * 0.1;
        }
    }

    n.record_night_cash(crate::ledger::CashCat::OpsFixed, -fixed);
    n.stats.ops_cost += fixed;
    // 门面房租：每晚固定开销，不论当晚有没有生意都要付（历史线 M4：DS-451 加的机制，负责人批准）。
    // 不并进 OpsFixed：账本里单独一个科目，跳年结算单和流水里看得清。
    n.record_night_cash(crate::ledger::CashCat::Rent, -cfg().economy.rent_per_night);
    n.stats.ops_cost += cfg().economy.rent_per_night;
    // 夜报的 ops_cost 仅保留固定运营开销与拍板事件支出（v57：不再混入渠道成本）
    n.summary.ops_cost = n.stats.ops_cost;

    // 人工：司管与客服每晚固定工资，不论当晚车队有没有出工都要付（DS-284/DS-285）
    let wage = i64::from(n.st.staff.managers) * cfg().staff.manager_wage;
    let cs_wage = i64::from(n.st.staff.cs) * cfg().staff.cs_wage;
    let labor = wage + cs_wage;
    if labor > 0 {
        n.record_night_cash(crate::ledger::CashCat::Labor, -labor);
        n.stats.labor_cost += labor;
    }
    n.summary.labor_cost = n.stats.labor_cost;

    // 客服：处理积压 + 当晚新增，先到先办；办不完的积压伤口碑、超期升级（DS-285）
    settle_cases(n);

    // 系统服务费：近 N 晚完成单数定档，按当晚单数收；热区预测另加算力费（DS-286）
    settle_system_fee(n);

    // 口碑跌破线的月结客户解约
    if n.ops_on("enterprise") && n.rating_r < crate::rules::ops::op_min_rate("enterprise").unwrap_or(0.0) {
        n.st.ops.insert("enterprise".into(), false);
        n.summary
            .notes
            .push(format!(
                "口碑跌破 ★{}，商务区的月结客户解约了。",
                crate::rules::ops::op_min_rate("enterprise").unwrap_or(0.0)
            ));
    }

    // 士气与离职（士气低于 25 有 60% 概率走人，走一次随机）。
    // 出工口径（rw-spec §3 排班）：档位加减/疲劳/离职摇骰只对出工司机；
    // 轮休的按 +8 结算（不吃档位和疲劳惩罚），但仍吃抽成档的 dm，不摇离职。
    let peak_bonus = i64::from(n.ops_on("peak"));
    let tier_takes = n.st.tier_takes;
    let global_take = n.st.take;
    let dm_of = |tier: DriverTier| -> i64 {
        let take_idx = tier_takes[tier.idx()].unwrap_or(global_take);
        cfg().economy.take_morale[take_idx as usize] as i64 + peak_bonus
    };
    let on_duty_count = n.drivers.len() as u64;
    let total_trips: u64 = n.drivers.iter().map(|d| u64::from(d.trips)).sum();
    let mut quits: Vec<usize> = Vec::new();
    let rt = &cfg().retention;
    // 干坐惩罚的准备：在岗时长 = min(收工时刻, 计划下线时刻) − 上线时刻（开夜时就定好，存在 start_at / leave_at 里）。
    let t_end = n.t;
    let spans: Vec<(f64, f64)> = n.drivers.iter().map(|d| (d.start_at, d.leave_at)).collect();
    let mut starved = 0u32;
    for (i, (start_at_i, leave_at_i)) in spans.into_iter().enumerate() {
        let earn = n.drivers[i].earn;
        let fat = n.drivers[i].fat;
        let trips = n.drivers[i].trips;
        let idx = n.drivers[i].idx;
        let (on_min, idle_min, busy_min) = (
            n.drivers[i].on_min,
            n.drivers[i].idle_min,
            n.drivers[i].busy_min,
        );
        // 平台士气冲击只和波与阶段有关，先算好再借司机（&n.st 不能和 &mut m 共存）
        let plat_dm = crate::rules::platform::platform_driver_morale_delta_for(&n.st);
        let m = &mut n.st.drivers[idx];
        let dm = dm_of(m.tier());
        m.nights += 1;
        m.orders += trips;
        m.last_trips = trips;
        m.last_earn = earn.round() as i64;
        if on_duty_count >= 2 && total_trips > 0 && u64::from(trips) * 2 * on_duty_count < total_trips {
            m.low_order_streak += 1;
        } else {
            m.low_order_streak = 0;
        }
        // 留存（v46）：单位时间净收入、空驶率的滑动平均和城市预期比，取代原来按当晚到手的固定档
        // 历史线 D6：driver_sub_pct（补贴期预期时薪抬高）随多轮补贴战一起删，预期时薪一律用留存配置的基线
        let expect_hourly = cfg().retention.expect_hourly;
        let bump = crate::rules::retention::night_update_with_expect(m, earn, on_min, idle_min, busy_min, expect_hourly)
            + if fat > rt.fatigue_level {
                rt.fatigue_morale
            } else {
                0
            };
        // 干坐惩罚（规格 §4.4）：在岗满 starve_min_hours、完单不到 starve_trips。
        // 在岗时长 = 计划下线（或收工）时刻 − 上线时刻；请假/早退的按当时刻算。
        let dcfg = &cfg().dispatch;
        let on_hours = (t_end.min(leave_at_i) - start_at_i) / 60.0;
        let starve = if on_hours >= dcfg.starve_min_hours && trips < dcfg.starve_trips {
            starved += 1;
            -dcfg.starve_morale
        } else {
            0
        };
        m.morale = (m.morale + dm + bump + plat_dm + starve).clamp(0, 100);
        if m.low_order_streak >= 3 && m.discontent == 0 {
            m.discontent = 1;
            m.unresolved_nights = 0;
        } else if m.discontent == 1 {
            m.unresolved_nights += 1;
            if m.unresolved_nights >= 2 {
                m.discontent = 2;
            }
        }
        let morale_warn_threshold = 45 + (i64::from(n.st.concession_habit) * 3).min(12);
        if m.morale < morale_warn_threshold && m.discontent == 0 {
            m.discontent = 1;
        }
        // DS-251：士气养回来了（>= 60）且今晚没有低单量连续，不满每晚自然降 1；
        // 降到 0 时 0.8× 的消极降效随之解除。
        if m.morale >= 60 && m.low_order_streak == 0 && m.discontent > 0 {
            m.discontent -= 1;
            if m.discontent == 0 {
                m.unresolved_nights = 0;
            }
        }
        // DS-251：抱怨条件成立就标记「明天该弹这个对话」；低单量连续和不满等级都没有
        // 变深（和上次弹出时一模一样）就不刷新标记——同一件事不会每晚重复弹。
        // 条件与 client driverEvents.ts 的 complain 弹窗一致（streak>=3 或轻度不满）。
        if m.low_order_streak >= 3 || m.discontent == 1 {
            let unchanged = m.complained_day == n.st.day
                && m.complained_streak == m.low_order_streak
                && m.complained_discontent == u32::from(m.discontent);
            if !unchanged {
                m.complained_day = n.st.day + 1;
                m.complained_streak = m.low_order_streak;
                m.complained_discontent = u32::from(m.discontent);
            }
        }
        let quit_prob = if m.deposit > 0 {
            rt.quit_p * cfg().economy.deposit_quit_mult
        } else {
            rt.quit_p
        };
        if m.morale < rt.quit_morale && n.rng.frac() < quit_prob {
            quits.push(idx);
        }
    }
    n.summary.starved = starved;
    n.summary.surge_quit = n.stats.surge_quit;
    if starved > 0 {
        n.summary.notes.push(format!(
            "{}：昨晚有 {} 个兄弟干坐了一宿，单子没几张，心里不痛快。",
            crate::rules::characters::DISPATCHER_NAME,
            starved
        ));
    }
    // 客人五星好评被夸（DS-208）：今晚有司机完成 >= 3 单且公司口碑 >= 4.5 时，有概率点名表扬
    if n.rating_r >= 4.5 {
        if let Some(best) = n.drivers.iter().filter(|d| d.trips >= 3).max_by_key(|d| d.trips) {
            if n.rng.frac() < 0.35 {
                let m = &mut n.st.drivers[best.idx];
                m.praise_count += 1;
                m.morale = (m.morale + 5).clamp(0, 100);
                n.st.weekly_praises += 1;
                n.st.pending_praise_driver = Some(m.id);
            }
        }
    }
    // 留存（v46）：嫌挣得少、今晚没上线的司机（不是老板安排的轮休、也不在培训）照样拿长期的
    // 时薪和空驶率掂量，士气照扣、照样摇离职——长期挣不到钱的人是一晚晚不来、最后退网的
    {
        let on_duty: Vec<usize> = n.drivers.iter().map(|d| d.idx).collect();
        for i in 0..n.st.drivers.len() {
            let m = &n.st.drivers[i];
            if on_duty.contains(&i) || m.shift_off || m.training || m.income_ema <= 0.0 {
                continue;
            }
            let dm = (crate::rules::retention::income_morale(m.income_ema)
                + crate::rules::retention::idle_morale(m.idle_ema))
            .clamp(rt.offline_morale_min, 0);
            let quit_prob = if m.deposit > 0 { rt.quit_p * cfg().economy.deposit_quit_mult } else { rt.quit_p };
            let m = &mut n.st.drivers[i];
            m.morale = (m.morale + dm).clamp(0, 100);
            if m.morale < rt.quit_morale && n.rng.frac() < quit_prob {
                quits.push(i);
            }
        }
    }
    // 轮休司机：+8 且吃 dm，不上工不计 shift、不摇离职；入职培训司机：收工后结束培训标记
    {
        let on_duty: Vec<usize> = n.drivers.iter().map(|d| d.idx).collect();
        for (i, m) in n.st.drivers.iter_mut().enumerate() {
            if m.training {
                m.training = false;
            }
            if m.shift_off && !on_duty.contains(&i) {
                let dm = dm_of(m.tier());
                m.morale = (m.morale + dm + 8).clamp(0, 100);
            }
        }
    }
    // 先按今晚原下标记录司机花名册，再从 st.drivers 删掉离职司机
    n.summary.drivers = n
        .drivers
        .iter()
        .map(|d| crate::types::SumDriver {
            name: n.st.drivers[d.idx].name.clone(),
            trips: d.trips,
            earn: d.earn.round() as i64,
            tired: d.fat > 0.85,
            on_min: d.on_min.round() as u32,
            idle_min: d.idle_min.round() as u32,
        })
        .collect();
    if !quits.is_empty() {
        // quits 存的是 st.drivers 的下标（倒着删才不串位）
        let mut qs = quits;
        qs.sort_unstable();
        qs.dedup();
        for &i in qs.iter().rev() {
            // 押金一直代管在外、没进现金，离职退给司机也不动公司现金
            n.summary.quits.push(n.st.drivers[i].name.clone());
            let dep = n.st.drivers.remove(i);
            crate::rules::characters::record_departed_driver(
                &mut n.st,
                &dep,
                crate::rules::characters::DepartureReason::Quit,
            );
        }
    }
    if n.st.ads_left > 0 {
        n.st.ads_left -= 1;
    }
    // W8/DS-233 被开除的司机几周后投靠对手，出现在对手事件里
    for msg in crate::rules::characters::step_departed_drivers_to_rivals(&mut n.st, &mut n.rng) {
        n.summary.rival_events.push(msg.clone());
        n.summary.notes.push(msg);
    }
    // W8/DS-233 帮过的饭店双周续约给优惠
    if let Some((bonus, msg)) = crate::rules::characters::settle_merchant_renewal(&mut n.st) {
        n.record_night_cash(crate::ledger::CashCat::Events, bonus);
        n.summary.notes.push(msg);
    }
    // W5/DS-221 对手 AI 动作放在司机花名册与离职删下标之后，避免 st.drivers 下标错位
    for msg in crate::rules::rivals::step_rivals_night(&mut n.st, &mut n.rng) {
        n.summary.rival_events.push(msg.clone());
        n.summary.notes.push(msg);
    }
    // W6/DS-225 大平台补贴期挖角与退潮期回流；白描句只进夜报（历史线任务 15）
    let (platform_news, platform_narration) = crate::rules::platform::step_platform_night(&mut n.st, &mut n.rng);
    for msg in platform_news {
        n.summary.platform_events.push(msg.clone());
        n.summary.notes.push(msg);
    }
    for msg in platform_narration {
        n.summary.notes.push(msg);
    }

    // 招募广告（v46）：投放期间按车队时薪摇来几个新司机，第二天就在车队里
    let recruits = crate::rules::retention::step_recruit(&mut n.st, &mut n.rng);
    if !recruits.is_empty() {
        n.summary.notes.push(format!(
            "招募广告：来了 {} 位新司机（{}）。",
            recruits.len(),
            recruits.join("、")
        ));
    }
    n.summary.recruits = recruits;

    // 结账（收工的随机顺序与原型一致：离职 → 明晚预报 → 救济）
    let settled_day = n.st.day;
    let net = n.st.cash - n.cash0;
    n.summary.net = net;
    n.summary.gross = n.stats.gross;
    n.summary.pay = n.stats.pay;
    n.summary.company = n.stats.company;
    n.summary.driver_accident_paid = n.stats.driver_accident_paid;
    n.summary.book = crate::ledger::Book {
        done: n.stats.done,
        lost: n.stats.lost,
        gross: n.stats.gross,
        commission: n.stats.commission,
        driver_net: n.stats.pay,
        subsidy: n.stats.subsidy,
        promo_subsidy: n.stats.promo_subsidy,
        reserve: n.stats.reserve,
        channel: n.stats.channel,
        ally_income: n.stats.overflow_income,
    };
    n.summary.overflow_orders = n.stats.overflow_orders;
    n.summary.overflow_income = n.stats.overflow_income;
    n.summary.overflow_failed = n.stats.overflow_failed;
    n.summary.overflow_complaints = n.stats.overflow_complaints;
    n.summary.overflow_full = n.stats.overflow_full;
    n.summary.stranded_off = n.stats.stranded_off;
    n.summary.stranded_refuse = n.stats.stranded_refuse;
    for (ri, &sent) in n.stats.overflow_by_ally.iter().enumerate() {
        if sent == 0 {
            continue;
        }
        let (done, income) = n.stats.overflow_income_by_ally.get(ri).copied().unwrap_or((0, 0));
        let day = n.st.day;
        let l = &mut n.st.rivals[ri].ally;
        l.last_day = day;
        l.last_sent = sent;
        l.last_done = done;
        l.last_income = income;
    }
    if n.stats.overflow_orders > 0 || n.stats.overflow_full > 0 {
        let done = n.stats.overflow_orders - n.stats.overflow_failed;
        let mut s = format!(
            "合纵分账：今晚 {} 单溢出订单转给盟友，跑成 {} 单",
            n.stats.overflow_orders, done
        );
        if n.stats.overflow_failed > 0 {
            s += &format!("、失约 {} 单（算我司丢单）", n.stats.overflow_failed);
        }
        if n.stats.overflow_complaints > 0 {
            s += &format!("，客人投诉 {} 起", n.stats.overflow_complaints);
        }
        s += &format!("，分账进账 ¥{}", n.stats.overflow_income);
        if n.stats.overflow_full > 0 {
            s += &format!("；盟友接满，另有 {} 单没转出去", n.stats.overflow_full);
        }
        s += "。";
        n.summary.notes.push(s);
    }
    n.st.earned += net.max(0);
    n.st.rating = (n.rating_r * 10.0).round() as i64;
    n.summary.rating1 = n.st.rating as f64 / 10.0;
    if n.st.strike_days > 0 {
        n.st.strike_days -= 1;
    }
    n.st.day += 1;
    n.st.date += 1;
    // 月度考核（历史线任务 13）：累计本晚原始数；跨月就对每份已签合同结账定档，考核卡插明早队首
    crate::rules::contract::month_tick(&mut n.st, n.stats.done, n.stats.platform_done);
    if crate::rules::contract::month_boundary(&n.st, n.st.date) {
        let keys: Vec<String> = n.st.contracts.iter().map(|c| c.key.clone()).collect();
        for k in keys {
            if crate::rules::contract::signed(&n.st, &k).is_some() {
                crate::rules::contract::month_close(&mut n.st, &k);
            }
        }
        // 保险月度结账（历史线任务 18）：包月收新月保费、算赔付率，连续过高解约
        let (premium, dropped) = crate::rules::insurance::month_close(&mut n.st);
        if premium > 0 {
            n.record_night_cash(crate::ledger::CashCat::InsPremium, -premium);
            n.summary
                .notes
                .push(format!("给全体司机交了下月的责任险保费 ¥{premium}（按人包月）。"));
        }
        if dropped {
            n.summary.notes.push(format!(
                "赔付率连续 {} 个月过高，保险方解约：本局买不了代驾责任险了，跳年换一家再说。",
                cfg().insurance.bad_months_drop
            ));
        }
    }
    // 规则单方改（历史线任务 14）：到日子推通知卡；过了答复期限没答复视为接受
    crate::rules::contract::push_due_notices(&mut n.st);
    crate::rules::contract::notice_tick(&mut n.st);
    // 平台单方下线（历史线任务 19）：到日子推通知卡；过了期限没撤销就终止
    crate::rules::contract::push_due_delist(&mut n.st);
    crate::rules::contract::delist_tick(&mut n.st);
    // 固定日期的全城事故（历史线任务 18）：日期到了，慰问拍板卡插明早队首
    crate::rules::insurance::maybe_fatal(&mut n.st);
    // 时间窗走完 → 等早上的复盘卡（历史线 D2：换章由日期驱动，目标只在复盘评级）
    if (n.st.ch as usize) < cfg().chapters.list.len()
        && n.st.date > crate::rules::chapters::window_end(n.st.ch as usize)
    {
        n.st.ch_done = true;
    }
    crate::rules::platform::sync_platform_phase(
        &mut n.st,
        &mut n.summary.platform_events,
        &mut n.summary.notes,
    );
    // 周一清零按真实星期：新的一天是周一（DayInfo.weekday == 0）就清（D8）
    if crate::calendar::day_info(&n.st).weekday == 0 {
        n.st.weekly_praises = 0;
        n.st.weekly_complaints = 0;
    }
    if n.st.day > cfg().economy.free_days {
        if n.st.take == 0 {
            n.st.take = 1;
        }
        for t in &mut n.st.tier_takes {
            if *t == Some(0) {
                *t = Some(1);
            }
        }
    }
    // 日推进结束：不再为明天抽预报——明天的天气是城市事实，白天界面直接问
    // day_info(明天)（st.date + 1；D5）。
    let mut end = NightEnd::Normal;
    if n.st.cash < 0 {
        // 连续负现金倒闭（D5）：没有救济，连续 bankrupt_days 晚为负就倒闭；转正清零
        n.st.negative_days += 1;
        if n.st.negative_days >= cfg().chapters.bankrupt_days {
            n.st.bankrupt = true;
            end = NightEnd::Bankrupt;
        }
    } else {
        n.st.negative_days = 0;
    }
    n.summary.end_set(end);
    // 服务商合同：付第二、三笔固定费分期（到点才扣；历史线任务 11）
    let contract_due = crate::rules::contract::night_due(&mut n.st);
    n.record_night_cash(crate::ledger::CashCat::ContractFee, -contract_due);
    n.summary.flow = n.stats.cash_flow.clone();
    debug_assert_eq!(
        n.cash0 + n.summary.flow.net(),
        n.st.cash,
        "夜间现金流不守恒：cash0={}, flow.net={}, cash={}",
        n.cash0,
        n.summary.flow.net(),
        n.st.cash
    );
    crate::ledger::close_night(n, driver_count as u32, settled_day);
    {
        // 自有渠道占比按实际订单计：平台导流单计入渠道单、不计入自有单（历史线任务 11，D7）
        let total_ch = n.stats.done;
        let own_ch = total_ch - n.stats.platform_done;
        let st = &mut n.st.stat;
        st.done_total += n.stats.done;
        st.margin_sum += net;
        st.cash_last = n.st.cash;
        st.rating_last = n.summary.rating1;
        st.own_orders += own_ch;
        st.total_channel_orders += total_ch;
        st.driver_pay_sum += n.summary.pay;
        st.driver_shifts += driver_count as u32;
        st.driver_quits += n.summary.quits.len() as u32;
        // 人工与系统费也按章累计（看板「人工占收入」「每单系统费」；DS-288）
        st.labor_sum += n.summary.labor_cost;
        st.system_sum += n.summary.system_fee;
        st.company_sum += n.summary.company;
        // 平台单：被平台先扣的钱、平台单量（复盘卡「平台拿走多少」，历史线任务 12）
        st.platform_taken += n.stats.platform_taken + n.stats.recoup_take;
        st.platform_orders += n.stats.platform_done;
    }

    // 跨过里程碑时抽 BUFF（a2b 约定放在夜末，原型在第二天早上，效果相同）
    let earned_before = n.st.earned - net.max(0);
    if !n.st.bankrupt {
        maybe_offer_buff(&mut n.st, earned_before, &mut n.rng);
    }
    // 不得招揽检查（历史线任务 14 / D8 #8）：随机数加在夜间随机流的末尾，减少对现有序列的扰动。
    // 有服务商合同且开着招揽类运营手段，按配置概率查一次；罚款进 ContractPenalty，夜报一句。
    let solicit_hits = crate::rules::contract::solicit_due(&mut n.st, &mut n.rng);
    for (key, fine) in solicit_hits {
        let expelled = crate::rules::contract::signed(&n.st, &key).is_none();
        let d = crate::rules::contract::def(&key);
        let name = d.map(|d| d.name.clone()).unwrap_or_else(|| key.clone());
        n.record_night_cash(crate::ledger::CashCat::ContractPenalty, -fine);
        if expelled {
            let msg = format!("{}：私自联系平台用户被查到第三次，合同清退。", name);
            n.summary.notes.push(msg.clone());
            n.summary.platform_events.push(msg);
        } else {
            n.summary
                .notes
                .push(format!("{}：私自联系平台用户被查到，罚 ¥{}。", name, fine));
        }
    }
    // 明早的晨间卡队列
    crate::command::roll_morning_queue(&mut n.st);
    n.st.slot_fares = n.stats.slot_fares.clone();
    n.st.max_player_share = n.st.max_player_share.max(n.st.player_share);
    (end, net)
}

/// 官司结算（W4/DS-217）：到期开庭的官司按玩家选的策略判（没选按硬扛）。
/// 判赔从公司现金里扣；结果记进夜报和江城晚报素材。
fn resolve_lawsuits(n: &mut Night) {
    use crate::rules::lawsuit as rules;
    use crate::types::{LawsuitRecord, LawsuitStrategy};
    let today = n.st.day;
    let mut due: Vec<crate::types::Lawsuit> = Vec::new();
    n.st.lawsuits.retain(|l| {
        if l.verdict_day <= today {
            due.push(l.clone());
            false
        } else {
            true
        }
    });
    for l in due {
        // 没选策略就开庭：按稳妥的庭外和解处理（和拍板事件的「默认项不摊大坑」一致）
        let strategy = l.strategy.unwrap_or(LawsuitStrategy::Settle);
        let won = match strategy {
            LawsuitStrategy::Settle => false,
            _ => n.rng.frac() < rules::win_p(strategy, l.layers),
        };
        let payout = match strategy {
            LawsuitStrategy::Settle => rules::settle_amount(l.claim),
            LawsuitStrategy::Lawyer | LawsuitStrategy::Tough => {
                if won {
                    0
                } else if strategy == LawsuitStrategy::Tough {
                    rules::tough_loss(l.claim)
                } else {
                    l.claim
                }
            }
        };
        n.record_night_cash(crate::ledger::CashCat::Lawsuit, -payout);
        // 官司判输会被江城晚报报道（复盘指标 paperMentions；历史线任务 3，事件 key 在 chapters.mention_events）
        if strategy != LawsuitStrategy::Settle && !won && cfg().chapters.mention_events.iter().any(|k| k == "lawsuit_lost") {
            n.st.stat.paper_mentions += 1;
        }
        if strategy == LawsuitStrategy::Settle {
            rate_w(n, -0.05);
        } else if won {
            rate_w(n, cfg().lawsuit.win_rating);
        } else {
            rate_w(n, -cfg().lawsuit.lose_rating);
        }
        let cost = l.paid + payout;
        let rec = LawsuitRecord {
            filed_day: l.filed_day,
            verdict_day: today,
            claim: l.claim,
            driver: l.driver.clone(),
            layers: l.layers,
            strategy,
            won,
            cost,
            payout,
        };
        let how = match strategy {
            LawsuitStrategy::Lawyer => "请了律师",
            LawsuitStrategy::Settle => "庭外和解",
            LawsuitStrategy::Tough => "硬扛",
        };
        let tail = if strategy == LawsuitStrategy::Settle {
            format!("和解赔 ¥{payout}")
        } else if won {
            "法院没支持索赔，公司全身而退".to_string()
        } else {
            format!("判赔 ¥{payout}")
        };
        let layer = if l.layers > 1 {
            "（单子经平台多层转来，责任最说不清）"
        } else {
            ""
        };
        n.summary.notes.push(format!(
            "{} 那起伤人事故{}，{}：{}。{}",
            l.driver, layer, how, tail, if cost > 0 { format!("合计支出 ¥{cost}") } else { String::new() }
        ));
        n.summary.lawsuits.push(rec.clone());
        n.st.lawsuit_log.insert(0, rec);
        n.st.lawsuit_log.truncate(cfg().lawsuit.log_max);
    }
}

fn o_t_p_missing(n: &Night, id: u32) -> bool {
    n.orders.iter().any(|o| o.id == id && o.t_p.is_none())
}

/// 摇一单事故（W4/DS-216，江城第一 §3.3）：概率随疲劳、雨雪、夜深、司机等级浮动。
/// 摇中就当场定责定损（apply_accident）。返回 Some(true) = 伤人重事故，
/// Some(false) = 剐蹭轻事故，None = 平安无事。
pub fn fire_accident(n: &mut Night, di: usize, fat: f64, tier: DriverTier) -> Option<bool> {
    let p = crate::rules::accident::trip_p(fat, n.info.weather, n.t, tier);
    if n.rng.frac() >= p {
        return None;
    }
    let heavy = n.rng.frac() < cfg().accident.heavy_p;
    Some(apply_accident(n, di, heavy))
}

/// 伤者起诉：按当前是否转单算层数，摇开庭日期（2–4 周后）。DS-217 / DS-285 升级共用。
fn file_lawsuit(n: &mut Night, driver_idx: usize, claim: i64) {
    // 有服务商合同时按合同定的层数转单（原「接入万象出行入口」的 +1 随合同走，历史线 D7）
    let layers = 1 + crate::rules::contract::signed_layers(&n.st);
    let span = cfg().lawsuit.verdict_days;
    let days = span.0 + n.rng.below(span.1 - span.0 + 1);
    n.st.lawsuits.push(crate::types::Lawsuit {
        filed_day: n.st.day,
        verdict_day: n.st.day + days,
        claim: crate::rules::lawsuit::suit_claim(claim),
        driver: n.st.drivers[driver_idx].name.clone(),
        layers,
        strategy: None,
        paid: 0,
    });
    n.stats.suits += 1;
}

/// 记一笔事故：定损、按真实顺序分层（车主交强险 → 商业三者险 → 代驾责任险 →
/// 公司和司机）、口碑影响。司机摊的份当场从今晚收入里扣；公司自掏的部分收工
/// 结算时一次性扣（end_night）。测试直接调它做确定性断言。返回是否重事故。
pub fn apply_accident(n: &mut Night, di: usize, heavy: bool) -> bool {
    let claim = crate::rules::accident::roll_claim(&mut n.rng, heavy);
    let owner_biz = n.rng.frac() < cfg().accident.owner_biz_p;
    // 代驾责任险这一层赔不赔看承保（历史线任务 18）：买了保险、没解约、
    // 这个司机出险没满 max_strikes。在保就记一次出险，理赔金额进当月账。
    let driver_id = n.st.drivers[n.drivers[di].idx].id;
    let covered = crate::rules::insurance::covers(&n.st, driver_id);
    let l = crate::rules::accident::settle(claim, heavy, owner_biz, covered);
    if covered {
        crate::rules::insurance::claim(&mut n.st, driver_id, l.chauffeur);
    }
    let (mut company, mut driver_paid) = crate::rules::accident::split_rest(l.rest);
    // 万象先赔追偿（历史线任务 19 / D8 #9）：这单是配了先赔的合同导来的平台单时，
    // 平台先赔客人——公司和司机当晚都不掏，待追偿额（剩余部分 × markup）记在合同上，
    // 下一次平台分账到账时从佣金里扣回。
    let platform_tag_early = n.drivers[di].order.and_then(|oid| n.orders.iter().find(|o| o.id == oid)).and_then(|o| o.platform);
    if let Some(pi) = platform_tag_early {
        let markup = n
            .st
            .contracts
            .get(pi as usize)
            .and_then(|c| crate::rules::contract::def(&c.key))
            .and_then(|d| d.advance_pay.as_ref().map(|a| a.recoup_markup));
        if let Some(markup) = markup {
            let advance = ((company + driver_paid) as f64 * markup).round() as i64;
            if let Some(c) = n.st.contracts.get_mut(pi as usize) {
                c.advance_owed += advance;
            }
            company = 0;
            driver_paid = 0;
        }
    }
    let tile = n.drivers[di].agent.cur_tile();
    let t = n.t;
    n.stats.accidents.push(AccidentRec {
        di,
        t,
        heavy,
        claim,
        jqx: l.jqx,
        biz: l.biz,
        chauffeur: l.chauffeur,
        owner_biz,
        company,
        driver_paid,
        tile,
    });
    // 司机摊的份从今晚个人收入里扣（用于留存计算），不从订单分账（stats.pay）里扣，
    // 另记 driver_accident_paid，保证订单账守恒。
    n.drivers[di].earn -= driver_paid as f64;
    n.stats.driver_accident_paid += driver_paid;
    // 平台单上的事故：计入月度考核的安全项；伤人重事故当场清退（历史线任务 13）。
    // 清退后把这单合同导来的在途单打回自有单，避免今晚再按它的档位分账。
    let platform_tag = n
        .drivers[di]
        .order
        .and_then(|oid| n.orders.iter().find(|o| o.id == oid))
        .and_then(|o| o.platform);
    if let Some(pi) = platform_tag {
        crate::rules::contract::month_accident(&mut n.st, pi);
        if heavy {
            if let Some(key) = n.st.contracts.get(pi as usize).map(|c| c.key.clone()) {
                crate::rules::contract::on_heavy_accident(&mut n.st, &key);
                for o in n.orders.iter_mut() {
                    if o.platform == Some(pi) {
                        o.platform = None;
                    }
                }
            }
        }
    }
    // 口碑：小事故小降，伤人大降
    if heavy {
        rate_w(n, -0.15);
    } else {
        rate_w(n, -0.04);
    }
    // W4 官司（DS-217）：伤人的重事故之后，伤者可能起诉。经万象聚合平台转来的单
    // 多一层转单（layers = 2），法院面前最说不清。开庭日期 2–4 周后。
    let driver_idx = n.drivers[di].idx;
    let mut sued = false;
    if heavy && n.rng.frac() < cfg().lawsuit.sue_after_heavy_p {
        file_lawsuit(n, driver_idx, claim);
        sued = true;
    }
    // 事故理赔也进客服事项（DS-285）：轻事故 2 件、重事故 5 件。
    let (kind, weight) = if heavy {
        (crate::types::CaseKind::HeavyAccident, cfg().staff.case_weight.heavy_accident)
    } else {
        (crate::types::CaseKind::LightAccident, cfg().staff.case_weight.light_accident)
    };
    add_case(n, kind, weight, Some(n.st.drivers[driver_idx].id), claim, sued);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("SIM_ACC_LOG").is_some() {
        eprintln!(
            "acc t={} di={} heavy={} claim={} jqx={} biz={} chuf={} co={} dr={}",
            t, di, heavy, claim, l.jqx, l.biz, l.chauffeur, company, driver_paid
        );
    }
    heavy
}

/// 跑一晚。`inputs` 可以是任意顺序；返回的 `NightResult.state` 是夜后存档。
pub fn run_night(state: &State, ctx: &NightCtx, seed: u32, inputs: &[Input]) -> NightResult {
    run_night_inner(state, ctx, seed, inputs, None)
}

/// 跑一晚并每隔 `night.checkpoint_ticks` 个 tick 记录一次状态哈希（与逐 tick Stepper + state_hash_now 同拍）。
pub fn run_night_with_checkpoints(
    state: &State,
    ctx: &NightCtx,
    seed: u32,
    inputs: &[Input],
) -> (NightResult, Vec<String>) {
    let mut checkpoints = Vec::new();
    let result = run_night_inner(state, ctx, seed, inputs, Some(&mut checkpoints));
    (result, checkpoints)
}

fn run_night_inner(
    state: &State,
    ctx: &NightCtx,
    seed: u32,
    inputs: &[Input],
    mut checkpoints: Option<&mut Vec<String>>,
) -> NightResult {
    // 旧档迁移先在入口做一次：破产分支直接原样返回存档，取不到 Night::new 里那次迁移（DS-289）。
    let mut migrated = state.clone();
    migrated.migrate_legacy();
    let state = &migrated;
    if state.bankrupt {
        return NightResult {
            state: state.clone(),
            net: 0,
            done: 0,
            lost: 0,
            applied: 0,
            ignored: inputs.len() as u32,
            slot_fares: Vec::new(),
            block_orders: Vec::new(),
            end: if state.bankrupt { NightEnd::Bankrupt } else { NightEnd::Normal },
            summary: crate::types::NightSummary {
                end: if state.bankrupt { NightEnd::Bankrupt } else { NightEnd::Normal },
                ..Default::default()
            },
        };
    }

    let mut n = Night::new(state.clone(), ctx.clone(), seed);

    // 操作先过一遍：tick 越界或比前一条已接受的操作更早（乱序）的计入 ignored。
    let mut ignored = 0u32;
    let mut accepted: Vec<&Input> = Vec::new();
    let mut last_tick = 0u32;
    for inp in inputs {
        let t = inp.tick();
        if t < last_tick || t >= TICKS {
            ignored += 1;
            continue;
        }
        last_tick = t;
        accepted.push(inp);
    }
    let mut applied = 0u32;
    let mut cursor = 0usize;

    let mut end = NightEnd::Normal;
    let mut net = 0i64;
    for tick in 0..TICKS {
        step(&mut n);
        while cursor < accepted.len() && accepted[cursor].tick() == tick {
            let inp = accepted[cursor];
            cursor += 1;
            if apply_input(&mut n, inp, tick) {
                applied += 1;
            } else {
                ignored += 1;
            }
        }
        let tick_done = tick + 1;
        if let Some(ref mut cps) = checkpoints {
            let interval = cfg().night.checkpoint_ticks;
            if tick_done.is_multiple_of(interval) {
                cps.push(format!("{:016x}", simcore::hash::state_hash(&n.st)));
            }
        }
        if n.t >= cfg().night.night_end as f64 {
            let (e, v) = end_night(&mut n);
            end = e;
            net = v;
            break;
        }
    }

    let (done, lost, slot_fares) = (n.stats.done, n.stats.lost, n.stats.slot_fares.clone());
    let block_orders = n.stats.block_orders.clone();
    let summary = n.summary.clone();
    n.st.slot_fares = slot_fares.clone();
    let st = n.into_state();
    NightResult {
        state: st,
        net,
        done,
        lost,
        applied,
        ignored,
        slot_fares,
        block_orders,
        end,
        summary,
    }
}

/// 应用一条操作。合法则返回 true；司机不存在、单不存在或不可用则返回 false。
pub(crate) fn apply_input(n: &mut Night, inp: &Input, _t: u32) -> bool {
    match inp {
        Input::Rest { driver, .. } => {
            let Some(di) = n.drivers.iter().position(|d| n.st.drivers[d.idx].id == *driver) else {
                return false;
            };
            if driver::avail(&n.drivers[di]) {
                driver::start_rest(n, di);
                true
            } else {
                false
            }
        }
        // 拍板：有待选卡片才合法（choice 按当前事件的选项数校验，rw-spec §5）
        Input::Decide { choice, .. } => {
            let ok = n
                .dec
                .as_ref()
                .is_some_and(|dec| *choice < crate::rules::decisions::DECISIONS[dec.def_idx].n_opts);
            if ok {
                apply_decision(n, *choice);
                true
            } else {
                false
            }
        }
        // 点名调人：非场所地块或槽在冷却中返回 false（rw-spec §3.2）
        Input::CallZone { lot, .. } => driver::call_zone(n, *lot),
    }
}

/// 累计净赚跨过当前里程碑、且没有待选 BUFF 时，按原型的 splice 写法抽 3 个候选。
pub fn maybe_offer_buff(st: &mut State, earned_before: i64, rng: &mut Rng) {
    let threshold = milestone_at(st.ms_idx);
    if st.buff_offer.is_some() || !(earned_before < threshold && st.earned >= threshold) {
        return;
    }
    let mut pool: Vec<&'static str> = BUFFS
        .iter()
        .map(|(k, _)| *k)
        .filter(|k| u64::from(*st.buffs.get(*k).unwrap_or(&0)) < u64::from(cfg().economy.buff_max))
        .collect();
    if pool.is_empty() {
        st.ms_idx += 1;
        return;
    }
    let mut offer: Vec<String> = Vec::new();
    while offer.len() < cfg().incident.buff_offer_size && !pool.is_empty() {
        let i = rng.js_below(pool.len() as u32) as usize;
        offer.push(pool.remove(i).to_string());
    }
    st.buff_offer = Some(offer);
    st.buff_free = false;
}

/// 存档能否跑批（连续跑多晚而不需要玩家选择）：未破产、没有待选 BUFF。历史线任务 17 会再加「时代事件当天不让快进」。
pub fn can_batch(state: &State) -> bool {
    if state.bankrupt || state.buff_offer.is_some() || state.jump_report.is_some() {
        return false;
    }
    // 时代事件当天不让快进（历史线 D12 / 任务 16）：免单周三这类补贴波事件日；
    // 合同通知、固定日期事故、停补日的禁用在任务 17 随晨卡判定一起做。
    if crate::rules::platform::event_day(state).is_some() {
        return false;
    }
    true
}

/// 比对测试用：从夜晚开始跑 N 个 tick（不收工），返回生成轨迹和现场。
#[doc(hidden)]
pub fn run_prefix(state: &State, ctx: &NightCtx, seed: u32, ticks: u32) -> PrefixOut {
    let mut n = Night::new(state.clone(), ctx.clone(), seed);
    for _ in 0..ticks {
        step(&mut n);
    }
    PrefixOut {
        t: n.t,
        n_demand: n.n_demand,
        done: n.stats.done,
        lost: n.stats.lost,
        trace: n.trace.clone(),
        orders: n
            .orders
            .iter()
            .map(|o| OrderRec {
                id: o.id,
                kind: o.kind.as_str(),
                v: o.v,
                v_ent: n.city.lots[o.v].ent,
                dest_ent: o.dest_ent,
                km: o.km,
                fare: o.fare,
                t0: o.t0,
                state: o.state.as_str(),
                t_p: o.t_p,
                d: o.d.map(|di| n.st.drivers[n.drivers[di].idx].id),
            })
            .collect(),
        drivers: n
            .drivers
            .iter()
            .map(|d| DriverRec {
                id: n.st.drivers[d.idx].id,
                state: d.state.as_str(),
                tile: d.agent.cur_tile(),
                seg: d.agent.seg,
                frac: d.agent.frac,
                fat: d.fat,
                earn: d.earn,
                trips: d.trips,
                order: d.order,
                home: d.home,
                wait: d.wait,
                rest_until: d.rest_until,
                away_until: d.away_until,
            })
            .collect(),
    }
}

/// run_prefix 的输出（比对测试的现场快照）。
#[derive(Debug, Clone, Serialize)]
pub struct PrefixOut {
    pub t: f64,
    pub n_demand: f64,
    pub done: u32,
    pub lost: u32,
    pub trace: Vec<SpawnRec>,
    pub orders: Vec<OrderRec>,
    pub drivers: Vec<DriverRec>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderRec {
    pub id: u32,
    pub kind: &'static str,
    pub v: usize,
    pub v_ent: u32,
    pub dest_ent: u32,
    pub km: f64,
    pub fare: i64,
    pub t0: f64,
    pub state: &'static str,
    pub t_p: Option<f64>,
    pub d: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DriverRec {
    pub id: u32,
    pub state: &'static str,
    pub tile: u32,
    pub seg: usize,
    pub frac: f64,
    pub fat: f64,
    pub earn: f64,
    pub trips: u32,
    pub order: Option<u32>,
    pub home: Option<usize>,
    pub wait: f64,
    pub rest_until: f64,
    pub away_until: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{apply_command, Command};
    use simcore::hash::state_hash;
    use crate::types::{new_state, NightCtx};

    fn ctx(owned: Vec<u32>, bonus: i64) -> NightCtx {
        NightCtx {
            owned_slots: owned,
            fare_bonus_pct: bonus,
        }
    }

    /// 一份杂乱的日志：休息、拍板（含乱序、非法的），用来喂逐 tick 的应用逻辑。
    fn busy_log() -> Vec<Input> {
        let mut v = Vec::new();
        for t in 0..TICKS {
            v.push(Input::Rest { tick: t, driver: 1 });
        }
        v
    }

    #[test]
    fn same_input_same_output() {
        let s = new_state();
        let log = busy_log();
        let a = run_night(&s, &ctx(vec![1, 3], 10), 99, &log);
        let b = run_night(&s, &ctx(vec![1, 3], 10), 99, &log);
        assert_eq!(a, b);
        assert_eq!(state_hash(&a.state), state_hash(&b.state));
    }

    /// DS-248：司机找热区用的需求曲线要和出单同源（按周几算）。
    /// 周六 00:00–02:00 酒吧街（Night）还在高峰，而基准曲线在这个点已经让位给
    /// 夜宵街（Snack）——修好前司机会去错街。周一同一时刻两边都说夜宵街，作对照。
    /// DS-252：罢工风险没人答 → 当晚自动停工；答了（谈/硬/分化）按所选处理。
    #[test]
    fn unanswered_strike_risk_strikes_that_night() {
        // 3/4 不满 → 罢工风险，白天没人处理 → 今晚没人出工
        let mut s = new_state();
        for d in s.drivers.iter_mut().take(3) {
            d.discontent = 2;
        }
        assert!(s.is_strike_risk());
        let r = run_night(&s, &ctx(vec![], 0), 77, &[]);
        assert!(r.summary.drivers.is_empty(), "没人答的罢工风险当晚停工");
        assert_eq!(r.summary.done, 0);
        assert_eq!(r.state.strike_days, 0, "停工夜收工时消耗掉");

        // 白天谈妥（清不满）→ 照常出工
        let mut s2 = new_state();
        for d in s2.drivers.iter_mut().take(3) {
            d.discontent = 2;
        }
        s2.cash = 5000;
        apply_command(
            &mut s2,
            &Command::ResolveDriverEvent { kind: "strike".into(), choice: 0, driver_id: None },
        )
        .expect("谈妥");
        assert!(!s2.is_strike_risk());
        let r2 = run_night(&s2, &ctx(vec![], 0), 77, &[]);
        assert!(!r2.summary.drivers.is_empty(), "谈妥了照常出工");

        // 白天硬来（选 1）→ 本来就置 strike_days=1，同样停工一晚
        let mut s3 = new_state();
        for d in s3.drivers.iter_mut().take(3) {
            d.discontent = 2;
        }
        apply_command(
            &mut s3,
            &Command::ResolveDriverEvent { kind: "strike".into(), choice: 1, driver_id: None },
        )
        .expect("硬来");
        let r3 = run_night(&s3, &ctx(vec![], 0), 77, &[]);
        assert!(r3.summary.drivers.is_empty(), "硬来后的停工夜");
    }

    /// DS-251：士气恢复后不满每晚降 1；同一件抱怨没有变深时不每晚重弹。
    #[test]
    fn discontent_decays_and_complaints_do_not_repeat_unchanged() {
        // 钉在晴天平常周一（第 15 晚）：低单量连续要看别人的单量，雨天没人出工比不出来。
        fn fresh_night(seed: u32) -> Night {
            let mut s = new_state();
            crate::night::tests_support::set_night(&mut s, 15);
            for d in &mut s.drivers {
                d.nights = 1;
                d.last_earn = 400;
            }
            Night::new(s, ctx(vec![], 0), seed)
        }

        // —— 降级：士气 80、没有低单量连续，discontent 2 → 1 → 0，速度恢复 1.0× ——
        let mut n = fresh_night(41);
        n.st.drivers[0].morale = 80;
        n.st.drivers[0].discontent = 2;
        n.st.drivers[0].low_order_streak = 0;
        let _ = end_night(&mut n);
        assert_eq!(n.st.drivers[0].discontent, 1, "第一晚 2 → 1");
        // 第二晚（接着第一晚的 state 重开夜）
        let st = n.st.clone();
        let mut n2 = Night::new(st, ctx(vec![], 0), 42);
        let _ = end_night(&mut n2);
        assert_eq!(n2.st.drivers[0].discontent, 0, "第二晚 1 → 0");
        assert_eq!(n2.st.drivers[0].unresolved_nights, 0);
        assert_eq!(n2.st.drivers[0].speed_mult(), 1.0, "不满清零后速度恢复");
        // 士气没养回来（< 60）不降
        let mut n = fresh_night(41);
        n.st.drivers[0].morale = 40;
        n.st.drivers[0].discontent = 2;
        let _ = end_night(&mut n);
        assert_eq!(n.st.drivers[0].discontent, 2, "士气 < 60 不自然降");
        // 有低单量连续也不降（0 单 + 其他人有单 → streak 涨）
        let mut n = fresh_night(41);
        n.st.drivers[0].morale = 80;
        n.st.drivers[0].discontent = 2;
        n.drivers[1].trips = 6;
        n.drivers[2].trips = 6;
        n.drivers[3].trips = 6;
        let _ = end_night(&mut n);
        assert!(n.st.drivers[0].low_order_streak > 0);
        assert_eq!(n.st.drivers[0].discontent, 2, "低单量连续时不降");

        // —— 不重弹：轻度不满（discontent 1）、连续没变深 → 标记只记一次 ——
        let mut n = fresh_night(43);
        let day0 = n.st.day;
        n.st.drivers[0].morale = 45; // 低于 60 不触发自然降
        n.st.drivers[0].discontent = 1;
        n.st.drivers[0].unresolved_nights = 0; // 不会升到 2
        let _ = end_night(&mut n);
        let d = &n.st.drivers[0];
        assert_eq!(d.discontent, 1, "轻度不满维持");
        assert_eq!(d.complained_day, day0 + 1, "收工时标记明天该弹");
        assert_eq!((d.complained_streak, d.complained_discontent), (0, 1));
        // 第二晚条件原样（streak 0、discontent 1、unresolved 1 < 2 不升级）→ 不刷新标记
        let st = n.st.clone();
        let mut n2 = Night::new(st, ctx(vec![], 0), 44);
        let _ = end_night(&mut n2);
        let d2 = &n2.st.drivers[0];
        assert_eq!(d2.discontent, 1);
        assert_eq!(d2.complained_day, day0 + 1, "没有新变化不重弹（标记不刷新到后天）");
        // 第三晚还是老样子 → 客户端第三天不会弹（complainedDay 已不是当天）
        // 变深了才重弹：给他一个低单量夜，连续从 3 涨到 4（有新变化）→ 标记刷新
        //（换个种子找到至少 3 人上工的夜，别人的单量才能把他的「低」衬托出来）
        let st = n2.st.clone();
        let mut n3 = (45..80u32)
            .map(|s| Night::new(st.clone(), ctx(vec![], 0), s))
            .find(|n| n.drivers.len() >= 3 && n.drivers[0].idx == 0)
            .expect("有 3 人上工且 0 号在列的种子");
        n3.st.drivers[0].low_order_streak = 3;
        for d in n3.drivers.iter_mut().skip(1) {
            d.trips = 6;
        }
        let _ = end_night(&mut n3);
        let d3 = &n3.st.drivers[0];
        assert!(d3.low_order_streak >= 4, "低单量连续变深");
        assert_eq!(d3.complained_day, n3.st.day, "变深后次日该再弹");
    }

    /// DS-248：司机找热区用的需求曲线要和出单同源（按周几算）。
    /// 周六 00:00–02:00 酒吧街（Night）还在高峰，而基准曲线在这个点已经让位给
    /// 夜宵街（Snack）——修好前司机会去错街。周一同一时刻两边都说夜宵街，作对照。
    #[test]
    fn hotzone_follows_dow_curve_on_saturday_small_hours() {
        fn zone_of_pick(day: u32, seed: u32, t: f64, near: Option<city::Zone>) -> (city::Zone, city::Zone, city::Zone) {
            let mut s = new_state();
            crate::night::tests_support::set_night(&mut s, day);
            s.up.heat = true;
            let mut n = Night::new(s, ctx(vec![], 0), seed);
            n.t = t;
            n.last_min = t;
            // 单司机；默认放公司门口，也可以指定站在某类商圈旁（对照时抵消距离项）
            let at = near
                .and_then(|z| city().venues.iter().copied().find(|&v| city().lots[v].z == z))
                .map(|v| city().lots[v].ent)
                .unwrap_or(n.hq_ent);
            n.drivers.truncate(1);
            n.drivers[0].state = driver::DrState::Idle;
            n.drivers[0].agent = driver::Agent::at(at);
            driver::send_to_hot(&mut n, 0);
            let picked = n.drivers[0].home.map(|v| city().lots[v].z).expect("选了热区");
            // 同一时刻按需求星期的曲线峰值 / 基准曲线峰值（诊断用，一并返回）
            let dow = crate::calendar::demand_dow(&n.info);
            let (is_summer, is_hol) = (n.info.season == city::calendar::Season::Summer, n.react.is_hol);
            let argmax = |f: &dyn Fn(city::Zone) -> f64| {
                crate::rules::demand::zd()
                    .iter()
                    .map(|(z, _)| *z)
                    .max_by(|a, b| f(*a).partial_cmp(&f(*b)).unwrap())
                    .unwrap()
            };
            let want = argmax(&|z| crate::rules::demand::g_for_context(z, t + cfg().drivers.hot_lookahead, dow, is_summer, is_hol));
            let base = argmax(&|z| crate::rules::demand::g(z, t + cfg().drivers.hot_lookahead));
            (picked, want, base)
        }

        // 周六 00:00–02:00 里找一个两条曲线分歧、且距离/抖动不碍事的时刻
        //（全程确定性：扫到的组合永久有效）
        let mut found: Option<(f64, city::Zone, city::Zone)> = None;
        for &t in &[24.0 * 60.0, 24.5 * 60.0, 25.0 * 60.0, 25.5 * 60.0, 26.0 * 60.0] {
            for seed in 1..=8u32 {
                // 5×5 大街区的城里公司在东北角、离酒吧街很远，距离项会盖过曲线差；
                // 所以让司机站在酒吧街旁，对照里站在夜宵街旁，两边都抵消距离项
                let (picked, want, base) = zone_of_pick(6, seed, t, Some(city::Zone::Night));
                if want != base && picked == want {
                    found = Some((t, picked, want));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((t_sat, picked, want)) = found else {
            panic!("周六 00:00–02:00 没找到曲线分歧且选择跟高峰一致的时刻");
        };
        println!("周六 {t_sat:.0} 分：司机去了 {picked:?}（按周几的高峰 {want:?}），基准曲线指向别处");

        // 对照：周一同一时刻，选择也要跟周一自己的曲线高峰一致
        //（两条曲线在周六分歧才是本测试的主张；周一只要同源就跟）
let mut ok_m = false;
        for seed in 1..=8u32 {
            let (picked_m, want_m, _base_m) = zone_of_pick(1, seed, t_sat, Some(city::Zone::Snack));
            if picked_m == want_m {
                println!("周一同时刻司机去了 {picked_m:?}（按周一曲线的高峰）");
                ok_m = true;
                break;
            }
        }
        assert!(ok_m, "周一同时刻没找到选择跟高峰一致的种子");
    }

    #[test]
    fn operations_apply_in_tick_order() {
        // 两条 tick 5 的休息：第一条生效，第二条因为司机已在休息而被忽略。
        let s = new_state();
        let log = vec![
            Input::Rest { tick: 5, driver: 1 },
            Input::Rest { tick: 5, driver: 1 },
        ];
        let r = run_night(&s, &ctx(vec![], 0), 1, &log);
        assert_eq!(r.applied, 1);
        assert_eq!(r.ignored, 1);
    }

    #[test]
    fn out_of_order_and_illegal_ops_are_ignored() {
        let s = new_state();
        let log = vec![
            Input::Rest { tick: 0, driver: 99 },  // 司机不存在
            Input::Decide { tick: 1, choice: 7 }, // 没有待选事件卡（choice 也越界）
            Input::Decide { tick: 2, choice: 0 }, // 没有待选事件卡
            Input::Rest { tick: 3, driver: 1 },   // 合法
            Input::Rest { tick: 2, driver: 2 },   // 乱序（早于 tick 3）
        ];
        let r = run_night(&s, &ctx(vec![], 0), 1, &log);
        assert_eq!(r.applied, 1);
        assert_eq!(r.ignored, 4);
    }

    #[test]
    fn owned_slot_fares_are_fifteen_percent_higher() {
        let s = new_state();
        let all: Vec<u32> = (0..SLOTS).collect();
        let owned = run_night(&s, &ctx(all, 0), 7, &[]);
        let plain = run_night(&s, &ctx(vec![], 0), 7, &[]);
        assert_eq!(owned.slot_fares.len(), SLOTS as usize);
        assert_eq!(plain.slot_fares.len(), SLOTS as usize);
        let plain_total: i64 = plain.slot_fares.iter().sum();
        let owned_total: i64 = owned.slot_fares.iter().sum();
        assert!(plain_total > 0, "场景必须完成订单");
        assert!(owned_total > plain_total);
        for (o, p) in owned.slot_fares.iter().zip(&plain.slot_fares) {
            if *p == 0 {
                assert_eq!(*o, 0);
            } else {
                assert!(*o <= *p * cfg().incident.owned_bonus_pct / 100 && *o >= *p * 110 / 100, "o={o}, p={p}");
            }
        }
    }

    #[test]
    fn milestone_crossing_offers_three_buffs() {
        let mut s = new_state();
        let thr = milestone_at(s.ms_idx);
        // 没跨过：不抽
        s.earned = thr - 1;
        let mut rng = Rng::new(3);
        maybe_offer_buff(&mut s, thr - 10, &mut rng);
        assert!(s.buff_offer.is_none());
        // 跨过：抽 3 个不重复的 BUFF（原型 splice 写法）
        s.earned = thr;
        maybe_offer_buff(&mut s, thr - 1, &mut rng);
        let offer = s.buff_offer.clone().expect("offer after crossing");
        assert_eq!(offer.len(), cfg().incident.buff_offer_size);
        assert_eq!(
            offer.iter().collect::<std::collections::BTreeSet<_>>().len(),
            cfg().incident.buff_offer_size
        );
    }

    #[test]
    fn can_batch_blocks_on_pending_offer_and_bankruptcy() {
        let mut s = new_state();
        assert!(can_batch(&s));
        s.buff_offer = Some(vec!["brand".into()]);
        assert!(!can_batch(&s));
        s.buff_offer = None;
        s.bankrupt = true;
        assert!(!can_batch(&s));
    }

    #[test]
    fn same_seed_and_log_give_same_state_hash() {
        let s = new_state();
        let log = busy_log();
        let a = run_night(&s, &ctx(vec![2], 5), 12345, &log);
        let b = run_night(&s, &ctx(vec![2], 5), 12345, &log);
        assert_eq!(state_hash(&a.state), state_hash(&b.state));
        assert_eq!(state_hash(&a), state_hash(&b));
    }

    #[test]
    fn first_night_without_any_input_completes_orders_via_auto_dispatch() {
        // 自动派单改版的验收口径：新公司第 1 晚不做任何操作（空日志），
        // 自动派单从第一个订单生成的 tick 起就把单派出去。
        let s = new_state();
        let r = run_night(&s, &ctx(vec![], 0), 20261120, &[]);
        assert_eq!(r.applied, 0);
        assert_eq!(r.ignored, 0);
        assert!(r.done > 0, "第 1 晚不操作也要有完成单，得到 {}", r.done);
        assert_eq!(
            r.summary.drivers.iter().map(|d| d.trips).sum::<u32>(),
            r.done,
            "所有完成单都来自自动派单"
        );
    }

    #[test]
    fn buff_pick_moves_to_next_milestone() {
        // 与 apply_command 配合：选 BUFF 后 offer 清空、里程碑前进
        let mut s = new_state();
        s.buff_offer = Some(vec!["brand".into(), "speed".into(), "rest".into()]);
        apply_command(&mut s, &Command::PickBuff { i: 1 }).unwrap();
        assert!(s.buff_offer.is_none());
        assert_eq!(s.ms_idx, 1);
        assert_eq!(s.buffs.get("speed"), Some(&1));
    }

    #[test]
    fn busy_log_completes_orders_with_real_gameplay() {
        // 真玩法下：有单生成、自动派出去、有完成也有丢单，钱和口碑在动
        let s = new_state();
        let r = run_night(&s, &ctx(vec![], 0), 7, &busy_log());
        assert!(r.done >= 1, "至少要完成一单，得到 {}", r.done);
        assert!(!r.slot_fares.is_empty());
        assert_ne!(r.state.rating, s.rating, "口碑会被订单改变");
        assert_eq!(r.state.day, s.day + 1);
        assert!(r.applied >= 1, "至少要有一条操作生效，得到 {}", r.applied);
    }

    /// 系统服务费（DS-286）：按近 30 晚单数分档，100 单在 0.3 / 0.4 / 2.9 档分别收 30 / 40 / 290。
    #[test]
    fn system_fee_charges_by_tier_and_heat_forecast() {
        let cases = [(1_399u32, 30i64), (1_400, 40), (2_900, 290)];
        for (prev, fee) in cases {
            let mut n = tests_support::fresh_night_for_tests(8);
            n.st.orders_30.clear();
            n.st.orders_30.push(prev);
            n.stats.done = 100; // 加上今晚后 = prev + 100，正好压 1,499 / 1,500 / 3,000
            let cash = n.st.cash;
            settle_system_fee(&mut n);
            assert_eq!(n.summary.system_fee, fee, "prev={prev}");
            assert_eq!(cash - n.st.cash, fee, "系统费从现金扣，不进运营固定开销");
            assert_eq!(n.stats.system_fee, fee);
            assert_eq!(n.st.orders_30.last(), Some(&100), "今晚完成单数进窗口");
        }
        // 有热区预测：每单多 0.3 → 100 单 × (0.4 + 0.3)
        let mut n = tests_support::fresh_night_for_tests(8);
        n.st.orders_30.clear();
        n.st.orders_30.push(1_400);
        n.st.up.heat = true;
        n.stats.done = 100;
        settle_system_fee(&mut n);
        assert_eq!(n.summary.system_fee, 70);
    }

    /// 系统服务费（DS-286）：换档当晚在夜报里提示。
    #[test]
    fn system_fee_tier_change_is_noted() {
        let mut n = tests_support::fresh_night_for_tests(9);
        n.st.orders_30.clear();
        n.st.orders_30.push(1_400); // 昨晚口径还在基础档
        n.stats.done = 100; // 近 30 晚合计 1,500 → 标准档
        settle_system_fee(&mut n);
        assert!(
            n.summary.notes.iter().any(|s| s.contains("系统升到标准档") && s.contains("每单 ¥0.4")),
            "换档提示：{:?}",
            n.summary.notes
        );
        // 单量掉回去，再提示一次（回到基础档）：窗口满 30 晚，最老的一晚（4,000 单）出窗
        n.summary.notes.clear();
        n.st.orders_30.clear();
        n.st.orders_30.push(4_000);
        while n.st.orders_30.len() < cfg().system.fee_window_nights as usize {
            n.st.orders_30.push(0);
        }
        n.stats.done = 0;
        n.stats.system_fee = 0;
        settle_system_fee(&mut n);
        assert!(n.summary.notes.iter().any(|s| s.contains("系统回到基础档")), "{:?}", n.summary.notes);
    }

    /// 客服（DS-285）：处理能力不足时，事项留到下一晚并扣口碑；summary 四个数对得上。
    #[test]
    fn backlog_follows_to_next_night_and_hurts_rating() {
        use crate::types::CaseKind;
        let mut n = tests_support::fresh_night_for_tests(5);
        // 个体户：老板 2 件、没有客服
        assert_eq!(n.st.staff.cs, 0);
        for _ in 0..3 {
            add_case(&mut n, CaseKind::Complaint, 1, None, 0, false);
        }
        let r0 = n.rating_r;
        settle_cases(&mut n);
        assert_eq!(n.summary.cases_new, 3);
        assert_eq!(n.summary.cases_handled, 2);
        assert_eq!(n.summary.cases_backlog, 1);
        assert_eq!(n.st.cases.len(), 1, "办不完的留到下一晚");
        assert!(n.rating_r < r0, "积压应让口碑向 3.0 靠");
        // 第二晚：新增 2 件，老板先办掉昨晚那件，再办今晚的一件
        n.st.day += 1;
        add_case(&mut n, CaseKind::Complaint, 1, None, 0, false);
        add_case(&mut n, CaseKind::Complaint, 1, None, 0, false);
        settle_cases(&mut n);
        assert_eq!(n.summary.cases_new, 2);
        assert_eq!(n.summary.cases_handled, 2);
        assert_eq!(n.summary.cases_backlog, 1);
        assert_eq!(n.summary.cases_avg7, 2.5, "近 7 晚日均 = (3 + 2) / 2");
    }

    /// 客服（DS-285）：积压满 escalate_nights 晚的事故让当事司机士气 -5，只升级一次。
    #[test]
    fn accident_escalates_once_after_three_nights() {
        use crate::types::{Case, CaseKind};
        let mut n = tests_support::fresh_night_for_tests(6);
        let id = n.st.drivers[0].id;
        n.st.drivers[0].morale = 70;
        let day = n.st.day;
        // 故意塞一件大工作量的事故（老板每晚 2 件办不完），放在队伍最前面
        n.st.cases.push(Case {
            kind: CaseKind::HeavyAccident,
            weight: 50,
            day,
            driver_id: Some(id),
            claim: 5000,
            sued: true, // 不再摇官司，本文只测士气
            escalated: false,
        });
        settle_cases(&mut n);
        assert_eq!(n.st.drivers[0].morale, 70, "还没满 3 晚不升级");
        n.st.day += cfg().staff.escalate_nights;
        settle_cases(&mut n);
        assert_eq!(n.st.drivers[0].morale, 70 + cfg().staff.escalate_morale);
        assert!(n.st.cases[0].escalated);
        // 再积一晚：已经升过级，不再扣
        n.st.day += 1;
        settle_cases(&mut n);
        assert_eq!(n.st.drivers[0].morale, 70 + cfg().staff.escalate_morale, "只升级一次");
    }

    /// 客服（DS-285）：老板自带 2 件，个体户阶段典型的一晚不招客服也不积压。
    #[test]
    fn solo_boss_handles_a_typical_early_night() {
        use crate::types::CaseKind;
        let mut n = tests_support::fresh_night_for_tests(7);
        add_case(&mut n, CaseKind::Complaint, 1, None, 0, false);
        add_case(&mut n, CaseKind::Incident, 1, None, 0, false);
        settle_cases(&mut n);
        assert_eq!(n.summary.cases_new, 2);
        assert_eq!(n.summary.cases_handled, 2);
        assert_eq!(n.summary.cases_backlog, 0);
        assert!(n.st.cases.is_empty());
        assert_eq!(n.summary.cases_avg7, 2.0);
        assert_eq!(n.summary.labor_cost, 0, "没雇人就没有人工成本");
    }

    /// 司管工资（DS-284）：不论出工与否，每晚按人数扣，进结算的 laborCost。
    #[test]
    fn manager_wages_are_charged_every_night() {
        let mut s = new_state();
        s.drivers.clear();
        s.staff.manager_post = true;
        let base = run_night(&s, &ctx(vec![], 0), 9, &[]);
        assert_eq!(base.summary.labor_cost, 0);
        s.staff.managers = 2;
        let paid = run_night(&s, &ctx(vec![], 0), 9, &[]);
        let wage = 2 * cfg().staff.manager_wage;
        assert_eq!(paid.summary.labor_cost, wage);
        assert_eq!(base.net - paid.net, wage, "工资应从净赚里扣掉");
    }

    /// 司管管理半径（DS-284）：1 名司管只覆盖前 8 名司机，第 9、10 名疲劳过线也不会被自动安排休息。
    #[test]
    fn manager_span_limits_auto_rest() {
        let mut n = tests_support::fresh_night_for_tests(42);
        // 补到 10 名出工司机（按入职先后，idx 就是覆盖顺序）
        while n.drivers.len() < 10 {
            let idx = n.st.drivers.len();
            let mut d = n.st.drivers[0].clone();
            d.id = 100 + idx as u32;
            d.name = format!("补{}", idx);
            n.st.drivers.push(d);
            n.drivers.push(driver::DriverRun {
                idx,
                state: driver::DrState::Idle,
                agent: driver::Agent::at(n.hq_ent),
                fat: 0.0,
                earn: 0.0,
                trips: 0,
                order: None,
                wait: 0.0,
                rest_until: 0.0,
                away_until: 0.0,
                away_to: String::new(),
                ret_tile: None,
                home: None,
                leave_after: false,
                on_min: 0.0,
                idle_min: 0.0,
                busy_min: 0.0,
                refuse_remote: false,
                idle_since: n.t,
                start_at: 0.0,
                leave_at: f64::MAX,
            });
        }
        // 1 名司管 × 半径 8 = 覆盖前 8 名
        n.st.staff.manager_post = true;
        n.st.staff.managers = 1;
        for d in &mut n.drivers {
            d.state = driver::DrState::Idle;
            d.wait = 0.0;
            d.fat = cfg().night.manager_rest + 0.1;
        }
        step(&mut n);
        for d in &n.drivers {
            assert_eq!(
                d.state == driver::DrState::Rest,
                d.idx < 8,
                "司机 idx={} 的自动休息判断不对",
                d.idx
            );
        }
        // 再雇一名：2 × 8 = 16，10 人全部覆盖
        n.st.staff.managers = 2;
        for d in &mut n.drivers {
            if d.state != driver::DrState::Rest {
                d.fat = cfg().night.manager_rest + 0.1;
            }
        }
        step(&mut n);
        assert!(n.drivers.iter().all(|d| d.state == driver::DrState::Rest), "再雇一名后应全部覆盖");
    }

    #[test]
    fn orders_spawn_only_after_first_minute() {
        // 时间按 tick 推进：t 到 18:01（tick 3 结束时）才处理第一个整分钟的生成
        let s = new_state();
        let out = run_prefix(&s, &ctx(vec![], 0), 42, 3);
        assert_eq!(out.trace.len(), 0, "18:00.75 之前不会有单");
        let out = run_prefix(&s, &ctx(vec![], 0), 42, 1200);
        assert!(out.trace.len() > 10, "到 23:00 应已生成不少单，得到 {}", out.trace.len());
        assert_eq!(out.trace[0].t0, out.trace[0].t0.floor());
        assert!(out.trace[0].t0 >= 1081.0);
    }
}

/// 客户/服务问题判断事件的内部单测（rw-spec 2026-11-20 §5；DS-158）。
/// 直接驱动 trigger_decision / apply_decision，覆盖每个事件的触发条件、
/// 每个选项的后果和超时默认（def）。
#[cfg(test)]
mod dec_tests {
    use super::*;
    use crate::rules::decisions::DECISIONS;

    fn fresh_night(seed: u32) -> Night {
        super::tests_support::fresh_night_for_tests(seed)
    }

    /// 钉在晴天平常周一（第 15 晚）开夜：ETA 几何和商圈占比的断言按好天气推的。
    fn fresh_sunny_night(seed: u32) -> Night {
        super::tests_support::fresh_night_for_tests_on(15, seed)
    }

    fn idx_of(k: &str) -> usize {
        DECISIONS.iter().position(|d| d.k == k).expect("事件在池里")
    }

    /// 一张手工订单。
    fn mk_order(id: u32, state: OrderState, t0: f64, d: Option<usize>, t_p: Option<f64>) -> Order {
        Order {
            id,
            kind: OrderKind::Normal,
            v: 0,
            dest_name: "测试目的地".into(),
            dest_ent: 0,
            path: vec![0, 1, 2],
            km: 5.0,
            fare: 50,
            pat: 16.0,
            t0,
            state,
            d,
            car: 0,
            t_p,
            care: false,
            surge: 1.0,
            platform: None,
        }
    }

    /// 推进到下一个批处理窗边界（含）为止，返回推进了几个 tick。
    fn step_to_batch(n: &mut Night) -> u32 {
        let target = n.next_batch;
        let mut k = 0;
        while n.t + 1e-9 < target {
            step(n);
            k += 1;
        }
        k
    }

    fn idle_at(n: &mut Night, tiles: &[u32]) {
        n.drivers.truncate(tiles.len());
        for (d, &t) in n.drivers.iter_mut().zip(tiles) {
            d.state = driver::DrState::Idle;
            d.wait = 0.0;
            d.fat = 0.0;
            d.agent = driver::Agent::at(t);
            d.idle_since = n.t;
        }
    }

    #[test]
    fn orders_wait_for_the_batch_boundary() {
        let mut n = fresh_night(41);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.orders = vec![mk_order(1, OrderState::Wait, n.t, None, None)];
        let w = cfg().dispatch.batch_win;
        assert_eq!(n.next_batch, cfg().night.night_start as f64 + w);
        step(&mut n); // 18:00.25，不在窗边界
        assert_eq!(n.orders[0].state, OrderState::Wait, "窗中间不派");
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Pick, "到窗边界一起派");
        assert_eq!(n.next_batch, cfg().night.night_start as f64 + 2.0 * w);
    }

    #[test]
    fn batch_minimises_total_pickup_not_first_come() {
        // 交叉用例：订单 1 离两个司机都近（司机 0 最近），订单 2 只有司机 0 够得着。
        // 逐单贪心按订单顺序先把司机 0 给了订单 1，订单 2 就派不出（只派出 1 单）；
        // KM 全局最优派出两单：司机 0 → 订单 2，司机 1 → 订单 1。
        let mut n = fresh_sunny_night(42);
        let c = city();
        // 找一对场所：a、b 之间司机 0 可达（≤ reach 格，骑车 ETA ≤ 派单上限 auto_range 分钟），
        // 且存在一个离 a 入口正好 3 格、但到 b 至少 reach + 1 格（ETA > 上限，司机 1 够不着）的格子。
        // reach = 上限 × 骑车速度（旧配置 18 × 1.8 → 32 格；速度改了这里跟着变）。
        let reach = (cfg().night.auto_range * city::config::cfg().travel.bike_speed).floor() as i32;
        let mut pick = None;
        for (ai, &a) in c.venues.iter().enumerate() {
            let fa = n.paths.field(c.lots[a].ent).clone();
            let Some(far) = (0..fa.len()).find(|&i| fa[i] == 3 * i32::from(path::FREE)) else {
                continue;
            };
            for &b in c.venues.iter().skip(ai + 1) {
                let fb = n.paths.field(c.lots[b].ent).clone();
                let d0_b = fb[c.lots[a].ent as usize];
                let d1_b = fb[far];
                if d0_b > 0 && d0_b <= reach * i32::from(path::FREE) && d1_b > reach * i32::from(path::FREE) {
                    pick = Some((a, b, far));
                    break;
                }
            }
            if pick.is_some() {
                break;
            }
        }
        let (a, b, far) = pick.expect("有一对满足交叉条件的场所");
        let a_ent = c.lots[a].ent;
        // 司机 0 在 a 入口，司机 1 在 a 入口 3 格外（背对 b 的方向）
        idle_at(&mut n, &[a_ent, far as u32]);
        let mut o1 = mk_order(1, OrderState::Wait, n.t, None, None);
        o1.v = a; // 订单 1 在 a：两个司机都够得着，司机 0 最近
        let mut o2 = mk_order(2, OrderState::Wait, n.t, None, None);
        o2.v = b; // 订单 2 在 b：只有司机 0 够得着
        n.orders = vec![o1, o2];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].d, Some(1), "订单 1 让给司机 1");
        assert_eq!(n.orders[1].d, Some(0), "订单 2 由够得着的司机 0 接");
    }

    #[test]
    fn tired_driver_is_not_sent_on_a_long_trip() {
        let mut n = fresh_night(43);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.st.drivers[n.drivers[0].idx].orders = 40; // 黄金，资格够
        n.st.drivers[n.drivers[0].idx].stars = 4.85;
        n.drivers[0].fat = 0.95;
        let mut long = mk_order(1, OrderState::Wait, n.t, None, None);
        long.kind = OrderKind::Long;
        long.km = 60.0;
        n.orders = vec![long];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Wait, "疲劳 0.95 跑不完 60 km");
    }

    #[test]
    fn no_remote_driver_skips_remote_orders_only() {
        let mut n = fresh_night(44);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.st.drivers[n.drivers[0].idx].no_remote = true;
        let mut far = mk_order(1, OrderState::Wait, n.t, None, None);
        far.km = cfg().dispatch.remote_km + 1.0;
        n.orders = vec![far];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Wait, "偏远单不派给他");
        n.orders[0].km = cfg().dispatch.remote_km - 1.0;
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Pick, "近单照派");
    }

    /// 两个司机：0 号离单子近一些，1 号远一些。返回派给了谁。
    fn near_vs_far(strategy: &str, setup: impl Fn(&mut Night)) -> Option<usize> {
        let mut n = fresh_sunny_night(45);
        let c = city();
        let v = c.venues[0];
        let ent = c.lots[v].ent;
        // 找一个离场所入口正好 3 格的可走格当「远一点」的位置：
        // 3 格 ETA ≈ 1.7 分钟，质量/空闲减免（3 分钟）刚好能盖过它，6 格就不行了。
        let f = n.paths.field(ent).clone();
        let far = (0..f.len()).find(|&i| f[i] == 3 * i32::from(path::FREE)).expect("场所入口 3 格外有可走格") as u32;
        idle_at(&mut n, &[ent, far]);
        n.st.dispatch_strategy = strategy.into();
        for d in &n.drivers {
            let m = &mut n.st.drivers[d.idx];
            m.stars = 4.6;
            m.orders = 0; // 都是青铜，等级减免相同
        }
        setup(&mut n);
        let mut o = mk_order(1, OrderState::Wait, n.t, None, None);
        o.v = v;
        n.orders = vec![o];
        step_to_batch(&mut n);
        n.orders[0].d
    }

    #[test]
    fn strategies_change_who_gets_the_order() {
        assert_eq!(near_vs_far("nearest", |_| {}), Some(0));
        // 全局均衡：只有一单时没有「拉平」可做，仍派最近的
        assert_eq!(near_vs_far("global", |_| {}), Some(0));
        // 高分保口碑：远一点的那个是 ★5.0（但仍是青铜：单数 0）
        assert_eq!(
            near_vs_far("quality", |n| {
                let i = n.drivers[1].idx;
                n.st.drivers[i].stars = 5.0;
            }),
            Some(1)
        );
        // 久未接单优先：远一点的那个已经空了 20 分钟，近的刚送完
        assert_eq!(
            near_vs_far("idle", |n| {
                n.drivers[1].idle_since = n.t - 20.0;
            }),
            Some(1)
        );
    }

    /// 性能探针（默认不跑）：`cargo test --release -p daijia perf_ -- --ignored --nocapture`。
    /// 看司机数增长时，一晚的逐 tick 耗时和单次批处理派单的耗时怎么涨。
    fn night_with_n_drivers(seed: u32, n_drivers: usize) -> Night {
        night_with_n_drivers_on(1, seed, n_drivers)
    }

    /// 第 `day` 晚、N 个司机的夜：商圈占比断言钉在晴天平常周一（第 15 晚）上。
    fn night_with_n_drivers_on(day: u32, seed: u32, n_drivers: usize) -> Night {
        let mut s = crate::types::new_state();
        crate::night::tests_support::set_night(&mut s, day);
        let tpl = s.drivers[0].clone();
        s.drivers = (0..n_drivers)
            .map(|i| {
                let mut d = tpl.clone();
                d.id = 1000 + i as u32;
                d.nights = 1;
                d.last_earn = 400;
                d
            })
            .collect();
        Night::new(s, NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }, seed)
    }

    #[test]
    #[ignore]
    fn perf_natural_night_scaling() {
        for &nd in &[4usize, 100, 300, 1000, 2000] {
            let mut n = night_with_n_drivers(7, nd);
            let (mut worst, mut total) = (0.0f64, 0.0f64);
            let ticks = 800;
            for _ in 0..ticks {
                let t0 = std::time::Instant::now();
                step(&mut n);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                total += ms;
                worst = worst.max(ms);
            }
            eprintln!(
                "perf natural drivers={nd:>5} ticks={ticks} avg={:.3}ms worst={:.2}ms orders={} done={}",
                total / f64::from(ticks),
                worst,
                n.orders.len(),
                n.stats.done
            );
        }
    }

    /// 司机从 18 点起陆续上线、到顶峰、再逐步下线：在线人数先升后降，下线的是先上线的。
    #[test]
    fn drivers_ramp_up_peak_and_wind_down() {
        let mut n = night_with_n_drivers(13, 60);
        let total = n.drivers.len();
        assert!(total >= 30, "夜里排得出足够多的司机来看曲线：{total}");
        // 上线 / 下线时刻是开夜时就定好的：先上线的先下线，且都在班次范围内
        let d = &cfg().night;
        for w in n.drivers.windows(2) {
            assert!(w[0].start_at <= w[1].start_at && w[0].leave_at <= w[1].leave_at);
        }
        assert_eq!(n.drivers[0].start_at, d.night_start as f64, "第一个 18:00 整上线");
        assert!(n.drivers.last().unwrap().start_at < d.night_start as f64 + d.ramp_up_min);
        assert!(n.drivers.iter().all(|x| x.leave_at <= d.night_end as f64));
        let online = |n: &Night| n.drivers.iter().filter(|x| x.wait <= 0.0 && x.state != driver::DrState::Off).count();
        let at = |n: &mut Night, hour: f64| {
            while n.t < hour * 60.0 {
                step(n);
            }
            online(n)
        };
        let early = at(&mut n, 18.0 + 0.5);
        let peak = at(&mut n, 21.5);
        let late = at(&mut n, 29.5);
        assert!(early < peak / 2, "开夜半小时只有少数上线：{early} vs 顶峰 {peak}");
        assert!(late < peak / 2, "收工前大半已下线：{late} vs 顶峰 {peak}");
    }

    /// 派单完整性：一批跑完后，不能还剩着「有空闲司机能接」的等待订单（最大匹配没有可增广的路）。
    #[test]
    fn batch_leaves_no_order_that_a_free_driver_could_take() {
        let c = city();
        for strategy in ["nearest", "global"] {
            for &(nd, no) in &[(40usize, 25usize), (120, 60), (30, 80)] {
                let mut n = night_with_n_drivers(21, nd);
                let f0 = n.paths.field(c.lots[c.venues[0]].ent).clone();
                let walk: Vec<u32> = (0..f0.len() as u32).filter(|&i| f0[i as usize] >= 0).collect();
                let nd = n.drivers.len();
                let tiles: Vec<u32> = (0..nd).map(|i| walk[(i * 7919 + 13) % walk.len()]).collect();
                idle_at(&mut n, &tiles);
                n.st.dispatch_strategy = strategy.into();
                n.orders = (0..no)
                    .map(|i| {
                        let mut o = mk_order(i as u32 + 1, OrderState::Wait, n.t, None, None);
                        o.v = c.venues[(i * 5) % c.venues.len()];
                        o
                    })
                    .collect();
                dispatch::run_batch(&mut n);
                let cap = cfg().night.auto_range;
                let fat_cap = cfg().dispatch.fat_cap;
                for o in n.orders.iter().filter(|o| o.state == OrderState::Wait) {
                    let f = n.paths.field(c.lots[o.v].ent).clone();
                    for di in 0..n.drivers.len() {
                        if !driver::avail(&n.drivers[di]) {
                            continue;
                        }
                        assert!(
                            dispatch::feasible_eta(&n, di, o, &f, cap, fat_cap).is_none(),
                            "{strategy} {nd} 司机 {no} 单：订单 {} 还在等，空闲司机 {di} 却能接",
                            o.id
                        );
                    }
                }
            }
        }
    }

    /// 探针（默认不跑）：真实生成一批订单（含 VIP / 长途 / 偏远），一批派完后，没派出去的单是什么原因。
    /// `cargo test --release -p daijia probe_unassigned -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn probe_unassigned_reasons() {
        use city::Zone;
        let c = city();
        let cap = cfg().night.auto_range;
        let fat_cap = cfg().dispatch.fat_cap;
        for &(nd, no) in &[(150usize, 40usize), (150, 120), (600, 120)] {
            let mut n = night_with_n_drivers(33, nd);
            let f0 = n.paths.field(c.lots[c.venues[0]].ent).clone();
            let walk: Vec<u32> = (0..f0.len() as u32).filter(|&i| f0[i as usize] >= 0).collect();
            let nd = n.drivers.len();
            let tiles: Vec<u32> = (0..nd).map(|i| walk[(i * 7919 + 13) % walk.len()]).collect();
            idle_at(&mut n, &tiles);
            n.orders.clear();
            let zones = [Zone::Food, Zone::Night, Zone::Snack, Zone::Hotel, Zone::Cbd];
            for i in 0..no {
                spawn::spawn_order(&mut n, zones[i % zones.len()], false);
            }
            let total = n.orders.len();
            dispatch::run_batch(&mut n);
            let (mut tier_blocked, mut far, mut other) = (0, 0, 0);
            let mut kinds = std::collections::BTreeMap::new();
            let left: Vec<usize> = (0..n.orders.len()).filter(|&i| n.orders[i].state == OrderState::Wait).collect();
            for &oi in &left {
                let o = &n.orders[oi];
                *kinds.entry(format!("{:?}", o.kind)).or_insert(0) += 1;
                let f = n.paths.field(c.lots[o.v].ent).clone();
                let any_free = (0..n.drivers.len()).any(|di| driver::avail(&n.drivers[di]) && dispatch::feasible_eta(&n, di, o, &f, cap, fat_cap).is_some());
                // 去掉等级门槛再看：能接就是被等级挡了
                let mut relaxed = o.clone();
                relaxed.kind = OrderKind::Normal;
                let any_if_normal = (0..n.drivers.len()).any(|di| driver::avail(&n.drivers[di]) && dispatch::feasible_eta(&n, di, &relaxed, &f, cap, fat_cap).is_some());
                if any_free {
                    other += 1; // 不该出现
                } else if any_if_normal {
                    tier_blocked += 1;
                } else {
                    far += 1;
                }
            }
            eprintln!(
                "unassigned drivers={nd} orders={total}: 剩 {} 单（按类型 {:?}）→ 被等级门槛挡 {tier_blocked}，范围内没有空闲司机 {far}，该派没派 {other}",
                left.len(),
                kinds
            );
        }
    }

    /// 司机多时按需求聚到热点：19 点餐饮是绝对热点，夜宵 / 酒吧几乎没单，不能每个商圈各分 20%。
    #[test]
    fn idle_drivers_gather_in_proportion_to_demand() {
        let c = city();
        let mut n = night_with_n_drivers_on(15, 11, 200);
        n.t = 19.0 * 60.0;
        // 司机散在城里各处（夜里的常态），不是全挤在总部门口：这样看到的是需求在起作用，不是出发点
        let f0 = n.paths.field(c.lots[c.venues[0]].ent).clone();
        let walk: Vec<u32> = (0..f0.len() as u32).filter(|&i| f0[i as usize] >= 0).collect();
        let total = n.drivers.len();
        for (i, d) in n.drivers.iter_mut().enumerate() {
            d.state = driver::DrState::Idle;
            d.agent = driver::Agent::at(walk[(i * 7919 + 13) % walk.len()]);
            d.home = None;
        }
        for di in 0..total {
            driver::send_to_hot(&mut n, di);
        }
        let share = |zs: &[city::Zone]| {
            n.drivers.iter().filter(|d| zs.contains(&c.lots[d.home.unwrap()].z)).count() as f64 / total as f64
        };
        use city::Zone;
        // 19 点餐饮占需求 78%：它的司机占比要明显高于任何别的商圈，夜宵 / 酒吧几乎没单
        let food = share(&[Zone::Food]);
        for z in [Zone::Cbd, Zone::Hotel, Zone::Night, Zone::Snack] {
            assert!(food > 1.5 * share(&[z]), "餐饮 {food} 应远多于 {z:?} {}", share(&[z]));
        }
        assert!(food > 0.4, "餐饮占需求大头：{food}");
        assert!(share(&[Zone::Night, Zone::Snack]) < 0.12, "19 点夜宵 / 酒吧没什么单：{}", share(&[Zone::Night, Zone::Snack]));
    }

    /// 探针（默认不跑）：N 个空闲司机依次挑热区，看各商圈分到的司机占比和需求占比是否对得上。
    /// `cargo test --release -p daijia probe_hotspot -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn probe_hotspot_distribution() {
        let c = city();
        let dow = 2usize;
        for &nd in &[12usize, 100, 500, 1000] {
            for &hour in &[19.0f64, 22.0, 26.0] {
                let mut n = night_with_n_drivers(11, nd);
                n.t = hour * 60.0;
                let ent = n.hq_ent;
                for d in n.drivers.iter_mut() {
                    d.state = driver::DrState::Idle;
                    d.agent = driver::Agent::at(ent);
                    d.home = None;
                }
                let nd = n.drivers.len(); // 夜里实际排得出来的司机数（可能比存档里的少）
                for di in 0..nd {
                    driver::send_to_hot(&mut n, di);
                }
                let mut by_zone: std::collections::BTreeMap<String, (usize, f64)> = std::collections::BTreeMap::new();
                let mut gsum = 0.0;
                for &v in c.venues.iter() {
                    let z = c.lots[v].z;
                    let g = crate::rules::demand::g_for_context(z, n.t + cfg().drivers.hot_lookahead, dow, false, false);
                    gsum += g;
                    by_zone.entry(format!("{z:?}")).or_insert((0, 0.0)).1 += g;
                }
                for d in &n.drivers {
                    let z = c.lots[d.home.unwrap()].z;
                    by_zone.get_mut(&format!("{z:?}")).unwrap().0 += 1;
                }
                let line: Vec<String> = by_zone
                    .iter()
                    .map(|(z, (k, g))| format!("{z}:{:.0}%/{:.0}%", 100.0 * *k as f64 / nd as f64, 100.0 * g / gsum))
                    .collect();
                eprintln!("hotspot drivers={nd:>5} hour={hour:>4} 司机占比/需求占比  {}", line.join("  "));
                // 街区分布：司机在中心 3×3 街区的占比 vs 订单预期占比（订单按街区权重抽场所）
                let inner = |cell: i8| {
                    let (r, col) = (cell / 5, cell % 5);
                    (1..=3).contains(&r) && (1..=3).contains(&col)
                };
                let d_inner = n.drivers.iter().filter(|d| inner(c.lot_cell[d.home.unwrap()])).count() as f64 / nd as f64;
                let mut exp_inner = 0.0;
                let mut exp_all = 0.0;
                for &z in &[city::Zone::Food, city::Zone::Night, city::Zone::Snack, city::Zone::Hotel, city::Zone::Cbd] {
                    let g = crate::rules::demand::g_for_context(z, n.t + cfg().drivers.hot_lookahead, dow, false, false);
                    let ws = crate::night::spawn::venue_weights(&n, z);
                    let tw: f64 = ws.iter().map(|x| x.1).sum();
                    for (v, w) in ws {
                        exp_all += g * w / tw;
                        if inner(c.lot_cell[v]) {
                            exp_inner += g * w / tw;
                        }
                    }
                }
                eprintln!("hotspot   中心3×3街区：司机 {:.0}% / 订单预期 {:.0}%", 100.0 * d_inner, 100.0 * exp_inner / exp_all);
            }
        }
    }

    #[test]
    #[ignore]
    fn perf_backlog_batch_scaling() {
        let c = city();
        for strategy in ["nearest", "global"] {
            for &(nd, no) in &[(100usize, 50usize), (300, 150), (1000, 300), (1000, 1000), (2000, 2000)] {
                let mut n = night_with_n_drivers(9, nd);
                let f = n.paths.field(c.lots[c.venues[0]].ent).clone();
                let walk: Vec<u32> = (0..f.len() as u32).filter(|&i| f[i as usize] >= 0).collect();
                let tiles: Vec<u32> = (0..nd).map(|i| walk[(i * 7919) % walk.len()]).collect();
                idle_at(&mut n, &tiles);
                n.st.dispatch_strategy = strategy.into();
                n.orders = (0..no)
                    .map(|i| {
                        let mut o = mk_order(i as u32 + 1, OrderState::Wait, n.t, None, None);
                        o.v = c.venues[i % c.venues.len()];
                        o
                    })
                    .collect();
                let t0 = std::time::Instant::now();
                dispatch::run_batch(&mut n);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                let assigned = n.orders.iter().filter(|o| o.state != OrderState::Wait).count();
                eprintln!("perf batch {strategy:>7} drivers={nd:>5} waiting={no:>5} -> {ms:>9.2}ms assigned={assigned}");
            }
        }
    }

    /// 全局均衡爆单时每个 tick 一批；单子少时仍按常规窗。
    #[test]
    fn global_strategy_batch_cadence_follows_order_volume() {
        let c = city();
        let ent = c.lots[c.venues[0]].ent;
        let window_after_batch = |strategy: &str, orders: usize| {
            let mut n = fresh_night(47);
            idle_at(&mut n, &[ent]);
            n.st.dispatch_strategy = strategy.into();
            n.orders = (0..orders).map(|i| mk_order(i as u32 + 1, OrderState::Wait, n.t, None, None)).collect();
            let before = n.next_batch;
            step_to_batch(&mut n);
            n.next_batch - before
        };
        let d = &cfg().dispatch;
        let burst = d.global_burst_pool as usize;
        assert!((window_after_batch("global", burst) - d.global_burst_win).abs() < 1e-9);
        assert!((window_after_batch("global", 1) - d.batch_win).abs() < 1e-9);
        assert!((window_after_batch("nearest", burst) - d.batch_win).abs() < 1e-9);
    }

    #[test]
    fn batch_is_deterministic() {
        let run = || {
            let mut n = fresh_night(46);
            for _ in 0..400 {
                step(&mut n);
            }
            (n.stats.done, n.stats.lost, n.orders.iter().map(|o| (o.id, o.d)).collect::<Vec<_>>())
        };
        assert_eq!(run(), run());
    }

    /// 让抽签型事件必然触发：换种子重开夜直到摇中（概率 ≥0.8%，几十次内必中）。
    fn force_trigger(k: &str, setup: impl Fn(&mut Night)) -> (Night, u32) {
        for seed in 1..=2000u32 {
            let mut n = fresh_night(seed);
            setup(&mut n);
            let before = n.rng.frac(); // 只为确认 rng 可用；实际消耗在 trigger 里
            let _ = before;
            trigger_decision(&mut n, idx_of(k));
            if n.dec.is_some() {
                return (n, seed);
            }
        }
        panic!("{k} 在 2000 个种子里都没触发");
    }

    #[test]
    fn late_care_triggers_on_long_wait_and_costs_coupon() {
        // 触发：等 ≥10 分钟还没派出去、没安抚过
        let mut n = fresh_night(11);
        n.orders = vec![mk_order(7, OrderState::Wait, n.t - 11.0, None, None)];
        trigger_decision(&mut n, idx_of("lateCare"));
        let dec = n.dec.clone().expect("应挂起");
        assert_eq!(dec.ord, Some(7));
        assert_eq!(dec.dr, None);

        // A 送 ¥15 券：现金 -15 进运营开销、该单耐心 +6、口碑向好
        let cash0 = n.st.cash;
        let r0 = n.rating_r;
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - 15);
        assert_eq!(n.stats.ops_cost, 15);
        assert_eq!(n.orders[0].pat, 22.0);
        assert!(n.orders[0].care);
        assert!(n.rating_r > r0, "送券口碑向好");

        // B 不送：口碑受损、不花钱；已安抚过的单不会再触发
        let mut n = fresh_night(11);
        n.orders = vec![mk_order(7, OrderState::Wait, n.t - 11.0, None, None)];
        trigger_decision(&mut n, idx_of("lateCare"));
        assert!(n.dec.is_some());
        let r0 = n.rating_r;
        apply_decision(&mut n, 1);
        assert!(n.rating_r < r0);
        assert_eq!(n.st.cash, 3000);
        assert!(n.orders[0].care);
        n.dec = Some(PendingDec { def_idx: idx_of("lateCare"), dr: None, ord: Some(7), t0: n.t });
        trigger_decision(&mut n, idx_of("lateCare"));
        // 直接再触发一次：单已 care，丢弃（这里手动清掉挂起再验条件路径）
        // 等待不足 10 分钟的单也不触发
        n.dec = None;
        n.orders = vec![mk_order(8, OrderState::Wait, n.t - 5.0, None, None)];
        trigger_decision(&mut n, idx_of("lateCare"));
        assert!(n.dec.is_none(), "等了 5 分钟不触发");
        // 默认项 = A（送券）
        assert_eq!(DECISIONS[idx_of("lateCare")].def, 0);
    }

    #[test]
    fn hurt_needs_bad_weather_and_rolls_twenty_percent() {
        // 好天气：直接丢弃
        let mut n = fresh_night(3);
        n.bad_wx = false;
        trigger_decision(&mut n, idx_of("hurt"));
        assert!(n.dec.is_none(), "好天气不出摔伤");

        // 恶劣天气 + 摇中：A 收工 + ¥100 安慰金 + 全员士气 +6
        let (mut n, _) = force_trigger("hurt", |n| {
            n.bad_wx = true;
        });
        let dec = n.dec.clone().expect("摇中后挂起");
        let dr = dec.dr.expect("有当事司机");
        let cash0 = n.st.cash;
        let m0 = n.st.drivers[0].morale;
        apply_decision(&mut n, 0);
        assert_eq!(n.drivers[dr].state, driver::DrState::Off);
        assert_eq!(n.st.cash, cash0 - 100);
        assert_eq!(n.stats.ops_cost, 100);
        assert_eq!(n.st.drivers[0].morale, m0 + 6, "全员士气 +6");

        // B 让他撑着：疲劳 +0.15、全员士气 -8
        let (mut n, _) = force_trigger("hurt", |n| {
            n.bad_wx = true;
        });
        let dr = n.dec.as_ref().unwrap().dr.unwrap();
        let fat0 = n.drivers[dr].fat;
        let _ = dr;
        let m0 = n.st.drivers[0].morale;
        apply_decision(&mut n, 1);
        assert!((n.drivers[dr].fat - fat0 - 0.15).abs() < 1e-9);
        assert_eq!(n.st.drivers[0].morale, m0 - 8);
        assert_eq!(DECISIONS[idx_of("hurt")].def, 0);
    }

    #[test]
    fn breakdown_reassigns_or_refunds() {
        // 没有行程中的单：丢弃
        let mut n = fresh_night(5);
        trigger_decision(&mut n, idx_of("breakdown"));
        assert!(n.dec.is_none());

        // 有行程中的单 + 摇中 3%
        let (mut n, _) = force_trigger("breakdown", |n| {
            n.orders = vec![mk_order(3, OrderState::Ride, n.t - 30.0, Some(0), Some(n.t - 12.0))];
            n.drivers[1].wait = 0.0; // 有一名可派的空闲司机
        });
        assert_eq!(n.dec.as_ref().unwrap().ord, Some(3));

        // A 就近改派：当事司机停在原地变空闲，单转给空闲司机（1 号在这里是空闲的）
        // 先把 1 号摆成可派：初始所有司机 Returning 且 wait<=0 的都 avail。
        let cash0 = n.st.cash;
        let r0 = n.rating_r;
        apply_decision(&mut n, 0);
        assert_eq!(n.drivers[0].state, driver::DrState::Idle, "抛锚司机停原地");
        let new_d = n.orders[0].d.expect("单还在");
        assert_ne!(new_d, 0, "转给了别的司机");
        assert_eq!(n.drivers[new_d].order, Some(3));
        assert_eq!(n.st.cash, cash0, "改派不花钱");
        assert!(n.rating_r < r0, "口碑 -0.05");

        // B 退单赔 ¥30：单删除、计丢单、现金 -30
        let (mut n, _) = force_trigger("breakdown", |n| {
            n.orders = vec![mk_order(3, OrderState::Ride, n.t - 30.0, Some(0), Some(n.t - 12.0))];
        });
        let cash0 = n.st.cash;
        let lost0 = n.stats.lost;
        apply_decision(&mut n, 1);
        assert!(n.orders.is_empty());
        assert_eq!(n.stats.lost, lost0 + 1);
        assert_eq!(n.st.cash, cash0 - 30);
        assert_eq!(n.stats.ops_cost, 30);
        assert_eq!(DECISIONS[idx_of("breakdown")].def, 0);
    }

    #[test]
    fn rude_needs_three_orders_and_low_star_driver() {
        // 今晚不足 3 单：不触发
        let mut n = fresh_night(7);
        n.stats.done = 2;
        n.st.drivers[0].stars = 4.6;
        trigger_decision(&mut n, idx_of("rude"));
        assert!(n.dec.is_none());

        // ≥3 单但没有低星司机（全 ★4.8 ≥4.75）：不触发
        n.stats.done = 3;
        for d in n.st.drivers.iter_mut() {
            d.stars = 4.8;
        }
        trigger_decision(&mut n, idx_of("rude"));
        assert!(n.dec.is_none());

        // ≥3 单且只有 2 号 ★<4.75：触发，主角就是 2 号（去掉错峰等待，才算在岗）
        for (i, d) in n.st.drivers.iter_mut().enumerate() {
            d.stars = if i == 2 { 4.6 } else { 4.8 };
        }
        n.drivers[2].wait = 0.0;
        trigger_decision(&mut n, idx_of("rude"));
        let dr = n.dec.as_ref().and_then(|d| d.dr).expect("挂起且有主角");
        assert_eq!(n.drivers[dr].idx, 2);

        // A 道歉送 ¥20 券
        let cash0 = n.st.cash;
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - 20);
        assert_eq!(n.stats.ops_cost, 20);

        // B 批评：士气 -12
        let mut n = fresh_night(7);
        n.stats.done = 3;
        for (i, d) in n.st.drivers.iter_mut().enumerate() {
            d.stars = if i == 2 { 4.6 } else { 4.8 };
        }
        n.drivers[2].wait = 0.0;
        trigger_decision(&mut n, idx_of("rude"));
        let m0 = n.st.drivers[2].morale;
        apply_decision(&mut n, 1);
        assert_eq!(n.st.drivers[2].morale, m0 - 12);

        // C 送培训：¥300、★+0.15 封顶 5.0（三选项事件，choice 2 合法）
        let mut n = fresh_night(7);
        n.stats.done = 3;
        for (i, d) in n.st.drivers.iter_mut().enumerate() {
            d.stars = if i == 2 { 4.6 } else { 4.8 };
        }
        n.drivers[2].wait = 0.0;
        trigger_decision(&mut n, idx_of("rude"));
        let cash0 = n.st.cash;
        apply_decision(&mut n, 2);
        assert_eq!(n.st.cash, cash0 - 300);
        assert_eq!(n.stats.ops_cost, 300);
        assert!((n.st.drivers[2].stars - 4.75).abs() < 1e-9);
        // 4.6 的司机经 C 到 4.75（事件只挑 ★<4.7 的司机，不会触顶）
        let mut n = fresh_night(7);
        n.stats.done = 3;
        for (i, d) in n.st.drivers.iter_mut().enumerate() {
            d.stars = if i == 2 { 4.6 } else { 4.8 };
        }
        n.drivers[2].wait = 0.0;
        trigger_decision(&mut n, idx_of("rude"));
        apply_decision(&mut n, 2);
        assert!((n.st.drivers[2].stars - 4.75).abs() < 1e-9);
        assert_eq!(DECISIONS[idx_of("rude")].def, 0);
    }

    #[test]
    fn damage_and_accident_need_a_completed_long_order() {
        // 没有长途完成：丢弃
        let mut n = fresh_night(9);
        trigger_decision(&mut n, idx_of("damage"));
        assert!(n.dec.is_none());
        trigger_decision(&mut n, idx_of("accident"));
        assert!(n.dec.is_none());

        // damage（8%）：A 走保险 -200；B 私了 -120 + 口碑降；C 拒赔口碑大跌 + 士气 -10
        let (mut n, _) = force_trigger("damage", |n| {
            n.last_long = Some(0);
        });
        assert_eq!(n.dec.as_ref().unwrap().dr, Some(0));
        let cash0 = n.st.cash;
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - 200);
        assert_eq!(n.stats.ops_cost, 200);

        let (mut n, _) = force_trigger("damage", |n| {
            n.last_long = Some(0);
        });
        let r0 = n.rating_r;
        let cash0 = n.st.cash;
        apply_decision(&mut n, 1);
        assert_eq!(n.st.cash, cash0 - 120);
        assert!(n.rating_r < r0);

        let (mut n, _) = force_trigger("damage", |n| {
            n.last_long = Some(0);
        });
        let r0 = n.rating_r;
        let m0 = n.st.drivers[n.drivers[0].idx].morale;
        apply_decision(&mut n, 2);
        assert_eq!(n.st.cash, 3000, "拒赔不花钱");
        assert!(n.rating_r < r0, "口碑大跌");
        assert_eq!(n.st.drivers[n.drivers[0].idx].morale, m0 - 10);

        // accident（0.8%）：A 私了 -400；B 走流程 -150 + 口碑降更多
        let (mut n, _) = force_trigger("accident", |n| {
            n.last_long = Some(1);
        });
        assert_eq!(n.dec.as_ref().unwrap().dr, Some(1));
        let cash0 = n.st.cash;
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - 400);

        let (mut n, _) = force_trigger("accident", |n| {
            n.last_long = Some(1);
        });
        let r0 = n.rating_r;
        let cash0 = n.st.cash;
        apply_decision(&mut n, 1);
        assert_eq!(n.st.cash, cash0 - 150);
        assert!(n.rating_r < r0);
        // 两个事件的默认都是 A
        assert_eq!(DECISIONS[idx_of("damage")].def, 0);
        assert_eq!(DECISIONS[idx_of("accident")].def, 0);
    }

    #[test]
    fn decide_choice_is_validated_against_event_options() {
        let mut n = fresh_night(13);
        // 三选项事件：choice 2 合法、3 非法
        n.dec = Some(PendingDec { def_idx: idx_of("rude"), dr: None, ord: None, t0: n.t });
        assert!(apply_input(&mut n, &Input::Decide { tick: 0, choice: 2 }, 0));
        n.dec = Some(PendingDec { def_idx: idx_of("rude"), dr: None, ord: None, t0: n.t });
        assert!(!apply_input(&mut n, &Input::Decide { tick: 0, choice: 3 }, 0));
        // 两选项事件：choice 2 非法
        n.dec = Some(PendingDec { def_idx: idx_of("lateCare"), dr: None, ord: None, t0: n.t });
        assert!(!apply_input(&mut n, &Input::Decide { tick: 0, choice: 2 }, 0));
    }

    #[test]
    fn pending_decision_at_night_end_walks_the_default() {
        // 「跑完今晚」的口径：收工时还挂着的拍板走 def（damage 默认 A，¥200 进运营开销）
        let mut n = fresh_night(17);
        n.dec = Some(PendingDec { def_idx: idx_of("damage"), dr: None, ord: None, t0: n.t });
        let cash0 = n.st.cash;
        let _ = end_night(&mut n);
        assert!(n.dec.is_none(), "收工后没有挂起");
        // 默认 A 走保险 -200，完成 0 单保险为 0；房租每晚照付（DS-451 机制）
        let rent = cfg().economy.rent_per_night;
        assert_eq!(n.st.cash, cash0 - 200 - rent);
        assert_eq!(n.summary.ops_cost, 200 + rent);
        assert_eq!(n.summary.decs, n.stats.decs);
    }

    #[test]
    fn insurance_is_charged_per_completed_order_and_zero_when_no_orders() {
        // 0 单时即使有 4 名司机出工，保险也为 0
        let mut n0 = fresh_night(21);
        let cash0 = n0.st.cash;
        let _ = end_night(&mut n0);
        assert_eq!(n0.summary.ins, 0);
        // 现金只动了每晚房租（DS-451 机制）
        assert_eq!(n0.st.cash, cash0 - cfg().economy.rent_per_night);

        // 保险是司机出：5 单各代扣一份（finish 逐单累计进 stats.reserve），公司现金不因保险减少
        let mut n5 = fresh_night(23);
        n5.stats.done = 5;
        n5.stats.reserve = 5 * cfg().insurance.per_order;
        let c5 = n5.st.cash;
        let _ = end_night(&mut n5);
        assert_eq!(n5.summary.ins, 5 * cfg().insurance.per_order);
        assert!(
            n5.st.cash >= c5 - n5.summary.ops_cost - n5.summary.system_fee - n5.summary.labor_cost,
            "保险不该从公司现金里扣"
        );

        // 同样完成 5 单，2 名司机与 4 名司机的按单保费一样：保费跟单走，不跟人头
        let mut n2 = fresh_night(22);
        n2.drivers.truncate(2);
        n2.stats.done = 5;
        n2.stats.reserve = 5 * cfg().insurance.per_order;
        let _ = end_night(&mut n2);

        let mut n4 = fresh_night(22);
        n4.stats.done = 5;
        n4.stats.reserve = 5 * cfg().insurance.per_order;
        let _ = end_night(&mut n4);

        assert_eq!(n2.summary.ins, 5 * cfg().insurance.per_order);
        assert_eq!(n4.summary.ins, 5 * cfg().insurance.per_order);
    }

    #[test]
    fn same_distance_auto_dispatch_prefers_higher_tier() {
        let mut n = fresh_night(31);
        n.drivers.truncate(2);
        // 0 号青铜，1 号黄金；放在同一格且同技能同疲劳
        n.st.drivers[0].stars = 4.7;
        n.st.drivers[0].orders = 0;
        n.st.drivers[1].stars = 4.85;
        n.st.drivers[1].orders = 35;
        let same_tile = city().lots[0].ent;
        for d in &mut n.drivers {
            d.state = driver::DrState::Idle;
            d.wait = 0.0;
            d.fat = 0.0;
            d.agent = driver::Agent::at(same_tile);
        }
        n.orders = vec![mk_order(1, OrderState::Wait, n.t, None, None)];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].d, Some(1), "同距离应优先派给黄金司机");
    }

    #[test]
    fn starved_driver_loses_morale_at_end_of_night() {
        let mut n = fresh_night(51);
        n.drivers.truncate(2);
        // 两人都在岗一整晚；0 号只跑了 2 单，1 号跑了 6 单
        n.stats.work_t = 0.0;
        n.drivers[0].trips = 2;
        n.drivers[1].trips = 6;
        for d in &mut n.drivers {
            d.earn = 150.0; // 收入在 80–260 之间，不吃收入的士气加减
            d.fat = 0.5;
        }
        n.t = cfg().night.night_end as f64; // 在岗满 12 小时
        let i0 = n.drivers[0].idx;
        let i1 = n.drivers[1].idx;
        let m0 = n.st.drivers[i0].morale;
        let m1 = n.st.drivers[i1].morale;
        end_night(&mut n);
        let d0 = n.st.drivers[i0].morale - m0;
        let d1 = n.st.drivers[i1].morale - m1;
        assert_eq!(d0 - d1, -cfg().dispatch.starve_morale, "干坐的多扣 starve_morale");
        assert_eq!(n.summary.starved, 1);
        assert!(
            n.summary.notes.iter().any(|s| s.contains(crate::rules::characters::DISPATCHER_NAME)),
            "晨报里有小周点名干坐的一句"
        );
    }

    #[test]
    fn vip_and_long_orders_require_gold_tier() {
        let mut n = fresh_night(32);
        n.drivers.truncate(2);
        // 0 号白银（★4.75, 10单），1 号黄金（★4.85, 22单）
        n.st.drivers[0].stars = 4.75;
        n.st.drivers[0].orders = 10;
        n.st.drivers[1].stars = 4.85;
        n.st.drivers[1].orders = 22;
        let same_tile = city().lots[0].ent;
        for d in &mut n.drivers {
            d.state = driver::DrState::Idle;
            d.wait = 0.0;
            d.fat = 0.0;
            d.agent = driver::Agent::at(same_tile);
        }
        let mut vip = mk_order(1, OrderState::Wait, n.t, None, None);
        vip.kind = OrderKind::Vip;
        let mut long = mk_order(2, OrderState::Wait, n.t, None, None);
        long.kind = OrderKind::Long;
        n.orders = vec![vip, long];

        // 白银司机不能接 VIP / 长途
        assert!(!driver::assign(&mut n, 1, 0));
        assert!(!driver::assign(&mut n, 2, 0));
        // 黄金司机可以接 VIP / 长途
        assert!(driver::assign(&mut n, 1, 1));
        n.drivers[1].state = driver::DrState::Idle;
        n.drivers[1].order = None;
        assert!(driver::assign(&mut n, 2, 1));
    }

    #[test]
    fn tier_take_overrides_commission_morale_and_accumulates_orders() {
        let mut n = fresh_night(33);
        n.drivers.truncate(2);
        n.st.drivers[0].stars = 4.7;
        n.st.drivers[0].orders = 0; // 青铜
        n.st.drivers[1].stars = 4.85;
        n.st.drivers[1].orders = 35; // 黄金
        n.st.tier_takes[DriverTier::Bronze.idx()] = Some(3); // 20% 抽成 (dm = -4)
        n.st.tier_takes[DriverTier::Gold.idx()] = Some(1);   // 10% 抽成 (dm = +5)

        let mut o0 = mk_order(10, OrderState::Ride, n.t - 5.0, Some(0), Some(n.t - 3.0));
        o0.fare = 100;
        let mut o1 = mk_order(11, OrderState::Ride, n.t - 5.0, Some(1), Some(n.t - 3.0));
        o1.fare = 100;
        n.orders = vec![o0, o1];
        n.drivers[0].order = Some(10);
        n.drivers[1].order = Some(11);

        driver::finish(&mut n, 0);
        driver::finish(&mut n, 1);

        // 100 * 0.8 - 5 - 3 = 72（青铜 20%，每单保险 ¥3 司机出）；100 * 0.9 - 5 - 3 = 82（黄金 10%）
        assert!((n.drivers[0].earn - 72.0).abs() < 1e-6);
        assert!((n.drivers[1].earn - 82.0).abs() < 1e-6);

        // v46 留存：青铜司机在线一整晚、大半时间空驶，按时薪和空驶率掂量；
        // 黄金司机在线不到 retention.min_online_min，今晚不计入，只吃抽成档
        n.drivers[0].on_min = 720.0;
        n.drivers[0].idle_min = 600.0;
        n.drivers[0].busy_min = 120.0;
        let m0_before = n.st.drivers[0].morale;
        let m1_before = n.st.drivers[1].morale;
        let _ = end_night(&mut n);
        assert_eq!(n.st.drivers[0].orders, 1);
        assert_eq!(n.st.drivers[1].orders, 36);
        let hourly = 72.0 / 12.0;
        let idle = 600.0 / 720.0;
        assert!((n.st.drivers[0].income_ema - hourly).abs() < 1e-9);
        let dm0 = crate::rules::retention::income_morale(hourly) + crate::rules::retention::idle_morale(idle);
        assert!(dm0 < 0, "时薪远低于预期、空驶率高，留存项为负");
        assert_eq!(n.st.drivers[0].morale, m0_before - 4 + dm0);
        assert_eq!(n.st.drivers[1].income_ema, 0.0, "在线太短不计入");
        assert_eq!(n.st.drivers[1].morale, m1_before + 5);
    }

    #[test]
    fn shift_ends_at_6am_and_spawns_stop_at_530() {
        assert_eq!(cfg().night.night_end, 30 * 60);
        assert_eq!(cfg().night.spawn_end, 29 * 60 + 30);
        assert_eq!(TICKS, 2880);
        let st = crate::types::new_state();
        let ctx = crate::types::NightCtx { owned_slots: vec![], fare_bonus_pct: 0 };
        let out = super::run_prefix(&st, &ctx, 2026, TICKS);
        assert_eq!(out.t, cfg().night.night_end as f64);
        assert!(
            out.trace.iter().all(|s| s.burst || s.t0 < cfg().night.spawn_end as f64),
            "05:30 后不应出普通新单"
        );
    }
}

/// W3 难缠客人事件的内部单测（江城第一 §3.2；DS-211）。
/// 直接驱动 trigger_decision / apply_decision，覆盖触发门槛、每个选项的
/// 现金/士气/口碑后果、投诉计数和无记录仪时据理力争的胜率带。
#[cfg(test)]
mod w3_dec_tests {
    use super::*;
    use crate::rules::decisions::DECISIONS;
    use crate::types::new_state;

    fn ctx() -> NightCtx {
        NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
    }

    fn fresh_night(seed: u32) -> Night {
        super::tests_support::fresh_night_for_tests(seed)
    }

    fn idx_of(k: &str) -> usize {
        DECISIONS.iter().position(|d| d.k == k).expect("事件在池里")
    }

    /// 抽签型 W3 事件必然触发：换种子重开夜直到摇中。
    fn force_w3_trigger(k: &str, setup: impl Fn(&mut Night)) -> (Night, u32) {
        for seed in 1..=2000u32 {
            let mut n = fresh_night(seed);
            setup(&mut n);
            trigger_decision(&mut n, idx_of(k));
            if n.dec.is_some() {
                return (n, seed);
            }
        }
        panic!("{k} 在 2000 个种子里都没触发");
    }

    /// 手工挂起一个拍板（当事司机固定 0 号，测试不看主角挑选的随机性）。
    fn pend(n: &mut Night, k: &str) {
        n.dec = Some(PendingDec { def_idx: idx_of(k), dr: Some(0), ord: None, t0: n.t });
    }

    fn morale_of(n: &Night, di: usize) -> i64 {
        n.st.drivers[n.drivers[di].idx].morale
    }

    /// 换种子重开夜统计「据理力争」的胜率（B 选项）。
    fn win_rate(k: &str, trials: u32, setup: impl Fn(&mut Night)) -> f64 {
        let mut wins = 0u32;
        for seed in 1..=trials {
            let mut n = fresh_night(seed);
            setup(&mut n);
            let cash0 = n.st.cash;
            pend(&mut n, k);
            apply_decision(&mut n, 1);
            // 各事件「赢」的口径不同：钱没变多/没赔就是没赢，这里由调用方传判定太绕，
            // 直接按事件分支数钱：收进钱或没花钱 = 赢。
            let won = match k {
                "fareDodge" => n.st.cash > cash0,
                "scratch" => n.st.cash == cash0,
                "vipPicky" => n.st.cash == cash0,
                _ => panic!("未接线的事件 {k}"),
            };
            if won {
                wins += 1;
            }
        }
        f64::from(wins) / f64::from(trials)
    }

    #[test]
    fn fare_dodge_options_and_complaint_on_failed_argue() {
        // 触发：有在岗司机 + 到点摇中 40%（换种子重试）
        let (n0, _) = force_w3_trigger("fareDodge", |n| {
            n.bad_wx = false;
        });
        let dec = n0.dec.clone().expect("摇中后挂起");
        assert!(dec.dr.is_some());
        // 摇不中的种子直接丢弃
        let mut dropped = 0;
        for seed in 1..=50u32 {
            let mut n = fresh_night(seed);
            trigger_decision(&mut n, idx_of("fareDodge"));
            if n.dec.is_none() {
                dropped += 1;
            }
        }
        assert!(dropped > 10, "多数种子摇不中：{dropped}");

        // A 息事宁人：免单补贴 ¥60 进运营开销，当事司机不受气
        let mut n = fresh_night(11);
        let cash0 = n.st.cash;
        let m0 = morale_of(&n, 0);
        pend(&mut n, "fareDodge");
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - cfg().incident.faredodge_comp);
        assert_eq!(n.stats.ops_cost, cfg().incident.faredodge_comp);
        assert_eq!(morale_of(&n, 0), m0 + 3);

        // B 据理力争：七成要到 ¥80；没要到 → 客人反咬投诉 + 口碑大跌 + 士气 -5
        let p = win_rate("fareDodge", 400, |_| {});
        println!("拒付据理力争 400 种子胜率 {p:.2}");
        assert!((0.60..=0.80).contains(&p), "胜率应在 0.70 附近：{p}");
        let mut complaints = 0u32;
        for seed in 1..=400u32 {
            let mut n = fresh_night(seed);
            let cash0 = n.st.cash;
            let m0 = morale_of(&n, 0);
            pend(&mut n, "fareDodge");
            apply_decision(&mut n, 1);
            if n.st.cash > cash0 {
                assert_eq!(n.st.cash - cash0, cfg().incident.faredodge_fare);
                assert_eq!(morale_of(&n, 0), m0 + 4);
            } else {
                assert_eq!(n.st.cash, cash0, "没要到钱公司也不再掏");
                assert_eq!(morale_of(&n, 0), m0 - 5);
                complaints += 1;
            }
        }
        assert!(complaints > 60, "败诉样本里应大量出投诉：{complaints}");

        // C 拉黑：不花钱不出投诉，司机咽下这口气
        let mut n = fresh_night(11);
        let cash0 = n.st.cash;
        let m0 = morale_of(&n, 0);
        pend(&mut n, "fareDodge");
        apply_decision(&mut n, 2);
        assert_eq!(n.st.cash, cash0);
        assert_eq!(morale_of(&n, 0), m0 - 4);
        assert_eq!(n.stats.complaints, 0);
    }

    #[test]
    fn scratch_argue_win_rate_without_dashcam_is_about_a_third() {
        // 无记录仪：各执一词，胜率约 0.35（有记录仪的对照在 DS-212 的装备测试里）
        let p = win_rate("scratch", 600, |n| {
            n.st.up.dashcam = false;
        });
        println!("无记录仪诬赖剐蹭据理力争 600 种子胜率 {p:.2}");
        assert!((0.25..=0.45).contains(&p), "胜率应在 0.35 附近：{p}");

        // A 息事宁人：私了 ¥150；C 拒赔拉黑：口碑大跌 + 投诉 + 司机解气
        let mut n = fresh_night(11);
        let cash0 = n.st.cash;
        pend(&mut n, "scratch");
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - cfg().incident.scratch_hush);
        assert_eq!(n.stats.complaints, 0);

        let mut n = fresh_night(11);
        let cash0 = n.st.cash;
        let m0 = morale_of(&n, 0);
        let r0 = n.rating_r;
        pend(&mut n, "scratch");
        apply_decision(&mut n, 2);
        assert_eq!(n.st.cash, cash0, "拒赔不掏钱");
        assert_eq!(n.stats.complaints, 1, "拒赔拉黑升级成投诉");
        assert_eq!(n.st.weekly_complaints, 1);
        assert_eq!(n.st.total_complaints, 1);
        assert_eq!(morale_of(&n, 0), m0 + 3);
        assert!(n.rating_r < r0, "口碑大跌");

        // 输掉的据理力争：照赔 ¥200 且口碑受损
        for seed in 1..=600u32 {
            let mut n = fresh_night(seed);
            n.st.up.dashcam = false;
            let cash0 = n.st.cash;
            pend(&mut n, "scratch");
            apply_decision(&mut n, 1);
            if n.st.cash != cash0 {
                assert_eq!(cash0 - n.st.cash, cfg().incident.scratch_claim);
                break;
            }
        }
    }

    #[test]
    fn illegal_ask_default_is_refuse_and_gambling_costs_fine() {
        // 默认项 = B（按规矩开，不赌罚款）
        assert_eq!(DECISIONS[idx_of("illegalAsk")].def, 1);

        // A 息事宁人照做：三成半被查罚 ¥200，没被抓客人还好评；司机总是提心吊胆士气 -3
        let mut fined = 0u32;
        for seed in 1..=400u32 {
            let mut n = fresh_night(seed);
            let cash0 = n.st.cash;
            let m0 = morale_of(&n, 0);
            pend(&mut n, "illegalAsk");
            apply_decision(&mut n, 0);
            assert_eq!(morale_of(&n, 0), m0 - 3);
            if n.st.cash < cash0 {
                assert_eq!(cash0 - n.st.cash, cfg().incident.illegal_fine);
                fined += 1;
            }
        }
        let p = f64::from(fined) / 400.0;
        println!("违规照做 400 种子被查率 {p:.2}");
        assert!((0.25..=0.45).contains(&p), "被查率应在 0.35 附近：{p}");

        // B 据理力争按规矩开：不花钱，客人不爽口碑小跌，司机觉得公司护规矩士气 +4
        let mut n = fresh_night(11);
        let cash0 = n.st.cash;
        let m0 = morale_of(&n, 0);
        let r0 = n.rating_r;
        pend(&mut n, "illegalAsk");
        apply_decision(&mut n, 1);
        assert_eq!(n.st.cash, cash0);
        assert_eq!(morale_of(&n, 0), m0 + 4);
        assert!(n.rating_r < r0);
    }

    #[test]
    fn vip_picky_needs_enterprise_and_losing_argument_costs_penalty() {
        // 企业月结没开：不出大客户挑剔
        let mut n = fresh_night(5);
        trigger_decision(&mut n, idx_of("vipPicky"));
        assert!(n.dec.is_none(), "没开企业月结没有大客户");

        // 开着才出
        let mut n = fresh_night(5);
        n.st.ops.insert("enterprise".into(), true);
        trigger_decision(&mut n, idx_of("vipPicky"));
        assert!(n.dec.is_some());

        // A 息事宁人：免单赔礼 ¥120
        let mut n = fresh_night(11);
        n.st.ops.insert("enterprise".into(), true);
        let cash0 = n.st.cash;
        pend(&mut n, "vipPicky");
        apply_decision(&mut n, 0);
        assert_eq!(n.st.cash, cash0 - cfg().incident.vip_placate);
        assert!(n.ops_on("enterprise"));

        // B 据理力争：五成五挽回；没挽回付违约金 ¥300
        let p = win_rate("vipPicky", 400, |n| {
            n.st.ops.insert("enterprise".into(), true);
        });
        println!("大客户据理力争 400 种子挽回率 {p:.2}");
        assert!((0.45..=0.65).contains(&p), "挽回率应在 0.55 附近：{p}");

        // C 解约：企业月结当场关掉，全员松口气
        let mut n = fresh_night(11);
        n.st.ops.insert("enterprise".into(), true);
        pend(&mut n, "vipPicky");
        apply_decision(&mut n, 2);
        assert!(!n.ops_on("enterprise"), "解约后企业月结关闭");
        assert_eq!(n.st.cash, n.cash0, "解约不掏钱");
    }

    #[test]
    fn complaint_counters_flow_into_summary_and_reset_weekly() {
        // 今晚投诉进 summary；收工后是周一（真实星期，weekday == 0）清 weekly、累计不清
        let mut n = fresh_night(21);
        crate::night::tests_support::set_night(&mut n.st, 7); // 收工后 day=8、date=江城二年五月九日周一
        n.stats.complaints = 3;
        n.st.weekly_complaints = 5;
        n.st.total_complaints = 5;
        let _ = end_night(&mut n);
        assert_eq!(n.summary.complaints, 3);
        assert_eq!(n.st.weekly_complaints, 0, "新的一周清零");
        assert_eq!(n.st.total_complaints, 5, "累计投诉不清零（W4 官司接这里）");

        // 不是周一不清
        let mut n = fresh_night(21);
        crate::night::tests_support::set_night(&mut n.st, 3); // 收工后是周四
        n.stats.complaints = 1;
        n.st.weekly_complaints = 2;
        n.st.total_complaints = 2;
        let _ = end_night(&mut n);
        assert_eq!(n.summary.complaints, 1);
        assert_eq!(n.st.weekly_complaints, 2);
        assert_eq!(n.st.total_complaints, 2);
    }

    #[test]
    fn dashcam_marks_arguing_false_scratch_much_likelier_to_win() {
        // 有记录仪时诬赖剐蹭的「据理力争」胜率明显更高（W3 验收口径）：
        // 无装备 ≈0.35，装了 ≈0.85，差值要拉开到 0.4 以上。
        let plain = win_rate("scratch", 600, |n| {
            n.st.up.dashcam = false;
        });
        let cam = win_rate("scratch", 600, |n| {
            n.st.up.dashcam = true;
        });
        println!("诬赖剐蹭据理力争胜率：无记录仪 {plain:.2} / 有记录仪 {cam:.2}");
        assert!((0.25..=0.45).contains(&plain), "无记录仪应在 0.35 附近：{plain}");
        assert!((0.78..=0.92).contains(&cam), "有记录仪应在 0.85 附近：{cam}");
        assert!(cam - plain > 0.4, "胜率要明显更高：{cam} vs {plain}");
    }

    #[test]
    fn w3_events_fire_in_real_nights_and_defaults_are_safe() {
        // 200 晚真实模拟（ch=2，全部走默认）：W3 事件确实会挂起；
        // 默认项都是不升级的稳妥处理——投诉数保持 0（30 秒不点按默认处理的口径）。
        let mut st = new_state();
        st.ch = 2;
        st.ch_seen = 3;
        let mut w3_nights = 0u32;
        let mut total_decs = 0u32;
        for k in 0..200u32 {
            let r = run_night(&st, &ctx(), 2026_1101 + k, &[]);
            total_decs += r.summary.decs;
            w3_nights += u32::from(r.summary.complaints > 0);
            assert_eq!(r.summary.complaints, 0, "默认处理不出投诉（seed {}）", 2026_1101 + k);
        }
        assert!(total_decs > 0);
        assert_eq!(w3_nights, 0);
    }
}

#[cfg(test)]
mod w4_accident_tests {
    use super::*;
    use crate::rules::accident as cfg;
    use crate::rules::tiers::DriverTier;
    use crate::types::new_state;

    fn ctx() -> NightCtx {
        NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
    }

    /// 一晚：4 名司机都出工，0 号司机手里有一单正在开（t_p 已填 = 真开过客人的车）。
    fn night_with_ride(ins_on: bool) -> Night {
        let mut s = new_state();
        s.ins_plan = if ins_on { crate::types::InsPlan::PerOrder } else { crate::types::InsPlan::None };
        for d in &mut s.drivers {
            d.nights = 1;
            d.last_earn = 400;
        }
        let mut n = Night::new(s, ctx(), 1);
        assert!(n.drivers.len() >= 4, "4 名司机都应出工");
        n.info.weather = "snow";
        n.bad_wx = true;
        n.t = 1700.0; // 凌晨，夜深系数最高
        n.drivers[0].fat = 1.0;
        n.st.ch = 5; // 事故第 4 章起才出（和真实夜晚一致）
        n.drivers[0].state = driver::DrState::Driving;
        n.drivers[0].order = Some(1);
        n.orders = vec![Order {
            id: 1,
            kind: OrderKind::Normal,
            v: 0,
            dest_name: "测试目的地".into(),
            dest_ent: 0,
            path: vec![0, 1, 2],
            km: 5.0,
            fare: 50,
            pat: 16.0,
            t0: n.t - 30.0,
            state: OrderState::Ride,
            d: Some(0),
            car: 0,
            t_p: Some(n.t - 5.0),
            care: false,
            surge: 1.0,
            platform: None,
        }];
        n
    }

    /// 找一个让 finish() 摇中事故的种子：第一次抽签过概率线，第二次决定轻重。
    fn seed_for(heavy: bool) -> u32 {
        let p = cfg::trip_p(1.0, "snow", 1700.0, DriverTier::Bronze);
        for seed in 1..=5000u32 {
            let mut r = Rng::new(seed);
            if r.frac() < p {
                let is_heavy = r.frac() < cfg().accident.heavy_p;
                if is_heavy == heavy {
                    return seed;
                }
            }
        }
        panic!("没找到种子");
    }

    #[test]
    fn heavy_accident_takes_the_driver_off_duty_and_deducts_his_share() {
        let seed = seed_for(true);
        let mut n = night_with_ride(true);
        n.rng = Rng::new(seed);
        driver::finish(&mut n, 0);
        let a = n.stats.accidents.last().copied().expect("应记一笔事故");
        assert!(a.heavy, "这个种子摇中的是伤人重事故");
        assert_eq!(n.drivers[0].state, driver::DrState::Off, "重事故司机今晚收工");
        assert!(n.orders.is_empty(), "当事单已结");
        assert!(a.claim >= cfg().accident.heavy_claim.0 && a.claim <= cfg().accident.heavy_claim.1);
        // 这一单：车费 50 + 等候费 15 = 65，整数抽佣 round(65*0.15 + 5) = 15，保险 ¥3 → 司机净得 ¥47；
        // 事故分摊从司机个人收入扣除，订单分账 stats.pay 保持 ¥47，单独记入 driver_accident_paid
        assert_eq!(n.drivers[0].earn, 47.0 - a.driver_paid as f64);
        assert_eq!(n.stats.pay, 47, "订单分账里的司机净收入不受事故分摊污染");
        assert_eq!(n.stats.driver_accident_paid, a.driver_paid, "司机事故分摊单独记账");
    }

    #[test]
    fn light_accident_delays_the_return_but_the_driver_keeps_working() {
        let seed = seed_for(false);
        let mut n = night_with_ride(true);
        n.rng = Rng::new(seed);
        let t0 = n.t;
        driver::finish(&mut n, 0);
        let a = n.stats.accidents.last().copied().expect("应记一笔事故");
        assert!(!a.heavy, "这个种子摇中的是剐蹭轻事故");
        assert_eq!(n.drivers[0].state, driver::DrState::Away, "轻事故照常回城");
        // 回程 12 分钟 + 现场定责 25 分钟
        assert_eq!(n.drivers[0].away_until, t0 + 12.0 + cfg().accident.light_delay_min);
    }

    #[test]
    fn end_night_charges_company_only_the_rest_layer() {
        // 定损区间和车主三层险的配比随任务 23 调过（heavy_claim 上界 25 万 < 交强 18 万 + 三者 10 万），
        // 代驾责任险层只在「车主没买三者险且定损超过交强限额」时才吃得到——扫一个这样的种子（确定性）。
        let mut probe = 0u32;
        let seed = loop {
            probe += 1;
            assert!(probe < 2000, "没扫到吃满代驾责任险层的种子");
            let mut t = night_with_ride(true);
            t.rng = Rng::new(probe);
            apply_accident(&mut t, 0, true);
            if t.stats.accidents[0].chauffeur > 0 {
                break probe;
            }
        };
        // 有代驾责任险：四层吃满后公司才掏，掏的正好是剩余层
        let mut n = night_with_ride(true);
        n.rng = Rng::new(seed);
        apply_accident(&mut n, 0, true);
        // 清掉在途单，收工结算里只剩下事故这一笔现金变化
        n.orders.clear();
        n.drivers[0].order = None;
        let a = n.stats.accidents[0];
        let cash0 = n.st.cash;
        let _ = end_night(&mut n);
        assert_eq!(
            n.st.cash,
            cash0 - a.company - cfg().economy.rent_per_night,
            "公司只付剩余层（房租每晚照付，DS-451 机制）"
        );
        assert_eq!(n.st.total_accidents, 1);
        assert_eq!(n.st.heavy_accidents, 1);
        assert_eq!(n.st.accident_paid_total, a.company);
        assert_eq!(n.summary.accident_list.len(), 1);
        assert_eq!(n.summary.accident_paid, a.company);

        // 关掉代驾责任险：同一笔定损（同种子），第三层为 0，公司多掏 chauffeur 那份
        let mut off = night_with_ride(false);
        off.rng = Rng::new(seed);
        apply_accident(&mut off, 0, true);
        let b = off.stats.accidents[0];
        assert_eq!(a.claim, b.claim, "同种子定损一致");
        assert_eq!(b.chauffeur, 0);
        assert_eq!(b.company + b.driver_paid, a.company + a.driver_paid + a.chauffeur);
        assert!(b.company > a.company, "关掉代驾责任险后公司自付更多");
    }

    #[test]
    fn company_pays_the_whole_gap_when_the_claim_outruns_every_policy() {
        // 极端：定损远大于四层限额（用一笔轻事故但制造成本上限之外不现实，
        // 这里直接验分层函数在重事故巨额定损下的口径）
        let l = cfg::settle(2_000_000, true, true, true);
        assert_eq!(l.jqx + l.biz + l.chauffeur, cfg().accident.owner_heavy_total() + cfg().accident.chauffeur_limit);
        assert_eq!(l.rest, 2_000_000 - cfg().accident.owner_heavy_total() - cfg().accident.chauffeur_limit);
        let (co, dr) = cfg::split_rest(l.rest);
        assert_eq!(co + dr, l.rest);
    }
}

#[cfg(test)]
mod return_trip_tests {
    use super::*;
    use crate::types::new_state;

    fn ctx() -> NightCtx {
        NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
    }

    /// 0 号司机正开着一单 `km` 公里的长途。第 1 章（不出事故），凌晨 1 点后、晴天、没有电动车。
    fn night_with_long_ride(km: f64) -> Night {
        let mut s = new_state();
        for d in &mut s.drivers {
            d.nights = 1;
            d.last_earn = 400;
            d.ebike = false;
            d.morale = 60;
        }
        s.ch = 0;
        let mut n = Night::new(s, ctx(), 1);
        n.info.weather = "sun";
        n.bad_wx = false;
        n.t = 1560.0;
        n.drivers[0].fat = 0.5;
        n.drivers[0].state = driver::DrState::Driving;
        n.drivers[0].order = Some(1);
        n.orders = vec![Order {
            id: 1,
            kind: if cfg().return_trip.is_remote(km) { OrderKind::Long } else { OrderKind::Normal },
            v: 0,
            dest_name: "郊区".into(),
            dest_ent: 0,
            path: vec![0, 1, 2],
            km,
            fare: 200,
            pat: 16.0,
            t0: n.t - 40.0,
            state: OrderState::Ride,
            d: Some(0),
            car: 0,
            t_p: Some(n.t - 30.0),
            care: false,
            surge: 1.0,
            platform: None,
        }];
        n
    }

    fn p_for(n: &Night) -> f64 {
        cfg().return_trip.stranded_p(n.t, n.bad_wx, n.drivers[0].fat, false, false)
    }

    /// 找一个让返程难摇中的种子：第一次抽签过概率线，第二次决定下线还是拒单。
    fn seed_for(p: f64, offline: bool) -> u32 {
        for seed in 1..=5000u32 {
            let mut r = Rng::new(seed);
            if r.frac() < p && (r.frac() < cfg().return_trip.offline_share) == offline {
                return seed;
            }
        }
        panic!("没找到种子");
    }

    #[test]
    fn stranded_driver_goes_offline_after_a_remote_drop() {
        let mut n = night_with_long_ride(40.0);
        n.rng = Rng::new(seed_for(p_for(&n), true));
        let morale0 = n.st.drivers[n.drivers[0].idx].morale;
        driver::finish(&mut n, 0);
        assert_eq!(n.drivers[0].state, driver::DrState::Off, "叫不到车，今晚收工");
        assert_eq!(n.stats.stranded_off, 1);
        assert_eq!(n.stats.stranded_refuse, 0);
        assert_eq!(n.stats.done, 1, "这一单照常结账");
        assert!(n.orders.is_empty());
        assert_eq!(n.st.drivers[n.drivers[0].idx].morale, morale0 - cfg().return_trip.morale_hit);
    }

    #[test]
    fn stranded_driver_comes_back_late_and_refuses_remote_orders() {
        let mut n = night_with_long_ride(40.0);
        n.rng = Rng::new(seed_for(p_for(&n), false));
        let t0 = n.t;
        driver::finish(&mut n, 0);
        assert_eq!(n.drivers[0].state, driver::DrState::Away, "还是会回城");
        assert!(n.drivers[0].refuse_remote);
        assert_eq!(n.stats.stranded_refuse, 1);
        // 回程 (4 + 40 × 1.5) = 64 分钟 + 在郊区干等
        assert_eq!(n.drivers[0].away_until, t0 + 64.0 + cfg().return_trip.stuck_delay_min);

        // 回城后：偏远单不接，市内单照接
        n.drivers[0].state = driver::DrState::Idle;
        n.drivers[0].wait = 0.0;
        n.drivers[0].fat = 0.0;
        n.st.drivers[n.drivers[0].idx].stars = 5.0;
        n.st.drivers[n.drivers[0].idx].orders = 10_000; // 够黄金等级，长途单的等级门槛不挡
        let mk = |id, km: f64, kind| Order {
            id,
            kind,
            v: 0,
            dest_name: "x".into(),
            dest_ent: 0,
            path: vec![0, 1],
            km,
            fare: 100,
            pat: 16.0,
            t0: n.t,
            state: OrderState::Wait,
            d: None,
            car: 0,
            t_p: None,
            care: false,
            surge: 1.0,
            platform: None,
        };
        n.orders = vec![mk(2, 45.0, OrderKind::Long), mk(3, 8.0, OrderKind::Normal)];
        assert!(!driver::assign(&mut n, 2, 0), "今晚不再接远单");
        assert!(driver::assign(&mut n, 3, 0), "市内单照接");
    }

    #[test]
    fn city_orders_never_roll_and_leave_the_rng_alone() {
        let mut n = night_with_long_ride(8.0);
        n.rng = Rng::new(7);
        let mut probe = Rng::new(7);
        driver::finish(&mut n, 0);
        assert_eq!(n.drivers[0].state, driver::DrState::Away);
        assert!(!n.drivers[0].refuse_remote);
        assert_eq!(n.stats.stranded_off + n.stats.stranded_refuse, 0);
        assert_eq!(n.rng.frac(), probe.frac(), "市内单不抽随机数");
    }

    #[test]
    fn ebike_shuttle_and_daytime_lower_the_odds_and_max_p_caps_them() {
        let r = &cfg().return_trip;
        let late = r.late_from as f64 + 10.0;
        let base = r.stranded_p(late, false, 0.0, false, false);
        assert!(r.stranded_p(late - 60.0, false, 0.0, false, false) < base, "有末班车时更容易回来");
        assert!(r.stranded_p(late, false, 0.0, true, false) < base, "折叠电动车能骑回来");
        assert!(r.stranded_p(late, false, 0.0, false, true) < base, "接驳车能捎回来");
        assert!(r.stranded_p(late, true, 1.0, false, false) > base, "坏天气、累了更难");
        assert!(r.stranded_p(late, true, 1.0, false, false) <= r.max_p);
    }

    #[test]
    fn real_nights_produce_some_stranded_drivers() {
        // 真实夜晚：黄金司机跑长途时偶尔会遇到返程难（不是永远 0，也不是每单都中）
        let mut st = new_state();
        for d in &mut st.drivers {
            d.stars = 5.0;
            d.orders = 10_000;
        }
        let (mut stranded, mut long_done) = (0u32, 0u32);
        for k in 0..60u32 {
            let mut n = Night::new(st.clone(), ctx(), 9000 + k);
            for _ in 0..TICKS {
                step(&mut n);
                if n.t >= cfg().night.night_end as f64 {
                    break;
                }
            }
            stranded += n.stats.stranded_off + n.stats.stranded_refuse;
            long_done += n.last_long.is_some() as u32;
        }
        assert!(long_done > 0, "这批夜晚里有长途单跑完");
        assert!(stranded > 0, "应出现返程难");
    }
}

/// 只在测试编译的造夜晚工具：surge.rs、dec 之外的测试模块共用，不留多份。
#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;

    /// 把存档挪到「第 day 晚」：day 和 date 同步推（历史线 D1：日期一律读 st.date）。
    /// 测试里所有 `s.day = n` 都要走这里，否则 day 推了 date 没推，天气/星期停在开局。
    pub fn set_night(st: &mut crate::types::State, day: u32) {
        st.day = day;
        let s = &cfg().calendar.start;
        st.date = city::calendar::ordinal(s.year_no, s.month, s.day).expect("开局日合法") + day - 1;
    }

    /// 新公司第 1 晚的夜晚，保证至少 4 个司机在线。
    pub fn fresh_night_for_tests(seed: u32) -> Night {
        fresh_night_for_tests_on(1, seed)
    }

    /// 第 `day` 晚开夜：天气对雨雪敏感的几何用例钉在晴天的平常周一上（第 15 晚，
    /// 2011-05-16），断言含义不变。
    pub fn fresh_night_for_tests_on(day: u32, seed: u32) -> Night {
        let mut s = crate::types::new_state();
        set_night(&mut s, day);
        for d in &mut s.drivers {
            d.nights = 1;
            d.last_earn = 400;
        }
        let mut n = Night::new(s, NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }, seed);
        if n.drivers.len() < 4 {
            let c = city();
            for idx in 0..4 {
                if !n.drivers.iter().any(|d| d.idx == idx) {
                    n.drivers.push(driver::DriverRun {
                        idx,
                        state: driver::DrState::Idle,
                        agent: driver::Agent::at(c.exits[(idx * city::EXIT_STRIDE) % c.exits.len()]),
                        fat: 0.0,
                        earn: 0.0,
                        trips: 0,
                        order: None,
                        wait: 0.0,
                        start_at: cfg().night.night_start as f64,
                        leave_at: cfg().night.night_end as f64,
                        rest_until: 0.0,
                        away_until: 0.0,
                        away_to: String::new(),
                        ret_tile: None,
                        home: None,
                        leave_after: false,
                        on_min: 0.0,
                        idle_min: 0.0,
                        busy_min: 0.0,
                        refuse_remote: false,
                        idle_since: n.t,
                    });
                }
            }
            n.drivers.sort_by_key(|d| d.idx);
        }
        n
    }

    /// 一张在场所 v 等着的普通单。
    pub fn mk_wait_order(id: u32, v: usize, t0: f64) -> Order {
        Order {
            id,
            kind: OrderKind::Normal,
            v,
            dest_name: "测试目的地".into(),
            dest_ent: 0,
            path: vec![0, 1, 2],
            km: 5.0,
            fare: 50,
            pat: 16.0,
            t0,
            state: OrderState::Wait,
            d: None,
            car: 0,
            t_p: None,
            care: false,
            surge: 1.0,
            platform: None,
        }
    }
}

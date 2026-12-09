//! 经营账本（v45 起步，v57 统一全盘现金流）：把夜里每一次完单、丢单、空驶，
//! 以及白天与夜间的每一笔现金收支，汇总成精确守恒的只读快照。
//!
//! - **单笔清算**：每笔完单在 `night::driver::finish` 里按整数拆成平台抽佣、司机净收入、
//!   司机补贴、老客补贴、风险准备金（每单保险）、渠道成本，零浮点误差累加到 `NightStats`。
//! - **全盘现金流**：白天通过 `State::record_day_cash`、夜间通过 `Night::record_night_cash`、
//!   在线奖励通过 `apply_pending_ledger` 入账，每分钱必经 `CashFlow` 科目，杜绝隐式改 `cash`。
//! - **小时快照**：每个 tick 结束时把 `NightStats` 相对上一次的增量记进当前游戏小时的桶，
//!   同时按司机状态累计在线 / 空驶 / 载客分钟。只读 `Night` 的现有字段、不摇随机数，
//!   所以不改变模拟结果。
//! - **每日快照**：收工救济判定后把一晚的合计与白天现金流压成一条 `DaySnap`，写进存档 `State.ledger`，
//!   只保留最近 `ledger.history_days` 天；前端的折线图、热力图、财报只读这份数据。
//!
//! 口径：
//! - 订单总额 `gross` = `commission` + `driver_net` + `reserve` − `subsidy`
//!   （`subsidy` 为公司额外贴给司机的钱，如高峰补贴；`promo_subsidy` 为老客营销补贴，不给司机）。
//! - 公司这一单的毛利 = `commission` − `subsidy` − `promo_subsidy` − `channel`；盟友分账 `ally_income` 另记。
//! - 空驶 = 司机在等单、回热区、骑车去接人（Idle / Returning / ToPickup）；
//!   载客 = 开着客人的车（Driving / Away，Away 含送出城后回城的路程）；休息不算两者。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::cfg;
use crate::night::driver::DrState;
use crate::night::Night;
use city::Zone;

/// 热力图的商圈顺序（`HourSnap.zone_*` 的下标）。
pub const ZONE_KEYS: [Zone; 9] = [
    Zone::Park,
    Zone::Res,
    Zone::Cbd,
    Zone::Hq,
    Zone::Food,
    Zone::Night,
    Zone::River,
    Zone::Snack,
    Zone::Hotel,
];

pub fn zone_idx(z: Zone) -> usize {
    ZONE_KEYS.iter().position(|&k| k == z).unwrap_or(0)
}

/// 一段时间的订单分账合计（元，精确整数）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct Book {
    /// 完单数。
    pub done: u32,
    /// 丢单数（没人接、超时取消、盟友失约等）。
    pub lost: u32,
    /// 订单总额（含等候费）。
    pub gross: i64,
    /// 平台抽佣（车费 × 抽成 + 信息费）。
    pub commission: i64,
    /// 司机净收入（扣完抽佣、信息费、每单保险，加上司机补贴）。
    pub driver_net: i64,
    /// 公司发给司机的补贴（高峰补贴等，进司机收入）。
    pub subsidy: i64,
    /// 公司承担的乘客/老客补贴（价格战补贴老客等，不进司机收入）。
    pub promo_subsidy: i64,
    /// 风险准备金：每单代驾责任险，从司机这一单里扣。
    pub reserve: i64,
    /// 渠道成本：商户返佣、导流抽成，公司出。
    pub channel: i64,
    /// 盟友溢出单分账进账。
    pub ally_income: i64,
}

impl Book {
    fn add(&mut self, o: &Book) {
        self.done += o.done;
        self.lost += o.lost;
        self.gross += o.gross;
        self.commission += o.commission;
        self.driver_net += o.driver_net;
        self.subsidy += o.subsidy;
        self.promo_subsidy += o.promo_subsidy;
        self.reserve += o.reserve;
        self.channel += o.channel;
        self.ally_income += o.ally_income;
    }

    /// 订单毛利：抽佣 − 司机补贴 − 老客补贴 − 渠道成本 + 盟友分账。
    pub fn company_margin(&self) -> i64 {
        self.commission - self.subsidy - self.promo_subsidy - self.channel + self.ally_income
    }
}

/// 全盘现金流科目（每笔 `cash` 变动必须归入以下之一）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashCat {
    /// 非月结订单现结净分成（抽佣 − 补贴 − 渠道成本）。
    OrderCash,
    /// 盟友溢出单分账进账。
    AllyIncome,
    /// 企业月结应收回款。
    ArCollected,
    /// 运营开关固定成本 + 老带新邀约费。
    OpsFixed,
    /// 司管与客服固定工资。
    Labor,
    /// 系统服务费。
    SystemFee,
    /// 需求推广广告 + 招募广告。
    Ads,
    /// 夜间拍板收支 + 白天司机/运营事件支出。
    Events,
    /// 挖角留人奖金/配车支出。
    Retain,
    /// 平台补贴战「跟着烧」现金支出。
    WarBurn,
    /// 推荐司机购买电动车佣金进账。
    EbikeComm,
    /// 事故公司自掏赔款。
    Accident,
    /// 官司律师费、和解款、判赔支出。
    Lawsuit,
    /// 招普通/熟手司机、增聘司管/客服、司机星级培训。
    HireTrain,
    /// 买断装备、开设司管岗位。
    Capex,
    /// 连横渠道签约、合纵结盟、吞并对手。
    Expansion,
    /// 在线版地盘费/赛季奖励等服务端流水入账。
    TurfReward,
    /// 服务商合同：开城固定费三笔分期 + 保证金（历史线任务 11）。
    ContractFee,
    /// 平台单分账回款（佣金 T+1 进应收，收回时记这里；历史线任务 12）。
    PlatformPayout,
    /// 服务商合同违约金（不得招揽被查到、清退；保证金不退也在这里记一条说明）。
    ContractPenalty,
    /// 代驾责任险按人包月的月付保费（公司出；按单的是司机代扣，不经过公司账，历史线任务 18）。
    InsPremium,
    /// 万象补贴账户充值（现金进平台的账户，第 7 条；历史线任务 19）。
    SubsidyTopUp,
    /// 门面房租：每晚固定开销，不管当晚有没有生意都要付（历史线 M4 平衡加的机制，DS-451 负责人批准）。
    Rent,
}

impl CashCat {
    /// 科目的稳定 key（账本备注用它标注科目；与 CashFlow 的 serde 字段名一致）。
    pub fn key(self) -> &'static str {
        match self {
            CashCat::OrderCash => "orderCash",
            CashCat::AllyIncome => "allyIncome",
            CashCat::ArCollected => "arCollected",
            CashCat::OpsFixed => "opsFixed",
            CashCat::Labor => "labor",
            CashCat::SystemFee => "systemFee",
            CashCat::Ads => "ads",
            CashCat::Events => "events",
            CashCat::Retain => "retain",
            CashCat::WarBurn => "warBurn",
            CashCat::EbikeComm => "ebikeComm",
            CashCat::Accident => "accident",
            CashCat::Lawsuit => "lawsuit",
            CashCat::HireTrain => "hireTrain",
            CashCat::Capex => "capex",
            CashCat::Expansion => "expansion",
            CashCat::TurfReward => "turfReward",
            CashCat::ContractFee => "contractFee",
            CashCat::PlatformPayout => "platformPayout",
            CashCat::ContractPenalty => "contractPenalty",
            CashCat::InsPremium => "insPremium",
            CashCat::SubsidyTopUp => "subsidyTopUp",
            CashCat::Rent => "rent",
        }
    }
}

/// 一段时间内的全盘现金流量表（元，流入为正、流出为负）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct CashFlow {
    pub order_cash: i64,
    pub ally_income: i64,
    pub ar_collected: i64,
    pub ops_fixed: i64,
    pub labor: i64,
    pub system_fee: i64,
    pub ads: i64,
    pub events: i64,
    pub retain: i64,
    pub war_burn: i64,
    pub ebike_comm: i64,
    pub accident: i64,
    pub lawsuit: i64,
    pub hire_train: i64,
    pub capex: i64,
    pub expansion: i64,
    pub turf_reward: i64,
    /// 服务商合同固定费分期 + 保证金。
    pub contract_fee: i64,
    /// 平台单分账回款。
    pub platform_payout: i64,
    /// 服务商合同违约金。
    pub contract_penalty: i64,
    /// 代驾责任险按人包月的月付保费（历史线任务 18）。
    pub ins_premium: i64,
    /// 万象补贴账户充值（历史线任务 19）。
    pub subsidy_top_up: i64,
    /// 门面房租（历史线 M4 平衡加的机制）。
    pub rent: i64,
}

impl CashFlow {
    pub fn add_cat(&mut self, cat: CashCat, delta: i64) {
        if delta == 0 {
            return;
        }
        let slot = match cat {
            CashCat::OrderCash => &mut self.order_cash,
            CashCat::AllyIncome => &mut self.ally_income,
            CashCat::ArCollected => &mut self.ar_collected,
            CashCat::OpsFixed => &mut self.ops_fixed,
            CashCat::Labor => &mut self.labor,
            CashCat::SystemFee => &mut self.system_fee,
            CashCat::Ads => &mut self.ads,
            CashCat::Events => &mut self.events,
            CashCat::Retain => &mut self.retain,
            CashCat::WarBurn => &mut self.war_burn,
            CashCat::EbikeComm => &mut self.ebike_comm,
            CashCat::Accident => &mut self.accident,
            CashCat::Lawsuit => &mut self.lawsuit,
            CashCat::HireTrain => &mut self.hire_train,
            CashCat::Capex => &mut self.capex,
            CashCat::Expansion => &mut self.expansion,
            CashCat::TurfReward => &mut self.turf_reward,
            CashCat::ContractFee => &mut self.contract_fee,
            CashCat::PlatformPayout => &mut self.platform_payout,
            CashCat::ContractPenalty => &mut self.contract_penalty,
            CashCat::InsPremium => &mut self.ins_premium,
            CashCat::SubsidyTopUp => &mut self.subsidy_top_up,
            CashCat::Rent => &mut self.rent,
        };
        *slot += delta;
    }

    /// 某个科目的累计额（账本备注核对用）。
    pub fn get(&self, cat: CashCat) -> i64 {
        match cat {
            CashCat::OrderCash => self.order_cash,
            CashCat::AllyIncome => self.ally_income,
            CashCat::ArCollected => self.ar_collected,
            CashCat::OpsFixed => self.ops_fixed,
            CashCat::Labor => self.labor,
            CashCat::SystemFee => self.system_fee,
            CashCat::Ads => self.ads,
            CashCat::Events => self.events,
            CashCat::Retain => self.retain,
            CashCat::WarBurn => self.war_burn,
            CashCat::EbikeComm => self.ebike_comm,
            CashCat::Accident => self.accident,
            CashCat::Lawsuit => self.lawsuit,
            CashCat::HireTrain => self.hire_train,
            CashCat::Capex => self.capex,
            CashCat::Expansion => self.expansion,
            CashCat::TurfReward => self.turf_reward,
            CashCat::ContractFee => self.contract_fee,
            CashCat::PlatformPayout => self.platform_payout,
            CashCat::ContractPenalty => self.contract_penalty,
            CashCat::InsPremium => self.ins_premium,
            CashCat::SubsidyTopUp => self.subsidy_top_up,
            CashCat::Rent => self.rent,
        }
    }

    pub fn add(&mut self, o: &CashFlow) {
        self.order_cash += o.order_cash;
        self.ally_income += o.ally_income;
        self.ar_collected += o.ar_collected;
        self.ops_fixed += o.ops_fixed;
        self.labor += o.labor;
        self.system_fee += o.system_fee;
        self.ads += o.ads;
        self.events += o.events;
        self.retain += o.retain;
        self.war_burn += o.war_burn;
        self.ebike_comm += o.ebike_comm;
        self.accident += o.accident;
        self.lawsuit += o.lawsuit;
        self.hire_train += o.hire_train;
        self.capex += o.capex;
        self.expansion += o.expansion;
        self.turf_reward += o.turf_reward;
        self.contract_fee += o.contract_fee;
        self.platform_payout += o.platform_payout;
        self.contract_penalty += o.contract_penalty;
        self.ins_premium += o.ins_premium;
        self.subsidy_top_up += o.subsidy_top_up;
        self.rent += o.rent;
    }

    pub fn is_zero(&self) -> bool {
        self == &CashFlow::default()
    }

    /// 经营现金流净额。
    pub fn operating_net(&self) -> i64 {
        self.order_cash
            + self.ally_income
            + self.ar_collected
            + self.ops_fixed
            + self.labor
            + self.system_fee
            + self.ads
            + self.events
            + self.retain
            + self.war_burn
            + self.ebike_comm
            + self.contract_fee
            + self.platform_payout
            + self.contract_penalty
            + self.ins_premium
            + self.subsidy_top_up
            + self.rent
    }

    /// 风险与法务现金流净额。
    pub fn risk_net(&self) -> i64 {
        self.accident + self.lawsuit
    }

    /// 投资与扩张现金流净额。
    pub fn investing_net(&self) -> i64 {
        self.hire_train + self.capex + self.expansion
    }

    /// 筹资、片区与终局现金流净额。
    pub fn financing_net(&self) -> i64 {
        self.turf_reward
    }

    /// 全部科目合计现金净变动。
    pub fn net(&self) -> i64 {
        self.operating_net() + self.risk_net() + self.investing_net() + self.financing_net()
    }

}

/// 一个游戏小时的快照。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct HourSnap {
    /// 这一小时从第几游戏分钟开始（1080 = 18:00，1440 以后是次日凌晨）。
    pub t0: u32,
    pub book: Book,
    /// 出工司机的在线分钟合计（除以 60 = 这一小时平均在线人数）。
    pub online_min: u32,
    /// 空驶分钟合计。
    pub idle_min: u32,
    /// 载客分钟合计。
    pub busy_min: u32,
    /// 各商圈新下的单（下标同 `ZONE_KEYS`）。
    pub zone_orders: Vec<u32>,
    /// 各商圈跑成的单（按接客地点，下标同 `ZONE_KEYS`）。
    pub zone_done: Vec<u32>,
}

/// 一晚的快照。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct DaySnap {
    pub day: u32,
    pub book: Book,
    /// 当晚救济前的现金净变化（含固定成本、事故、官司、拍板事件、应收回款等，和夜报的「净」一致）。
    pub net: i64,
    /// 当天白天的现金流水明细。
    pub day_flow: CashFlow,
    /// 当晚夜间的现金流水明细（含救济注资）。
    pub night_flow: CashFlow,
    /// 当天白天开局前的期初现金（= 开夜现金 − 白天净现金流）。
    pub cash_open: i64,
    /// 当晚收工含救济后的期末现金（= `state.cash`）。
    pub cash_close: i64,
    /// 出工司机数。
    pub drivers: u32,
    /// 当晚离职人数。
    pub quits: u32,
    pub online_min: u32,
    pub idle_min: u32,
    pub busy_min: u32,
    /// 收工时的口碑（星）。
    pub rating: f64,
    /// 收工时的用户数。
    pub users: i64,
}

/// 一个商圈最近一晚的口碑快照（v49）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct ZoneSnap {
    /// 商圈键（park / res / cbd …）。
    pub zone: String,
    /// 收工后的口碑（星）。
    pub rep: f64,
    /// 明晚这个商圈的新单倍率。
    pub mult: f64,
    /// 今晚的服务分（星）；没人下单时为空，口碑不动。
    pub score: Option<f64>,
    pub orders: u32,
    pub done: u32,
    pub lost: u32,
    /// 平均等车分钟（没接到客人时为 0）。
    pub wait: f64,
    /// 今晚该商圈完单车费合计（元，DS-292）。
    pub fares: i64,
}

const fn default_initial_cash() -> i64 {
    3000
}

/// 一条账本备注：0 元的科目说明（比如「终止合同，保证金 N 元不退」——钱早已在签约时扣走，
/// 这里只记去向，不动现金）。最多保留 [`Ledger::NOTES_MAX`] 条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LedgerNote {
    /// 记这笔备注的当晚（day）。
    pub day: u32,
    /// 科目 key（[`CashCat::key`]）。
    pub cat: String,
    /// 说明文字。
    pub text: String,
}

/// 存档里的账本。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct Ledger {
    /// 开局初始现金（用于全生命周期现金守恒核对）。
    #[serde(default = "default_initial_cash")]
    pub initial_cash: i64,
    /// 开业以来的订单分账合计。
    pub total: Book,
    /// 开业以来的全盘现金流量累计（含已结算夜与当前未开夜的白天）。
    pub total_cash: CashFlow,
    /// 当天尚未开夜的白天现金流（收工写入 `DaySnap.day_flow` 后清零）。
    pub pending_day: CashFlow,
    /// 最近几晚的每日快照（旧的在前）。
    pub days: Vec<DaySnap>,
    /// 最近一晚的小时快照。
    pub last_night: Vec<HourSnap>,
    /// 最近一晚各商圈的口碑（v49，顺序同 `ZONE_KEYS`）。
    pub zones: Vec<ZoneSnap>,
    /// 账本备注（0 元科目的去向说明；新的在前，最多 [`Ledger::NOTES_MAX`] 条）。
    #[serde(default)]
    pub notes: Vec<LedgerNote>,
}

impl Ledger {
    /// 备注最多保留多少条（新的在前）。
    pub const NOTES_MAX: usize = 50;
}

impl Default for Ledger {
    fn default() -> Self {
        Ledger {
            initial_cash: default_initial_cash(),
            total: Book::default(),
            total_cash: CashFlow::default(),
            pending_day: CashFlow::default(),
            days: Vec::new(),
            last_night: Vec::new(),
            zones: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// 夜里的累加器（不进存档）。订单金额已精确整数清算，小时桶累加保持 0 误差。
#[derive(Debug, Clone, Default)]
pub struct NightLedger {
    hours: Vec<HourAcc>,
    seen: Seen,
    /// 各商圈全晚的服务统计（区域口碑用，下标同 `ZONE_KEYS`）。
    pub zones: [ZoneAcc; ZONE_KEYS.len()],
}

/// 一个商圈一晚的服务统计。
#[derive(Debug, Clone, Copy, Default)]
pub struct ZoneAcc {
    /// 新下的单。
    pub orders: u32,
    /// 丢的单（超时没人接、盟友失约、被抢、事件退单）。
    pub lost: u32,
    /// 接到客人的单：等车分钟合计、接单司机星级合计、单数。
    pub wait_sum: f64,
    pub stars_sum: f64,
    pub wait_n: u32,
}

#[derive(Debug, Clone, Default)]
struct HourAcc {
    done: u32,
    lost: u32,
    gross: i64,
    commission: i64,
    driver_net: i64,
    subsidy: i64,
    promo_subsidy: i64,
    reserve: i64,
    channel: i64,
    ally_income: i64,
    online: f64,
    idle: f64,
    busy: f64,
    zone_orders: [u32; ZONE_KEYS.len()],
    zone_done: [u32; ZONE_KEYS.len()],
}

/// 上一次采样时 `NightStats` 的值（求增量用）。
#[derive(Debug, Clone, Default)]
struct Seen {
    done: u32,
    lost: u32,
    gross: i64,
    commission: i64,
    pay: i64,
    subsidy: i64,
    promo_subsidy: i64,
    reserve: i64,
    channel: i64,
    ally_income: i64,
}

fn hours_per_night() -> usize {
    let c = &cfg().night;
    ((c.night_end - c.night_start) / 60).max(1) as usize
}

impl NightLedger {
    pub fn new() -> NightLedger {
        NightLedger { hours: vec![HourAcc::default(); hours_per_night()], seen: Seen::default(), zones: Default::default() }
    }

    fn hour_of(&self, t: f64) -> usize {
        let h = ((t - cfg().night.night_start as f64) / 60.0).floor();
        (h.max(0.0) as usize).min(self.hours.len() - 1)
    }

    /// 新下了一单（spawn 时调）。
    pub fn on_order(&mut self, t: f64, z: Zone) {
        let h = self.hour_of(t);
        self.hours[h].zone_orders[zone_idx(z)] += 1;
        self.zones[zone_idx(z)].orders += 1;
    }

    /// 丢了一单（区域口碑的取消率）。
    pub fn on_lost(&mut self, z: Zone) {
        self.zones[zone_idx(z)].lost += 1;
    }

    /// 接到了客人（区域口碑的等车时长与司机评分）。
    pub fn on_pickup(&mut self, z: Zone, wait: f64, stars: f64) {
        let a = &mut self.zones[zone_idx(z)];
        a.wait_sum += wait;
        a.stars_sum += stars;
        a.wait_n += 1;
    }

    /// 跑成一单（finish 时调，按接客商圈记热力图）。
    pub fn on_done(&mut self, t: f64, z: Zone) {
        let h = self.hour_of(t);
        self.hours[h].zone_done[zone_idx(z)] += 1;
    }
}

/// 每个 tick 末尾调：把流水增量记进当前小时，累计司机在线 / 空驶 / 载客时间。
pub fn sample(n: &mut Night, dt: f64) {
    // 流水（完单 / 丢单 / 金额）和 on_done 一样按 tick 末的时刻入账：tick 末恰好
    // 跨整点时，热力图的 zone_done 和小时的 book.done 才会落进同一个桶。
    let hf = n.ledger.hour_of(n.t);
    // 司机在线时间是持续量，按刚过去的这个 tick 的时间段归属。
    let h = n.ledger.hour_of(n.t - dt);
    let s = &n.stats;
    let led = &mut n.ledger;
    let a = &mut led.hours[hf];
    let p = &mut led.seen;
    a.done += s.done - p.done;
    a.lost += s.lost - p.lost;
    a.gross += s.gross - p.gross;
    a.commission += s.commission - p.commission;
    a.driver_net += s.pay - p.pay;
    a.subsidy += s.subsidy - p.subsidy;
    a.promo_subsidy += s.promo_subsidy - p.promo_subsidy;
    a.reserve += s.reserve - p.reserve;
    a.channel += s.channel - p.channel;
    a.ally_income += s.overflow_income - p.ally_income;
    *p = Seen {
        done: s.done,
        lost: s.lost,
        gross: s.gross,
        commission: s.commission,
        pay: s.pay,
        subsidy: s.subsidy,
        promo_subsidy: s.promo_subsidy,
        reserve: s.reserve,
        channel: s.channel,
        ally_income: s.overflow_income,
    };
    if dt > 0.0 {
        let m = &mut led.hours[h];
        for d in &mut n.drivers {
            match d.state {
                DrState::Off => continue,
                DrState::Idle | DrState::Returning | DrState::ToPickup => {
                    m.idle += dt;
                    d.idle_min += dt;
                }
                DrState::Driving | DrState::Away => {
                    m.busy += dt;
                    d.busy_min += dt;
                }
                DrState::Rest => {}
            }
            m.online += dt;
            d.on_min += dt;
        }
    }
}

fn round_u(x: f64) -> u32 {
    x.round().max(0.0) as u32
}

fn hour_snaps(led: &NightLedger) -> Vec<HourSnap> {
    let start = cfg().night.night_start.max(0) as u32;
    led.hours
        .iter()
        .enumerate()
        .map(|(i, a)| HourSnap {
            t0: start + i as u32 * 60,
            book: Book {
                done: a.done,
                lost: a.lost,
                gross: a.gross,
                commission: a.commission,
                driver_net: a.driver_net,
                subsidy: a.subsidy,
                promo_subsidy: a.promo_subsidy,
                reserve: a.reserve,
                channel: a.channel,
                ally_income: a.ally_income,
            },
            online_min: round_u(a.online),
            idle_min: round_u(a.idle),
            busy_min: round_u(a.busy),
            zone_orders: a.zone_orders.to_vec(),
            zone_done: a.zone_done.to_vec(),
        })
        .collect()
}

/// 收工时调（救济判定之后、夜报数字都填好）：写最近一晚的小时快照、追加每日快照、累加总账。
pub fn close_night(n: &mut Night, drivers: u32, settled_day: u32) {
    sample(n, 0.0);
    let hours = hour_snaps(&n.ledger);
    let s = &n.stats;
    let book = Book {
        done: s.done,
        lost: s.lost,
        gross: s.gross,
        commission: s.commission,
        driver_net: s.pay,
        subsidy: s.subsidy,
        promo_subsidy: s.promo_subsidy,
        reserve: s.reserve,
        channel: s.channel,
        ally_income: s.overflow_income,
    };
    let day_flow = std::mem::take(&mut n.st.ledger.pending_day);
    let night_flow = n.stats.cash_flow.clone();
    let cash_open = n.cash0 - day_flow.net();
    let cash_close = n.st.cash;
    debug_assert_eq!(
        cash_open + day_flow.net() + night_flow.net(),
        cash_close,
        "日内现金流不守恒：open={cash_open}, day={}, night={}, close={cash_close}",
        day_flow.net(),
        night_flow.net()
    );
    let sum = |f: fn(&HourSnap) -> u32| hours.iter().map(f).sum::<u32>();
    let day = DaySnap {
        day: settled_day,
        book: book.clone(),
        net: n.summary.net,
        day_flow,
        night_flow,
        cash_open,
        cash_close,
        drivers,
        quits: n.summary.quits.len() as u32,
        online_min: sum(|h| h.online_min),
        idle_min: sum(|h| h.idle_min),
        busy_min: sum(|h| h.busy_min),
        rating: n.st.rating as f64 / 10.0,
        users: n.st.users,
    };
    let keep = cfg().ledger.history_days.max(1);
    let l = &mut n.st.ledger;
    l.total.add(&book);
    l.days.push(day);
    if l.days.len() > keep {
        let cut = l.days.len() - keep;
        l.days.drain(..cut);
    }
    l.last_night = hours;
    let scores = crate::rules::reputation::close_night(&mut n.st, &n.ledger.zones);
    let mut zones = Vec::with_capacity(ZONE_KEYS.len());
    for (i, z) in ZONE_KEYS.iter().enumerate() {
        let a = &n.ledger.zones[i];
        let rep = n.st.zone_rep[i];
        // 和 hour_snaps 一致：完单按接客商圈算
        let done = n.ledger.hours.iter().map(|h| h.zone_done[i]).sum();
        let fares = if n.stats.slot_fares.len() == 12 {
            match z {
                Zone::Food => n.stats.slot_fares[0] + n.stats.slot_fares[1] + n.stats.slot_fares[2],
                Zone::Night => n.stats.slot_fares[3] + n.stats.slot_fares[4] + n.stats.slot_fares[5],
                Zone::Snack => n.stats.slot_fares[6] + n.stats.slot_fares[7],
                Zone::Cbd => n.stats.slot_fares[8] + n.stats.slot_fares[9],
                Zone::Hotel => n.stats.slot_fares[10] + n.stats.slot_fares[11],
                _ => 0,
            }
        } else {
            0
        };
        zones.push(ZoneSnap {
            zone: z.as_str().to_string(),
            rep,
            mult: (crate::rules::reputation::mult_of(rep) * 1000.0).round() / 1000.0,
            score: scores[i].map(|s| (s * 100.0).round() / 100.0),
            orders: a.orders,
            done,
            lost: a.lost,
            wait: if a.wait_n > 0 { (a.wait_sum / f64::from(a.wait_n) * 10.0).round() / 10.0 } else { 0.0 },
            fares,
        });
    }
    n.st.ledger.zones = zones;
}

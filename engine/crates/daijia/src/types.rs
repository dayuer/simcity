//! 前后端共用的数据结构。字段名按 camelCase 序列化，并导出为 TypeScript。
//! 钱、评分都是整数（评分为十分之一分），不使用浮点。

use crate::config::cfg;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::rules::chapters::GoalResult;
pub use crate::rules::characters::{DepartedDriver, DepartureReason, DriverTemper, PersonMemory};
pub use crate::rules::lawsuit::LawsuitStrategy;
pub use crate::rules::platform::PlatformPhase;
pub use crate::rules::rivals::{RivalCompany, RivalStyle};

fn default_rivals() -> Vec<RivalCompany> {
    crate::rules::rivals::initial_rivals()
}

fn default_player_share() -> f64 {
    cfg().rivals.initial_player_share
}

/// 旧档司机缺 `orders` 时补的单数（= 黄金门槛）。
fn legacy_driver_orders() -> u32 {
    crate::config::cfg().tiers.senior_init_orders()
}

/// 一个司机。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Driver {
    pub id: u32,
    pub name: String,
    /// 骑车速度系数（0.92–1.08）。
    #[serde(default = "default_skill")]
    pub skill: f64,
    /// 士气（0–100）。
    #[serde(default = "default_morale")]
    pub morale: i64,
    /// 星级（4.55–4.95，VIP 要 ★4.7 以上）。
    #[serde(default = "default_stars")]
    pub stars: f64,
    /// 上工晚数（复盘用）。
    #[serde(default)]
    pub nights: u32,
    /// 今晚轮休（rw-spec 2026-11-20 §3 排班）：不出工、没有收入；
    /// 收工士气按 +8 结算（仍吃抽成档 dm）。旧档默认 false。
    #[serde(default)]
    pub shift_off: bool,
    /// 司机自购的电动车（DS-170：骑行速度 ×1.35）。旧档默认 false。
    #[serde(default)]
    pub ebike: bool,
    /// 不接偏远单（规格 2026-11-21 §3.2）：长途单和 remote_km 以上的单不派给他。旧档默认 false。
    #[serde(default)]
    pub no_remote: bool,
    /// 上一晚实得收入（用于估算时薪，决定购买电动车意愿）。旧档默认 0。
    #[serde(default)]
    pub last_earn: i64,
    /// 累计完成单数（用于计算司机等级）。
    /// 旧档（等级上线前）没有这个字段：按黄金门槛补 22 单，免得老司机一夜之间掉成青铜、
    /// 接不了 VIP 和长途（等级之前 VIP 只看 ★4.7、长途不设门槛）。新招的司机显式从 0 开始。
    #[serde(default = "legacy_driver_orders")]
    pub orders: u32,
    /// 招人时收取的押金（元，0 表示免押，300 表示收押；进负债，离职退还；旧档缺省为 0）。
    #[serde(default)]
    pub deposit: i64,
    /// 是否正在进行入职培训（true 时第一晚不上线，收工后清零；旧档缺省为 false）。
    #[serde(default)]
    pub training: bool,
    /// 连续单量低于当晚出工平均 50% 的晚数（DS-207）。
    #[serde(default)]
    pub low_order_streak: u32,
    /// 不满等级（DS-207：0 正常 / 1 抱怨理论 / 2 消极降效 / 3 极度不满）。
    #[serde(default)]
    pub discontent: u8,
    /// 不满后未处理的连续晚数（DS-207）。
    #[serde(default)]
    pub unresolved_nights: u32,
    /// 累计被客人夸奖次数（DS-207）。
    #[serde(default)]
    pub praise_count: u32,
    /// 上一晚完成单数（DS-207）。
    #[serde(default)]
    pub last_trips: u32,
    /// 抱怨对话最近一次该弹的白天（DS-251，收工时记 day+1；0 = 从没弹过）。
    #[serde(default)]
    pub complained_day: u32,
    /// 上次弹抱怨时的低单量连续和不满等级（DS-251：没变深就不重弹）。
    #[serde(default)]
    pub complained_streak: u32,
    #[serde(default)]
    pub complained_discontent: u32,
    /// 司机脾气性格（W8/DS-233）。
    #[serde(default)]
    pub temper: DriverTemper,
    /// 单位时间净收入的滑动平均（元/在线小时；0 = 还没正经跑过一晚，v46 留存模型）。
    #[serde(default)]
    pub income_ema: f64,
    /// 空驶率的滑动平均（空驶 ÷（空驶 + 载客），v46 留存模型）。
    #[serde(default)]
    pub idle_ema: f64,
    /// 被平台签约筛掉（不接平台导流单，仍接自家电话单；历史线任务 16）。
    /// 没有 serde default：旧档走重置工具（D10）。
    pub screened: bool,
}

impl Driver {
    /// 按当前星级与累计完成单数计算司机等级。
    pub fn tier(&self) -> crate::rules::tiers::DriverTier {
        crate::rules::tiers::driver_tier(self.stars, self.orders)
    }

    /// 司机是否处于不满状态（DS-207）。
    pub fn is_discontent(&self) -> bool {
        self.discontent > 0 || self.morale < 45
    }

    /// 消极接单/降效时的骑行速度倍率（DS-207）。
    pub fn speed_mult(&self) -> f64 {
        if self.discontent >= 2 {
            0.80
        } else {
            1.0
        }
    }
}

fn default_skill() -> f64 {
    1.0
}

fn default_morale() -> i64 {
    70
}

fn default_dispatch_strategy() -> String {
    "nearest".into()
}

fn default_surge_cap() -> f64 {
    crate::config::cfg().dispatch.surge_cap_default
}

fn default_stars() -> f64 {
    4.7
}

/// 三项升级是否已买，字段顺序即序列化顺序（旧存档多余的 auto/center/ebike 字段会被忽略）。
/// 自动派单改版（2026-11-20 §1）：auto（智能派单）从第 1 晚起人人常开、center（调度中心）
/// 的 VIP/长途自动派免费，两个升级不再是商品。
/// DS-170：ebike（电动车）改为司机个人购买，不再是公司装备。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Upgrades {
    #[serde(default)]
    pub heat: bool,
    #[serde(default)]
    pub station: bool,
    /// 已废弃：司管改成了岗位 + 雇人（见 `staff.manager_post`）。只为读旧档保留，
    /// 迁移时由 `State::migrate_legacy` 转过去，新存档不再写这个字段。
    #[serde(default, skip_serializing_if = "is_false")]
    pub manager: bool,
    /// 行车记录仪（W3/DS-212）：诬赖剐蹭时据理力争胜率大增。旧档默认没有。
    #[serde(default)]
    pub dashcam: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// 人力（司管、客服）的存档状态。客服人数在 DS-285 接上。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StaffState {
    /// 司管岗位是否已开（开岗一次性付费，之后减到 0 人也保留）。
    #[serde(default)]
    pub manager_post: bool,
    /// 在岗的司管人数。
    #[serde(default)]
    pub managers: u32,
    /// 客服人数（DS-285）。
    #[serde(default)]
    pub cs: u32,
}

/// 客服要处理的一类事项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CaseKind {
    /// 客人投诉。
    Complaint,
    /// 难缠客人拍板（拒付、诬赖剐蹭、违规要求、大客户挑剔）。
    Incident,
    /// 轻事故（剐蹭）理赔。
    LightAccident,
    /// 重事故（伤人）理赔。
    HeavyAccident,
}

/// 一件等客服处理的事项（DS-285）。处理能力按 weight 计件，处理不完就积压、升级。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Case {
    pub kind: CaseKind,
    /// 工作量（件，见 staff.case_weight）。
    pub weight: u32,
    /// 产生的当晚（day）。
    pub day: u32,
    /// 事故当事司机的 id（只有事故有；升级扣士气用）。
    #[serde(default)]
    pub driver_id: Option<u32>,
    /// 事故定损金额（只有事故有；重事故升级时可能起诉）。
    #[serde(default)]
    pub claim: i64,
    /// 重事故在事发当晚已经摇到起诉（升级时不再重复摇）。
    #[serde(default)]
    pub sued: bool,
    /// 已经升级过（只升级一次）。
    #[serde(default)]
    pub escalated: bool,
}

/// 代驾责任险的计费方式（历史线任务 18，D8 第 10 条缩小版）：
/// 按单（每完成一单从司机收入代扣）或按人包月（公司按人头每月付）。
/// 新开局默认按单，承接旧档 `ins_per_order: true` 的口径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, rename_all = "snake_case")]
pub enum InsPlan {
    /// 没买：事故赔付里没有代驾责任险这一层。
    None,
    /// 按单：司机每单代扣 `insurance.per_order`。
    PerOrder,
    /// 按人包月：公司每月按人头付 `insurance.monthly_per_head`。
    MonthlyPerHead,
}

/// 白天的存档（sim 的 State）。夜间模拟需要的经营字段按原型 meta 补齐（阶段 C）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct State {
    pub day: u32,
    /// 城市日期序号（city::calendar 的 n；历史线 D1）。每晚收工 +1，跳年时直接设成下一章开局日。
    /// 星期、节日、天气由 city::calendar::day(st.date, st.map_seed) 查。没有 serde default：旧档必须走重置工具（D10）。
    pub date: u32,
    pub cash: i64,
    pub earned: i64,
    /// 评分，单位为十分之一分（4.5 分存为 45）。
    pub rating: i64,
    pub drivers: Vec<Driver>,
    pub up: Upgrades,
    /// 人力（司管、客服）。旧档缺省为没开岗、没人。
    #[serde(default)]
    pub staff: StaffState,
    /// 等客服处理的积压事项，按产生先后排（DS-285）。
    #[serde(default)]
    pub cases: Vec<Case>,
    /// 最近 7 晚每晚新增的事项件数（旧→新；看板的近 7 晚日均用）。
    #[serde(default)]
    pub case_history: Vec<u32>,
    /// 最近 `system.fee_window_nights` 晚每晚完成单数（旧→新），系统服务费按总和分档（DS-286）。
    #[serde(default)]
    pub orders_30: Vec<u32>,
    /// 已拿到的 BUFF 层数，键为 BUFF 名。
    pub buffs: BTreeMap<String, u32>,
    pub ms_idx: u32,
    pub buff_offer: Option<Vec<String>>,
    pub buff_free: bool,
    pub ch: u32,
    pub bankrupt: bool,
    /// 现金连续为负的晚数（转正清零；达到 chapters.bankrupt_days 倒闭，D5）。
    pub negative_days: u32,
    /// 本章第一天的存档（重来用）。快照自己的 chapter_start 恒为 None，只嵌一层（D3）。
    pub chapter_start: Option<Box<State>>,
    /// 本章已重来的次数（RestartChapter +1；ReviewAck 记进复盘并清零）。
    pub restarts: u32,
    /// 价格方案（0 实惠跑量 / 1 标准均衡 / 2 尊享长途；DS-183 兼容旧档 price 字段）。
    #[serde(default = "default_fare_plan", alias = "price")]
    pub fare_plan: u32,
    /// 公司抽成档位（0 免佣 / 1 十 / 2 十五 / 3 二十）。
    #[serde(default = "default_take")]
    pub take: u32,
    /// 用户数。
    #[serde(default = "default_users")]
    pub users: i64,
    /// 广告剩下的晚数。
    #[serde(default)]
    pub ads_left: u32,
    /// 招募广告剩下的晚数（v46）。
    #[serde(default)]
    pub recruit_left: u32,
    /// 开着的运营手段（键见 rules::ops::OPS）。
    #[serde(default)]
    pub ops: BTreeMap<String, bool>,
    /// 重点商圈（商圈槽下标 0..12，最多 2 个；rw-spec 2026-11-20 §3.1）。
    /// 空闲司机选蹲守点时，重点商圈的场所地块打分 +15。
    #[serde(default)]
    pub focus: Vec<u32>,
    /// 派单策略（规格 2026-11-21 §4.2）：nearest / quality / idle。旧档默认 nearest。
    #[serde(default = "default_dispatch_strategy")]
    pub dispatch_strategy: String,
    /// 商圈溢价上限（规格 §5.3），取值见 dispatch.surge_cap_options。旧档用配置默认值。
    #[serde(default = "default_surge_cap")]
    pub surge_cap: f64,
    /// 本章目标已达成，等早上的复盘卡确认。
    #[serde(default)]
    pub ch_done: bool,
    /// 已看过开场白的章（0 基；ch_seen < ch 时先出章节开场卡）。
    #[serde(default)]
    pub ch_seen: u32,
    /// 开局卡（开业抽成）是否已经出过。
    #[serde(default)]
    pub opened: bool,
    /// 早上还没选完的经营卡队列。
    #[serde(default)]
    pub morning_q: Vec<MorningCard>,
    /// 本章累计统计（复盘卡用；换章清零）。
    #[serde(default)]
    pub stat: ChapterStat,
    /// 上一章的复盘指标（复盘卡里「上一章是 X」用）。
    #[serde(default)]
    pub prev_m: Option<BTreeMap<String, f64>>,
    /// 打完的章的复盘记录，一章一条（时间轴用；历史线任务 3）。没有 serde default：旧档走重置工具（D10）。
    pub reviews: Vec<ReviewRecord>,
    /// 待确认的跳年报告（ReviewAck 后有值，AckJump 清掉；跳年页读它）。旧档走重置工具（D10）。
    pub jump_report: Option<JumpReport>,
    /// 累计电动车销售佣金（DS-170）。旧档默认 0。
    #[serde(default)]
    pub ebike_comm: i64,
    /// 按司机等级覆盖的抽成档位（下标 0..4 对应青铜..王者；None 表示沿用全局 take）。旧档默认全 None。
    #[serde(default)]
    pub tier_takes: [Option<u32>; 4],
    /// 企业月结应收账款列表（DS-181；旧档缺省为空）。
    #[serde(default)]
    pub receivables: Vec<Receivable>,
    /// 已签的服务商合同（历史线任务 11）。没有 serde default：旧档必须走重置工具（D10）。
    pub contracts: Vec<ContractState>,
    /// 被清退后不能再签的合同 key（本章内有效；历史线任务 13 清退时填）。
    pub contract_banned: Vec<String>,
    /// 自己做了叫单小程序（第 2 章「三条路」之一；抵消一部分飞鸽的散客倍率，任务 15）。旧档走重置工具（D10）。
    pub own_app: bool,
    /// 「三条路」已定夺的选项位（bit0 App / bit1 共享 / bit2 商户 / bit3 都不选；任务 15）。旧档走重置工具（D10）。
    pub fork_done: u8,
    /// 签约餐饮商户每单返佣档位（0 = ¥3, 1 = ¥5, 2 = ¥8；DS-182，旧档默认 0）。
    /// 原来餐饮和酒吧共用这一个档位；分开设置后它只管餐饮。
    #[serde(default)]
    pub partner_rebate: u32,
    /// 本周被客人夸奖次数（DS-207，周一清零）。
    #[serde(default)]
    pub weekly_praises: u32,
    /// 集体停工剩余晚数（DS-207）。
    #[serde(default)]
    pub strike_days: u32,
    /// 让步处理累计次数（DS-207，谈/让步会养成习惯）。
    #[serde(default)]
    pub concession_habit: u32,
    /// 硬来处理累计次数（DS-207，硬来伤口碑、招人变难）。
    #[serde(default)]
    pub hardline_rep: u32,
    /// 待处理的被夸司机 id（DS-208，次日调度员对话框弹出）。
    #[serde(default)]
    pub pending_praise_driver: Option<u32>,
    /// 本周客人投诉数（W3，周一清零；看板「客诉率」用）。
    #[serde(default)]
    pub weekly_complaints: u32,
    /// 累计客人投诉数（W3；W4 的官司事件从这里接）。
    #[serde(default)]
    pub total_complaints: u32,
    /// 签约酒吧 KTV 每单返佣档位（main）。旧档没有这个字段（None）时沿用原来共用的档位。
    #[serde(default)]
    pub partner_rebate_night: Option<u32>,
    /// 今天已处理过的司机事件（kind → 处理时的 day；DS-250，一天一次）。旧档缺省为空。
    #[serde(default)]
    pub driver_events_day: BTreeMap<String, u32>,
    /// 代驾责任险计费（历史线任务 18，D8 第 10 条缩小版）：按单 / 按人包月二选一。
    /// 没买、保险方解约或司机出险满 `insurance.max_strikes` 时，
    /// 事故赔付里没有代驾责任险这一层，剩余部分公司自掏。
    /// 没有 serde default：旧档走重置工具（D10）。新开局默认按单（承接旧的 true）。
    pub ins_plan: InsPlan,
    /// 同一司机累计出险次数（司机 id → 次数；满 `insurance.max_strikes` 后不再承保）。
    pub ins_strikes: BTreeMap<u32, u32>,
    /// 本月保险理赔支出（元，代驾责任险那一层实际赔的）。
    pub ins_claims_month: i64,
    /// 本月保费（按单：司机代扣合计；包月：公司月付）。
    pub ins_premium_month: i64,
    /// 赔付率连续过高的月数（好的月份清零）。
    pub ins_bad_months: u32,
    /// 保险方解约：本局买不了，跳年换保险方后清除（历史线任务 18）。
    pub ins_dropped: bool,
    /// 累计事故数（W4/DS-216）。
    #[serde(default)]
    pub total_accidents: u32,
    /// 累计伤人重事故数（W4/DS-216，跨周官司的源头）。
    #[serde(default)]
    pub heavy_accidents: u32,
    /// 累计公司自掏的事故赔款（元，W4/DS-216）。
    #[serde(default)]
    pub accident_paid_total: i64,
    /// 进行中的官司（跨周长期事件，W4/DS-217）。旧档缺省为空。
    #[serde(default)]
    pub lawsuits: Vec<Lawsuit>,
    /// 已结案的官司（新的在前，最多 `rules::lawsuit::LOG_MAX` 条；江城晚报素材）。
    #[serde(default)]
    pub lawsuit_log: Vec<LawsuitRecord>,
    /// 同城小代驾对手公司（W5/DS-220）。
    #[serde(default = "default_rivals")]
    pub rivals: Vec<RivalCompany>,
    /// 玩家本周累计完成单量（周日收工后结算份额并清零）。
    #[serde(default)]
    pub player_week_orders: u32,
    /// 玩家当前全城单量份额（0.0..=1.0，每周更新，与 rivals 之和 = 1.0）。
    #[serde(default = "default_player_share")]
    pub player_share: f64,
    /// 玩家上周全城单量份额（0.0..=1.0）。
    #[serde(default = "default_player_share")]
    pub player_prev_share: f64,
    /// 近期对手动态（新的在前，看板/江城晚报用，最多保留 12 条）。
    #[serde(default)]
    pub rival_news: Vec<String>,
    /// 大平台「万象出行」当前阶段（W6/DS-225）。
    #[serde(default)]
    pub platform_phase: PlatformPhase,
    /// 大平台全城新闻（新的在前，最多保留 12 条，W6/DS-225）。
    #[serde(default)]
    pub platform_news: Vec<String>,
    /// 当前所在补贴波的 key（platform.waves；空 = 还没有任何波进场。历史线 D6）。
    #[serde(default)]
    pub platform_wave: String,
    /// 平台补贴战的应对策略（0 跟着烧 / 1 守大客户 / 3 合纵抱团；「接入平台」随任务 11 的合同走）。
    #[serde(default)]
    pub platform_strategy: Option<u8>,
    /// 玩家的护城河用户数（不受补贴战叛逃影响，DS-295）。
    #[serde(default)]
    pub moat_users: i64,
    /// 万象平台累计抢走并留存的用户数（DS-295）。
    #[serde(default)]
    pub wanxiang_users: i64,

    /// 已签约的跨界连横渠道（insurance/bank/dealer4s/liquor，W6/DS-226）。
    #[serde(default)]
    pub channel_partners: Vec<String>,
    /// 吞并收购后接收的商户合同商圈 key（W6/DS-226）。
    #[serde(default)]
    pub acquired_zones: Vec<String>,
    /// 人物记忆台账（小周、司机、对手老板、平台地区经理、合作商户，W8/DS-233）。
    #[serde(default)]
    pub memories: BTreeMap<String, PersonMemory>,
    /// 离队司机档案（用于追踪被开除后投靠对手，W8/DS-233）。
    #[serde(default)]
    pub departed_drivers: Vec<DepartedDriver>,
    /// 帮合作饭店/商户兜底处理难缠客人的次数（续约给优惠，W8/DS-233）。
    #[serde(default)]
    pub merchant_helped: u32,
    /// 经营账本：总账、每日快照、最近一晚的小时快照（v45，前端报表只读这份）。
    #[serde(default)]
    pub ledger: crate::ledger::Ledger,
    /// 各商圈口碑（星，v49，下标同 `ledger::ZONE_KEYS`）。旧档为空，按 `reputation.start` 算。
    #[serde(default)]
    pub zone_rep: Vec<f64>,
    /// 树大招风威胁度（0.0..=1.0，DS-292）。
    #[serde(default)]
    pub threat: f64,
    /// 上一晚各商圈槽位车费（DS-292，供对手瞄准玩家最赚钱商圈）。
    #[serde(default)]
    pub slot_fares: Vec<i64>,
    /// 价格战应对策略（0: 跟降 / 1: 拼服务 / 2: 补贴老客；None 为无价格战，DS-293）。
    #[serde(default)]
    pub price_war_strategy: Option<u8>,
    /// 当前发起价格战的对手 id（DS-293）。
    #[serde(default)]
    pub price_war_rival_id: Option<String>,
    /// 历史最高单量份额（DS-303）。
    #[serde(default)]
    pub max_player_share: f64,
    /// 下一家新对手进城的目标天数（None 为暂无排期，DS-296）。
    #[serde(default)]
    pub next_entrant_day: Option<u32>,
    /// 平滑平均等车时长（分钟，DS-308 回流浮动用）。
    #[serde(default = "default_avg_pickup")]
    pub avg_pickup: f64,
    /// 本局专属地图种子（0 或缺省为标准默认城 `MAP_SEED`，新开局随机分配模块化新地图）。
    #[serde(default = "default_map_seed")]
    pub map_seed: u32,
}

fn default_avg_pickup() -> f64 {
    15.0
}

fn default_map_seed() -> u32 {
    city::MAP_SEED
}

/// 一场进行中的官司（W4/DS-217）：伤者起诉，玩家三选一，几周后出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Lawsuit {
    /// 立案那天（day）。
    pub filed_day: u32,
    /// 出结果的那天（day）；和解会缩短到一周内。
    pub verdict_day: u32,
    /// 伤者索赔金额（元）。
    pub claim: i64,
    /// 当事司机名字。
    pub driver: String,
    /// 转单层数（1 = 自家派单；2 = 经万象聚合平台转来，最说不清）。
    pub layers: u32,
    /// 玩家选的应对；None = 还没选，出结果时按硬扛处理。
    pub strategy: Option<LawsuitStrategy>,
    /// 已经付掉的费用（律师费之类，选策略时扣）。
    #[serde(default)]
    pub paid: i64,
}

/// 一场官司的结果（江城晚报素材）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LawsuitRecord {
    pub filed_day: u32,
    pub verdict_day: u32,
    pub claim: i64,
    pub driver: String,
    pub layers: u32,
    pub strategy: LawsuitStrategy,
    /// 公司是否全身而退（和解记为 true）。
    pub won: bool,
    /// 律师费 / 和解款 / 判赔合计（元，含已付的律师费）。
    pub cost: i64,
    /// 其中判赔（和解款计入这里；胜诉为 0）。
    pub payout: i64,
}

/// 应收账款的来源（历史线任务 12）：回款时按它记不同的现金科目。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ReceivableSource {
    /// 企业月结客户（DS-181），回款记 `CashCat::ArCollected`。
    Enterprise,
    /// 平台单分账佣金（T+1 到账），回款记 `CashCat::PlatformPayout`。
    Platform,
}

/// 一笔企业月结应收账款（DS-181）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Receivable {
    /// 到期回款的天数（记录当晚 day + 30）。
    pub due_day: u32,
    /// 应收金额（元）。
    pub amount: i64,
    /// 来源（历史线任务 12）：企业月结 / 平台单分账。没有 serde default：旧档走重置工具（D10）。
    pub source: ReceivableSource,
    /// 到期核销比例（0..1，坏账归服务商；只有走万象账期的平台单有）。
    #[serde(default)]
    pub bad_debt_rate: Option<f64>,
}

/// 合同的月度考核累计（本月 1 日起；历史线任务 13 月底结算用）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MonthStat {
    /// 本月已过晚数。
    pub nights: u32,
    /// 本月完单总数（含平台单）。
    pub done: u32,
    /// 本月平台单上的事故件数。
    pub accidents: u32,
    /// 本月平台单数。
    pub orders: u32,
    /// 本月客诉数。
    pub complaints: u32,
    /// 本月被查到招揽的次数。
    pub solicit_hits: u32,
}

/// 一份签了的服务商合同（历史线任务 11 / D7）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ContractState {
    /// 合同 key（config contracts.defs 里的 key，如 "kuaima"）。
    pub key: String,
    /// 签约那天（城市日期序号）。
    pub signed_date: u32,
    /// 签约后第几晚（收工 +1；第二、三笔按它到点扣）。
    pub nights: u32,
    /// 已付的分期笔数（1..=3；第一笔在签约当场付）。
    pub tranches_paid: u8,
    /// 平台代管的保证金（元；终止不退）。
    pub deposit_held: i64,
    /// 考核档位 0..=3，0 最好（任务 13 月底定档；佣金、导流都按它）。
    pub tier: u8,
    /// 累计被查到招揽的次数（到 solicit_max 清退）。
    pub solicit_hits: u32,
    /// 保证金被扣后，必须在这个 day 之前补足，否则暂停导流。
    pub topup_due: Option<u32>,
    /// 本月累计（考核用，任务 13）。
    pub month: MonthStat,
    /// 规则单方改通知的 id，等答复（任务 14）。
    pub pending_notice: Option<u32>,
    /// 通知答复截止（day；`notice_nights` 晚没答复视为接受）。
    pub notice_deadline: Option<u32>,
    /// 已接受的规则变化 id（考核与佣金按它叠加效果；任务 14）。
    pub applied_rules: Vec<u32>,
    /// 佣金比例加项（负数 = 佣金少几个点；跳年 ContractRule 事件直接生效，任务 14）。
    pub commission_shift: f64,
    /// 补贴账户余额（元；玩家充值进，平台按补贴单扣，第 7 条，只有万象配了）。
    pub subsidy_balance: i64,
    /// 补贴账户累计充值（元；每满 1 万换平台服务费折扣）。
    pub subsidy_topup_total: i64,
    /// 先赔追偿的待扣额（元，已按 recoup_markup 放大；下次平台分账到账时扣，第 9 条）。
    pub advance_owed: i64,
    /// 平台单方下线通知已送达、还没了结（第 6 条，只有万象配了）。
    pub pending_delist: bool,
    /// 下线通知的终止截止（day；过了这晚合同终止并禁签）。
    pub delist_deadline: Option<u32>,
}

impl State {
    /// 旧档迁移（DS-284）：司管从买断装备（`up.manager`）改成「开岗 + 雇人」。
    /// `up.manager = true` → 岗位已开、司管 1 人。返回是否改动了存档。
    pub fn migrate_legacy(&mut self) -> bool {
        if !self.up.manager {
            return false;
        }
        self.up.manager = false;
        if !self.staff.manager_post {
            self.staff.manager_post = true;
        }
        if self.staff.managers == 0 {
            self.staff.managers = 1;
        }
        true
    }

    /// 司管覆盖的司机数：司管人数 × 管理半径。
    pub fn manager_cover(&self) -> usize {
        (self.staff.managers as usize).saturating_mul(crate::config::cfg().staff.manager_span as usize)
    }

    /// 取指定等级司机当前生效的抽成档位（优先读按等级配置，未配置则沿用全局 take）。
    pub fn effective_take(&self, tier: crate::rules::tiers::DriverTier) -> u32 {
        self.tier_takes[tier.idx()].unwrap_or(self.take)
    }

    /// 某家签约商户（餐饮街或酒吧街）的返佣档位下标。
    pub fn partner_rebate_idx(&self, zone: city::Zone) -> usize {
        let i = match zone {
            city::Zone::Night => self.partner_rebate_night.unwrap_or(self.partner_rebate),
            _ => self.partner_rebate,
        };
        (i as usize).min(cfg().economy.partner_rebates.len() - 1)
    }

    /// 某家签约商户当前每单返佣金额（元）。
    pub fn partner_rebate_yen(&self, zone: city::Zone) -> i64 {
        cfg().economy.partner_rebates[self.partner_rebate_idx(zone)]
    }

    /// 某家签约商户当前对应的商圈单量倍率。
    pub fn partner_rebate_mult(&self, zone: city::Zone) -> f64 {
        cfg().economy.partner_rebate_mults[self.partner_rebate_idx(zone)]
    }

    /// 当前生效的价格方案（DS-183）。
    pub fn effective_fare_plan(&self) -> &'static crate::rules::constants::FarePlan {
        let idx = (self.fare_plan as usize).min(crate::config::cfg().fare.plans.len() - 1);
        &crate::config::cfg().fare.plans[idx]
    }

    /// 当前未回款的应收账款总额。
    pub fn total_receivable(&self) -> i64 {
        self.receivables.iter().map(|r| r.amount).sum()
    }

    /// 当前在职司机的押金负债总额（元，DS-191）。
    pub fn total_deposit(&self) -> i64 {
        self.drivers.iter().map(|d| d.deposit).sum()
    }

    /// 记入一笔应收账款（按到期日合并并保持有序）。
    pub fn add_receivable(&mut self, due_day: u32, amount: i64, source: ReceivableSource) {
        self.add_receivable_with_rate(due_day, amount, source, None);
    }

    /// 同上，另带到期核销比例（万象的平台单佣金走账期、按比例核销坏账，任务 19）。
    pub fn add_receivable_with_rate(
        &mut self,
        due_day: u32,
        amount: i64,
        source: ReceivableSource,
        bad_debt_rate: Option<f64>,
    ) {
        if amount <= 0 {
            return;
        }
        if let Some(entry) = self
            .receivables
            .iter_mut()
            .find(|r| r.due_day == due_day && r.source == source && r.bad_debt_rate == bad_debt_rate)
        {
            entry.amount += amount;
        } else {
            self.receivables.push(Receivable { due_day, amount, source, bad_debt_rate });
            self.receivables.sort_by_key(|r| r.due_day);
        }
    }

    /// 结算所有已到期的应收账款（`due_day <= current_day`），返回回款总额。
    pub fn collect_receivables(&mut self, current_day: u32) -> i64 {
        let mut collected = 0i64;
        self.receivables.retain(|r| {
            if r.due_day <= current_day {
                collected += r.amount;
                false
            } else {
                true
            }
        });
        collected
    }

    /// 结算到期的应收账款，企业月结和平台分账按各自的「当前晚数」收（回款日不同：
    /// 企业月结沿用 +1 的口径——第 30 晚收第 1 晚的；平台佣金 T+1，当晚记的下一晚收）。
    /// 带核销比例的（万象账期单）按比例扣掉坏账，只收回实收（任务 19）。
    /// 返回（企业回款，平台实收，核销坏账）。
    pub fn collect_receivables_by_source(&mut self, ent_day: u32, plat_day: u32) -> (i64, i64, i64) {
        let mut ent = 0i64;
        let mut plat = 0i64;
        let mut bad = 0i64;
        self.receivables.retain(|r| {
            let due = match r.source {
                ReceivableSource::Enterprise => ent_day,
                ReceivableSource::Platform => plat_day,
            };
            if r.due_day <= due {
                let write_off = r
                    .bad_debt_rate
                    .map(|rate| (r.amount as f64 * rate).round() as i64)
                    .unwrap_or(0)
                    .clamp(0, r.amount);
                match r.source {
                    ReceivableSource::Enterprise => ent += r.amount - write_off,
                    ReceivableSource::Platform => plat += r.amount - write_off,
                }
                bad += write_off;
                false
            } else {
                true
            }
        });
        (ent, plat, bad)
    }

    /// 司机平均满意度（0–100，无司机时为 0；DS-207）。
    pub fn satisfaction_pct(&self) -> i64 {
        if self.drivers.is_empty() {
            return 0;
        }
        let sum: i64 = self.drivers.iter().map(|d| d.morale).sum();
        sum / (self.drivers.len() as i64)
    }

    /// 当前不满的司机人数（DS-207）。
    pub fn discontent_count(&self) -> usize {
        self.drivers.iter().filter(|d| d.is_discontent()).count()
    }

    /// 是否超过一半司机不满（触发集体停工条件；DS-207）。
    pub fn is_strike_risk(&self) -> bool {
        !self.drivers.is_empty() && self.discontent_count() * 2 > self.drivers.len()
    }

    /// 白天唯一现金流记账入口：同步更新现金余额、当日待结白天流水与累计现金流量表。
    pub fn record_day_cash(&mut self, cat: crate::ledger::CashCat, delta: i64) {
        if delta == 0 {
            return;
        }
        self.cash += delta;
        self.ledger.pending_day.add_cat(cat, delta);
        self.ledger.total_cash.add_cat(cat, delta);
    }

    /// 在账本里记一条科目说明（`delta` 非 0 时同时按白天流水入账；为 0 时只写备注，不动现金）。
    /// 用于「钱早已扣走、这里只记去向」的场合，比如终止合同后保证金不退。
    pub fn record_ledger_note(&mut self, cat: crate::ledger::CashCat, delta: i64, text: String) {
        self.record_day_cash(cat, delta);
        self.ledger.notes.insert(
            0,
            crate::ledger::LedgerNote { day: self.day, cat: cat.key().to_string(), text },
        );
        if self.ledger.notes.len() > crate::ledger::Ledger::NOTES_MAX {
            self.ledger.notes.truncate(crate::ledger::Ledger::NOTES_MAX);
        }
    }

    /// 账本里是否有这个科目的流水或备注（看板按科目显隐用）。
    pub fn ledger_has(&self, cat: crate::ledger::CashCat) -> bool {
        self.ledger.total_cash.get(cat) != 0
            || self.ledger.pending_day.get(cat) != 0
            || self.ledger.notes.iter().any(|n| n.cat == cat.key())
    }
}

/// 一章内的累计统计（复盘卡指标的原材料；换章清零）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ChapterStat {
    pub nights: u32,
    pub orders: u32,
    pub lost: u32,
    pub wait_sum: f64,
    pub wait_n: u32,
    /// 骑车赶路的时间（游戏分钟）。
    pub bike_t: f64,
    /// 在岗时间（游戏分钟）。
    pub work_t: f64,
    /// 获客花费（新人券 + 地推 + 老带新的每晚成本）。
    pub acq_spend: i64,
    pub new_users: i64,
    pub keep_sum: f64,
    /// 第 4–7 章复盘指标累计（DS-43）。
    #[serde(default)]
    pub done_total: u32,
    #[serde(default)]
    pub margin_sum: i64,
    #[serde(default)]
    pub cash_last: i64,
    #[serde(default)]
    pub rating_last: f64,
    #[serde(default)]
    pub own_orders: u32,
    #[serde(default)]
    pub total_channel_orders: u32,
    #[serde(default)]
    pub driver_pay_sum: i64,
    #[serde(default)]
    pub driver_shifts: u32,
    #[serde(default)]
    pub driver_quits: u32,
    /// 本章人工工资累计（司管 + 客服；DS-288 看板「人工占收入」）。
    #[serde(default)]
    pub labor_sum: i64,
    /// 本章系统服务费累计（DS-288 看板「每单系统费」）。
    #[serde(default)]
    pub system_sum: i64,
    /// 本章公司收入累计（平台抽佣 + 信息费；「人工占收入」的分母）。
    #[serde(default)]
    pub company_sum: i64,
    /// 本章被大平台挖走的司机数（复盘指标 poached；历史线任务 3）。
    #[serde(default)]
    pub poached: u32,
    /// 本章公司自掏的事故赔款（保险先赔的部分不算；复盘指标 accidentPaid）。
    #[serde(default)]
    pub accident_paid: i64,
    /// 本章江城晚报提到公司的次数（chapters.mention_events 里的事件发生时 +1）。
    #[serde(default)]
    pub paper_mentions: u32,
    /// 本章平台单上被平台先扣走的钱合计（附加费 + 平台抽成 + 系统费；复盘卡「平台拿走多少」，历史线任务 12）。
    #[serde(default)]
    pub platform_taken: i64,
    /// 本章完单里的平台单数（历史线任务 12）。
    #[serde(default)]
    pub platform_orders: u32,
    /// 本章到期应收里核销掉的坏账（万象账期 30 晚、百之三；复盘「坏账」一行，任务 19）。
    #[serde(default)]
    pub bad_debt: i64,
}

/// 跳年报告里的一行结转明细（现金、司机、用户、口碑，或一个时代事件）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct JumpLine {
    pub label: String,
    pub before: i64,
    pub after: i64,
}

/// 跳年报告（跳年页读它；AckJump 清掉）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct JumpReport {
    pub from_ch: u32,
    pub years: u32,
    pub bankrupt: bool,
    /// 白描，占位符已按结转结果替换。
    pub text: String,
    /// 结转明细：现金、司机、用户，加每个时代事件一行。
    pub lines: Vec<JumpLine>,
}

/// 一章的复盘记录（ReviewAck 时存一份；时间轴、名号旁边都读它）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReviewRecord {
    pub ch: u32,
    pub nights: u32,
    pub goals: Vec<GoalResult>,
    /// 本章重来的次数（RestartChapter 计数；本章没重来过是 0）。
    pub restarts: u32,
    /// 本章是不是倒闭收场（AcceptBankrupt 后 ReviewAck 为 true）。
    pub bankrupt: bool,
}

/// 早上的经营卡。开局卡是固定卡，其余从卡池抽。
/// 自动派单改版：小周从第 1 晚起就是调度员，「第 2 天送智能派单」的卡删除。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "k", rename_all = "camelCase")]
#[ts(export, tag = "k", rename_all = "camelCase")]
pub enum MorningCard {
    /// 开业抽成选择（免佣 / 15%）。
    Opening,
    /// 卡池里的第 i 张（rules::cards::CARDS 的下标）。
    Pool { i: u32 },
    /// 价格战拍板卡（跟降 / 拼服务 / 补贴老客，DS-293）。
    PriceWar {
        rival_id: String,
        rival_name: String,
    },
    /// 挖角潮拍板卡（加留人奖 / 只留王牌 / 不留，DS-294）。
    PoachWave {
        rival_id: String,
        rival_name: String,
        targets: Vec<u32>,
    },
    /// 平台补贴战拍板卡（跟着烧 / 守大客户 / 合纵抱团；「接入平台」随合同走，历史线任务 11）。
    PlatformWar {
        /// 哪个波进场了（platform.waves 的 key）。
        wave: String,
    },
    /// 第 2 章「三条路」拍板卡（自己做 App / 接共享订单 / 守住商户和老客 / 都不选；
    /// 可以多选，选项文字在 chapter_events.fork.text，历史线任务 15）。
    Chapter2Fork,
    /// 月度考核结果卡（历史线任务 13）：五类达标定档，只读。
    ContractScore {
        /// 哪份合同（contracts.defs 的 key）。
        key: String,
        /// 达标项数 0..=5。
        passed: u8,
        /// 五类是否达标：规模 / 安全 / 治理 / 客诉 / 合规。
        items: [bool; 5],
        /// 上月档位（0 最好）。
        tier_before: u8,
        /// 本月档位。
        tier_after: u8,
    },
    /// 规则单方改通知卡（历史线任务 14）：到日期推送，`notice_nights` 晚没答复视为接受，
    /// 拒绝 = 解约。选项 0 接受 / 1 拒绝；也走 `Command::AnswerNotice`。
    ContractNotice {
        /// 哪条规则（contracts.rule_changes 的 id）。
        id: u32,
    },
    /// 江城九年 9 月 12 日全城事故的慰问拍板卡（历史线任务 18）：
    /// 快马司机赶去接单路上被撞身亡，全城的大事，不是夜鹰自己的事故。
    /// 选项 0 给家属慰问金 / 1 按平台保险流程走 / 2 给全体司机加意外险（包月）。
    Condolence,
    /// 平台单方下线通知卡（历史线任务 19）：选项 0 花钱协商 / 1 接受。
    /// 不答复也行：`notice_nights` 晚后合同照常终止。
    DelistNotice,
}

impl Default for NightSummary {
    fn default() -> Self {
        NightSummary {
            day: 0,
            done: 0,
            lost: 0,
            late: 0,
            snatched: 0,
            gross: 0,
            pay: 0,
            company: 0,
            ins: 0,
            ops_cost: 0,
            labor_cost: 0,
            cases_new: 0,
            cases_handled: 0,
            cases_backlog: 0,
            cases_avg7: 0.0,
            system_fee: 0,
            users0: 0,
            users_new: 0,
            users_gone: 0,
            users1: 0,
            keep: 0.0,
            rating0: 0.0,
            rating1: 0.0,
            cash0: 0,
            net: 0,
            quits: Vec::new(),
            notes: Vec::new(),
            complaints: 0,
            end: NightEnd::Normal,
            decs: 0,
            ar_added: 0,
            ar_collected: 0,
            accidents: 0,
            accident_heavy: 0,
            accident_paid: 0,
            accident_list: Vec::new(),
            lawsuits: Vec::new(),
            rival_events: Vec::new(),
            platform_events: Vec::new(),
            overflow_orders: 0,
            overflow_income: 0,
            overflow_failed: 0,
            overflow_complaints: 0,
            overflow_full: 0,
            stranded_off: 0,
            stranded_refuse: 0,
            drivers: Vec::new(),
            recruits: Vec::new(),
            starved: 0,
            surge_quit: 0,
            book: crate::ledger::Book::default(),
            flow: crate::ledger::CashFlow::default(),
            driver_accident_paid: 0,
        }
    }
}

impl NightSummary {
    /// end_night 里夜终枚举定了以后回填。
    pub fn end_set(&mut self, end: NightEnd) {
        self.end = end;
    }
}

/// 收工结算面板的数字（原型 showSummary 的 summary 对象）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NightSummary {
    pub day: u32,
    pub done: u32,
    pub lost: u32,
    pub late: u32,
    pub snatched: u32,
    /// 车费流水。
    pub gross: i64,
    /// 司机所得。
    pub pay: i64,
    /// 公司抽成（含信息费）。
    pub company: i64,
    /// 司机保险。
    pub ins: i64,
    /// 运营投入。
    pub ops_cost: i64,
    /// 人工（司管 + 客服工资，DS-284/285）。
    #[serde(default)]
    pub labor_cost: i64,
    /// 客服：当晚新增的事项件数（DS-285）。
    #[serde(default)]
    pub cases_new: u32,
    /// 客服：当晚处理掉的件数。
    #[serde(default)]
    pub cases_handled: u32,
    /// 客服：收工时还积压的件数。
    #[serde(default)]
    pub cases_backlog: u32,
    /// 客服：近 7 晚日均新增件数。
    #[serde(default)]
    pub cases_avg7: f64,
    /// 系统服务费（当晚完成单数 × 费率，含热区预测附加费；DS-286）。
    #[serde(default)]
    pub system_fee: i64,
    pub users0: i64,
    pub users_new: i64,
    pub users_gone: i64,
    pub users1: i64,
    /// 老客留存率（0..1）。
    pub keep: f64,
    pub rating0: f64,
    pub rating1: f64,
    pub cash0: i64,
    pub net: i64,
    pub quits: Vec<String>,
    pub notes: Vec<String>,
    pub end: NightEnd,
    /// 今晚挂起过的拍板数（改版后的判断密度）。
    #[serde(default)]
    pub decs: u32,
    /// 今晚新增的客人投诉数（W3；难缠客人事件的升级路径）。
    #[serde(default)]
    pub complaints: u32,
    /// 今晚新增的企业月结应收账款（DS-181）。
    #[serde(default)]
    pub ar_added: i64,
    /// 今晚到期的企业月结回款（DS-181）。
    #[serde(default)]
    pub ar_collected: i64,
    /// 今晚事故数（W4/DS-216）。
    #[serde(default)]
    pub accidents: u32,
    /// 其中伤人的重事故数（W4/DS-216）。
    #[serde(default)]
    pub accident_heavy: u32,
    /// 今晚公司自掏的事故赔款（元，W4/DS-216）。
    #[serde(default)]
    pub accident_paid: i64,
    /// 今晚事故的分层赔付明细（结算页/江城晚报用，W4/DS-216）。
    #[serde(default)]
    pub accident_list: Vec<SumAccident>,
    /// 今晚出结果的官司（W4/DS-217）。
    #[serde(default)]
    pub lawsuits: Vec<LawsuitRecord>,
    /// 今晚对手公司动态（W5/DS-220/221）。
    #[serde(default)]
    pub rival_events: Vec<String>,
    /// 今晚大平台动态（进城/补贴挖角/退潮回流，W6/DS-225）。
    #[serde(default)]
    pub platform_events: Vec<String>,
    /// 今晚转给盟友的溢出订单数（W6/DS-226）。
    #[serde(default)]
    pub overflow_orders: u32,
    /// 今晚溢出订单分账收入（元，W6/DS-226）。
    #[serde(default)]
    pub overflow_income: i64,
    /// 转给盟友后盟友失约的单数（算丢单，v44）。
    #[serde(default)]
    pub overflow_failed: u32,
    /// 盟友跑成后被客人投诉的单数（记在我司客诉里，v44）。
    #[serde(default)]
    pub overflow_complaints: u32,
    /// 盟友都接满、没转出去的溢出单数（算丢单，v44）。
    #[serde(default)]
    pub overflow_full: u32,
    /// 送完远郊单回不来、直接收工的司机数（返程难，v45）。
    #[serde(default)]
    pub stranded_off: u32,
    /// 送完远郊单回来晚了、之后不接远单的司机数（返程难，v45）。
    #[serde(default)]
    pub stranded_refuse: u32,
    /// 司机花名册（结算页用，按挣得多少排是显示层的事）。
    pub drivers: Vec<SumDriver>,
    /// 今晚招募广告招来的新司机（v46）。
    #[serde(default)]
    pub recruits: Vec<String>,
    /// 今晚在岗满 starve_min_hours 却完单不到 starve_trips 的司机数（规格 §4.4）。
    #[serde(default)]
    pub starved: u32,
    /// 今晚被商圈溢价劝退的单数（规格 §5.5）。
    #[serde(default)]
    pub surge_quit: u32,
    /// 今晚订单分账表（与账本一致，精确整数）。
    #[serde(default)]
    pub book: crate::ledger::Book,
    /// 今晚全量现金流量表（含事故、官司、固定成本、回款、救济等）。
    #[serde(default)]
    pub flow: crate::ledger::CashFlow,
    /// 今晚事故中由司机分摊的赔款合计（从司机当晚收入扣减，不经过公司现金）。
    #[serde(default)]
    pub driver_accident_paid: i64,
}

/// 结算页的一笔事故赔付（W4/DS-216）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SumAccident {
    pub driver: String,
    /// 重事故（伤人）。
    pub heavy: bool,
    /// 定损总额（元）。
    pub claim: i64,
    /// 车主交强险出。
    pub jqx: i64,
    /// 车主商业三者险出。
    pub biz: i64,
    /// 代驾责任险出（没按单买时为 0）。
    pub chauffeur: i64,
    /// 车主是否买了商业三者险。
    pub owner_biz: bool,
    /// 公司自掏。
    pub company: i64,
    /// 司机摊（从当晚收入里扣）。
    pub driver_paid: i64,
}

/// 结算页的一名司机。
#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[ts(export)]
pub struct SumDriver {
    pub name: String,
    pub trips: u32,
    /// 今晚到手。
    pub earn: i64,
    /// 收工时累坏了（原型 fat > 0.85）。
    pub tired: bool,
    /// 今晚在线分钟 / 空驶分钟（v46）。
    #[serde(default, rename = "onMin")]
    pub on_min: u32,
    #[serde(default, rename = "idleMin")]
    pub idle_min: u32,
}

fn default_fare_plan() -> u32 {
    1
}

fn default_take() -> u32 {
    2
}

fn default_users() -> i64 {
    400
}

/// 夜晚开始时由服务器快照下来的上下文：本片区地盘归属等。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NightCtx {
    pub owned_slots: Vec<u32>,
    /// 车费加成百分比（整数）。
    pub fare_bonus_pct: i64,
}

/// 夜晚中途的一次操作，带 tick 时刻。
/// 自动派单改版（2026-11-20 §1）：派单是调度员小周的活，从第 1 晚起常开——
/// 手动派单和派单开关两个旧操作删除，旧版提交会被反序列化拒绝。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
#[ts(export, tag = "type", rename_all = "camelCase")]
pub enum Input {
    Rest { tick: u32, driver: u32 },
    Decide { tick: u32, choice: u32 },
    /// 夜里点名调人（rw-spec 2026-11-20 §3.2）：距离所点场所最近的至多 3 名空闲司机
    /// 改道去该场所入口蹲守。lot 必须是 19 个场所地块之一；同商圈槽 15 游戏分钟冷却。
    CallZone { tick: u32, lot: u32 },
}

impl Input {
    pub fn tick(&self) -> u32 {
        match self {
            Input::Rest { tick, .. } | Input::Decide { tick, .. } | Input::CallZone { tick, .. } => {
                *tick
            }
        }
    }
}

/// 夜晚如何结束。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum NightEnd {
    Normal,
    Bankrupt,
}

/// 一晚模拟的结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NightResult {
    pub state: State,
    pub net: i64,
    pub done: u32,
    pub lost: u32,
    pub applied: u32,
    pub ignored: u32,
    pub slot_fares: Vec<i64>,
    /// 今晚每个大街区（排 × 5 + 列，共 25 格）出的单数（统计用，不影响模拟）。
    #[serde(default)]
    pub block_orders: Vec<u32>,
    pub end: NightEnd,
    /// 收工结算面板要用的数字。
    pub summary: NightSummary,
}

/// 新存档：与原型 newMeta 的开局一致（现金 3000、评分 4.5、四名司机、用户 400、标准价、15% 抽成）。
/// 原型的司机属性由 Math.random 抽；这里用固定值保证 new_state 确定性。
impl State {
    /// 拍章首快照（重来用）：把当前存档整个存进 `chapter_start`，快照自己的 chapter_start 置空，
    /// 所以最多嵌一层（D3）。新开局和每次进下一章（ReviewAck）各拍一次。
    pub fn snapshot_chapter_start(&mut self) {
        let mut snap = self.clone();
        snap.chapter_start = None;
        snap.jump_report = None; // 章首不该挂着没确认的跳年页（重来后不复活）
        self.chapter_start = Some(Box::new(snap));
    }
}

pub fn new_state() -> State {
    new_state_with_seed(city::MAP_SEED)
}

/// 按指定地图种子创建新存档（`map_seed == 0` 退回 `MAP_SEED`）。
pub fn new_state_with_seed(map_seed: u32) -> State {
    let norm_seed = if map_seed == 0 {
        city::MAP_SEED
    } else {
        map_seed
    };
    let drivers = [0usize, 1, 2, 3]
        .into_iter()
        .map(|i| Driver {
            id: i as u32 + 1,
            name: crate::rules::constants::DRIVER_NAMES[i].into(),
            skill: 1.0,
            morale: 70,
            stars: 4.7,
            nights: 0,
            shift_off: false,
            ebike: false,
            no_remote: false,
            last_earn: 0,
            orders: 0,
            deposit: 0,
            training: false,
            low_order_streak: 0,
            discontent: 0,
            unresolved_nights: 0,
            praise_count: 0,
            last_trips: 0,
            complained_day: 0,
            complained_streak: 0,
            complained_discontent: 0,
            temper: crate::rules::characters::temper_for_driver(i as u32 + 1),
            income_ema: 0.0,
            idle_ema: 0.0,
            screened: false,
        })
        .collect();
    let mut st = State {
        day: 1,
        date: crate::rules::chapters::window_start(0),
        cash: 3000,
        earned: 0,
        rating: 45,
        drivers,
        up: Upgrades::default(),
        staff: StaffState::default(),
        cases: Vec::new(),
        case_history: Vec::new(),
        orders_30: Vec::new(),
        buffs: BTreeMap::new(),
        ms_idx: 0,
        buff_offer: None,
        buff_free: false,
        ch: 0,
        bankrupt: false,
        negative_days: 0,
        chapter_start: None,
        restarts: 0,
        fare_plan: 1,
        take: 2,
        users: 400,
        ads_left: 0,
        recruit_left: 0,
        ops: BTreeMap::new(),
        focus: Vec::new(),
        dispatch_strategy: default_dispatch_strategy(),
        surge_cap: default_surge_cap(),
        ch_done: false,
        ch_seen: 0,
        opened: false,
        morning_q: Vec::new(),
        stat: ChapterStat::default(),
        prev_m: None,
        reviews: Vec::new(),
        jump_report: None,
        ebike_comm: 0,
        tier_takes: [None; 4],
        receivables: Vec::new(),
        contracts: Vec::new(),
        contract_banned: Vec::new(),
        own_app: false,
        fork_done: 0,
        partner_rebate: 0,
        weekly_praises: 0,
        strike_days: 0,
        concession_habit: 0,
        hardline_rep: 0,
        pending_praise_driver: None,
        weekly_complaints: 0,
        total_complaints: 0,
        partner_rebate_night: Some(0),
        driver_events_day: BTreeMap::new(),
        ins_plan: InsPlan::PerOrder,
        ins_strikes: BTreeMap::new(),
        ins_claims_month: 0,
        ins_premium_month: 0,
        ins_bad_months: 0,
        ins_dropped: false,
        total_accidents: 0,
        heavy_accidents: 0,
        accident_paid_total: 0,
        lawsuits: Vec::new(),
        lawsuit_log: Vec::new(),
        rivals: crate::rules::rivals::initial_rivals(),
        player_week_orders: 0,
        player_share: cfg().rivals.initial_player_share,
        player_prev_share: cfg().rivals.initial_player_share,
        rival_news: Vec::new(),
        platform_phase: PlatformPhase::PreEntry,
        platform_news: Vec::new(),
        channel_partners: Vec::new(),
        acquired_zones: Vec::new(),
        memories: crate::rules::characters::initial_memories(),
        departed_drivers: Vec::new(),
        merchant_helped: 0,
        ledger: crate::ledger::Ledger::default(),
        zone_rep: Vec::new(),
        threat: 0.0,
        slot_fares: Vec::new(),
        price_war_strategy: None,
        price_war_rival_id: None,
        platform_wave: String::new(),
        platform_strategy: None,
        moat_users: 0,
        wanxiang_users: 0,
        max_player_share: 0.0,
        next_entrant_day: None,
        avg_pickup: 15.0,
        map_seed: norm_seed,
    };
    st.snapshot_chapter_start();
    st
}

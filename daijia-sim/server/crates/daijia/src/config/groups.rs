//! 配置分组里的标量数值（字段含义见各字段注释；默认值在 config/games/daijia.jsonc）。

use serde::{Deserialize, Serialize};

use super::{ChannelDef, Config};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Economy {
    /// 企业月结账期（满 30 晚回款，DS-181）。
    pub receivable_days: u32,
    /// 「现金能撑几晚」低于该阈值时提前预警（DS-181）。
    pub cash_runway_warn_nights: f64,
    /// 签约商户每单返佣档位（元/单，DS-182）。
    pub partner_rebates: [i64; 3],
    /// 各返佣档位对应的签约商圈单量倍率（DS-182：¥3 时维持原 1.30 倍）。
    pub partner_rebate_mults: [f64; 3],
    /// 招一个司机的价格（免佣期半价，见 command 模块）。
    pub hire_cost: i64,
    /// 熟手招聘的固定价（不走免佣期半价，rw-spec 2026-11-20 §3）。
    pub senior_hire_cost: i64,
    /// 招人可选押金（元，进负债，离职时退还；DS-191）。
    pub hire_deposit: i64,
    /// 收了押金的司机离职摇骰概率倍率（DS-191：0.6 × 0.45 = 0.27）。
    pub deposit_quit_mult: f64,
    /// 入职培训星级加成（第一晚不上线，星级 +0.1；DS-191）。
    pub training_stars_bonus: f64,
    /// 熟手的即战力属性（★/技能/士气）。
    pub senior_stars: f64,
    pub senior_skill: f64,
    pub senior_morale: i64,
    /// 每个司机每晚的保险（v13 main 的按人头保险；DS-171 起改按单收，见 INS_PER_ORDER）。
    pub ins_per_driver: i64,
    /// 电动车车价（DS-169 定价：司机自购 ¥2,000，公司收 30% 佣金 = ¥600）。
    pub ebike_price: i64,
    pub ebike_comm: i64,
    /// 强制配车对司机的士气惩罚。
    pub ebike_force_morale: i64,
    /// 司机入职满多少晚后才考虑自愿购买电动车（DS-197：避免早期佣金过早冲高现金）。
    pub ebike_min_nights: u32,
    /// 原来的司机人数上限。v13 起招人不设上限；这个数只给平衡回归里的机器人当招人目标用。
    pub max_drivers: usize,
    /// 投一次广告的价格（3 晚需求 +22%）。
    pub ads_cost: i64,
    /// 开业免佣最多用到第几晚。
    pub free_days: u32,
    /// 司机每单另交的信息费（抽成档）。
    pub info_fee: i64,
    /// 免佣期每单信息费（DS-197：按单收保险后调高免佣期信息费以覆盖早期固定运营费）。
    pub free_info_fee: i64,
    /// 新人券每晚的实际成本（DS-197：从 90 降至 80，适度降低早期固定运营费）。
    pub coupon_night: i64,
    /// 门面房租：每晚固定开销，不论当晚有没有生意都要付（历史线 M4 平衡加的机制，
    /// DS-451 负责人批准；没有它「什么都不做」的公司永远不会倒闭。初值是设定值，轮 3 校准）。
    pub rent_per_night: i64,
    /// 同一个 BUFF 最多叠几层。
    pub buff_max: u32,
    /// 各星期的单量倍率，周一在前（平日 0.8–1.0，周五周六 1.3–1.6，周日 0.9）。
    pub dow_mult: [f64; 7],
    /// 抽成档位对应的每晚士气变化（免佣、10%、15%、20%）。
    pub take_morale: [i32; 4],
    /// 兼职司机单晚折算工时（18:00–06:00 共 12 小时）。
    pub shift_hours: f64,
    /// 免佣期（抽成档 0）招普通司机的价格。
    pub hire_cost_free_take: i64,
    /// 「现金能撑几晚」估算：日烧钱的下限（元/晚）。
    pub runway_min_burn: f64,
    /// 「现金能撑几晚」估算最多往后推多少晚。
    pub runway_horizon_nights: u32,
    /// 司机自愿买电动车的概率：时薪不超过 ebike_buy_hourly_from 时的基础概率。
    pub ebike_buy_base: f64,
    /// 超过这个时薪（元/小时）后概率才开始往上涨。
    pub ebike_buy_hourly_from: f64,
    /// 每超过 1 元时薪，概率增加多少。
    pub ebike_buy_per_yuan: f64,
    /// 概率上限。
    pub ebike_buy_cap: f64,
}

/// 代驾责任险（历史线任务 18，D8 第 10 条缩小版）。计费二选一：
/// 按单（司机每单代扣）或按人包月（公司按人头每月付）。
/// 免责只做「私了不赔」一项：「超时超距不赔」「30 分钟内报案」依赖事故没有的
/// 时长和距离字段，不做（理由见 D8 第 10 条）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Insurance {
    /// 按单：每完成一单从司机收入里代扣（元）。初值设定值。
    pub per_order: i64,
    /// 按人包月：每人每月（元，试写稿 120）。初值设定值。
    pub monthly_per_head: i64,
    /// 同一司机累计出险几次后不再承保。
    pub max_strikes: u32,
    /// 当月理赔 ÷ 保费 超过它算赔付率过高。
    pub bad_ratio: f64,
    /// 连续几个月赔付率过高，保险方解约（跳年换一家）。
    pub bad_months_drop: u32,
    /// 免责项。只支持 `private_settle`（私了不赔）：拍板里的私了/息事宁人是公司
    /// 直接掏钱，不走保险、不进理赔账。
    pub excluded: Vec<String>,
}

/// 运营手段的数值（文案在 rules/ops.rs）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Ops {
    /// 每晚固定成本（元），key 是运营手段的 key；没写的手段没有固定成本。
    pub fixed: std::collections::BTreeMap<String, i64>,
    /// 口碑门槛：低于它这个手段会被锁住/解约（企业月结）。
    pub min_rate: std::collections::BTreeMap<String, f64>,
    /// 各运营手段在夜里的效果。
    pub effects: OpsEffects,
}

/// 运营手段在夜里的效果倍率。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OpsEffects {
    pub member_demand: f64,
    pub surge_bad_wx_demand: f64,
    pub surge_bad_wx_fare: f64,
    pub ground_zone: f64,
    pub enterprise_cbd: f64,
    /// 高峰补贴时段（游戏分钟，左闭右开）。
    pub peak_from: i32,
    pub peak_to: i32,
    /// 高峰补贴每单让给司机的钱（元）。
    pub peak_bonus: f64,
    /// 接驳车：出城回程骑车段的时间倍率。
    pub shuttle_away: f64,
    /// 接驳车：去热区的骑行速度倍率。
    pub shuttle_return_speed: f64,
}

fn one() -> f64 {
    1.0
}

/// 对一条潮汐曲线的调整（周几 / 夏季夜宵季）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CurveAdj {
    /// 强度倍率。
    #[serde(default = "one")]
    pub w: f64,
    /// 高峰平移（分钟）。
    #[serde(default)]
    pub dc: f64,
    /// 宽度倍率。
    #[serde(default = "one")]
    pub s: f64,
    /// 直接指定高峰时刻（小时），优先于 dc。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c_h: Option<f64>,
    /// 直接指定宽度（分钟），优先于 s。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s_abs: Option<f64>,
}

/// 一个商圈的基准潮汐曲线。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CurveCfg {
    pub zone: String,
    pub w: f64,
    /// 高峰时刻（小时）。
    pub c_h: f64,
    /// 宽度（分钟）。
    pub s: f64,
}

/// 需求端：总单量和各商圈潮汐曲线。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Demand {
    pub base_orders: f64,
    pub block_weights: Vec<Vec<f64>>,
    pub rating_base: f64,
    pub rating_pivot: f64,
    pub rating_slope: f64,
    pub rating_min: f64,
    pub rating_max: f64,
    pub growth_base: f64,
    pub growth_users: f64,
    pub growth_min: f64,
    pub growth_max: f64,
    pub ads_mult: f64,
    pub owl_from: i32,
    pub owl_to: i32,
    pub owl_per_buff: f64,
    pub curves: Vec<CurveCfg>,
    pub dow: Vec<std::collections::BTreeMap<String, CurveAdj>>,
    pub summer: std::collections::BTreeMap<String, CurveAdj>,
    pub holiday_dc: f64,
    pub holiday_s: f64,
    /// 城市代驾渗透率的年增长倍数（按周折算）。
    pub penetration_yearly: f64,
    /// 渗透率倍率的上限。
    pub penetration_cap: f64,
}

/// 订单：类型、里程、车费加成、耐心和完单评分。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Orders {
    pub vip_p: f64,
    pub vip_per_buff: f64,
    pub vip_zones: Vec<String>,
    pub vip_fare_mult: f64,
    pub long_p: f64,
    pub long_zones: Vec<String>,
    pub long_km_min: f64,
    pub long_km_span: f64,
    pub city_km_min: f64,
    pub city_km_span: f64,
    pub city_km_pow: f64,
    pub brand_per_buff: f64,
    pub partner_patience_bonus: f64,
    pub vip_good: f64,
    pub vip_bad: f64,
    pub vip_tired_fat: f64,
    pub vip_w: f64,
    pub on_time: f64,
    pub late: f64,
    pub very_late: f64,
    pub very_late_min: f64,
    pub surge_bad_wx: f64,
    pub normal_w: f64,
    pub lost_score: f64,
    pub lost_w: f64,
}

/// 供给端：司机的疲劳、休息、回程和挑热区。
/// 骑车 / 开车的基础速度是城市事实，在 `city::config` 的 travel 里。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Drivers {
    pub ebike_mult: f64,
    pub fat_slow_from: f64,
    pub fat_slow_k: f64,
    pub fat_idle: f64,
    pub fat_returning: f64,
    pub fat_to_pickup: f64,
    pub fat_driving: f64,
    pub fat_away: f64,
    pub fat_iron_per_buff: f64,
    pub vip_max_fat: f64,
    pub rest_min: f64,
    pub rest_min_station: f64,
    pub rest_recover: f64,
    pub rest_recover_station: f64,
    pub away_base_min: f64,
    pub away_drive_per_km: f64,
    pub away_bike_per_km: f64,
    pub focus_bonus: f64,
    pub hot_lookahead: f64,
    pub heat_demand: f64,
    pub heat_dist: f64,
    pub heat_crowd: f64,
    pub heat_jitter: f64,
    pub plain_demand: f64,
    pub plain_dist: f64,
    pub plain_crowd: f64,
    pub plain_jitter: f64,
}

/// 装备买断价格（文案在 rules/equipment.rs）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Equipment {
    /// 价格（元），key 是装备的 key。司管已改成岗位 + 雇人，价格在 `staff.manager_setup_cost`。
    pub costs: std::collections::BTreeMap<String, i64>,
}

/// 人力成本：司管（管理半径 + 每晚工资）和客服（按事项量雇人）。
/// 规格：docs/superpowers/specs/2026-11-22-labor-costs.md §1–2。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Staff {
    /// 开设司管岗位的一次性费用（元，含第 1 名司管）。
    pub manager_setup_cost: i64,
    /// 岗位已开后再雇一名司管的招聘费（元）。
    pub manager_hire_cost: i64,
    /// 每名司管每晚的工资（元，车队当晚没出工也照付）。
    pub manager_wage: i64,
    /// 管理半径：每名司管能覆盖几个司机（按入职先后，老司机优先）。
    pub manager_span: u32,
    /// 老板自己每晚顺手处理几件客服事项（不花钱，保证个体户阶段不用招客服）。
    pub boss_cases: u32,
    /// 雇一名客服的招聘费（元）。
    pub cs_hire_cost: i64,
    /// 每名客服每晚的工资（元）。
    pub cs_wage: i64,
    /// 每名客服每晚处理几件。
    pub cs_cases: u32,
    /// 各类事项每起算几件工作量。
    pub case_weight: CaseWeight,
    /// 积压超过几晚后升级。
    pub escalate_nights: u32,
    /// 事故理赔升级时当事司机的士气变化。
    pub escalate_morale: i64,
    /// 重事故升级时官司起诉概率的倍率。
    pub escalate_sue_mult: f64,
}

/// 各类待处理事项的工作量（件）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CaseWeight {
    /// 客人投诉。
    pub complaint: u32,
    /// 难缠客人拍板（拒付、诬赖剐蹭、违规要求、大客户挑剔）。
    pub incident: u32,
    /// 轻事故（剐蹭）理赔。
    pub light_accident: u32,
    /// 重事故（伤人）理赔。
    pub heavy_accident: u32,
}

/// 系统服务费：调度系统按近 N 晚完成单数分档按单收，热区预测另加每单费。
/// 规格：docs/superpowers/specs/2026-11-22-labor-costs.md §3。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct System {
    /// 费率分档的统计窗口（晚数）。
    pub fee_window_nights: u32,
    /// 档位：[近 N 晚完成单数起点, 每单费（元）]。起点严格递增，第一项必须为 0。
    pub fee_tiers: Vec<[f64; 2]>,
    /// 热区预测的每单附加费（元）。
    pub heat_per_order: f64,
}

/// 夜晚储备和出车令的按时间补充（服务器用；白天面板的文案读 `tables_json`）。
/// 自动补充有每日上限，补满当天额度后只能看 30 秒经营小知识补一晚。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Refill {
    /// 夜晚储备每隔多少分钟自动补 1 晚。
    pub charge_interval_min: i64,
    /// 夜晚储备最多存几晚（自动补充补到这里为止；新账号从这里开始）。
    pub charge_cap: i32,
    /// 每个自然日（北京时间）自动补充最多几晚。
    pub charge_daily_max: i32,
    /// 出车令每隔多少分钟补 1 张。
    pub token_interval_min: i64,
    /// 出车令最多存几张。
    pub token_cap: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Night {
    /// 开夜时刻（游戏分钟，18:00）。
    pub night_start: i32,
    /// 收工时刻（30:00，即次日早上 6:00）。
    pub night_end: i32,
    /// 新单截止时刻（29:30，即次日 5:30）。
    pub spawn_end: i32,
    /// 没人接的订单客人肯等的时间（游戏分钟）。
    pub patience: i32,
    /// VIP 单要 ★几以上的司机才能接。
    pub vip_stars: f64,
    /// 自动派单的最远 ETA（分钟），超过不派。
    pub auto_range: f64,
    /// 司管安排司机去歇的疲劳线。
    pub manager_rest: f64,
    /// 点名调人一次最多调动几名司机（rw-spec §3.2）。
    pub call_zone_movers: usize,
    /// 点名调人的商圈槽冷却（游戏分钟）。
    pub call_cd: f64,
    /// 上线曲线：当晚出工的司机在这么多游戏分钟内陆续上线。
    pub ramp_up_min: f64,
    /// 每名司机上工多久后收工（游戏分钟）。
    pub shift_min: f64,
    /// 检查点哈希采样间隔（tick 数，必须 >= 1）。
    pub checkpoint_ticks: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    /// 批处理窗长（游戏分钟，0.25 的整数倍）。
    pub batch_win: f64,
    /// 全局均衡的爆单加速：等着的单 ≥ 这个数时，改用 `global_burst_win` 跑批。
    pub global_burst_pool: u32,
    /// 爆单时的批处理窗长（游戏分钟，0.25 的整数倍；0.25 = 每个 tick 一批）。
    pub global_burst_win: f64,
    /// 召回分桶边长（地块）。
    pub grid_cell: u32,
    /// 体力门槛。
    pub fat_cap: f64,
    /// 偏远单公里线。
    pub remote_km: f64,
    /// 高分保口碑的最大减免（分钟）。
    pub quality_k: f64,
    /// 久未接单：每分钟减免与封顶分钟。
    pub idle_k: f64,
    pub idle_cap: f64,
    /// 干坐惩罚。
    pub starve_min_hours: f64,
    pub starve_trips: u32,
    pub starve_morale: i64,
    /// 商圈溢价扫描。
    pub surge_win: f64,
    pub surge_up: f64,
    pub surge_down: f64,
    pub supply_tiles: i32,
    pub recent_win: f64,
    pub recent_w: f64,
    /// 档位、可选上限、默认上限、总封顶。
    pub surge_levels: Vec<f64>,
    pub surge_cap_options: Vec<f64>,
    pub surge_cap_default: f64,
    pub surge_total_cap: f64,
    /// 价格敏感度与劝退。
    pub sens_normal: f64,
    pub sens_vip: f64,
    pub sens_long: f64,
    pub surge_quit_k: f64,
    pub surge_quit_score: f64,
    /// 运力引导。
    pub surge_pull: f64,
    pub surge_broadcast_tiles: i32,
}

/// 路况：代驾对城市的反应（weighted-roads 设计稿）。
/// 道路物理（成本档位、时段、封桥绕行）是城市事实，在 `city::config` 的 roads 里；
/// 这里只配商圈高峰怎么把路压堵、散场爆单怎么加压。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Roads {
    /// 商圈高峰影响的路格半径（曼哈顿）。
    pub zone_radius: u32,
    /// 各商圈高峰对周边路况的权重。
    pub zone_weight: ZoneWeight,
    /// 散场爆单后周边额外压力。
    pub burst_add: f64,
    /// 散场爆单的路况持续分钟数。
    pub burst_dur: u32,
}

/// 有需求曲线的五个商圈各自的路况权重。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ZoneWeight {
    pub food: f64,
    pub night: f64,
    pub snack: f64,
    pub cbd: f64,
    pub hotel: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Incident {
    /// 持有商圈的车费加成（百分比）。
    pub owned_bonus_pct: i64,
    /// BUFF 三选一的候选数。
    pub buff_offer_size: usize,
    /// 服务态度投诉的星级线（★<4.75 的司机会被客人点名投诉，rw-spec §5.1）。
    pub rude_stars: f64,
    /// —— W3 难缠客人的数值（江城第一 §3.2；均为初值，平衡归 DS-213）——
    /// 拒付单息事宁人时公司补贴司机的钱（免单 + 工资照发的粗粒度折算）。
    pub faredodge_comp: i64,
    /// 拒付单据理力争时要回的车费。
    pub faredodge_fare: i64,
    /// 拒付单据理力争的成功率。
    pub faredodge_collect_p: f64,
    /// 诬赖剐蹭息事宁人的私了钱（比对方要的 ¥200 低：花钱买清净）。
    pub scratch_hush: i64,
    /// 诬赖剐蹭据理力争失败后照赔的钱。
    pub scratch_claim: i64,
    /// 违规要求照做后被查的概率。
    pub illegal_caught_p: f64,
    /// 违规被查的罚款。
    pub illegal_fine: i64,
    /// 大客户挑剔息事宁人的免单赔礼钱。
    pub vip_placate: i64,
    /// 大客户挑剔据理力争挽回的概率。
    pub vip_keep_p: f64,
    /// 大客户挑剔据理力争失败付的违约金。
    pub vip_penalty: i64,
    /// 拒付逃单的触发摇率（默认项要花钱，平衡回归压着它）。
    pub faredodge_fire_p: f64,
    /// 诬赖剐蹭的触发摇率。
    pub scratch_fire_p: f64,
}

/// 返程难：送到偏远郊区后司机回不来，可能直接下线或今晚拒接远单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ReturnTrip {
    /// 送出多少公里算偏远郊区。
    pub remote_km: f64,
    /// 基础概率。
    pub base_p: f64,
    /// 从这个时刻起没有末班车（游戏分钟）。
    pub late_from: i32,
    /// 没有末班车时的概率倍率。
    pub late_mult: f64,
    /// 雨、暴雨、雪天的概率倍率。
    pub bad_wx_mult: f64,
    /// 疲劳系数：概率乘 (1 + fat_k × 疲劳)。
    pub fat_k: f64,
    /// 司机自己有折叠电动车时的概率倍率。
    pub ebike_mult: f64,
    /// 开了接驳车时的概率倍率。
    pub shuttle_mult: f64,
    /// 概率上限。
    pub max_p: f64,
    /// 返程难里直接下线的占比。
    pub offline_share: f64,
    /// 不下线时在郊区多耽误的时间（游戏分钟）。
    pub stuck_delay_min: f64,
    /// 返程难扣的士气。
    pub morale_hit: i64,
}

impl ReturnTrip {
    /// 送到 `km` 公里外是否算偏远郊区。
    pub fn is_remote(&self, km: f64) -> bool {
        km >= self.remote_km
    }

    /// 一次偏远完单触发返程难的概率。`t` 是完单时刻（游戏分钟）。
    pub fn stranded_p(&self, t: f64, bad_wx: bool, fat: f64, ebike: bool, shuttle: bool) -> f64 {
        let p = self.base_p
            * (if t >= self.late_from as f64 { self.late_mult } else { 1.0 })
            * (if bad_wx { self.bad_wx_mult } else { 1.0 })
            * (1.0 + self.fat_k * fat.clamp(0.0, 1.0))
            * (if ebike { self.ebike_mult } else { 1.0 })
            * (if shuttle { self.shuttle_mult } else { 1.0 });
        p.clamp(0.0, self.max_p)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Accident {
    /// 每完成一单的事故基础概率（其余系数在其上浮动）。
    pub trip_base_p: f64,
    /// 事故里重事故（伤人）的占比。
    pub heavy_p: f64,
    /// 轻事故（剐蹭）定损区间（元，含两端）。上界够到豪车漆面。
    pub light_claim: (i64, i64),
    /// 重事故（伤人）定损区间（元，含两端）。
    pub heavy_claim: (i64, i64),
    /// 车主交强险：财产损失限额（轻事故走这个）。
    pub jqx_prop_limit: i64,
    /// 车主交强险：死伤残限额（重事故走这个）。
    pub jqx_injury_limit: i64,
    /// 车主买了商业三者险的比例（其余只买了交强险；代驾责任险正是补这个缺口）。
    pub owner_biz_p: f64,
    /// 车主商业三者险每事故限额。
    pub biz_limit: i64,
    /// 代驾责任险每事故限额（按单收的保险，¥2/单）。
    pub chauffeur_limit: i64,
    /// 公司和司机分摊：司机担一成。
    pub driver_share: f64,
    /// 司机分摊封顶（元，从当晚收入里扣）。
    pub driver_share_cap: i64,
    /// 轻事故处理定责耽误司机的时间（游戏分钟）。
    pub light_delay_min: f64,
}

impl Accident {
    /// 车主两层保险合计（轻事故口径，车主买了三者险时）。
    pub fn owner_light_total(&self) -> i64 {
        self.jqx_prop_limit + self.biz_limit
    }
    /// 车主两层保险合计（重事故口径，车主买了三者险时）。
    pub fn owner_heavy_total(&self) -> i64 {
        self.jqx_injury_limit + self.biz_limit
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Lawsuit {
    /// 请律师的律师费（当场付）。
    pub lawyer_fee: i64,
    /// 和解赔款占索赔额的比例（不赌胜率）。
    pub settle_share: f64,
    /// 请律师时公司全身而退的胜率。
    pub lawyer_win: f64,
    /// 硬扛时公司全身而退的胜率（赌）。
    pub tough_win: f64,
    /// 每多一层转单（经平台进来），公司更难说清，胜率再降这么多。
    pub layer_penalty: f64,
    /// 硬扛输了，判赔之外还要担的诉讼费等（倍数）。
    pub tough_loss_mult: f64,
    /// 伤人重事故之后，伤者起诉的概率。
    pub sue_after_heavy_p: f64,
    /// 官司拖多久出结果（天）：2–4 周。
    pub verdict_days: (u32, u32),
    /// 和解结案的天数（一周内）。
    pub settle_days: u32,
    /// 判输时口碑降幅；判赢时小幅回升。
    pub lose_rating: f64,
    pub win_rating: f64,
    /// 官司记录最多留几条。
    pub log_max: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Alliance {
    pub alliance_fee: i64,
    /// 解锁合纵结盟/吞并：公司用户数、司机数都要达到（万象进城后才生效）。
    pub min_users: i64,
    pub min_drivers: u32,
    /// 解锁连横渠道合作：门槛比结盟更高。
    pub channel_min_users: i64,
    pub channel_min_drivers: u32,
    pub overflow_split_rate: f64,
    /// 每家盟友一晚最多接 司机数 × 这个数 张溢出单。
    pub overflow_cap_per_driver: u32,
    /// 盟友跑成溢出单的概率：口碑 ★4.5 时为 base，每高/低 0.1 星加/减 per_tenth，限制在 [min, max]。
    pub ally_done_base: f64,
    pub ally_done_per_tenth: f64,
    pub ally_done_min: f64,
    pub ally_done_max: f64,
    /// 盟友跑成的单被客人投诉的概率：★4.5 时为 base，每低 0.1 星多 per_tenth（每高 0.1 星少），上限 max。
    pub ally_complaint_base: f64,
    pub ally_complaint_per_tenth: f64,
    pub ally_complaint_max: f64,
    pub acquire_cash_threshold: i64,
    pub acquire_base_cost: i64,
    pub acquire_per_driver_cost: i64,
    pub acquired_driver_morale: i64,
    /// 连横：四个跨界渠道（签约费、单量倍率、生效商圈）。
    pub channels: Vec<ChannelDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Rivals {
    /// 开局的同城对手名单。
    pub initial: Vec<InitialRival>,
    /// 对手降价促销期间，每家使玩家散客单量乘的倍率。
    pub price_cut_mult: f64,
    /// 对手常规价低于玩家当前方案时，每家乘的倍率。
    pub cheaper_plan_mult: f64,
    /// 对手压制散客单量的倍率下限。
    pub walkin_floor: f64,
    /// 对手在某商圈抢签商户时，该商圈单量乘的倍率。
    pub signed_zone_mult: f64,
    /// 对手在某商圈蹲点时，该商圈单量乘的倍率。
    pub squat_zone_mult: f64,
    /// 商圈单量倍率下限。
    pub zone_floor: f64,
    /// 对手当晚单量估算：占全城需求的比例与最低单量。
    pub demand_share: f64,
    pub min_base_orders: f64,
    /// 每多少个虚拟司机折算 1.0 的运力，及运力系数的上下限。
    pub drivers_per_unit: f64,
    pub driver_k_range: [f64; 2],
    /// 口碑折算基数（十分之一分），及口碑系数的上下限。
    pub rating_base: f64,
    pub rating_k_range: [f64; 2],
    /// 按价格方案（实惠/标准/尊享）的系数。
    pub plan_k: Vec<f64>,
    /// 降价促销期的系数；每个抢签/蹲点商圈各加多少。
    pub price_cut_k: f64,
    pub signed_zone_k: f64,
    pub squat_zone_k: f64,
    /// 新手保护：第几天起对手才会主动出招。
    pub protection_until_day: u32,
    /// 补贴期对手每晚烧掉的现金（独立 / 已结盟）。
    pub subsidy_burn: i64,
    pub subsidy_burn_allied: i64,
    /// 每晚有一家对手出招的概率。
    pub act_p: f64,
    /// 盟友背叛概率（平常 / 价格屠夫或现金低于 betray_low_cash 时），及背叛后降价晚数。
    pub betray_p: f64,
    pub betray_p_high: f64,
    pub betray_low_cash: i64,
    pub betray_cut_days: u32,
    /// 三种性格选动作的累计概率阈值（依次对应各自动作顺序里的前三项，其余归最后一项）。
    /// 价格屠夫：降价 / 蹲点 / 抢商户 / 挖人；商户关系户：抢商户 / 蹲点 / 降价 / 挖人；服务口碑派：挖人 / 蹲点 / 抢商户 / 降价。
    pub action_cum_price: [f64; 3],
    pub action_cum_merchant: [f64; 3],
    pub action_cum_service: [f64; 3],
    /// 降价促销持续晚数。
    pub price_cut_days: u32,
    /// 挖人：司机数需大于这个数、士气低于 poach_morale_below 才真挖走，否则士气下降 poach_wobble_morale。
    pub poach_min_drivers: usize,
    pub poach_morale_below: i64,
    pub poach_wobble_morale: i64,
    /// 每家对手同时保持的签约商圈数 / 蹲点商圈数上限。
    pub max_signed_zones: usize,
    pub max_squat_zones: usize,
    /// 对手「快马代驾」从第几章进场。
    /// 玩家开局初始全城份额（与 `initial_rivals()` 之和 = 1.0）。
    pub initial_player_share: f64,
    pub rival_news_max: usize,

    // --- 树大招风：威胁度 (§2) ---
    /// 威胁度起始份额：低于此值威胁度基础为 0。
    pub share_from: f64,
    /// 威胁度满额份额：达到此值威胁度基础为 1。
    pub share_to: f64,
    /// 玩家份额领先所有对手时的威胁度加成。
    pub leader_bonus: f64,
    /// 威胁度对出招概率的放大系数：act_p * (1 + threat * act_threat_k)。
    pub act_threat_k: f64,
    /// 对手每晚出招概率封顶。
    pub act_p_cap: f64,
    /// 针对玩家出招的威胁度阈值。
    pub target_threat: f64,
    /// 触发联手围攻的威胁度阈值。
    pub gang_threat: f64,
    /// 满足联手围攻条件时每周判定的概率。
    pub gang_p: f64,

    // --- 价格战事件与拍板 (§3) ---
    /// 跟降选项的车费折扣倍率。
    pub follow_fare: f64,
    /// 拼服务选项中，口碑达到或超过此星级时散客单只掉一半。
    pub service_rate: f64,
    /// 补贴老客选项中，每单对老客/会员的补贴金额（元）。
    pub loyal_sub: i64,
    /// 价格战期间对手每晚烧钱数额（元）。
    pub war_burn: i64,
    /// 对手现金低于此值时退出价格战（元）。
    pub war_exit_cash: i64,
    /// 价格战单次最长持续晚数。
    pub war_max_nights: u32,
    /// 价格战结束后的冷却晚数。
    pub war_cooldown: u32,

    // --- 挖角潮与留人 (§4) ---
    /// 挖角潮开价的目标司机数（时薪或星级前 N 名）。
    pub poach_targets: usize,
    /// 加留人奖选项中，每人一次性留人奖金额（元）。
    pub retain_bonus: i64,
    /// 挖角潮离职基础概率。
    pub poach_leave_base: f64,
    /// 司机士气偏离 50 时，每点士气对离职概率的影响。
    pub poach_leave_per_morale: f64,
    /// 黄金及以上等级司机的离职概率减免。
    pub poach_leave_gold_bonus: f64,
    /// 挖角离职概率的上下限区间 [min, max]。
    pub poach_leave_range: [f64; 2],

    // --- 新对手进城 (§6) ---
    /// 对手被吞并或退出后，新公司进城的间隔周数。
    pub entrant_gap_weeks: u32,
    /// 新公司进城时的初始现金区间 [min, max]（元）。
    pub entrant_cash: [i64; 2],
    /// 新公司开业大促持续晚数。
    pub entrant_promo_nights: u32,
    /// 新公司备选名字名单。
    pub entrant_names: Vec<String>,
    /// 保持在场的独立对手数量区间 [min, max]。
    pub independent_rivals_range: [usize; 2],
}

impl Rivals {
    /// 计算指定份额和排名的威胁度（0.0 ..= 1.0）。
    pub fn calc_threat(&self, player_share: f64, player_first: bool) -> f64 {
        let base = if self.share_to > self.share_from {
            ((player_share - self.share_from) / (self.share_to - self.share_from)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bonus = if player_first { self.leader_bonus } else { 0.0 };
        (base + bonus).clamp(0.0, 1.0)
    }

    /// 根据威胁度计算当晚对手出招概率（封顶 act_p_cap）。
    pub fn calc_act_p(&self, threat: f64) -> f64 {
        (self.act_p * (1.0 + threat * self.act_threat_k)).min(self.act_p_cap)
    }

    /// 挖角潮离开概率。
    pub fn calc_poach_leave_p(&self, morale: i64, is_gold_plus: bool, deposit_quit_mult: f64) -> f64 {
        let p = self.poach_leave_base
            - (morale - 50) as f64 * self.poach_leave_per_morale
            - if is_gold_plus { self.poach_leave_gold_bonus } else { 0.0 };
        let clamped = p.clamp(self.poach_leave_range[0], self.poach_leave_range[1]);
        (clamped * deposit_quit_mult).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Characters {
    /// 被开除的司机至少经过多少天后出现在对手事件里（2 周 = 14 天）。
    pub fired_to_rival_days: u32,
    pub memory_tags_max: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Retention {
    /// 城市平均预期时薪（元/在线小时）：司机拿自己的收入和它比。
    pub expect_hourly: f64,
    /// 滑动平均的权重（每晚新数据占多少；越小越看长期）。
    pub ema_w: f64,
    /// 一晚在线不到多少分钟就不计入滑动平均。
    pub min_online_min: f64,
    /// 时薪比预期每高 / 低 10%，士气每晚变化多少。
    pub income_per_10pct: f64,
    /// 收入项每晚士气变化的上下限。
    pub income_morale_max: i64,
    pub income_morale_min: i64,
    /// 能容忍的空驶率；超过后每多 10 个百分点，士气每晚扣多少。
    pub idle_tol: f64,
    pub idle_per_10pct: f64,
    /// 空驶项每晚最多扣多少士气。
    pub idle_morale_min: i64,
    /// 嫌挣得少、今晚没上线的司机：按长期时薪和空驶率只扣不加，每晚最多扣这么多。
    pub offline_morale_min: i64,
    /// 收工疲劳超过多少算累坏，累坏的士气变化。
    pub fatigue_level: f64,
    pub fatigue_morale: i64,
    /// 士气低于多少开始摇离职，以及每晚离职的概率（收了押金的再乘 economy.deposit_quit_mult）。
    pub quit_morale: i64,
    pub quit_p: f64,
    /// 白天面板提示「有离职风险」的士气线。
    pub risk_morale: i64,
    /// 招募广告：一次投放的价格、持续几晚、最多同时排几晚。
    pub recruit_cost: i64,
    pub recruit_nights: u32,
    pub recruit_max_left: u32,
    /// 投放期间每晚摇几次、每次来一个人的基础概率、概率上限。
    /// 实际概率 = 基础概率 × 车队平均时薪 ÷ 城市预期时薪（再截到上限）。
    pub recruit_tries: u32,
    pub recruit_base_p: f64,
    pub recruit_p_max: f64,
    /// 应聘来的司机的初始士气。
    pub recruit_morale: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Reputation {
    /// 各商圈口碑的初始值（星），也是派单倍率 = 1 的中性点。
    pub start: f64,
    pub neutral: f64,
    /// 一晚的服务分：等车不超过多少分钟算满分，之后每多等 1 分钟扣多少星。
    pub wait_ok_min: f64,
    pub wait_per_min: f64,
    /// 取消率（丢单 ÷ 下单）每 10 个百分点扣多少星。
    pub cancel_per_10pct: f64,
    /// 服务分里等待、取消、司机评分三项的权重（相加为 1）。
    pub w_wait: f64,
    pub w_cancel: f64,
    pub w_driver: f64,
    /// 口碑每晚向服务分靠拢的权重；单量不到 full_orders 的商圈按比例少动。
    pub ema_w: f64,
    pub full_orders: f64,
    /// 口碑比中性点每高 / 低 1 星，这个商圈的新单量乘多少（1 ± per_star），再截到上下限。
    pub mult_per_star: f64,
    pub mult_min: f64,
    pub mult_max: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    /// 存档里保留最近多少晚的每日快照（经营报表的折线图用）。
    pub history_days: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub news_max: usize,
    /// 市场台阶：从 from 起生效，取日期最近的一档。飞鸽是常驻的自营平台，不是补贴窗口。
    /// walkin_mult：对全城散客单量的倍率；poach_p：每晚挖走士气最低司机的概率（司机数需大于 poach_min_drivers）。
    /// take：该台阶下平台的司机抽成比例（展示用，任务 17 上头条；玩法影响在任务 11 的合同里）。
    pub market: Vec<MarketStep>,
    /// 补贴波：有进场日和停补日，每个波只有一轮（多轮补贴战已删）。
    /// walkin_mult_by_week 从进场那一周起按 7 天一周依次往后排，排完用 walkin_mult_after。
    pub waves: Vec<Wave>,
    /// 司机数大于这个数才可能被挖。
    pub poach_min_drivers: usize,
    /// 士气低于这个数才可能被挖。
    pub poach_morale_below: i64,
    /// 挖人事件抽中后真被挖走的概率，否则只是动摇。
    pub poach_p: f64,
    /// 动摇时的士气下降。
    pub wobble_morale: i64,
    /// 停补期每晚回流事件的概率（在波上）。
    pub ebb_return_morale: i64,
    /// 停补事件里平台地区经理的人物记忆好感变化。
    pub ebb_memory_delta: i32,
    /// 跟着烧应对下，公司每单承担的补贴金额（元）。
    pub burn_per_order: i64,
    /// 合纵抱团选项中，盟友背叛概率的放大倍率。
    pub ally_betray_mult: f64,

    // --- 用户叛逃与退潮 (§5.1) ---
    /// 补贴期散客用户每晚基础叛逃比例。
    pub defect_rate: f64,
    /// 平台在城市中的基准口碑（星）。
    pub rating_wanxiang: f64,
    /// 口碑每比平台高 0.1 星，叛逃率相对降低的比例。
    pub defect_rating_relief: f64,
    /// 退潮期叛逃用户的基础回流比例。
    pub return_share: f64,
    /// 浮动回流下限（DS-308）。
    pub return_share_min: f64,
    /// 浮动回流上限（DS-308，严格 < 1.0，保证部分用户永久损失）。
    pub return_share_max: f64,
    /// 口碑对回流比例的加成系数（DS-308）。
    pub return_rating_k: f64,
    /// 等车时长基准线（分钟，DS-308）。
    pub return_pickup_pivot: f64,
    /// 等车时长对回流比例的影响系数（DS-308）。
    pub return_pickup_k: f64,
}

/// 一档市场台阶（历史线 D6）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MarketStep {
    /// 从这一天起生效（含）。
    pub from: Ymd,
    pub name: String,
    pub walkin_mult: f64,
    pub poach_p: f64,
    pub take: f64,
}

/// 一段补贴波（历史线 D6）：进场日 ≤ date 的最近一个波生效。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Wave {
    pub key: String,
    pub name: String,
    /// 进场日（含）：出 PlatformWar 拍板卡，进 Subsidy。
    pub enter: Ymd,
    /// 停补日（含）：进 Ebb，散客和司机开始回流。
    pub ebb: Ymd,
    pub walkin_mult_by_week: Vec<f64>,
    pub walkin_mult_after: f64,
    /// 补贴期对手抢单概率（对等得久的单子）。
    pub snatch_p: f64,
    /// 对手蹲守商圈时的抢单概率。
    pub snatch_p_squat: f64,
    /// 补贴期每晚对在岗司机士气的冲击。
    pub morale_delta_subsidy: i64,
    /// 停补期每晚对在岗司机士气的冲击。
    pub morale_delta_ebb: i64,
    /// 补贴期每晚对最低士气司机动手的概率。
    pub subsidy_event_p: f64,
    /// 停补期每晚回流事件的概率。
    pub ebb_event_p: f64,
    /// 窗口内的事件日（历史线任务 16：飞鸽全城免单的周三）。
    #[serde(default)]
    pub event_days: Vec<WaveEventDay>,
}

impl Platform {
    /// 随口碑和平均等车时长浮动的退潮回流比例（DS-308）。
    pub fn calc_return_share(&self, rating: f64, avg_pickup: f64) -> f64 {
        let raw = self.return_share
            + (rating - self.rating_wanxiang) * self.return_rating_k
            + (self.return_pickup_pivot - avg_pickup) * self.return_pickup_k;
        raw.clamp(self.return_share_min, self.return_share_max)
    }
}
/// 江城纪年里的一个日期（year_no 是江城几年，不是公元年）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Ymd {
    pub y: u32,
    pub m: u8,
    pub d: u8,
}

/// 一份服务商合同的定义（历史线 D7/D8：快马、万象共用同一套引擎，数据不同）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ContractDef {
    /// 合同 key（kuaima / wanxiang），也是 `State.contracts[].key`。
    pub key: String,
    /// 给玩家看的合同名。
    pub name: String,
    /// 平台从这天起开放签约；章结束或合同终止后不能再签。
    pub offer_from: Ymd,
    /// 0 基章号：只能在这一章（和下一章初）签（快马第 3 章、可带到第 4 章；万象第 5 章）。
    pub offer_ch: u32,
    /// 开城固定费总额（元），按 `tranches` 分三笔扣。
    pub fixed_fee: i64,
    /// 三笔比例（签约当场 / 系统对接 / 开城），和为 1。
    pub tranches: [f64; 3],
    /// 第二笔：签约后第几晚扣（系统对接完成）。
    pub setup_nights: u32,
    /// 第三笔：签约后第几晚扣（开城）。
    pub open_nights: u32,
    /// 保证金（元），签约当场和第一笔一起扣；终止不退，被扣之后要在 `deposit_topup_nights` 晚内补足。
    pub deposit: i64,
    /// 保证金被扣之后几晚内补足，否则暂停导流。
    pub deposit_topup_nights: u32,
    /// 分账（每个平台单）：附加费占车费比例，平台先扣。
    pub attach_rate: f64,
    /// 平台抽成占车费比例。
    pub platform_take: f64,
    /// 每单系统费（元）。
    pub saas_per_order: f64,
    /// 服务商佣金占车费比例，按考核档位 0..=3（任务 13 定档）。
    pub commission_by_tier: [f64; 4],
    /// 平台导流：对全城散客需求的附加倍率，按考核档位 0..=3。
    pub traffic_by_tier: [f64; 4],
    /// 每晚固定费（元，签约期间照付）。
    pub fixed_per_night: i64,
    /// 官司转单层数（有合同时官司按 `layers` 层算，取代原「接入万象出行入口」的 +1）。
    pub layers: u32,
    /// 签了这份合同就不能再开的运营手段（不得招揽，D8 #8；任务 14 查）。
    pub solicit_ops: Vec<String>,
    /// 每晚被查到招揽的概率。
    pub solicit_detect_p: f64,
    /// 被查到一次的违约金（元）。
    pub solicit_fine: i64,
    /// 累计几次清退。
    pub solicit_max: u32,
    /// 停补期导流倍率折扣（波进入 Ebb 时 `traffic_by_tier` 乘它；历史线任务 16）。
    #[serde(default = "ebb_traffic_k_default")]
    pub ebb_traffic_k: f64,
    /// 签约筛司机（历史线任务 16）：按 `reject_ratio` 比例标记「被筛掉」的司机，
    /// 不接平台导流单、仍接自家电话单。没有就完全不筛。
    #[serde(default)]
    pub screen: Option<ScreenCfg>,
    /// 合同页的条款摘要（narrator 白描，一行一条；任务 17 前端直接显示）。
    #[serde(default)]
    pub summary: Vec<String>,
    /// 坏账账期（D8 #3，只有万象）：平台单佣金过了这么多晚才回款。没有就 T+1（快马）。
    #[serde(default)]
    pub ar_nights: Option<u32>,
    /// 到期应收的核销比例（0..1，坏账归服务商）。要配 `ar_nights` 才有意义。
    #[serde(default)]
    pub bad_debt_rate: Option<f64>,
    /// 补贴账户（D8 #7，只有万象）：预充值，余额不够平台停发补贴单的导流。
    #[serde(default)]
    pub subsidy_account: Option<SubsidyCfg>,
    /// 先赔追偿（D8 #9，只有万象）：平台单上的事故平台先赔，分账到账时按倍数扣回。
    #[serde(default)]
    pub advance_pay: Option<AdvancePayCfg>,
    /// 平台单方下线（D8 #6，只有万象）：固定日期提前通知，期满终止，可花钱协商。
    #[serde(default)]
    pub delist: Option<DelistCfg>,
}

fn ebb_traffic_k_default() -> f64 {
    1.0
}

/// 签约筛司机的参数（历史线任务 16）：比例是设定值；人选按 id+seed 的确定性哈希排序取。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ScreenCfg {
    /// 筛掉的比例（0..1）：取 floor(司机数 × ratio)。
    pub reject_ratio: f64,
}

/// 补贴账户的参数（历史线任务 19 / D8 #7）。数值都是设定值。

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SubsidyCfg {
    /// 余额跌到它（含）平台停发补贴单的导流（补贴导流那一段归零）。
    pub min_balance: i64,
    /// 每张补贴单平台从账户里扣的钱（元）。
    pub daily_burn_per_order: i64,
    /// 账户累计充值每满 1 万，平台让出的服务费（附加费比例，按单）。
    pub fee_discount_per_10k: f64,
    /// 服务费折扣封顶（附加费比例最多让这么多）。
    pub fee_discount_max: f64,
}

/// 先赔追偿的参数（历史线任务 19 / D8 #9）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdvancePayCfg {
    /// 平台先赔的钱在追偿时按它放大（1.2 = 多收两成）。
    pub recoup_markup: f64,
}

/// 平台单方下线的参数（历史线任务 19 / D8 #6）：固定日期，不随机。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DelistCfg {
    /// 下线通知送达的日子（江城纪年）。
    pub date: Ymd,
    /// 通知后这么多晚合同终止（不足 1 晚没有意义）。
    pub notice_nights: u32,
    /// 协商一次的钱（元，付了不退）。
    pub negotiate_cost: i64,
    /// 协商成功的概率（0..1；用 day_rng 派生的确定性随机数，不进夜间随机流）。
    pub negotiate_p: f64,
    /// 通知卡正文（era：平台邮件原文）。
    pub era: String,
}

/// 服务商合同配置组。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Contracts {
    /// 规则单方改的答复窗口（晚数）：`notice_nights` 晚没答复视为接受（任务 14）。
    pub notice_nights: u32,
    /// 合同定义（key 不得重复）。
    pub defs: Vec<ContractDef>,
    /// 月度考核（任务 13）。
    pub monthly: MonthlyCfg,
    /// 平台单方改的规则（任务 14）：到日期推通知卡，`notice_nights` 晚没答复视为接受，拒绝即解约。
    #[serde(default)]
    pub rule_changes: Vec<RuleChange>,
}

/// 补贴波窗口里的事件日（历史线任务 16）：飞鸽全城免单的周三这类。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WaveEventDay {
    /// 星期（DayInfo.weekday，0 = 周一 … 6 = 周日）。
    pub weekday: u8,
    /// 从这天起（含）。
    pub from: Ymd,
    /// 到这天止（含）。
    pub to: Ymd,
    /// 当晚全城需求倍率。
    pub dem: f64,
    /// 当晚自家（散客电话）需求的倍率（分流）。
    pub walkin: f64,
    /// 时代事件名（任务 17 头条表用；快进禁用判定也按它）。
    pub headline: String,
}

/// 纪年里的当天头条（era：时代的声音，任务 17）：date 当天的晨报头条栏显示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Headline {
    /// 哪一天（江城纪年）。
    pub date: Ymd,
    /// 头条原文，用【】或「」框成引用；从不提夜鹰。
    pub era: String,
}

/// 一条平台单方改的规则（历史线 D8 #5）。平台只通知不商量。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleChange {
    /// 通知 id（唯一；`ContractState.applied_rules` 记它）。
    pub id: u32,
    /// 哪份合同（contracts.defs 的 key）。
    pub contract: String,
    /// 这天推通知卡。
    pub date: Ymd,
    /// 通知卡原文（era：时代的声音，用【】框起来）。
    pub era: String,
    /// 接受后的效果。
    #[serde(default)]
    pub effect: RuleEffect,
}

/// 一条规则变化的效果（接受后叠加进考核与佣金）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct RuleEffect {
    /// 月度考核规模线的加项（日均平台单量）。
    pub scale_min_daily_done_add: f64,
    /// 佣金比例加项（负数 = 佣金少几个点；跳年 ContractRule 事件直接生效）。
    pub commission_shift: f64,
}

/// 月度考核的五类判定与档位表（历史线 D8 #4）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MonthlyCfg {
    /// 规模：日均平台单量达标线。
    pub scale_min_daily_done: f64,
    /// 安全：当月平台单事故件数上限。
    pub safety_max_accidents: u32,
    /// 治理：司管覆盖率达标线（司管覆盖的司机数 / 全部司机数）。
    pub gov_min_manager_cover: f64,
    /// 客诉：当月平台单投诉率上限。
    pub complaint_max_rate: f64,
    /// 达标项数 0..=5 对应的档位（0 最好）。
    pub tier_by_passed: [u8; 6],
    /// 平台单上发生伤人重事故当场清退。
    pub heavy_accident_expels: bool,
    /// 每月几号下发下个月的目标（1..=28；提前一周）。
    pub target_notice_day: u8,
}

/// 章里的固定事件配置（历史线任务 15、18）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChapterEvents {
    /// 第 2 章第一天的「三条路」拍板卡。
    pub fork: ForkCfg,
    /// 第 4 章固定日期的全城事故和慰问拍板（历史线任务 18）。
    pub fatal: FatalCfg,
}

/// 固定日期的全城事故（历史线任务 18）：江城九年 9 月 12 日凌晨，快马司机赶去
/// 接单的路上被撞身亡（第 4 章年份按江城九年，待确认 #1）。日期是史料锚点，
/// 成本和士气效果都是设定值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FatalCfg {
    /// 出事的日子（江城纪年）。
    pub date: FatalDate,
    /// 选项 0「给家属慰问金」的钱（元；试写稿 8 万按玩家现金量级缩到 8000，设定值）。
    pub condolence_amount: i64,
    /// 慰问金选项的全员士气提升（设定值）。
    pub morale_gain: i64,
    /// 按平台流程走的全员士气打击（设定值）。
    pub morale_loss: i64,
    /// 卡面白描正文（narrator；快马的「居间关系」说法作 era 引用）。
    pub text: String,
    /// 三个选项的卡面文案（narrator）。
    pub options: FatalOptions,
}

/// 江城纪年日期。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FatalDate {
    pub y: u32,
    pub m: u8,
    pub d: u8,
}

/// 慰问拍板卡的三个选项文案（narrator）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FatalOptions {
    /// 0 给家属慰问金。
    pub condolence: String,
    /// 1 按平台保险流程走。
    pub platform: String,
    /// 2 给全体司机加意外险（一份一个月的按人包月 × 司机数，包月生效）。
    pub insure: String,
}

/// 通关大事记（历史线任务 20）：第 5 章结束后、跳年页前的「江城 O2O 大事记」特刊页。
/// 只列平台的里程碑，夜鹰不在上面（「无人在意」）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChronicleCfg {
    /// 特刊标题（era）。
    pub title: String,
    /// 大事记行（era，一行一条：醉驾入刑、飞鸽登陆、快马进城、万象开放服务商、价格行为规则）。
    pub lines: Vec<String>,
    /// 白描一句（narrator）。
    pub note: String,
    /// 最后一行物件细节（narrator；白板背面与没擦干净的一格，内容在这里不进代码）。
    pub object: String,
}

/// 「三条路」的数值与文案（历史线任务 15）：自己做 App / 接共享订单 / 守住商户和老客。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ForkCfg {
    /// 自己做 App 的一次性投入（元）。
    pub app_cost: i64,
    /// 做了 App 之后对飞鸽散客倍率的回补（加回去，最多补到 1.0）。
    pub app_recover: f64,
    /// 三条路的卡面文案（narrator 白描，一段一条）＋「都不选」。
    pub text: ForkTexts,
}

/// 「三条路」卡面文案（narrator）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ForkTexts {
    /// 自己做 App。
    pub app: String,
    /// 接共享订单。
    pub share: String,
    /// 守住商户和老客。
    pub keep: String,
    /// 都不选。
    pub none: String,
}

/// 叙事文案组（narrator 白描；era 时代的声音在任务 17 随头条表进）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Narrative {
    /// 白描句，运行时带司机名这类真值。
    pub narrator: NarratorTexts,
}

/// narrator 白描模板。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NarratorTexts {
    /// 飞鸽挖走司机时的夜报一句，`{name}` 替换成司机名。
    pub poach_feige: String,
}

/// 复盘目标的比较方向。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Cmp {
    Lt,
    Gt,
}

/// 一条章末复盘目标：整章累计的复盘指标和门槛比一次（不达标不拦人，只在复盘卡上评级）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Goal {
    /// 复盘指标 key（rules::chapters::METRIC 里的）。
    pub metric: String,
    pub cmp: Cmp,
    pub v: f64,
}

/// 一章的定义：时间窗走完就换章，不管目标达没达成。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChapterDef {
    pub key: String,
    /// 章名（复盘卡、时间轴、章首卡标题）。
    pub n: String,
    /// 窗口第一天（含），江城纪年。
    pub from: Ymd,
    /// 窗口最后一天（含），江城纪年。
    pub to: Ymd,
    /// 章末评级用的目标（1–3 条；goals 的 metric 必须在本章 keys 里）。
    pub goals: Vec<Goal>,
    /// 复盘卡上展示的指标 key（METRIC 表里的）。
    pub keys: Vec<String>,
    /// 本章新开放的运营手段（累计：之前章开放的继续开）。
    pub ops: Vec<String>,
    /// 本章新开放的装备。
    pub ups: Vec<String>,
    /// 本章第几晚起，晨间卡才开始推荐本章新开放的运营手段（教学节奏）。
    pub suggest_after: u32,
    /// 章首旁白（narrator；任务 9 填）。
    pub intro: String,
}

/// 成长名号的一档（看板展示用，不影响玩法；D11）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TitleTier {
    /// 名号。
    pub n: String,
    /// 至少几名司机。
    pub min_drivers: u32,
    /// 全城单量份额至少。
    pub min_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Title {
    /// 从低到高排；取满足门槛的最后一档（rules::title::title_of）。
    pub tiers: Vec<TitleTier>,
}

/// 一个跳年时代事件（D4 第 8 步；确定性执行，每个事件在跳年报告里占一行）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct JumpEvent {
    pub kind: JumpKind,
    /// UsersMult / DriversMult：倍率；OverheadWeeks：停摆周数；CashDelta：元（负数是亏）；
    /// AllyDissolve：不用；ContractRule：佣金比例加项（负数 = 佣金少几个点，如 -0.02）。
    pub v: f64,
    /// 报告里这一行的名字（narrator，一个名词短语）。
    pub label: String,
    /// ContractRule：改哪份合同（contracts.defs 的 key）。
    #[serde(default)]
    pub contract: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "PascalCase")]
pub enum JumpKind {
    UsersMult,
    DriversMult,
    OverheadWeeks,
    CashDelta,
    AllyDissolve,
    /// 平台在跳年里单方改合同规则（历史线任务 14）：佣金比例直接调整，报告加一行。
    ContractRule,
}

/// 一段跳年的定义（第 i 章 → 第 i+1 章；最后一段是第 5 章 → 自由经营）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct JumpDef {
    /// 跳年白描（narrator），占位符见 rules::jump::render（任务 9 换正式文案）。
    pub text: String,
    /// 城市渗透率涨了，下一章行情补进来的新增用户（先乘后加）。
    pub market_new_users: i64,
    pub events: Vec<JumpEvent>,
}

/// 平衡探针的验收区间（sim_balance 读，玩法不读）。任务 22 按 D13 补全（待确认 #8）：
/// 区间是产品判断（建议值随计划批准），任务 23 只调玩法数值不改这里；要改区间找负责人。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Targets {
    /// 每个机器人跑多少个种子（1..=seeds）。
    pub seeds: u32,
    /// 留出验证种子区间 [起, 止]（闭区间；不得和 1..=seeds 重叠，任务 23 第 5 轮防过拟合用）。
    pub holdout_seeds: [u32; 2],
    /// Default 机器人每章倒闭率上限（按进入该章的存档算；下标 0 基 = 章号）。
    pub default_bankrupt_max: [f64; 5],
    /// Careless 第 1 章倒闭率下限（「什么都不做」不能是出路，规格 §4）。
    pub careless_bankrupt_min_ch1: f64,
    /// Careless 到第 3 章的累计倒闭率下限。
    pub careless_cum_bankrupt_min_ch3: f64,
    /// Default 每个目标达成率的区间 [min, max]。
    pub goal_rate: [f64; 2],
    /// 第 3 章末现金中位数 Contract / Default 之比的区间（两条路都不是陷阱或白捡）。
    pub contract_vs_none_cash_ratio: [f64; 2],
    /// Default 进下一章司机数 / 上一章末司机数 的下限（D13 结转检查）。
    pub carry_min_driver_ratio: f64,
    /// Default 通关率（打完第 5 章不倒闭）的区间 [min, max]。
    pub clear_rate: [f64; 2],
}

/// 跳年结转比例（D4）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Carry {
    /// 跳年固定开销按这个比例折算（0,1]。
    pub overhead_share: f64,
    /// 每过一年剩下的司机比例（0,1]。
    pub driver_keep_per_year: f64,
    /// 每过一年剩下的用户比例（0,1]。
    pub user_keep_per_year: f64,
    /// 口碑向 city_rating 回归的比例（0,1]。
    pub rating_regress: f64,
    /// 城市平均口碑（口碑回归的目标值，0..=5）。
    pub city_rating: f64,
    /// 倒闭重来后剩下的司机比例（0,1]。
    pub bankrupt_keep_drivers: f64,
    /// 倒闭重来后剩下的用户比例（0,1]。
    pub bankrupt_keep_users: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Chapters {
    /// 五章历史线，按时间先后排（电话代驾 → 手机叫代驾 → 服务商 → 居间 → 九块九）。
    pub list: Vec<ChapterDef>,
    /// 第 5 章之后的自由经营：章名和开场白。
    pub free_n: String,
    pub free_intro: String,
    /// 自由经营的开局日（第 5 章 → 自由经营的跳年落点；不在 list 里）。
    pub free_from: Ymd,
    /// 现金连续几晚为负就倒闭。
    pub bankrupt_days: u32,
    /// 江城晚报会报道的事件 key（paperMentions 计数用；历史线任务 3）。初值只有 lawsuit_lost（设定值）。
    pub mention_events: Vec<String>,
    /// 前几个里程碑的累计净赚门槛（BUFF），之后每次 ×2.5。
    pub milestones: Vec<i64>,
    pub carry: Carry,
    /// list.len() 段跳年（第 i 章 → 第 i+1 章；最后一段是第 5 章 → 自由经营）。任务 5 补全。
    pub jumps: Vec<JumpDef>,
    /// 平衡探针的验收区间（sim_balance 读，玩法不读）。任务 22 补全。
    pub targets: Targets,
}

/// 开局的一家对手。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InitialRival {
    pub id: String,
    pub name: String,
    pub style: crate::rules::rivals::RivalStyle,
    /// 价格方案（0 实惠 / 1 标准 / 2 尊享）。
    pub fare_plan: u32,
    /// 口碑（十分之一分，如 44 = 4.4）。
    pub rating: i64,
    /// 虚拟司机数。
    pub drivers: u32,
    /// 开局全城单量份额。
    pub share: f64,
    /// 现金储备（元）。
    pub cash: i64,
}

/// 叙事字段校验（历史线任务 9 收紧）：必须写真实文案；留空和「（任务 9 填）」这类占位符都不再放行。
fn check_narrative(field: &str, s: &str) -> Result<(), String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(format!("{field}：叙事文案不能为空（任务 9 之后校验收紧）"));
    }
    const JUNK: [&str; 6] = ["todo", "tbd", "待填", "待写", "占位", "（任务 9 填）"];
    if JUNK.contains(&t.to_lowercase().as_str()) {
        return Err(format!("{field}：{s:?} 是没填的占位符，要写真实文案"));
    }
    Ok(())
}

/// 数值合法性检查（标量部分）。
pub fn validate(c: &Config) -> Result<(), String> {
    fn prob(name: &str, v: f64) -> Result<(), String> {
        if (0.0..=1.0).contains(&v) { Ok(()) } else { Err(format!("{name} = {v}：概率必须在 0 到 1 之间")) }
    }
    fn nonneg(name: &str, v: f64) -> Result<(), String> {
        if v >= 0.0 && v.is_finite() { Ok(()) } else { Err(format!("{name} = {v}：不能是负数或非有限数")) }
    }
    let rf = &c.refill;
    if rf.charge_interval_min <= 0 || rf.token_interval_min <= 0 {
        return Err("refill：补充间隔必须大于 0 分钟".into());
    }
    if rf.charge_cap <= 0 || rf.charge_daily_max <= 0 || rf.token_cap <= 0 {
        return Err("refill：上限必须大于 0".into());
    }
    let bw = &c.demand.block_weights;
    if bw.len() != 5 || bw.iter().any(|r| r.len() != 5) {
        return Err("demand.block_weights：必须是 5 排 × 5 列".into());
    }
    if let Some(v) = bw.iter().flatten().find(|v| !(**v > 0.0 && v.is_finite())) {
        return Err(format!("demand.block_weights = {v}：权重必须大于 0（每个街区都要能出单）"));
    }
    let r = &c.retention;
    prob("retention.ema_w", r.ema_w)?;
    prob("retention.idle_tol", r.idle_tol)?;
    prob("retention.quit_p", r.quit_p)?;
    prob("retention.recruit_base_p", r.recruit_base_p)?;
    prob("retention.recruit_p_max", r.recruit_p_max)?;
    if r.expect_hourly <= 0.0 || !r.expect_hourly.is_finite() {
        return Err("retention.expect_hourly：城市预期时薪必须大于 0".into());
    }
    if r.income_morale_min > 0 || r.income_morale_max < 0 || r.idle_morale_min > 0 || r.offline_morale_min > 0 {
        return Err("retention：士气上下限的符号不对（下限 ≤ 0 ≤ 上限）".into());
    }
    if r.recruit_nights == 0 || r.recruit_max_left < r.recruit_nights {
        return Err("retention：recruit_nights 至少 1 晚，且不能超过 recruit_max_left".into());
    }
    let rp = &c.reputation;
    prob("reputation.ema_w", rp.ema_w)?;
    for (k, v) in [("w_wait", rp.w_wait), ("w_cancel", rp.w_cancel), ("w_driver", rp.w_driver)] {
        prob(&format!("reputation.{k}"), v)?;
    }
    if ((rp.w_wait + rp.w_cancel + rp.w_driver) - 1.0).abs() > 1e-6 {
        return Err("reputation：w_wait + w_cancel + w_driver 必须等于 1".into());
    }
    for (k, v) in [("start", rp.start), ("neutral", rp.neutral)] {
        if !(1.0..=5.0).contains(&v) {
            return Err(format!("reputation.{k} = {v}：口碑必须在 1 到 5 星之间"));
        }
    }
    for (k, v) in [
        ("wait_ok_min", rp.wait_ok_min),
        ("wait_per_min", rp.wait_per_min),
        ("cancel_per_10pct", rp.cancel_per_10pct),
        ("mult_per_star", rp.mult_per_star),
    ] {
        nonneg(&format!("reputation.{k}"), v)?;
    }
    if rp.full_orders <= 0.0 || !(0.0 < rp.mult_min && rp.mult_min <= 1.0 && 1.0 <= rp.mult_max) {
        return Err("reputation：full_orders 必须大于 0，且 0 < mult_min ≤ 1 ≤ mult_max".into());
    }
    if c.ledger.history_days == 0 {
        return Err("ledger.history_days：至少保留 1 晚".into());
    }
    let i = &c.incident;
    prob("incident.faredodge_collect_p", i.faredodge_collect_p)?;
    prob("incident.illegal_caught_p", i.illegal_caught_p)?;
    prob("incident.vip_keep_p", i.vip_keep_p)?;
    prob("incident.faredodge_fire_p", i.faredodge_fire_p)?;
    prob("incident.scratch_fire_p", i.scratch_fire_p)?;
    let a = &c.accident;
    prob("accident.trip_base_p", a.trip_base_p)?;
    prob("accident.heavy_p", a.heavy_p)?;
    prob("accident.owner_biz_p", a.owner_biz_p)?;
    prob("accident.driver_share", a.driver_share)?;
    if a.light_claim.0 > a.light_claim.1 { return Err("accident.light_claim：下限不能大于上限".into()); }
    if a.heavy_claim.0 > a.heavy_claim.1 { return Err("accident.heavy_claim：下限不能大于上限".into()); }
    let dm = &c.demand;
    {
        use city::{Zone, VENUE_Z};
        let zone_ok = |k: &str| Zone::from_key(k).is_some_and(|z| VENUE_Z.contains(&z));
        let mut seen: Vec<&str> = Vec::new();
        for cv in &dm.curves {
            if !zone_ok(&cv.zone) { return Err(format!("demand.curves：`{}` 不是有场所的商圈（food/night/snack/cbd/hotel）", cv.zone)); }
            if seen.contains(&cv.zone.as_str()) { return Err(format!("demand.curves：商圈 `{}` 重复", cv.zone)); }
            seen.push(&cv.zone);
            if cv.s <= 0.0 || cv.w < 0.0 { return Err(format!("demand.curves.{}：w 不能是负数，s 必须大于 0", cv.zone)); }
        }
        if seen.len() != VENUE_Z.len() { return Err("demand.curves：五个商圈（food/night/snack/cbd/hotel）都要有曲线".into()); }
        if dm.dow.len() != 7 { return Err("demand.dow：必须正好 7 项（周一到周日）".into()); }
        for (i, day) in dm.dow.iter().chain(std::iter::once(&dm.summer)).enumerate() {
            for (k, a) in day {
                let at = if i < 7 { format!("demand.dow[{i}].{k}") } else { format!("demand.summer.{k}") };
                if !zone_ok(k) { return Err(format!("{at}：未知商圈")); }
                if a.w < 0.0 || a.s <= 0.0 || a.s_abs.is_some_and(|v| v <= 0.0) { return Err(format!("{at}：w 不能是负数，s / s_abs 必须大于 0")); }
            }
        }
        if dm.holiday_s <= 0.0 { return Err("demand.holiday_s 必须大于 0".into()); }
        if dm.growth_users <= 0.0 { return Err("demand.growth_users 必须大于 0".into()); }
        if dm.rating_min > dm.rating_max || dm.growth_min > dm.growth_max { return Err("demand：rating_min/growth_min 不能大于对应的 max".into()); }
        if dm.owl_from > dm.owl_to { return Err("demand.owl_from 不能晚于 owl_to".into()); }
        let o = &c.orders;
        prob("orders.vip_p", o.vip_p)?;
        prob("orders.long_p", o.long_p)?;
        for z in o.vip_zones.iter().chain(o.long_zones.iter()) {
            if !zone_ok(z) { return Err(format!("orders.vip_zones/long_zones：`{z}` 不是有场所的商圈")); }
        }
        for (k, v) in [("vip_score", o.vip_good), ("vip_bad", o.vip_bad), ("on_time", o.on_time), ("late", o.late), ("very_late", o.very_late), ("surge_bad_wx", o.surge_bad_wx), ("lost_score", o.lost_score)] {
            if !(1.0..=5.0).contains(&v) { return Err(format!("orders.{k} = {v}：评分必须在 1 到 5 之间")); }
        }
        for (k, v) in [("vip_w", o.vip_w), ("normal_w", o.normal_w), ("lost_w", o.lost_w)] { prob(&format!("orders.{k}"), v)?; }
        let d = &c.drivers;
        // 骑车 / 开车基础速度的校验在 city::config；这里只管剧本自己的倍率
        for (k, v) in [("ebike_mult", d.ebike_mult)] {
            if v <= 0.0 || !v.is_finite() { return Err(format!("drivers.{k} 必须大于 0")); }
        }
        for (k, v) in [("rest_min", d.rest_min), ("rest_min_station", d.rest_min_station), ("rest_recover", d.rest_recover), ("rest_recover_station", d.rest_recover_station), ("away_base_min", d.away_base_min), ("away_drive_per_km", d.away_drive_per_km), ("away_bike_per_km", d.away_bike_per_km), ("fat_away", d.fat_away), ("fat_to_pickup", d.fat_to_pickup), ("fat_driving", d.fat_driving), ("fat_returning", d.fat_returning)] {
            nonneg(&format!("drivers.{k}"), v)?;
        }
        let e = &c.ops.effects;
        if e.peak_from > e.peak_to { return Err("ops.effects.peak_from 不能晚于 peak_to".into()); }
        if e.shuttle_return_speed <= 0.0 { return Err("ops.effects.shuttle_return_speed 必须大于 0".into()); }
    }
    let r = &c.return_trip;
    prob("return_trip.base_p", r.base_p)?;
    prob("return_trip.max_p", r.max_p)?;
    prob("return_trip.offline_share", r.offline_share)?;
    for (k, v) in [("remote_km", r.remote_km), ("late_mult", r.late_mult), ("bad_wx_mult", r.bad_wx_mult), ("fat_k", r.fat_k), ("ebike_mult", r.ebike_mult), ("shuttle_mult", r.shuttle_mult), ("stuck_delay_min", r.stuck_delay_min)] {
        nonneg(&format!("return_trip.{k}"), v)?;
    }
    if r.morale_hit < 0 { return Err("return_trip.morale_hit 不能是负数".into()); }
    let l = &c.lawsuit;
    prob("lawsuit.settle_share", l.settle_share)?;
    prob("lawsuit.lawyer_win", l.lawyer_win)?;
    prob("lawsuit.tough_win", l.tough_win)?;
    prob("lawsuit.sue_after_heavy_p", l.sue_after_heavy_p)?;
    if l.verdict_days.0 > l.verdict_days.1 { return Err("lawsuit.verdict_days：下限不能大于上限".into()); }
    prob("alliance.overflow_split_rate", c.alliance.overflow_split_rate)?;
    for (k, v) in [("ally_done_base", c.alliance.ally_done_base), ("ally_done_min", c.alliance.ally_done_min), ("ally_done_max", c.alliance.ally_done_max), ("ally_complaint_base", c.alliance.ally_complaint_base), ("ally_complaint_max", c.alliance.ally_complaint_max)] {
        prob(&format!("alliance.{k}"), v)?;
    }
    if c.alliance.ally_done_min > c.alliance.ally_done_max { return Err("alliance.ally_done_min 不能大于 ally_done_max".into()); }
    prob("rivals.initial_player_share", c.rivals.initial_player_share)?;
    let rv = &c.rivals;
    let share_sum: f64 = rv.initial.iter().map(|r| r.share).sum::<f64>() + rv.initial_player_share;
    if (share_sum - 1.0).abs() > 1e-6 {
        return Err(format!("rivals：玩家初始份额 + 各对手 initial[].share 之和必须等于 1，现在是 {share_sum}"));
    }
    if rv.initial.iter().any(|r| r.fare_plan > 2) { return Err("rivals.initial[].fare_plan 只能是 0、1、2".into()); }
    if rv.plan_k.len() != 3 { return Err("rivals.plan_k：必须正好 3 项（实惠/标准/尊享）".into()); }
    for (n, v) in [("price_cut_mult", rv.price_cut_mult), ("cheaper_plan_mult", rv.cheaper_plan_mult), ("walkin_floor", rv.walkin_floor), ("signed_zone_mult", rv.signed_zone_mult), ("squat_zone_mult", rv.squat_zone_mult), ("zone_floor", rv.zone_floor), ("act_p", rv.act_p), ("betray_p", rv.betray_p), ("betray_p_high", rv.betray_p_high)] {
        prob(&format!("rivals.{n}"), v)?;
    }
    for (n, a) in [("action_cum_price", rv.action_cum_price), ("action_cum_merchant", rv.action_cum_merchant), ("action_cum_service", rv.action_cum_service)] {
        if !(a[0] <= a[1] && a[1] <= a[2] && a[0] >= 0.0 && a[2] <= 1.0) { return Err(format!("rivals.{n}：必须是 0..1 内递增的三个累计概率")); }
    }
    if rv.driver_k_range[0] > rv.driver_k_range[1] || rv.rating_k_range[0] > rv.rating_k_range[1] { return Err("rivals：driver_k_range / rating_k_range 下限不能大于上限".into()); }
    if rv.drivers_per_unit <= 0.0 || rv.rating_base <= 0.0 { return Err("rivals：drivers_per_unit 和 rating_base 必须大于 0".into()); }
    prob("rivals.share_from", rv.share_from)?;
    prob("rivals.share_to", rv.share_to)?;
    if rv.share_from >= rv.share_to { return Err("rivals：share_from 必须小于 share_to".into()); }
    prob("rivals.leader_bonus", rv.leader_bonus)?;
    nonneg("rivals.act_threat_k", rv.act_threat_k)?;
    prob("rivals.act_p_cap", rv.act_p_cap)?;
    if rv.act_p > rv.act_p_cap { return Err("rivals：act_p 不能大于 act_p_cap".into()); }
    prob("rivals.target_threat", rv.target_threat)?;
    prob("rivals.gang_threat", rv.gang_threat)?;
    prob("rivals.gang_p", rv.gang_p)?;
    prob("rivals.follow_fare", rv.follow_fare)?;
    if !(1.0..=5.0).contains(&rv.service_rate) { return Err("rivals.service_rate 必须在 1 到 5 星之间".into()); }
    if rv.loyal_sub < 0 { return Err("rivals.loyal_sub 不能为负".into()); }
    if rv.war_burn <= 0 { return Err("rivals.war_burn 必须大于 0".into()); }
    if rv.war_exit_cash < 0 { return Err("rivals.war_exit_cash 不能为负".into()); }
    if rv.war_max_nights == 0 || rv.war_cooldown == 0 { return Err("rivals：war_max_nights 和 war_cooldown 必须 ≥ 1".into()); }
    if rv.poach_targets == 0 { return Err("rivals.poach_targets 至少 1 人".into()); }
    if rv.retain_bonus < 0 { return Err("rivals.retain_bonus 不能为负".into()); }
    prob("rivals.poach_leave_base", rv.poach_leave_base)?;
    nonneg("rivals.poach_leave_per_morale", rv.poach_leave_per_morale)?;
    nonneg("rivals.poach_leave_gold_bonus", rv.poach_leave_gold_bonus)?;
    prob("rivals.poach_leave_range[0]", rv.poach_leave_range[0])?;
    prob("rivals.poach_leave_range[1]", rv.poach_leave_range[1])?;
    if rv.poach_leave_range[0] > rv.poach_leave_range[1] { return Err("rivals.poach_leave_range 下限不能大于上限".into()); }
    if rv.entrant_gap_weeks == 0 { return Err("rivals.entrant_gap_weeks 至少 1 周".into()); }
    if rv.entrant_cash[0] < 0 || rv.entrant_cash[0] > rv.entrant_cash[1] { return Err("rivals.entrant_cash 下限不能为负且不能大于上限".into()); }
    if rv.entrant_promo_nights == 0 { return Err("rivals.entrant_promo_nights 至少 1 晚".into()); }
    if rv.entrant_names.is_empty() { return Err("rivals.entrant_names 名单不能为空".into()); }
    if rv.independent_rivals_range[0] > rv.independent_rivals_range[1] || rv.independent_rivals_range[0] == 0 { return Err("rivals.independent_rivals_range 下限必须 ≥ 1 且不能大于上限".into()); }
    let p = &c.platform;
    prob("platform.poach_p", p.poach_p)?;
    if p.burn_per_order < 0 { return Err("platform.burn_per_order 不能为负".into()); }
    if p.ally_betray_mult < 1.0 { return Err("platform.ally_betray_mult 不能小于 1.0".into()); }
    prob("platform.defect_rate", p.defect_rate)?;
    if !(1.0..=5.0).contains(&p.rating_wanxiang) { return Err("platform.rating_wanxiang 必须在 1 到 5 星之间".into()); }
    prob("platform.defect_rating_relief", p.defect_rating_relief)?;
    prob("platform.return_share", p.return_share)?;
    prob("platform.return_share_min", p.return_share_min)?;
    prob("platform.return_share_max", p.return_share_max)?;
    if p.return_share_min > p.return_share_max { return Err("platform.return_share_min 不能大于 return_share_max".into()); }
    if p.return_share_max >= 1.0 { return Err("platform.return_share_max 必须小于 1.0（保证部分用户永久损失）".into()); }
    nonneg("platform.return_rating_k", p.return_rating_k)?;
    nonneg("platform.return_pickup_pivot", p.return_pickup_pivot)?;
    nonneg("platform.return_pickup_k", p.return_pickup_k)?;
    if p.market.is_empty() { return Err("platform.market：市场台阶不能为空（飞鸽常驻）".into()); }
    let mut prev_from = 0u32;
    for (i, m) in p.market.iter().enumerate() {
        let Some(from) = city::calendar::ordinal(m.from.y, m.from.m, m.from.d) else {
            return Err(format!("platform.market[{}].from：{}年{}月{}日 不是合法的江城日期", i, m.from.y, m.from.m, m.from.d));
        };
        if from <= prev_from { return Err(format!("platform.market[{}]：from 必须比上一档晚", i)); }
        prev_from = from;
        nonneg(&format!("platform.market[{}].walkin_mult", i), m.walkin_mult)?;
        prob(&format!("platform.market[{}].poach_p", i), m.poach_p)?;
        prob(&format!("platform.market[{}].take", i), m.take)?;
    }
    if p.waves.is_empty() { return Err("platform.waves：至少要有一段补贴波（快马）".into()); }
    let mut prev_enter = 0u32;
    let mut keys = std::collections::BTreeSet::new();
    for (i, w) in p.waves.iter().enumerate() {
        let Some(enter) = city::calendar::ordinal(w.enter.y, w.enter.m, w.enter.d) else {
            return Err(format!("platform.waves[{}].enter：{}年{}月{}日 不是合法的江城日期", i, w.enter.y, w.enter.m, w.enter.d));
        };
        let Some(ebb) = city::calendar::ordinal(w.ebb.y, w.ebb.m, w.ebb.d) else {
            return Err(format!("platform.waves[{}].ebb：{}年{}月{}日 不是合法的江城日期", i, w.ebb.y, w.ebb.m, w.ebb.d));
        };
        if enter >= ebb { return Err(format!("platform.waves[{}]：进场日必须早于停补日", i)); }
        if enter <= prev_enter { return Err(format!("platform.waves[{}]：进场日必须比上一段波晚", i)); }
        prev_enter = enter;
        if w.key.is_empty() { return Err(format!("platform.waves[{}]：key 不能为空", i)); }
        if !keys.insert(w.key.as_str()) { return Err(format!("platform.waves：key {} 重复", w.key)); }
        if w.walkin_mult_by_week.is_empty() { return Err(format!("platform.waves[{}]：walkin_mult_by_week 至少要有一周", i)); }
        for (k, v) in w.walkin_mult_by_week.iter().enumerate() {
            nonneg(&format!("platform.waves[{}].walkin_mult_by_week[{}]", i, k), *v)?;
        }
        nonneg(&format!("platform.waves[{}].walkin_mult_after", i), w.walkin_mult_after)?;
        prob(&format!("platform.waves[{}].snatch_p", i), w.snatch_p)?;
        prob(&format!("platform.waves[{}].snatch_p_squat", i), w.snatch_p_squat)?;
        prob(&format!("platform.waves[{}].subsidy_event_p", i), w.subsidy_event_p)?;
        prob(&format!("platform.waves[{}].ebb_event_p", i), w.ebb_event_p)?;
        for (k, ev) in w.event_days.iter().enumerate() {
            if ev.weekday > 6 {
                return Err(format!("platform.waves[{}].event_days[{}].weekday：0 到 6（周一到周日）", i, k));
            }
            let from = city::calendar::ordinal(ev.from.y, ev.from.m, ev.from.d);
            let to = city::calendar::ordinal(ev.to.y, ev.to.m, ev.to.d);
            if from.is_none() || to.is_none() {
                return Err(format!("platform.waves[{}].event_days[{}]：日期不合法", i, k));
            }
            if from.unwrap() > to.unwrap() {
                return Err(format!("platform.waves[{}].event_days[{}]：from 必须不晚于 to", i, k));
            }
            if ev.dem <= 0.0 || ev.walkin <= 0.0 {
                return Err(format!("platform.waves[{}].event_days[{}]：dem 和 walkin 必须大于 0", i, k));
            }
            check_narrative(&format!("platform.waves[{}].event_days[{}].headline", i, k), &ev.headline)?;
        }
    }
    let e = &c.economy;
    if e.partner_rebates.len() != e.partner_rebate_mults.len() { return Err("economy：partner_rebates 和 partner_rebate_mults 长度必须一致".into()); }
    if e.rent_per_night < 0 { return Err(format!("economy.rent_per_night = {}：房租不能是负数", e.rent_per_night)); }
    if e.dow_mult.iter().any(|m| m.is_nan() || *m <= 0.0) { return Err("economy.dow_mult：每天的倍率必须大于 0".into()); }
    if e.take_morale.len() != c.fare.takes.len() { return Err("economy.take_morale 的长度必须等于 fare.takes".into()); }
    let n = &c.night;
    if n.checkpoint_ticks == 0 {
        return Err("night.checkpoint_ticks：必须 >= 1".into());
    }
    nonneg("night.ramp_up_min", n.ramp_up_min)?;
    if n.shift_min <= 0.0 { return Err("night.shift_min：必须为正".into()); }
    if !(0 <= n.night_start && n.night_start < n.spawn_end && n.spawn_end <= n.night_end) {
        return Err("night：必须满足 night_start < spawn_end <= night_end".into());
    }
    if n.night_end - n.night_start != 720 {
        return Err("night：夜班长度（night_end − night_start）目前必须是 720 游戏分钟（tick 数固定为 2880）".into());
    }
    // 道路物理（level_cost / level_at / epoch_min / detour_add）的校验在 city::config，这里只校验剧本的加压参数
    let r = &c.roads;
    let zw = &r.zone_weight;
    for (k, v) in [("food", zw.food), ("night", zw.night), ("snack", zw.snack), ("cbd", zw.cbd), ("hotel", zw.hotel)] {
        nonneg(&format!("roads.zone_weight.{k}"), v)?;
    }
    nonneg("roads.burst_add", r.burst_add)?;
    let ch = &c.chapters;
    // 五章历史线：章数、时间窗、目标、开放清单的校验（历史线任务 1）。
    if ch.list.len() != 5 { return Err(format!("chapters.list：必须正好 5 章，现在是 {} 章", ch.list.len())); }
    let mut prev_to = 0u32;
    for (i, def) in ch.list.iter().enumerate() {
        let name = format!("chapters.list[{}]", i);
        let Some(from) = city::calendar::ordinal(def.from.y, def.from.m, def.from.d) else {
            return Err(format!("{name}.from：{}年{}月{}日 不是合法的江城日期", def.from.y, def.from.m, def.from.d));
        };
        let Some(to) = city::calendar::ordinal(def.to.y, def.to.m, def.to.d) else {
            return Err(format!("{name}.to：{}年{}月{}日 不是合法的江城日期", def.to.y, def.to.m, def.to.d));
        };
        if from > to { return Err(format!("{name}：窗口开头晚于结尾")); }
        if from <= prev_to { return Err(format!("{name}：必须晚于上一章的窗口结尾")); }
        prev_to = to;
        if def.goals.is_empty() || def.goals.len() > 3 {
            return Err(format!("{name}.goals：要 1 到 3 条目标，现在是 {} 条", def.goals.len()));
        }
        for g in &def.goals {
            if !crate::rules::chapters::METRIC.iter().any(|(k, _)| *k == g.metric) {
                return Err(format!("{name}.goals：metric {:?} 不在复盘指标表 METRIC 里", g.metric));
            }
            if !def.keys.iter().any(|k| k == &g.metric) {
                return Err(format!("{name}.goals：目标 {} 不在本章 keys 里，复盘认不出它", g.metric));
            }
            if !g.v.is_finite() {
                return Err(format!("{name}.goals：目标 {} 的门槛不是有限数", g.metric));
            }
        }
        for k in &def.keys {
            if !crate::rules::chapters::METRIC.iter().any(|(mk, _)| *mk == k) {
                return Err(format!("{name}.keys：{k:?} 不在复盘指标表 METRIC 里"));
            }
        }
        for k in &def.ops {
            if !crate::rules::ops::OPS.iter().any(|(ok, _)| *ok == k) {
                return Err(format!("{name}.ops：{k:?} 不在运营手段表 OPS 里"));
            }
        }
        for k in &def.ups {
            if !crate::rules::equipment::UPS.iter().any(|(uk, _)| *uk == k) {
                return Err(format!("{name}.ups：{k:?} 不在装备表 UPS 里"));
            }
        }
        check_narrative(&format!("{name}.intro"), &def.intro)?;
    }
    check_narrative("chapters.free_n", &ch.free_n)?;
    check_narrative("chapters.free_intro", &ch.free_intro)?;
    if ch.bankrupt_days == 0 { return Err("chapters.bankrupt_days：至少要连续 1 晚为负才倒闭".into()); }
    if ch.mention_events.iter().any(|k| k.trim().is_empty()) {
        return Err("chapters.mention_events：事件 key 不能是空串".into());
    }
    let t = &c.title;
    if t.tiers.is_empty() { return Err("title.tiers：至少要有一档名号".into()); }
    if let Some(w) = t.tiers.windows(2).find(|w| w[0].min_drivers >= w[1].min_drivers || w[0].min_share >= w[1].min_share) {
        return Err(format!(
            "title.tiers：名号要按门槛从低到高排（{} 的门槛不高于 {}）",
            w[1].n, w[0].n
        ));
    }
    for tier in &t.tiers {
        if !(0.0..=1.0).contains(&tier.min_share) {
            return Err(format!("title.tiers：{} 的 min_share = {}：份额必须在 0 到 1 之间", tier.n, tier.min_share));
        }
    }
    if ch.milestones.is_empty() || ch.milestones.windows(2).any(|w| w[0] >= w[1]) { return Err("chapters.milestones：不能为空且必须严格递增".into()); }
    let cy = &ch.carry;
    for (k, v) in [("overhead_share", cy.overhead_share), ("driver_keep_per_year", cy.driver_keep_per_year),
        ("user_keep_per_year", cy.user_keep_per_year), ("rating_regress", cy.rating_regress),
        ("bankrupt_keep_drivers", cy.bankrupt_keep_drivers), ("bankrupt_keep_users", cy.bankrupt_keep_users)] {
        if !(0.0 < v && v <= 1.0) { return Err(format!("chapters.carry.{k} = {v}：结转比例必须在 (0, 1] 里")); }
    }
    if !(0.0..=5.0).contains(&cy.city_rating) {
        return Err(format!("chapters.carry.city_rating = {}：城市口碑必须在 0 到 5 之间", cy.city_rating));
    }
    // 跳年段数与章数一致（历史线任务 5 收紧）；targets 齐全性仍留给任务 22。
    if ch.jumps.len() != ch.list.len() {
        return Err(format!("chapters.jumps：每章之间一段跳年，要 {} 段，现在是 {} 段", ch.list.len(), ch.jumps.len()));
    }
    for (i, j) in ch.jumps.iter().enumerate() {
        if j.text.trim().is_empty() {
            return Err(format!("chapters.jumps[{}].text：跳年白描不能为空", i));
        }
        if j.market_new_users < 0 {
            return Err(format!("chapters.jumps[{}].market_new_users：行情补进的新用户不能是负数", i));
        }
        for (k, e) in j.events.iter().enumerate() {
            match e.kind {
                JumpKind::UsersMult | JumpKind::DriversMult => {
                    if !(0.0 < e.v && e.v <= 1.0) {
                        return Err(format!("chapters.jumps[{}].events[{}]：{} 的倍率必须在 (0, 1] 里", i, k, e.label));
                    }
                }
                JumpKind::OverheadWeeks => {
                    if e.v < 0.0 { return Err(format!("chapters.jumps[{}].events[{}]：停摆周数不能是负数", i, k)); }
                }
                JumpKind::ContractRule => {
                    if e.v < -1.0 || e.v > 0.0 {
                        return Err(format!("chapters.jumps[{}].events[{}]：佣金比例加项应在 -1 到 0 之间", i, k));
                    }
                    let key = e.contract.as_deref().unwrap_or("");
                    if !c.contracts.defs.iter().any(|d| d.key == key) {
                        return Err(format!("chapters.jumps[{}].events[{}]：contract `{}` 不在 contracts.defs 里", i, k, key));
                    }
                }
                _ => {}
            }
            if e.label.trim().is_empty() {
                return Err(format!("chapters.jumps[{}].events[{}]：label 不能为空", i, k));
            }
        }
    }
    if city::calendar::ordinal(ch.free_from.y, ch.free_from.m, ch.free_from.d).is_none() {
        return Err(format!("chapters.free_from：{}年{}月{}日 不是合法的江城日期", ch.free_from.y, ch.free_from.m, ch.free_from.d));
    }
    // 平衡探针验收区间（历史线任务 22 / D13）：区间自身要合法，sim_balance 的通过/不过才可信。
    let t = &ch.targets;
    if t.seeds == 0 {
        return Err("chapters.targets.seeds：至少要跑 1 个种子".into());
    }
    if t.holdout_seeds[0] <= t.seeds || t.holdout_seeds[0] > t.holdout_seeds[1] {
        return Err(format!(
            "chapters.targets.holdout_seeds：必须是 [{}, …] 这样的闭区间（和 1..={} 不重叠、起点 ≤ 终点）",
            t.seeds + 1,
            t.seeds
        ));
    }
    let in01 = |name: &str, v: f64| -> Result<(), String> {
        if !(0.0..=1.0).contains(&v) {
            Err(format!("chapters.targets.{name} = {v}：比率必须在 0 到 1 之间"))
        } else {
            Ok(())
        }
    };
    for (i, v) in t.default_bankrupt_max.iter().enumerate() {
        in01(&format!("default_bankrupt_max[{i}]"), *v)?;
    }
    in01("careless_bankrupt_min_ch1", t.careless_bankrupt_min_ch1)?;
    in01("careless_cum_bankrupt_min_ch3", t.careless_cum_bankrupt_min_ch3)?;
    in01("goal_rate[0]", t.goal_rate[0])?;
    in01("goal_rate[1]", t.goal_rate[1])?;
    if t.goal_rate[0] > t.goal_rate[1] {
        return Err(format!(
            "chapters.targets.goal_rate：区间要从小到大，现在是 [{}, {}]",
            t.goal_rate[0], t.goal_rate[1]
        ));
    }
    if t.contract_vs_none_cash_ratio[0] <= 0.0 || t.contract_vs_none_cash_ratio[0] > t.contract_vs_none_cash_ratio[1] {
        return Err("chapters.targets.contract_vs_none_cash_ratio：必须是正的、从小到大的区间".into());
    }
    if !(0.0 < t.carry_min_driver_ratio && t.carry_min_driver_ratio <= 1.0) {
        return Err(format!(
            "chapters.targets.carry_min_driver_ratio = {}：必须在 (0, 1] 里",
            t.carry_min_driver_ratio
        ));
    }
    in01("clear_rate[0]", t.clear_rate[0])?;
    in01("clear_rate[1]", t.clear_rate[1])?;
    if t.clear_rate[0] > t.clear_rate[1] {
        return Err(format!(
            "chapters.targets.clear_rate：区间要从小到大，现在是 [{}, {}]",
            t.clear_rate[0], t.clear_rate[1]
        ));
    }
    // 服务商合同（历史线任务 11）
    let ct = &c.contracts;
    if ct.notice_nights == 0 {
        return Err("contracts.notice_nights：答复窗口至少 1 晚".into());
    }
    for (i, d) in ct.defs.iter().enumerate() {
        if d.key.trim().is_empty() {
            return Err(format!("contracts.defs[{}].key：不能为空", i));
        }
        if ct.defs.iter().filter(|x| x.key == d.key).count() > 1 {
            return Err(format!("contracts.defs：key `{}` 重复", d.key));
        }
        if d.name.trim().is_empty() {
            return Err(format!("contracts.defs[{}].name：不能为空", i));
        }
        if city::calendar::ordinal(d.offer_from.y, d.offer_from.m, d.offer_from.d).is_none() {
            return Err(format!("contracts.defs[{}].offer_from：{}年{}月{}日 不是合法的江城日期", i, d.offer_from.y, d.offer_from.m, d.offer_from.d));
        }
        if ((d.tranches.iter().sum::<f64>()) - 1.0).abs() > 1e-6 {
            return Err(format!("contracts.defs[{}].tranches：三笔比例之和必须等于 1", i));
        }
        if d.setup_nights == 0 || d.open_nights <= d.setup_nights {
            return Err(format!("contracts.defs[{}]：open_nights 必须晚于 setup_nights（都要 ≥1）", i));
        }
        if d.fixed_fee < 0 || d.deposit < 0 || d.fixed_per_night < 0 || d.solicit_fine < 0 {
            return Err(format!("contracts.defs[{}]：金额不能是负数", i));
        }
        if d.solicit_max == 0 {
            return Err(format!("contracts.defs[{}]：solicit_max 至少 1 次", i));
        }
        prob(&format!("contracts.defs[{}].attach_rate", i), d.attach_rate)?;
        prob(&format!("contracts.defs[{}].platform_take", i), d.platform_take)?;
        prob(&format!("contracts.defs[{}].solicit_detect_p", i), d.solicit_detect_p)?;
        nonneg(&format!("contracts.defs[{}].saas_per_order", i), d.saas_per_order)?;
        for (t, v) in d.commission_by_tier.iter().enumerate() {
            prob(&format!("contracts.defs[{}].commission_by_tier[{}]", i, t), *v)?;
        }
        for (t, v) in d.traffic_by_tier.iter().enumerate() {
            nonneg(&format!("contracts.defs[{}].traffic_by_tier[{}]", i, t), *v)?;
        }
        if d.layers == 0 {
            return Err(format!("contracts.defs[{}]：layers 至少 1 层", i));
        }
        nonneg(&format!("contracts.defs[{}].ebb_traffic_k", i), d.ebb_traffic_k)?;
        if let Some(screen) = &d.screen {
            if !(0.0..=1.0).contains(&screen.reject_ratio) {
                return Err(format!("contracts.defs[{}].screen.reject_ratio：比例必须在 0 到 1 之间", i));
            }
        }
    }
    // 规则单方改（历史线任务 14）
    let mut rule_ids: Vec<u32> = Vec::new();
    for (i, rc) in c.contracts.rule_changes.iter().enumerate() {
        if !c.contracts.defs.iter().any(|d| d.key == rc.contract) {
            return Err(format!("contracts.rule_changes[{}]：contract `{}` 不在 defs 里", i, rc.contract));
        }
        if rule_ids.contains(&rc.id) {
            return Err(format!("contracts.rule_changes[{}]：id {} 重复", i, rc.id));
        }
        rule_ids.push(rc.id);
        if city::calendar::ordinal(rc.date.y, rc.date.m, rc.date.d).is_none() {
            return Err(format!("contracts.rule_changes[{}].date：{}年{}月{}日 不是合法的江城日期", i, rc.date.y, rc.date.m, rc.date.d));
        }
        check_narrative(&format!("contracts.rule_changes[{}].era", i), &rc.era)?;
        if rc.effect.scale_min_daily_done_add < 0.0 || rc.effect.commission_shift < -1.0 {
            return Err(format!("contracts.rule_changes[{}]：effect 数值不合理（规模加项 ≥ 0，佣金加项 ≥ -1）", i));
        }
    }
    // 月度考核（历史线任务 13）
    let m = &c.contracts.monthly;
    for (i, t) in m.tier_by_passed.iter().enumerate() {
        if *t > 3 {
            return Err(format!("contracts.monthly.tier_by_passed[{}]：档位最大 3（0 最好）", i));
        }
    }
    prob("contracts.monthly.gov_min_manager_cover", m.gov_min_manager_cover)?;
    prob("contracts.monthly.complaint_max_rate", m.complaint_max_rate)?;
    nonneg("contracts.monthly.scale_min_daily_done", m.scale_min_daily_done)?;
    if !(1..=28).contains(&m.target_notice_day) {
        return Err("contracts.monthly.target_notice_day：必须在 1 到 28 之间".into());
    }
    // 章内固定事件（历史线任务 15）
    let fk = &c.chapter_events.fork;
    if fk.app_cost < 0 {
        return Err("chapter_events.fork.app_cost：不能是负数".into());
    }
    nonneg("chapter_events.fork.app_recover", fk.app_recover)?;
    if fk.app_recover > 1.0 {
        return Err("chapter_events.fork.app_recover：回补不能超过 1".into());
    }
    check_narrative("chapter_events.fork.text.app", &fk.text.app)?;
    check_narrative("chapter_events.fork.text.share", &fk.text.share)?;
    check_narrative("chapter_events.fork.text.keep", &fk.text.keep)?;
    check_narrative("chapter_events.fork.text.none", &fk.text.none)?;
    // 固定日期的全城事故（历史线任务 18）
    let ft = &c.chapter_events.fatal;
    if city::calendar::ordinal(ft.date.y, ft.date.m, ft.date.d).is_none() {
        return Err(format!(
            "chapter_events.fatal.date：{}年{}月{}日 不是合法的江城日期", ft.date.y, ft.date.m, ft.date.d
        ));
    }
    nonneg("chapter_events.fatal.condolence_amount", ft.condolence_amount as f64)?;
    if ft.morale_gain < 0 || ft.morale_gain > 100 || ft.morale_loss < 0 || ft.morale_loss > 100 {
        return Err("chapter_events.fatal.morale_gain/morale_loss：士气变化必须在 0 到 100 之间".into());
    }
    check_narrative("chapter_events.fatal.text", &ft.text)?;
    check_narrative("chapter_events.fatal.options.condolence", &ft.options.condolence)?;
    check_narrative("chapter_events.fatal.options.platform", &ft.options.platform)?;
    check_narrative("chapter_events.fatal.options.insure", &ft.options.insure)?;
    // 代驾责任险（历史线任务 18）
    let ins = &c.insurance;
    nonneg("insurance.per_order", ins.per_order as f64)?;
    nonneg("insurance.monthly_per_head", ins.monthly_per_head as f64)?;
    if ins.max_strikes == 0 {
        return Err("insurance.max_strikes：至少 1 次（出险满 max_strikes 不再承保）".into());
    }
    nonneg("insurance.bad_ratio", ins.bad_ratio)?;
    if ins.bad_months_drop == 0 {
        return Err("insurance.bad_months_drop：至少 1 个月".into());
    }
    for k in &ins.excluded {
        if k != "private_settle" {
            return Err(format!("insurance.excluded：免责项只支持 `private_settle`（私了不赔），不支持 `{k}`"));
        }
    }
    // 通关大事记（历史线任务 20）
    let ch = &c.chronicle;
    check_narrative("chronicle.title", &ch.title)?;
    if ch.lines.is_empty() {
        return Err("chronicle.lines：至少一行大事记".into());
    }
    for (i, line) in ch.lines.iter().enumerate() {
        check_narrative(&format!("chronicle.lines[{}]", i), line)?;
    }
    check_narrative("chronicle.note", &ch.note)?;
    check_narrative("chronicle.object", &ch.object)?;
    // 叙事文案（历史线任务 15）
    check_narrative("narrative.narrator.poach_feige", &c.narrative.narrator.poach_feige)?;
    if !c.narrative.narrator.poach_feige.contains("{name}") {
        return Err("narrative.narrator.poach_feige：必须带 {name} 占位符（运行时替换司机名）".into());
    }
    // 合同条款摘要（任务 17）
    for (i, d) in c.contracts.defs.iter().enumerate() {
        for (k, line) in d.summary.iter().enumerate() {
            check_narrative(&format!("contracts.defs[{}].summary[{}]", i, k), line)?;
        }
        // 万象的独有机制（历史线任务 19）
        if let Some(ar) = d.ar_nights {
            if ar == 0 {
                return Err(format!("contracts.defs[{}].ar_nights：至少 1 晚", i));
            }
        }
        if let Some(rate) = d.bad_debt_rate {
            prob(&format!("contracts.defs[{}].bad_debt_rate", i), rate)?;
            if d.ar_nights.is_none() {
                return Err(format!("contracts.defs[{}]：bad_debt_rate 要配 ar_nights（按账期到期核销）", i));
            }
        }
        if let Some(s) = &d.subsidy_account {
            nonneg("subsidy_account.min_balance", s.min_balance as f64)?;
            nonneg("subsidy_account.daily_burn_per_order", s.daily_burn_per_order as f64)?;
            prob("subsidy_account.fee_discount_per_10k", s.fee_discount_per_10k)?;
            prob("subsidy_account.fee_discount_max", s.fee_discount_max)?;
            if s.fee_discount_per_10k > s.fee_discount_max {
                return Err("subsidy_account：每满一万的折扣不能超过封顶".into());
            }
        }
        if let Some(a) = &d.advance_pay {
            if a.recoup_markup < 1.0 || !a.recoup_markup.is_finite() {
                return Err(format!("contracts.defs[{}].advance_pay.recoup_markup：至少 1.0（追偿要多收）", i));
            }
        }
        if let Some(dl) = &d.delist {
            if city::calendar::ordinal(dl.date.y, dl.date.m, dl.date.d).is_none() {
                return Err(format!("contracts.defs[{}].delist.date：{}年{}月{}日 不是合法的江城日期", i, dl.date.y, dl.date.m, dl.date.d));
            }
            if dl.notice_nights == 0 {
                return Err(format!("contracts.defs[{}].delist.notice_nights：至少 1 晚", i));
            }
            nonneg("delist.negotiate_cost", dl.negotiate_cost as f64)?;
            prob("delist.negotiate_p", dl.negotiate_p)?;
            check_narrative(&format!("contracts.defs[{}].delist.era", i), &dl.era)?;
        }
    }
    // 头条表（任务 17）：日期落在某一章窗口内、同一天不超过 3 条
    use std::collections::BTreeMap;
    let mut per_day: BTreeMap<u32, u32> = BTreeMap::new();
    for (i, h) in c.headlines.iter().enumerate() {
        let Some(date) = city::calendar::ordinal(h.date.y, h.date.m, h.date.d) else {
            return Err(format!("headlines[{}].date：{}年{}月{}日 不是合法的江城日期", i, h.date.y, h.date.m, h.date.d));
        };
        // 第一章开局起、最后一章收尾止：窗口内的日子直接落在某章，间隙的日子是跳年当天的时代声音
        let span_from = city::calendar::ordinal(c.chapters.list[0].from.y, c.chapters.list[0].from.m, c.chapters.list[0].from.d).unwrap_or(0);
        let last = c.chapters.list.last().unwrap();
        let span_to = city::calendar::ordinal(last.to.y, last.to.m, last.to.d).unwrap_or(u32::MAX);
        if !(span_from..=span_to).contains(&date) {
            return Err(format!("headlines[{}]：{}年{}月{}日 不在章节跨度内（{} 到最后一章收尾）", i, h.date.y, h.date.m, h.date.d, c.chapters.list[0].from.d));
        }
        let n = per_day.entry(date).or_insert(0);
        *n += 1;
        if *n > 3 {
            return Err(format!("headlines[{}]：同一天的头条超过 3 条", i));
        }
        check_narrative(&format!("headlines[{}].era", i), &h.era)?;
    }
    let d = &c.dispatch;
    let ticks = d.batch_win / 0.25;
    if d.batch_win <= 0.0 || (ticks - ticks.round()).abs() > 1e-9 {
        return Err(format!("dispatch.batch_win = {}：必须为正、且是 0.25 的整数倍", d.batch_win));
    }
    let bticks = d.global_burst_win / 0.25;
    if d.global_burst_win <= 0.0 || d.global_burst_win > d.batch_win || (bticks - bticks.round()).abs() > 1e-9 {
        return Err(format!("dispatch.global_burst_win = {}：必须为正、不超过 batch_win、且是 0.25 的整数倍", d.global_burst_win));
    }
    if d.global_burst_pool == 0 { return Err("dispatch.global_burst_pool：必须 ≥1".into()); }
    if d.grid_cell == 0 { return Err("dispatch.grid_cell：必须 ≥1".into()); }
    for (k, v) in [("fat_cap", d.fat_cap), ("remote_km", d.remote_km), ("quality_k", d.quality_k), ("idle_k", d.idle_k), ("idle_cap", d.idle_cap), ("starve_min_hours", d.starve_min_hours), ("surge_win", d.surge_win), ("surge_up", d.surge_up), ("surge_down", d.surge_down), ("recent_win", d.recent_win), ("recent_w", d.recent_w), ("surge_quit_k", d.surge_quit_k), ("surge_pull", d.surge_pull)] {
        nonneg(&format!("dispatch.{k}"), v)?;
    }
    if d.surge_win <= 0.0 { return Err("dispatch.surge_win：必须为正".into()); }
    if d.surge_down >= d.surge_up { return Err("dispatch.surge_down 必须小于 surge_up".into()); }
    if d.surge_levels.first() != Some(&1.0) || d.surge_levels.windows(2).any(|w| w[1] <= w[0]) {
        return Err("dispatch.surge_levels：必须从 1.0 起严格递增".into());
    }
    if d.surge_cap_options.iter().any(|c| !d.surge_levels.contains(c)) {
        return Err("dispatch.surge_cap_options：每一项都必须是 surge_levels 里的档位".into());
    }
    if !d.surge_cap_options.contains(&d.surge_cap_default) {
        return Err(format!("dispatch.surge_cap_default = {}：必须是 surge_cap_options 之一", d.surge_cap_default));
    }
    if d.surge_total_cap < 1.0 { return Err("dispatch.surge_total_cap：不能小于 1.0".into()); }
    for (k, v) in [("sens_normal", d.sens_normal), ("sens_vip", d.sens_vip), ("sens_long", d.sens_long)] {
        nonneg(&format!("dispatch.{k}"), v)?;
    }
    if !(0.0..=5.0).contains(&d.surge_quit_score) { return Err("dispatch.surge_quit_score：必须在 0 到 5 之间".into()); }
    let st = &c.staff;
    if st.manager_span == 0 { return Err("staff.manager_span：管理半径至少 1 人".into()); }
    if st.cs_cases == 0 { return Err("staff.cs_cases：每名客服每晚至少处理 1 件".into()); }
    if st.escalate_nights == 0 { return Err("staff.escalate_nights：积压升级至少要 1 晚".into()); }
    if st.escalate_sue_mult < 1.0 { return Err("staff.escalate_sue_mult：升级只会让起诉概率变大，不能小于 1".into()); }
    for (k, v) in [("manager_setup_cost", st.manager_setup_cost), ("manager_hire_cost", st.manager_hire_cost), ("manager_wage", st.manager_wage), ("cs_hire_cost", st.cs_hire_cost), ("cs_wage", st.cs_wage)] {
        if v < 0 { return Err(format!("staff.{k} = {v}：不能是负数")); }
    }
    let cw = &st.case_weight;
    if [cw.complaint, cw.incident, cw.light_accident, cw.heavy_accident].contains(&0) {
        return Err("staff.case_weight：每一类事项至少算 1 件".into());
    }
    let sy = &c.system;
    if sy.fee_window_nights == 0 { return Err("system.fee_window_nights：统计窗口至少 1 晚".into()); }
    match sy.fee_tiers.first() {
        Some(first) if first[0] == 0.0 => {}
        _ => return Err("system.fee_tiers：不能为空，且第一档的单数起点必须是 0".into()),
    }
    if sy.fee_tiers.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return Err("system.fee_tiers：单数起点必须严格递增".into());
    }
    for (i, t) in sy.fee_tiers.iter().enumerate() {
        if !t[0].is_finite() || !t[1].is_finite() || t[1] < 0.0 {
            return Err(format!("system.fee_tiers[{i}] = {t:?}：起点必须是有限数，每单费不能为负"));
        }
    }
    nonneg("system.heat_per_order", sy.heat_per_order)?;
    Ok(())
}

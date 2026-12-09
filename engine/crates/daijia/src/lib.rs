//! 模拟核心（原生 + WASM）。规则的唯一来源：前端 WASM 和服务器原生版共用这份代码。
#![recursion_limit = "256"]

pub mod calendar;
pub mod command;
pub mod config;
pub mod game;
pub mod json;
pub mod ledger;
pub mod night;
pub mod power;
pub mod rules;
pub mod stepper;
pub mod types;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use command::{apply_command, Command, CmdError};
pub use game::Daijia;
pub use night::{can_batch, run_night, run_night_with_checkpoints};
pub use power::{challenge_state, challenge_wins, state_power, win_rate_bps, TURF_BUFF_KEY};
pub use rules::chapters::{cash_runway, cash_runway_warning};
pub use rules::constants::{
    compute_fare, driver_hourly_yuan, driver_online_prob, expected_online_drivers, fare_tier_of,
    FareBreakdown, FarePlan,
};
pub use rules::characters::{
    DepartedDriver, DepartureReason, DriverTemper, PersonMemory,
};
pub use rules::platform::PlatformPhase;
pub use rules::rivals::{RivalCompany, RivalStyle};
pub use rules::tiers::DriverTier;
pub use types::{
    new_state, new_state_with_seed, Driver, Input, NightCtx, NightEnd, NightResult,
    Receivable, State, Upgrades,
};

/// 任何改变模拟结果的修改（包括调数值）都要 +1。
/// v2：DS-38 用原型的订单生成、寻路和司机状态机替换了占位模拟。
/// v3：DS-39 补上自动派单、司管、调度中心、突发事件、拍板和完整收工结算。
/// v6：DS-53 商圈数对齐片区 12 槽，slot_fares 按槽位汇总每晚车费。
/// v7：DS-124 按 Zone + venues 序号映射到 12 个商圈，确保 12 个商圈均有订单。
/// v8：DS-155 自动派单改版第一步——删掉手动派单和派单开关，自动派单从第 1 晚起
///     常开（对所有订单、不等 2 分钟、VIP/长途不再要调度中心）。
/// v9：DS-157 引导热区——Input 加 CallZone（点名调人，15 游戏分钟/槽冷却）、
///     State 加 focus（重点商圈，蹲守打分 +15）；存档序列化变化，全部哈希重录。
/// v10：DS-158 判断事件改版——每晚拍板 3–5 个（原 2–3）、DecisionDef 加
///     def/nOpts/minCh、新 6 个客户/服务问题事件按章解锁、Decide 按选项数校验、
///     事件钱进 ops_cost（夜报口径同步改为全量运营开销）。
/// v11：DS-159 司机管理——Hire 加 senior（熟招 ¥1,500 固定价）、新 SetShift
///     （轮休：不出工/不交保险/士气 +8 但吃 dm）、Driver 加 shift_off；
///     保险和 driver_shifts 只算出工司机。
/// v13：招司机不设人数上限（原来最多 12 人）；运营手段和装备第 1 天全开，只看钱。
/// v12：开晚时司机从城市四边的路口（exits，按步长 7 轮转）开进城，不再全从总部出发；
///     运营手段 / 装备 / 晨间卡改为按天解锁（chapters::UNLOCK_DAY），不再按章。
/// 以下 v13–v21 是 plan/0（Beluga 市场对标分支）上的编号，和 main 的 v13 并行；合进 main 后统一为 v22：
/// v13：DS-170 电动车从公司装备改为司机个人购买（Driver.ebike），新增 RecommendEbike 命令
///     按时薪概率/强制售卖并给公司 30% 佣金（¥600/台），夜里速度按人算，去掉公司级 up.ebike。
/// v14：DS-171 保险从按出工人数固定扣费改为按完成单数每单扣 ¥2（INS_PER_ORDER）。
/// v15：DS-197 成本结构再平衡（免佣期信息费 ¥10、早期运营费下调、司机满 12 晚才考虑买车）。
/// v16：DS-176 司机等级（青铜/白银/黄金/王者），按星级+完成单数计算，用于派单优先、VIP/长途准入、按等级抽成。
/// v17：DS-181 企业月结单先记入 30 晚应收账款（不进当晚现金），「现金能撑几晚」纳入应收与回款预期并提前预警。
/// v18：DS-182 签约商户每单返佣可设 ¥3 / ¥5 / ¥8（SetPartnerRebate），返佣越高商户商圈单量越多、每单毛利越低。
/// v19：DS-183 价格三档改为结构化价格方案（起步价含里程+夜间加价+超里程费+等候费+长途返程费），SetPrice 替换为 SetFarePlan，旧档 price 自动映射。
/// v20：DS-184 兼职司机开晚按时薪与天气（雨雪下降）用确定性随机数决定上线，轮休强制不上线。
/// v21：DS-191 招人可选收 ¥300 押金（进负债，降低离职率，离职退还）与可选入职培训（第一晚不上线，星级 +0.1）。
/// v22：合并 main（不限招人、运营/装备只看钱、看广告开一晚）与 plan/0（市场对标 P0–P2）。
/// v23：价格方案改为参考 e代驾 的阶梯计价：起步价按下单时段分四档（22 点前 / 22 点 / 23 点 / 0 点后）含 10km，超程每 10km 一段加价（不足一段按一段），免费等候后按分钟收等候费。
/// v24：夜班改为 18:00–06:00（12 小时、2880 tick，05:30 后停止出新单），疲劳与时薪按 12 小时折算。
/// v25：周一到周日七种夜晚的总量（DOW_MULT）与分商圈时段曲线（周五周六推迟加宽、周日提前收）。
/// v26：年度日历增强（冬季工作日年宴加成、夏季夜宵季、随机赛事夜、随机政策冲击、节日高峰提前拉长、渗透率按周增长）。
/// v27：W1 平衡回归调参（首个里程碑门槛 ¥5,000 → ¥3,500）。
/// v28：DS-207 司机情绪与记忆（单量对比、被夸、不满等级与降效）。
/// v29：W3 客人难缠（江城第一 §3.2）——呕吐改三选项（公司垫付/据理力争/司机自认），
///      新增拒付、诬赖剐蹭、违规要求、大客户挑剔四类拍板事件与投诉计数。
/// v30：DS-248 司机找热区改用按周几的需求曲线（g_for_context），和出单同源。
/// v31：合并 main——餐饮和酒吧 KTV 的商户返佣分开设置（State.partner_rebate_night）、
///      每单保险改为从司机这一单的收入里扣（公司不出，结算的保险行只做展示）、司管 ¥6,000。
/// v32：DS-250 司机事件只接受当前状态里真实存在的（praise/strike/poach/complain/mentor/leave
///      各自对上状态条件），且同一种一天只处理一次（State.driver_events_day）。
/// v33：DS-251 士气 >= 60 且无低单量连续时不满每晚自然降 1；抱怨没有变深时不再每晚重弹
///      （Driver.complained_day/streak/discontent 标记，客户端按 complainedDay 弹）。
/// v34：DS-252 罢工风险白天没人处理 → 当晚自动停工（夜里开始时 strike_days = 1）。
/// v35：W4/DS-216 事故（江城第一 §3.3）——每完成一单按疲劳/雨雪/夜深/等级摇事故，
///      赔付按交强险 → 商业三者险 → 代驾责任险 → 公司和司机分层，State 加
///      ins_per_order（v62 起并入 insurance 计费）/ total_accidents / heavy_accidents / accident_paid_total。
/// v36：W4/DS-217 跨周官司与 DS-218 事故/官司 UI、平衡回归。
/// v37：W5/DS-220 同城小公司 AI 对手模型与全城份额排名（江北快跑/极速代驾/星途代驾）。
/// v38：W6/DS-225 大平台「万象出行」第 8 周进城、补贴期散客下滑/挖角与第 12 周退潮回流。
/// v39：W6/DS-226 连横（跨界渠道合作）、合纵（结盟分账/背叛）与吞并（现金流断裂收购）。
/// v40：W7/DS-230 五阶段成长（个体户→小车队→区级公司→连锁品牌→江城巨头）、阶段解锁与「江城第一」胜利条件。
/// v41：W8/DS-233 人物与记忆（小周/老司机性格/对手老板/平台地区经理/商户续约优惠、离队司机投靠对手）。
/// v45：调度撮合——自动派单改为每 1 分钟批处理 + KM 全局匹配，三种派单策略、不接偏远单、体力门槛、干坐惩罚；商圈动态溢价（劝退乘客 + 引导司机）。
/// v44：溢出单轮流分给所有盟友（原来只给第一家）；盟友有接单上限、按口碑的完单率与投诉率，失约算丢单、投诉记在我司。
/// v43：联盟解锁门槛——万象进城后，结盟/吞并要用户≥2500且司机≥10，渠道合作要用户≥3000且司机≥12（新错误码 AllianceLocked）。
/// v42：跨界渠道合作签约费统一提到 ¥5000，结盟费提到 ¥2500。
/// v45：经营账本——单笔清算流水、小时/每日快照写进 State.ledger（只统计，不改模拟结果）。
/// v46：司机留存——士气按单位时间净收入、空驶率的滑动平均和城市预期比，嫌挣得少不上线的也会退网；招募广告（RecruitAd）。
/// v47：返程难——送到偏远郊区（≥ return_trip.remote_km）后按时段/天气/疲劳/电动车/接驳车摇一次，
///      中了要么直接下线，要么在郊区多等一阵、回城后今晚拒接偏远单；司机扣士气。（分支上原为 v45，合并时重排）
/// v48：调度撮合——自动派单改为每 1 分钟批处理 + KM 全局匹配，三种派单策略、不接偏远单、体力门槛、干坐惩罚；商圈动态溢价（劝退乘客 + 引导司机）。（规划时叫 v45，合并时重排）
/// v49：区域口碑——9 个商圈各按等车时长、取消率、接单司机星级每晚打服务分，口碑乘在这个商圈的新单量上（`config.reputation`）。
/// v51：道路拥堵——由商圈高峰、爆单和过桥绕行抬高路上时间（`config.roads`）。
/// v52：城市改成 5×5 大街区（57×47 格，每格一类场所、至少一个出单场所，类型 food 8 / snack 6 / hotel 4 / night 4 / cbd 3，中心街区 night）；
///      订单在同类型场所里按街区权重抽（`demand.block_weights`），出城口 30 个、轮转步长 `EXIT_STRIDE`=7（与出城口数互质）；江北岸 23、24 行是双向四车道；`NightResult.block_orders` 统计每格出单。
/// v54：派单与司机分布——新增派单策略「全局均衡」（接驾费用取 ETA²，整批匹配时把接驾时间拉平；爆单时每 tick 一批，
///      `dispatch.global_burst_pool` / `global_burst_win`）；空闲司机按每个场所的预期单量（类型需求 × 街区权重，和订单抽场所同源）聚到热点，拥挤只扣超出应得名额的部分；
///      司机在 `night.ramp_up_min` 内陆续上线、各自上工 `night.shift_min` 后下线（取代 `night.start_stagger_min`），夜里在线人数先升后降。
/// v55：合入 Beluga 的人力与系统成本（DS-283~289）和后期竞争（DS-291~312）——对手威胁度 / 价格战 / 平台周期战 / 被收购结局 / 阶段降级与退潮回流，
///      管理员与客服成为雇员岗位，系统服务费随近期单量分档；State、Command、NightSummary 随之新增字段。
/// v56：模块化城市组装（State.map_seed），新开局与重开生成专属 5×5 合规地图并随存档透传。
/// v57：统一全盘现金流与经营账本——拆分 `CashFlow` 19 科目，分离 `promo_subsidy` 与 `driver_accident_paid`，订单零浮点拆分并打通救济/在线奖励守恒。
/// v58：移除夜间「客人吐车里（vomit）」拍板事件及对应 `incident.vomit_*` 配置字段。
/// v59：代驾改读江城真实日历（city::calendar::DayInfo，O2O 第 2 步）——删掉 16 晚一轮的
///      架空节日和 4 晚一季；天气和城市事件改由地图种子 + 日期决定，不再用夜晚种子抽
///      （State.fc、Forecast、season_bonus_until 删除）；周清零和周结算按真实星期；
///      节日换成真实名称（calendar.holiday_react 按 key 配倍率）；开局定为
///      江城二年五月二日（2011-05-02，周一，劳动节假期最后一天）。每晚随机流整体变化。
/// v60：历史线 M1——五章时间窗按 `State.date` 推进（每晚收工 +1，跳年直落下一章开局），
///      目标只在章末复盘评级（reviews），跳年结转（jump_report）、连续负现金倒闭
///      （negative_days/bankrupt_days）、章首快照（chapter_start，重来用）；
///      删夺冠/降级/收购/救济；飞鸽市场台阶与快马、万象补贴波按日期进场。全状态序列化变化。
/// v62：历史线 M3 T18——代驾责任险改成两种计费（`InsPlan`：按单/按人包月二选一），
///      State 换 `ins_plan/ins_strikes/ins_claims_month/ins_premium_month/ins_bad_months/ins_dropped`
///      （无 serde default，旧档走重置工具），删 `ins_per_order` 与 `economy.ins_per_order`；
///      出险满不保、赔付率连续三月解约（跳年清 `ins_dropped`）、私了不赔；
///      第 4 章固定日期全城事故（江城九年 9 月 12 日）出慰问拍板卡 `MorningCard::Condolence`。
///      v63（历史线 M4 平衡，DS-451 负责人批准）：加 `economy.rent_per_night` 每晚门面房租
///      （科目 `rent`）——没有它闲置公司永远不倒，Careless 倒闭率目标调不出来。
pub const SIM_VERSION: u32 = 63;

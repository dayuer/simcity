//! 白天命令。前后端都调用同一个 `apply_command`，结果必须一致。

use crate::config::cfg;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use simcore::rng::Rng;
use crate::rules::cards::CARDS;
use crate::rules::chapters;
use crate::rules::chapters::chapter_metrics_for_state;
use crate::rules::buffs::milestone_at;
use crate::rules::tiers::DriverTier;
use crate::types::{Driver, MorningCard, State};

/// 普招新人的技能、初始士气、星级（原型 mkDriver 的固定取值）。
const PLAIN_SKILL: f64 = 1.0;
const PLAIN_MORALE: i64 = 70;
const PLAIN_STARS: f64 = 4.7;

/// 建一个普招新人（招人、招募广告共用）：取下一个 id 和候选池里第一个没用的名字，
/// 士气扣掉「强硬名声」的折扣（每层 3 点，最多 15）。不放进车队，由调用方 push。
pub fn new_plain_driver(state: &State, morale: i64) -> Driver {
    let id = state.drivers.iter().map(|d| d.id).max().unwrap_or(0) + 1;
    // 原型 mkDriver 用 Math.random 抽属性；这里固定取候选池里第一个没用的名字
    let used: Vec<&str> = state.drivers.iter().map(|d| d.name.as_str()).collect();
    let name = crate::rules::constants::DRIVER_NAMES
        .iter()
        .find(|n| !used.contains(n))
        .map(|n| n.to_string())
        .unwrap_or_else(|| format!("司机{id}"));
    let hardline_pen = (i64::from(state.hardline_rep) * 3).min(15);
    Driver {
        id,
        name,
        skill: PLAIN_SKILL,
        morale: (morale - hardline_pen).clamp(0, 100),
        stars: PLAIN_STARS,
        temper: crate::rules::characters::temper_for_driver(id),
        ..Driver::default()
    }
}

/// 招一个司机的价格（普招免佣期打折，原型 hireCost；熟招固定价不走免佣期半价）。
pub fn hire_cost(take: u32) -> i64 {
    if take == 0 {
        cfg().economy.hire_cost_free_take
    } else {
        cfg().economy.hire_cost
    }
}



/// 三项升级的价格，取自原型 UPS 表。自动派单改版（2026-11-20 §1）：auto/center 删除；
/// DS-170：ebike 改为司机个人购买，不再是公司升级。
/// 三项升级的价格。装备表（rules::equipment::UPS）是唯一来源——main 上 UPS 和这里
/// 各写一份出现过 ¥6,000 / ¥3,000 的分叉，这里改为直接读表。
pub fn upgrade_cost(key: &str) -> Option<i64> {
    crate::rules::equipment::up_cost(key)
}

/// 按司机估算时薪（元/小时）计算自愿购买电动车的概率。时薪越高越愿意买。
pub fn ebike_buy_prob(hourly_yuan: f64) -> f64 {
    let e = &cfg().economy;
    (e.ebike_buy_base + (hourly_yuan - e.ebike_buy_hourly_from).max(0.0) * e.ebike_buy_per_yuan)
        .clamp(e.ebike_buy_base, e.ebike_buy_cap)
}

fn fallback_hourly_yuan(state: &State) -> f64 {
    if state.stat.driver_shifts > 0 {
        (state.stat.driver_pay_sum as f64 / f64::from(state.stat.driver_shifts)) / cfg().economy.shift_hours
    } else {
        let p = state.effective_fare_plan().mult;
        let t = cfg().fare.takes.get(state.take as usize).map_or(cfg().fare.take_fallback, |t| t.v);
        cfg().fare.newcomer_hourly_base * p * (1.0 - t)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
#[ts(export, tag = "type", rename_all = "camelCase")]
pub enum Command {
    /// 招司机：senior=false 普招（免佣期 ¥200 / 平时 ¥600），true 熟招（固定 ¥1,500，
    /// ★4.85 / 技能 1.05 / 士气 75，rw-spec 2026-11-20 §3）。
    /// deposit=true 收取 ¥300 押金（进负债，离职退还，降低流失率；DS-191）。
    /// training=true 入职培训（第一晚不上线，星级 +0.1；DS-191）。
    /// 旧客户端 {type:'hire'} 不带这些字段也不受影响（serde 默认 false）。
    Hire {
        #[serde(default)]
        senior: bool,
        #[serde(default)]
        deposit: bool,
        #[serde(default)]
        training: bool,
    },
    /// 买装备/开岗位。key = "manager" 时是开司管岗位（扣 staff.manager_setup_cost，含第 1 名）。
    BuyUpgrade { key: String },
    /// 再雇一名司管（需岗位已开；扣 staff.manager_hire_cost；DS-284）。
    HireManager,
    /// 辞退一名司管（不退招聘费；减到 0 人岗位保留；DS-284）。
    FireManager,
    /// 把客服人数设成 n（增加按人扣 staff.cs_hire_cost，减少不退钱；DS-285）。
    SetCs { n: u32 },
    PickBuff { i: u32 },
    /// 选择结构化价格方案（0 实惠跑量 / 1 标准均衡 / 2 尊享长途；DS-183 取代 SetPrice）。
    SetFarePlan { i: u32 },
    /// 抽成档位（0 免佣 … 3 二十）。免佣只在开业前 6 晚可选。
    SetTake { i: u32 },
    /// 按司机等级设置抽成档位（0 免佣 … 3 二十）。免佣只在开业前 6 晚可选。
    SetTierTake { tier: DriverTier, i: u32 },
    /// 签约商户每单返佣档位（0 = ¥3 / 1 = ¥5 / 2 = ¥8；DS-182，需已签约餐饮楼或酒吧 KTV）。
    /// 设签约商户每单返佣档位。partner = "food"（餐饮）/ "night"（酒吧 KTV）；
    /// 旧客户端不带 partner 时两家一起设（和分开之前一样）。
    SetPartnerRebate {
        i: u32,
        #[serde(default)]
        partner: Option<String>,
    },
    /// 开 / 关一个运营手段（开要章节解锁）。
    ToggleOp { key: String },
    /// 投一轮广告（¥500，3 晚 +22% 需求）。
    Ads,
    /// 投一轮招募广告（v46，价格和晚数见 retention.recruit_*）：投放期间每晚收工时按车队时薪摇来几个新司机。
    RecruitAd,
    /// 培训一个司机（¥300，★+0.15）。
    Train { driver: u32 },
    /// 选当前晨间卡（choice 0 = 左边的选项）。
    PickCard { choice: u32 },
    /// 复盘卡确认：进入下一章，送一次免费 BUFF 三选一。
    ReviewAck,
    /// 看完章节开场白。
    AckChapter,
    /// 定重点商圈（rw-spec 2026-11-20 §3.1）：slots 是商圈槽下标（0..12），
    /// 每次整表替换，最多同时 2 个；满了要先取消（传不含它的整表）。免费。
    SetFocus { slots: Vec<u32> },
    /// 派单策略（规格 2026-11-21 §4.2）：nearest 就近效率 / quality 高分保口碑 / idle 久未接单优先 / global 全局均衡（接驾时间拉平）。免费，当晚生效。
    SetDispatchStrategy { key: String },
    /// 商圈溢价上限（规格 §5.3）：pct = 上限 × 100（100 = 关、120、130、150），必须对应 dispatch.surge_cap_options 之一。
    SetSurgeCap { pct: u32 },
    /// 给某个司机开/关「不接偏远单」（规格 §3.2）。
    SetDriverNoRemote { driver: u32, on: bool },
    /// 排班（轮休，rw-spec 2026-11-20 §3）：给司机拨「今晚休息」。免费，再点一次取消。
    /// 休息的司机当晚不出工、没有收入；收工士气按 +8 结算（仍吃抽成档 dm）。
    SetShift { driver: u32, off: bool },
    /// 向还没电动车的司机推荐买车（DS-170：车价 ¥2,000，每卖一台公司收 30% 佣金 = ¥600）。
    /// force=false 按时薪决定的概率自愿购买；force=true 强制配车，全员买车但每人扣士气 15。
    RecommendEbike {
        #[serde(default)]
        force: bool,
    },
    /// 处理白天调度员对话框里的司机情绪/管理事件（DS-208）。
    ResolveDriverEvent {
        kind: String,
        choice: u32,
        #[serde(default)]
        driver_id: Option<u32>,
    },
    /// 买 / 换 / 停代驾责任险（历史线任务 18）：按单或按人包月二选一，`None` 是不买。
    /// 保险方解约后（`ins_dropped`）买不了，跳年换一家后才能再买。
    SetInsurance {
        plan: crate::types::InsPlan,
    },
    /// 应对一场官司（W4/DS-217）：choice 0 请律师 / 1 和解 / 2 硬扛，
    /// 作用于最早一场还没选策略的官司。请律师的律师费当场扣。
    Lawsuit { choice: u32 },
    /// 签约跨界连横渠道（insurance / bank / dealer4s / liquor，W6/DS-226）。
    SignChannel { channel: String },
    /// 与同城小公司合纵结盟（共享溢出订单、统一价格，W6/DS-226）。
    FormAlliance { rival_id: String },
    /// 解除与同城小公司的合纵结盟（W6/DS-226）。
    BreakAlliance { rival_id: String },
    /// 吞并收购现金流断裂的对手，接收其司机与商户合同（W6/DS-226）。
    AcquireRival { rival_id: String },
    /// 签一份服务商合同（历史线任务 11）：当场付第一笔固定费 + 保证金。
    /// 只有平台开放后（contracts.defs[].offer_from 起、对应章内）能签。
    SignContract { key: String },
    /// 终止一份服务商合同（历史线任务 11）：保证金不退。
    Terminate { key: String },
    /// 答复一张合同通知卡（历史线任务 14）：accept=true 接受规则变化，false 拒绝（解约，保证金不退）。
    /// `notice_nights` 晚没答复由夜末自动视为接受。
    AnswerNotice { accept: bool },
    /// 给万象补贴账户充值（历史线任务 19 / D8 #7）：现金进平台的账户，按单补贴从账户扣。
    /// 账户累计每满 1 万换平台服务费折扣。现金不够拒绝。
    TopUpSubsidy { amount: i64 },
    /// 倒闭后回到本章第一天的快照（历史线任务 4）。
    RestartChapter,
    /// 倒闭后接受本章提前结束：复盘卡照出，ReviewAck 时按倒闭结转（任务 5）。
    AcceptBankrupt,
    /// 确认跳年页，进入新章的白天循环（历史线任务 5）。
    AckJump,
}

/// 命令被拒绝的原因。被拒绝时状态不变。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, rename_all = "snake_case")]
pub enum CmdError {
    NotEnoughCash,
    MaxDrivers,
    UnknownUpgrade,
    AlreadyOwned,
    NoBuffOffer,
    BadBuffIndex,
    Bankrupt,
    BadPrice,
    BadTake,
    TakeLocked,
    BadRebate,
    PartnerNotSigned,
    UnknownOp,
    OpLocked,
    AdsFull,
    /// 招募广告已经排满（v46）。
    RecruitFull,
    BadDriver,
    TrainMaxed,
    NoCard,
    NoChapterDone,
    /// 没有倒闭：重来和接受倒闭只在倒闭后可用（历史线任务 4）。
    NotBankrupt,
    /// 没有待确认的跳年页（历史线任务 5）。
    NoJump,
    /// SetFocus 的 slots 多于 2 个或下标越界（≥12）。
    BadFocus,
    /// SetDispatchStrategy 的 key 不是 nearest / quality / idle / global。
    BadStrategy,
    /// SetSurgeCap 的 pct 不在可选上限里。
    BadSurgeCap,
    /// 无效的司机事件或选项（DS-208）。
    BadEvent,
    /// 没有进行中的官司，或官司选项非法（W4/DS-217）。
    BadLawsuit,
    /// 未知跨界渠道或已签约（W6/DS-226）。
    BadChannel,
    /// 对手不存在、状态不满足结盟/收购条件（W6/DS-226）。
    BadRival,
    /// 联盟/渠道合作还没解锁：万象未进城，或公司用户、司机规模没达标（v43）。
    AllianceLocked,
    /// 司管岗位还没开，不能直接雇人（DS-284）。
    ManagerPostClosed,
    /// 没有司管可辞（DS-284）。
    NoManager,
    /// 这份服务商合同现在不能签（平台没开放 / 已签过 / 已被清退），或没有这份合同可终止（历史线任务 11）。
    ContractUnavailable,
    /// 没有待答复的合同通知（历史线任务 14）。
    NoNotice,
    /// 保险方已解约，这个局买不了代驾责任险（历史线任务 18）。
    InsDropped,
}

/// 应用一条白天命令。先校验，全部通过才修改 `state`；失败时 `state` 不变。
pub fn apply_command(state: &mut State, cmd: &Command) -> Result<(), CmdError> {
    // 倒闭后只放行出路命令：重来、接受倒闭、复盘确认、章首确认、跳年确认
    if state.bankrupt
        && !matches!(
            cmd,
            Command::RestartChapter
                | Command::AcceptBankrupt
                | Command::ReviewAck
                | Command::AckChapter
                | Command::AckJump
        )
    {
        return Err(CmdError::Bankrupt);
    }
    match cmd {
        Command::Hire { senior, deposit, training } => {
            // 招人不设人数上限（v13）：只看钱够不够。MaxDrivers 错误码保留给旧客户端，不再返回。
            // 熟招固定价，不走免佣期半价（rw-spec §3）
            let cost = if *senior { cfg().economy.senior_hire_cost } else { hire_cost(state.take) };
            if state.cash < cost {
                return Err(CmdError::NotEnoughCash);
            }
            let dep = if *deposit {
                cfg().economy.hire_deposit
            } else {
                0
            };
            // 押金是司机的钱，公司代管、不能花：不进现金（审计：进现金会让「免佣期招人」每招一个净赚 ¥100）
            state.record_day_cash(crate::ledger::CashCat::HireTrain, -cost);
            let (skill, morale, base_stars) = if *senior {
                (
                    cfg().economy.senior_skill,
                    cfg().economy.senior_morale,
                    cfg().economy.senior_stars,
                )
            } else {
                (PLAIN_SKILL, PLAIN_MORALE, PLAIN_STARS)
            };
            let stars = if *training {
                (((base_stars + cfg().economy.training_stars_bonus) * 100.0).round() / 100.0).min(5.0)
            } else {
                base_stars
            };
            let mut d = new_plain_driver(state, morale);
            d.skill = skill;
            d.stars = stars;
            d.orders = if *senior { cfg().tiers.senior_init_orders() } else { 0 };
            d.deposit = dep;
            d.training = *training;
            let (id, dname) = (d.id, d.name.clone());
            state.drivers.push(d);
            crate::rules::characters::record_memory(
                state,
                &format!("driver:{id}"),
                &dname,
                "司机",
                if *training { 5 } else { 0 },
                format!("第{}天入职", state.day),
                if *senior {
                    "熟手老司机进队，看重派单公不公平。".to_string()
                } else {
                    "新进车队，正跟着老司机熟悉片区。".to_string()
                },
            );
            Ok(())
        }
        Command::BuyUpgrade { key } => {
            let cost = upgrade_cost(key).ok_or(CmdError::UnknownUpgrade)?;
            if !chapters::up_open_at_ch(state.ch, key) {
                return Err(CmdError::OpLocked);
            }
            // 司管是开岗（一次性，含第 1 名），其余是买断装备（DS-284）。
            if key == "manager" {
                if state.staff.manager_post {
                    return Err(CmdError::AlreadyOwned);
                }
                if state.cash < cost {
                    return Err(CmdError::NotEnoughCash);
                }
                state.record_day_cash(crate::ledger::CashCat::Capex, -cost);
                state.staff.manager_post = true;
                state.staff.managers = 1;
                return Ok(());
            }
            let already = match key.as_str() {
                "heat" => state.up.heat,
                "station" => state.up.station,
                "dashcam" => state.up.dashcam,
                _ => return Err(CmdError::UnknownUpgrade),
            };
            if already {
                return Err(CmdError::AlreadyOwned);
            }
            if state.cash < cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Capex, -cost);
            match key.as_str() {
                "heat" => state.up.heat = true,
                "station" => state.up.station = true,
                "dashcam" => state.up.dashcam = true,
                _ => unreachable!(),
            }
            Ok(())
        }
        Command::HireManager => {
            if !state.staff.manager_post {
                return Err(CmdError::ManagerPostClosed);
            }
            let cost = cfg().staff.manager_hire_cost;
            if state.cash < cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::HireTrain, -cost);
            state.staff.managers += 1;
            Ok(())
        }
        Command::FireManager => {
            if state.staff.managers == 0 {
                return Err(CmdError::NoManager);
            }
            // 不退招聘费；减到 0 人岗位保留，下次再雇不用重新开岗。
            state.staff.managers -= 1;
            Ok(())
        }
        Command::SetCs { n } => {
            // 增加按人扣招聘费；减少不退钱（DS-285）。
            if *n > state.staff.cs {
                let cost = i64::from(*n - state.staff.cs) * cfg().staff.cs_hire_cost;
                if state.cash < cost {
                    return Err(CmdError::NotEnoughCash);
                }
                state.record_day_cash(crate::ledger::CashCat::HireTrain, -cost);
            }
            state.staff.cs = *n;
            Ok(())
        }
        Command::PickBuff { i } => {
            let offer = state.buff_offer.as_ref().ok_or(CmdError::NoBuffOffer)?;
            let key = offer
                .get(*i as usize)
                .cloned()
                .ok_or(CmdError::BadBuffIndex)?;
            *state.buffs.entry(key).or_insert(0) += 1;
            if !state.buff_free {
                state.ms_idx += 1;
            }
            state.buff_offer = None;
            state.buff_free = false;
            roll_morning_queue(state);
            Ok(())
        }
        Command::SetFarePlan { i } => {
            if (*i as usize) >= cfg().fare.plans.len() {
                return Err(CmdError::BadPrice);
            }
            state.fare_plan = *i;
            Ok(())
        }
        Command::SetTake { i } => {
            if *i > 3 {
                return Err(CmdError::BadTake);
            }
            if *i == 0 && state.day > cfg().economy.free_days {
                return Err(CmdError::TakeLocked);
            }
            state.take = *i;
            Ok(())
        }
        Command::SetTierTake { tier, i } => {
            if *i > 3 {
                return Err(CmdError::BadTake);
            }
            if *i == 0 && state.day > cfg().economy.free_days {
                return Err(CmdError::TakeLocked);
            }
            state.tier_takes[tier.idx()] = Some(*i);
            Ok(())
        }
        Command::SetPartnerRebate { i, partner } => {
            if *i > 2 {
                return Err(CmdError::BadRebate);
            }
            let on = |k: &str| state.ops.get(k).copied().unwrap_or(false);
            match partner.as_deref() {
                Some("food") => {
                    if !on("partner_food") {
                        return Err(CmdError::PartnerNotSigned);
                    }
                    state.partner_rebate = *i;
                }
                Some("night") => {
                    if !on("partner_night") {
                        return Err(CmdError::PartnerNotSigned);
                    }
                    state.partner_rebate_night = Some(*i);
                }
                None => {
                    if !on("partner_food") && !on("partner_night") {
                        return Err(CmdError::PartnerNotSigned);
                    }
                    state.partner_rebate = *i;
                    state.partner_rebate_night = Some(*i);
                }
                Some(_) => return Err(CmdError::BadRebate),
            }
            Ok(())
        }
        Command::ToggleOp { key } => {
            let open = chapters::op_open_at_ch(state.ch, key);
            match state.ops.get(key.as_str()).copied() {
                Some(on) => {
                    if !on && !open {
                        return Err(CmdError::OpLocked);
                    }
                    state.ops.insert(key.clone(), !on);
                    Ok(())
                }
                None => {
                    if !open {
                        // 认识但没解锁的手段报「锁着」，不认识的才报未知
                        return Err(if crate::rules::ops::op_def(key).is_some() {
                            CmdError::OpLocked
                        } else {
                            CmdError::UnknownOp
                        });
                    }
                    state.ops.insert(key.clone(), true);
                    Ok(())
                }
            }
        }
        Command::Ads => {
            if state.ads_left >= 6 {
                return Err(CmdError::AdsFull);
            }
            if state.cash < cfg().economy.ads_cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Ads, -cfg().economy.ads_cost);
            state.ads_left += 3;
            Ok(())
        }
        Command::RecruitAd => {
            let r = &cfg().retention;
            if state.recruit_left + r.recruit_nights > r.recruit_max_left {
                return Err(CmdError::RecruitFull);
            }
            if state.cash < r.recruit_cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Ads, -r.recruit_cost);
            state.recruit_left += r.recruit_nights;
            Ok(())
        }
        Command::Train { driver } => {
            let d = state
                .drivers
                .iter_mut()
                .find(|d| d.id == *driver)
                .ok_or(CmdError::BadDriver)?;
            if d.stars >= 4.95 {
                return Err(CmdError::TrainMaxed);
            }
            if state.cash < 300 {
                return Err(CmdError::NotEnoughCash);
            }
            d.stars = (d.stars + 0.15).min(5.0);
            state.record_day_cash(crate::ledger::CashCat::HireTrain, -300);
            Ok(())
        }
        Command::PickCard { choice } => {
            let card = state.morning_q.first().cloned().ok_or(CmdError::NoCard)?;
            apply_card(state, &card, *choice)?;
            // 有的卡处理器在答复时会把队列里同型卡摘掉（ContractNotice 的 retain，任务 14），
            // 队首那张可能已经收走；队首还是刚选的这张才由这里收走，否则不能再摘一次
            //（否则通知卡单独在队里时 remove(0) 直接崩：DS-450 跑机器人时发现）。
            if state.morning_q.first() == Some(&card) {
                state.morning_q.remove(0);
            }
            Ok(())
        }
        Command::ReviewAck => {
            if !state.ch_done {
                return Err(CmdError::NoChapterDone);
            }
            // 章末评级只记录不拦截（历史线 D2）：先把这一章的复盘存进时间轴
            let r = chapters::review(state);
            state.reviews.push(crate::types::ReviewRecord {
                ch: r.ch,
                nights: r.nights,
                goals: r.goals,
                restarts: state.restarts,
                bankrupt: state.bankrupt,
            });
            state.restarts = 0;
            // 下一章的复盘卡要和这一章比（原型的 prevM）——必须在跳年前取，跳年会清 stat
            state.prev_m = Some(chapter_metrics_for_state(state));
            // 跳年结转（历史线任务 5）：纯函数，倒闭收场按倒闭结转
            let bankrupt = state.bankrupt;
            let report = crate::rules::jump::apply(state, state.ch, bankrupt);
            state.jump_report = Some(report);
            state.ch += 1;
            // 章节奖励：免费 BUFF 三选一（不看里程碑）
            let mut rng = day_rng(state.day);
            roll_buff_offer(state, &mut rng, true);
            // 新章的章首快照（重来用；快照里不带待确认的跳年页）
            state.snapshot_chapter_start();
            Ok(())
        }
        Command::RestartChapter => {
            if !state.bankrupt {
                return Err(CmdError::NotBankrupt);
            }
            let Some(snap) = state.chapter_start.as_deref().cloned() else {
                return Err(CmdError::NotBankrupt);
            };
            // 重来次数不能被快照回滚清掉：先取出来，恢复后再写回去（任务 4 验收）
            let restarts = state.restarts + 1;
            *state = snap;
            state.snapshot_chapter_start();
            state.restarts = restarts;
            Ok(())
        }
        Command::AcceptBankrupt => {
            if !state.bankrupt {
                return Err(CmdError::NotBankrupt);
            }
            // 自由经营没有「下一章」：只有重来和全部重开（D5）
            if (state.ch as usize) >= cfg().chapters.list.len() {
                return Err(CmdError::NotBankrupt);
            }
            state.ch_done = true; // 复盘卡照出，ReviewAck 时按倒闭结转（任务 5）
            Ok(())
        }
        Command::AckJump => {
            if state.jump_report.take().is_none() {
                return Err(CmdError::NoJump);
            }
            roll_morning_queue(state);
            Ok(())
        }
        Command::AckChapter => {
            state.ch_seen = state.ch + 1;
            roll_morning_queue(state);
            Ok(())
        }
        Command::SetFocus { slots } => {
            if slots.len() > 2 || slots.iter().any(|&s| s >= crate::night::SLOTS) {
                return Err(CmdError::BadFocus);
            }
            state.focus = slots.clone();
            Ok(())
        }
        Command::SetDispatchStrategy { key } => {
            if !crate::night::dispatch::STRATEGIES.contains(&key.as_str()) {
                return Err(CmdError::BadStrategy);
            }
            state.dispatch_strategy = key.clone();
            Ok(())
        }
        Command::SetSurgeCap { pct } => {
            let cap = f64::from(*pct) / 100.0;
            if !cfg().dispatch.surge_cap_options.iter().any(|&c| (c - cap).abs() < 1e-9) {
                return Err(CmdError::BadSurgeCap);
            }
            state.surge_cap = cap;
            Ok(())
        }
        Command::SetDriverNoRemote { driver, on } => {
            let d = state.drivers.iter_mut().find(|d| d.id == *driver).ok_or(CmdError::BadDriver)?;
            d.no_remote = *on;
            Ok(())
        }
        Command::SetShift { driver, off } => {
            let d = state
                .drivers
                .iter_mut()
                .find(|d| d.id == *driver)
                .ok_or(CmdError::BadDriver)?;
            d.shift_off = *off;
            Ok(())
        }
        Command::RecommendEbike { force } => {
            // 强制配车不开放（界面从来没有这个按钮）：服务器照单全收会变成每人 ¥600 的刷钱口子（审计）
            if *force {
                return Err(CmdError::OpLocked);
            }
            if state.drivers.is_empty() {
                return Err(CmdError::BadDriver);
            }
            if state.drivers.iter().all(|d| d.ebike) {
                return Err(CmdError::AlreadyOwned);
            }
            let base_hourly = fallback_hourly_yuan(state);
            let mut sold: i64 = 0;
            for d in &mut state.drivers {
                if d.ebike {
                    continue;
                }
                if *force {
                    d.ebike = true;
                    d.morale = (d.morale + cfg().economy.ebike_force_morale).clamp(0, 100);
                    sold += 1;
                } else {
                    if d.nights < cfg().economy.ebike_min_nights {
                        continue;
                    }
                    let hourly = if d.last_earn > 0 {
                        d.last_earn as f64 / cfg().economy.shift_hours
                    } else {
                        base_hourly * d.skill
                    };
                    let prob = ebike_buy_prob(hourly);
                    let mut rng = Rng::new(
                        state.day.wrapping_mul(0x9E37_79B9)
                            ^ d.id.wrapping_mul(0x85EB_CA6B)
                            ^ 0xEB1C_E001,
                    );
                    if rng.frac() < prob {
                        d.ebike = true;
                        sold += 1;
                    }
                }
            }
            let comm = sold * cfg().economy.ebike_comm;
            state.record_day_cash(crate::ledger::CashCat::EbikeComm, comm);
            state.ebike_comm += comm;
            Ok(())
        }
        Command::ResolveDriverEvent {
            kind,
            choice,
            driver_id,
        } => resolve_driver_event(state, kind, *choice, *driver_id),
        Command::SetInsurance { plan } => {
            if state.ins_dropped && *plan != crate::types::InsPlan::None {
                return Err(CmdError::InsDropped);
            }
            state.ins_plan = *plan;
            Ok(())
        }
        Command::Lawsuit { choice } => {
            let strategy =
                crate::rules::lawsuit::LawsuitStrategy::from_choice(*choice).ok_or(CmdError::BadLawsuit)?;
            let idx = state
                .lawsuits
                .iter()
                .position(|l| l.strategy.is_none())
                .ok_or(CmdError::BadLawsuit)?;
            let fee = strategy.fee();
            if state.cash < fee {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Lawsuit, -fee);
            let l = &mut state.lawsuits[idx];
            l.strategy = Some(strategy);
            l.paid += fee;
            // 和解：一周内结案，不拖到开庭
            if strategy == crate::rules::lawsuit::LawsuitStrategy::Settle {
                let quick = state.day + cfg().lawsuit.settle_days;
                l.verdict_day = l.verdict_day.min(quick);
            }
            Ok(())
        }
        Command::SignChannel { channel } => {
            if !crate::rules::alliance::channels_unlocked(state) {
                return Err(CmdError::AllianceLocked);
            }
            let def = crate::rules::alliance::channel_def(channel).ok_or(CmdError::BadChannel)?;
            if state.channel_partners.iter().any(|c| c == channel) {
                return Err(CmdError::BadChannel);
            }
            if state.cash < def.cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Expansion, -def.cost);
            state.channel_partners.push(channel.clone());
            state.rival_news.insert(
                0,
                format!("第{}天：【连横合作】与「{}」签约成功，{}。", state.day, def.name, def.desc),
            );
            state.rival_news.truncate(12);
            Ok(())
        }
        Command::FormAlliance { rival_id } => {
            if !crate::rules::alliance::alliance_unlocked(state) {
                return Err(CmdError::AllianceLocked);
            }
            let ri = state
                .rivals
                .iter()
                .position(|r| r.id == *rival_id)
                .ok_or(CmdError::BadRival)?;
            if state.rivals[ri].acquired || state.rivals[ri].allied {
                return Err(CmdError::BadRival);
            }
            let fee = cfg().alliance.alliance_fee;
            if state.cash < fee {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Expansion, -fee);
            let plan = state.fare_plan.min(2);
            let r = &mut state.rivals[ri];
            r.allied = true;
            r.ally.since = state.day;
            r.ally.fees += fee;
            r.fare_plan = plan;
            r.price_cut_days = 0;
            r.squat_zones.clear();
            let rname = r.name.clone();
            state.rival_news.insert(
                0,
                format!(
                    "第{}天：【合纵结盟】与「{rname}」达成同盟：共享溢出订单、统一价格不打价格战。",
                    state.day
                ),
            );
            state.rival_news.truncate(12);
            let boss = crate::rules::characters::rival_boss_name(rival_id);
            crate::rules::characters::record_memory(
                state,
                &format!("rival:{rival_id}"),
                &format!("{boss}（{rname}）"),
                "对手老板",
                25,
                format!("第{}天合纵结盟", state.day),
                "「咱们把价格稳住、溢出单互相兜着，别让大平台看笑话。」",
            );
            Ok(())
        }
        Command::BreakAlliance { rival_id } => {
            let ri = state
                .rivals
                .iter()
                .position(|r| r.id == *rival_id)
                .ok_or(CmdError::BadRival)?;
            if state.rivals[ri].acquired || !state.rivals[ri].allied {
                return Err(CmdError::BadRival);
            }
            state.rivals[ri].allied = false;
            let rname = state.rivals[ri].name.clone();
            let boss = crate::rules::characters::rival_boss_name(rival_id);
            crate::rules::characters::record_memory(
                state,
                &format!("rival:{rival_id}"),
                &format!("{boss}（{rname}）"),
                "对手老板",
                -30,
                format!("第{}天解除同盟", state.day),
                "「既然拆伙了，往后各凭本事抢单。」",
            );
            Ok(())
        }
        Command::AcquireRival { rival_id } => {
            if !crate::rules::alliance::alliance_unlocked(state) {
                return Err(CmdError::AllianceLocked);
            }
            let ri = state
                .rivals
                .iter()
                .position(|r| r.id == *rival_id)
                .ok_or(CmdError::BadRival)?;
            if state.rivals[ri].acquired
                || state.rivals[ri].cash > cfg().alliance.acquire_cash_threshold
            {
                return Err(CmdError::BadRival);
            }
            let cost = crate::rules::alliance::acquire_cost(&state.rivals[ri]);
            if state.cash < cost {
                return Err(CmdError::NotEnoughCash);
            }
            state.record_day_cash(crate::ledger::CashCat::Expansion, -cost);
            let rname = state.rivals[ri].name.clone();
            let recv_drivers = state.rivals[ri].drivers;
            let recv_zones = state.rivals[ri].signed_zones.clone();
            let recv_share = state.rivals[ri].share;

            // 接收对方司机（士气从 ACQUIRED_DRIVER_MORALE 起步，需磨合）
            for _ in 0..recv_drivers {
                let id = state.drivers.iter().map(|d| d.id).max().unwrap_or(0) + 1;
                let used: Vec<&str> = state.drivers.iter().map(|d| d.name.as_str()).collect();
                let name = crate::rules::constants::DRIVER_NAMES
                    .iter()
                    .find(|n| !used.contains(n))
                    .map(|n| (*n).to_string())
                    .unwrap_or_else(|| format!("司机{id}"));
                let mut rng = simcore::rng::Rng::new(state.day ^ id.wrapping_mul(0x9E37_79B9));
                let skill = 0.85 + rng.frac() * 0.25;
                let stars = 4.3 + rng.frac() * 0.4;
                state.drivers.push(Driver {
                    id,
                    name,
                    skill,
                    morale: cfg().alliance.acquired_driver_morale,
                    stars,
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
                    temper: crate::rules::characters::temper_for_driver(id),
                    income_ema: 0.0,
                    idle_ema: 0.0,
                    screened: false,
                });
            }

            // 接收对方商户合同
            for zk in &recv_zones {
                if zk == "food" {
                    state.ops.insert("partner_food".into(), true);
                } else if zk == "night" {
                    state.ops.insert("partner_night".into(), true);
                } else if zk == "cbd" {
                    state.ops.insert("enterprise".into(), true);
                }
                state.acquired_zones.push(zk.clone());
            }

            let r = &mut state.rivals[ri];
            r.acquired = true;
            r.allied = false;
            r.drivers = 0;
            r.signed_zones.clear();
            r.squat_zones.clear();
            r.share = 0.0;
            state.player_share = (state.player_share + recv_share).min(1.0);

            // 吞并后在场对手减少，排定新对手进城（DS-296）
            let active_count = state.rivals.iter().filter(|r| !r.acquired && !r.retired).count();
            if active_count < cfg().rivals.independent_rivals_range[1] && state.next_entrant_day.is_none() {
                let gap_days = if active_count < cfg().rivals.independent_rivals_range[0] { 21 } else { 42 };
                state.next_entrant_day = Some(state.day + gap_days);
            }

            state.rival_news.insert(
                0,
                format!(
                    "第{}天：【重磅收购】我司吞并「{rname}」，接收 {} 名司机与 {} 项商户合同（司机士气尚需磨合）。",
                    state.day,
                    recv_drivers,
                    recv_zones.len()
                ),
            );
            state.rival_news.truncate(12);
            let boss = crate::rules::characters::rival_boss_name(rival_id);
            crate::rules::characters::record_memory(
                state,
                &format!("rival:{rival_id}"),
                &format!("{boss}（{rname}）"),
                "对手老板",
                25,
                format!("第{}天合纵结盟", state.day),
                "「咱们把价格稳住、溢出单互相兜着，别让大平台看笑话。」",
            );
            Ok(())
        }
        Command::SignContract { key } => crate::rules::contract::sign(state, key),
        Command::Terminate { key } => crate::rules::contract::terminate(state, key),
        Command::AnswerNotice { accept } => crate::rules::contract::answer_notice(state, *accept),
        Command::TopUpSubsidy { amount } => crate::rules::contract::topup_subsidy(state, *amount),
    }
}

fn find_driver_idx(state: &State, driver_id: Option<u32>) -> Result<usize, CmdError> {
    let id = driver_id.ok_or(CmdError::BadDriver)?;
    state
        .drivers
        .iter()
        .position(|d| d.id == id)
        .ok_or(CmdError::BadDriver)
}

/// 客户端 poach 对话在没有极度不满的目标时，逢 day % 6 == 0 挑「星级、单数最高」的
/// 司机当目标（driverEvents.ts 的排序取第一名，同分取数组靠前的）。服务端同款挑选，
/// 用来核对提交的目标是不是对话框里那一位（DS-250）。
fn is_periodic_poach_target(state: &State, idx: usize) -> bool {
    if !(state.day >= 5 && state.day.is_multiple_of(6)) {
        return false;
    }
    let me = &state.drivers[idx];
    // 排头 = 全场 (stars, orders) 最高；同分取数组靠前的那位（JS 稳定排序取 [0] 的行为）
    let better_exists = state
        .drivers
        .iter()
        .any(|d| d.stars > me.stars || (d.stars == me.stars && d.orders > me.orders));
    let earlier_tie = state.drivers[..idx]
        .iter()
        .any(|d| d.stars == me.stars && d.orders == me.orders);
    !better_exists && !earlier_tie
}

fn resolve_driver_event(
    state: &mut State,
    kind: &str,
    choice: u32,
    driver_id: Option<u32>,
) -> Result<(), CmdError> {
    // 每种事件一天只处理一次（DS-250：白天对话框 id 本来就按天去重，服务端同样拦一道）
    if state
        .driver_events_day
        .get(kind)
        .is_some_and(|&d| d == state.day)
    {
        return Err(CmdError::BadEvent);
    }
    // 只接受当前状态里真实存在的事件（DS-250）：条件与 client driverEvents.ts 的弹窗条件一一对应
    let r = match kind {
        "praise" => {
            let pending = state.pending_praise_driver.ok_or(CmdError::BadEvent)?;
            if let Some(id) = driver_id {
                if id != pending {
                    return Err(CmdError::BadEvent);
                }
            }
            let idx = find_driver_idx(state, Some(pending))?;
            let did = state.drivers[idx].id;
            let dname = state.drivers[idx].name.clone();
            match choice {
                0 => {
                    for (i, d) in state.drivers.iter_mut().enumerate() {
                        let delta = if i == idx { 8 } else { -2 };
                        d.morale = (d.morale + delta).clamp(0, 100);
                    }
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        10,
                        format!("第{}天全员通报表扬", state.day),
                        "「老板在群里点名夸我了，跑起单来更有面儿。」",
                    );
                }
                1 => {
                    if state.cash < 50 {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Events, -50);
                    state.drivers[idx].morale = (state.drivers[idx].morale + 15).clamp(0, 100);
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        18,
                        format!("第{}天发¥50表扬奖金", state.day),
                        "「老板实在，真金白银发了 ¥50 奖金！」",
                    );
                }
                _ => return Err(CmdError::BadEvent),
            }
            crate::rules::characters::record_memory(
                state,
                "zhou",
                crate::rules::characters::DISPATCHER_NAME,
                "调度员",
                2,
                format!("第{}天表扬{dname}", state.day),
                format!("「{dname}干劲明显足了，我继续盯着客诉和好评。」"),
            );
            state.pending_praise_driver = None;
            Ok(())
        }
        "complain_streak" => {
            let idx = find_driver_idx(state, driver_id)?;
            // 只有真的在抱怨的司机才有这个对话（低单量连续或轻度不满，与客户端一致）
            let d = &state.drivers[idx];
            if !(d.low_order_streak >= 3 || d.discontent == 1) {
                return Err(CmdError::BadEvent);
            }
            let did = state.drivers[idx].id;
            let dname = state.drivers[idx].name.clone();
            match choice {
                0 => {
                    if state.cash < 50 {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Events, -50);
                    let d = &mut state.drivers[idx];
                    d.morale = (d.morale + 12).clamp(0, 100);
                    d.discontent = 0;
                    d.low_order_streak = 0;
                    d.unresolved_nights = 0;
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        12,
                        format!("第{}天补¥50单量津贴", state.day),
                        "「老板没亏待兄弟，低谷期还贴了 ¥50。」",
                    );
                }
                1 => {
                    let d = &mut state.drivers[idx];
                    d.morale = (d.morale - 4).clamp(0, 100);
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        -8,
                        format!("第{}天被画饼拖延", state.day),
                        "「嘴上说多派单，手头还是空的。」",
                    );
                }
                _ => return Err(CmdError::BadEvent),
            }
            Ok(())
        }
        "strike" => {
            // 只有超过一半司机不满（「司机群炸了」）才有罢工对话
            if !state.is_strike_risk() {
                return Err(CmdError::BadEvent);
            }
            match choice {
            // 谈（让步）：全员士气上升、平息不满，但养成让步习惯
            0 => {
                let cost = 50 * (state.drivers.len() as i64).min(6);
                if state.cash < cost {
                    return Err(CmdError::NotEnoughCash);
                }
                state.record_day_cash(crate::ledger::CashCat::Events, -cost);
                for d in &mut state.drivers {
                    d.morale = (d.morale + 15).clamp(0, 100);
                    d.discontent = 0;
                    d.unresolved_nights = 0;
                }
                state.strike_days = 0;
                state.concession_habit += 1;
                crate::rules::characters::record_memory(
                    state,
                    "zhou",
                    crate::rules::characters::DISPATCHER_NAME,
                    "调度员",
                    3,
                    format!("第{}天让步平息停工", state.day),
                    "「大家情绪稳下来了，不过往后可能会更习惯要补贴。」",
                );
                Ok(())
            }
            // 硬（开除带头、扣押金、停工一晚）：口碑受损、招人变难
            1 => {
                if state.drivers.is_empty() {
                    return Err(CmdError::BadDriver);
                }
                let leader_idx = state
                    .drivers
                    .iter()
                    .position(|d| d.is_discontent())
                    .unwrap_or(0);
                let leader = state.drivers.remove(leader_idx);
                let leader_name = leader.name.clone();
                crate::rules::characters::record_departed_driver(
                    state,
                    &leader,
                    crate::rules::characters::DepartureReason::Fired,
                );
                for d in &mut state.drivers {
                    d.morale = (d.morale - 12).clamp(0, 100);
                }
                state.hardline_rep += 1;
                state.strike_days = 1;
                crate::rules::characters::record_memory(
                    state,
                    "zhou",
                    crate::rules::characters::DISPATCHER_NAME,
                    "调度员",
                    -5,
                    format!("第{}天开除{leader_name}", state.day),
                    format!("「{leader_name}临走前放狠话要去对手家，队里气氛有点紧。」"),
                );
                Ok(())
            }
            // 分化（给老手加钱稳住局面）：老手士气升且平息，普通司机士气略降，不停工
            2 => {
                if state.drivers.is_empty() {
                    return Err(CmdError::BadDriver);
                }
                if state.cash < 80 {
                    return Err(CmdError::NotEnoughCash);
                }
                state.record_day_cash(crate::ledger::CashCat::Events, -80);
                let vet_idx = state
                    .drivers
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, d)| (d.orders, (d.stars * 100.0) as i64))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                for (i, d) in state.drivers.iter_mut().enumerate() {
                    if i == vet_idx {
                        d.morale = (d.morale + 12).clamp(0, 100);
                        d.discontent = 0;
                        d.unresolved_nights = 0;
                    } else {
                        d.morale = (d.morale - 8).clamp(0, 100);
                    }
                }
                state.strike_days = 0;
                Ok(())
            }
            _ => Err(CmdError::BadEvent),
        }
        },
        "poach_high" => {
            let idx = find_driver_idx(state, driver_id)?;
            // 被挖角对话只有两类真实目标：极度不满（discontent >= 2）的司机，
            // 或逢 day%6==0 的 periodic 挖角里排头的那位（与客户端同款挑选）
            if !(state.drivers[idx].discontent >= 2 || is_periodic_poach_target(state, idx)) {
                return Err(CmdError::BadEvent);
            }
            let did = state.drivers[idx].id;
            let dname = state.drivers[idx].name.clone();
            match choice {
                0 => {
                    if state.cash < 200 {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Retain, -200);
                    let d = &mut state.drivers[idx];
                    d.morale = (d.morale + 18).clamp(0, 100);
                    d.discontent = 0;
                    d.unresolved_nights = 0;
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        15,
                        format!("第{}天加钱¥200留人", state.day),
                        "「老板肯出钱留我，这人情我记着。」",
                    );
                }
                1 => {
                    if state.cash < 100 {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Retain, -100);
                    let d = &mut state.drivers[idx];
                    d.ebike = true;
                    d.morale = (d.morale + 12).clamp(0, 100);
                    d.discontent = 0;
                    d.unresolved_nights = 0;
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        12,
                        format!("第{}天配车留人", state.day),
                        "「给配了电车，接单快了不少，留下来好好干。」",
                    );
                }
                2 => {
                    let dep = state.drivers.remove(idx);
                    crate::rules::characters::record_departed_driver(
                        state,
                        &dep,
                        crate::rules::characters::DepartureReason::Poached,
                    );
                }
                _ => return Err(CmdError::BadEvent),
            }
            Ok(())
        }
        "mentor" => {
            // 老带新：逢 day%5==2，且队里同时有老手（>=22 单）和新人（<10 单）
            if state.day % 5 != 2
                || !state.drivers.iter().any(|d| d.orders >= 22)
                || !state.drivers.iter().any(|d| d.orders < 10)
            {
                return Err(CmdError::BadEvent);
            }
            match choice {
            0 => {
                if state.cash < 60 {
                    return Err(CmdError::NotEnoughCash);
                }
                let rookie_idx = state
                    .drivers
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, d)| d.orders)
                    .map(|(i, _)| i);
                let mentor_idx = state
                    .drivers
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, d)| d.orders)
                    .map(|(i, _)| i);
                if let (Some(ri), Some(mi)) = (rookie_idx, mentor_idx) {
                    if ri == mi {
                        return Err(CmdError::BadDriver);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Events, -60);
                    state.drivers[ri].stars = (state.drivers[ri].stars + 0.08).min(5.0);
                    state.drivers[mi].morale = (state.drivers[mi].morale + 5).clamp(0, 100);
                    Ok(())
                } else {
                    Err(CmdError::BadDriver)
                }
            }
            1 => Ok(()),
            _ => Err(CmdError::BadEvent),
        }
        },
        "driver_leave" => {
            let idx = find_driver_idx(state, driver_id)?;
            // 请假对话：day%4==3、至少 3 人、请的是当天轮到的那位且还没在休息
            if state.drivers.len() < 3
                || state.day % 4 != 3
                || idx != ((state.day - 1) % state.drivers.len() as u32) as usize
                || state.drivers[idx].shift_off
            {
                return Err(CmdError::BadEvent);
            }
            let did = state.drivers[idx].id;
            let dname = state.drivers[idx].name.clone();
            match choice {
                0 => {
                    let d = &mut state.drivers[idx];
                    d.shift_off = true;
                    d.morale = (d.morale + 6).clamp(0, 100);
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        8,
                        format!("第{}天准假轮休", state.day),
                        "「家里事紧，老板二话不说准了假，记在心里。」",
                    );
                }
                1 => {
                    let d = &mut state.drivers[idx];
                    d.morale = (d.morale - 10).clamp(0, 100);
                    crate::rules::characters::record_memory(
                        state,
                        &format!("driver:{did}"),
                        &dname,
                        "司机",
                        -10,
                        format!("第{}天请假被拒", state.day),
                        "「家里有事也不放行，心里有点凉。」",
                    );
                }
                _ => return Err(CmdError::BadEvent),
            }
            Ok(())
        }
        _ => Err(CmdError::BadEvent),
    };
    if r.is_ok() {
        state.driver_events_day.insert(kind.to_string(), state.day);
    }
    r
}

/// 抽一轮 BUFF 三选一。`free` = 章节奖励，不看里程碑。
pub fn roll_buff_offer(state: &mut State, rng: &mut Rng, free: bool) {
    if state.buff_offer.is_some() {
        return;
    }
    if !free && state.earned < milestone_at(state.ms_idx) {
        return;
    }
    let pool: Vec<String> = crate::rules::buffs::BUFFS
        .iter()
        .map(|(k, _)| (*k).to_string())
        .filter(|k| {
            state.buffs.get(k.as_str()).copied().unwrap_or(0) < cfg().economy.buff_max
        })
        .collect();
    if pool.is_empty() {
        if !free {
            state.ms_idx += 1;
        }
        return;
    }
    let mut pool = pool;
    let mut offer: Vec<String> = Vec::new();
    while offer.len() < 3 && !pool.is_empty() {
        let j = rng.js_below(pool.len() as u32) as usize;
        offer.push(pool.remove(j));
    }
    state.buff_offer = Some(offer);
    state.buff_free = free;
}

/// 白天用的随机源：只由天数派生，和夜里的种子互不影响。
fn day_rng(day: u32) -> Rng {
    Rng::new(day.wrapping_mul(0x9E37_79B9).wrapping_add(0xC0FF_EE01))
}

/// 晨间卡队列。复盘卡 / BUFF 三选一 / 章节开场优先，队列空了才补卡。
pub fn roll_morning_queue(state: &mut State) {
    // 跳年页没确认前不发晨间卡（历史线任务 5）
    if state.jump_report.is_some() {
        return;
    }
    if !state.morning_q.is_empty() || state.ch_done || state.buff_offer.is_some() {
        return;
    }
    if state.ch_seen <= state.ch {
        return; // 先看章节开场（ch_seen = 已看过开场白的章数）
    }
    if !state.opened {
        state.opened = true;
        state.morning_q.push(MorningCard::Opening);
        return;
    }
    let mut rng = day_rng(state.day);
    let mut q: Vec<MorningCard> = Vec::new();
    // 第 2 章的「三条路」（历史线任务 15）：进了第 2 章就挂出来，直到三个选项都定过或选了「都不选」
    let fork_all_taken = state.own_app && (state.fork_done & 0b0110) == 0b0110;
    if state.ch == 1 && state.fork_done & 0b1000 == 0 && !fork_all_taken {
        q.push(MorningCard::Chapter2Fork);
    }
    let n_cards = if state.day.is_multiple_of(3) { 2 } else { 1 };
    let mut pool: Vec<u32> = (0..CARDS.len() as u32)
        .filter(|&i| card_offerable(state, i))
        .collect();
    for _ in 0..n_cards {
        if pool.is_empty() {
            break;
        }
        let j = rng.js_below(pool.len() as u32) as usize;
        q.push(MorningCard::Pool { i: pool.remove(j) });
    }
    state.morning_q = q;
}

/// 卡池里的第 i 张今天会不会被抽到（原型 CARDS 的过滤条件）。
fn card_offerable(state: &State, i: u32) -> bool {
    let c = &CARDS[i as usize];
    if let Some(op) = c.op {
        // W7：按章解锁，再按本章教学节奏推荐（历史线任务 1：suggest_after）
        return chapters::op_open_at_ch(state.ch, op)
            && chapters::suggest_ready(state, op)
            && !state.ops.get(op).copied().unwrap_or(false);
    }
    match c.k {
        Some("complainTake") => state.take >= 2,
        Some("media") => state.ch >= 2, // 第 3 章起（media 的 min_ch 语义，历史线任务 1）
        Some("license") => false, // 第 4 章起才有（DS-43）
        _ => false,
    }
}

/// 应用一张晨间卡。choice 0 = 左边的选项。
pub fn apply_card(state: &mut State, card: &MorningCard, choice: u32) -> Result<(), CmdError> {
    match card {
        MorningCard::Opening => {
            // 免佣 / 正常 15% 抽成
            state.take = if choice == 0 { 0 } else { 2 };
            Ok(())
        }
        MorningCard::Pool { i } => {
            let c = &CARDS[*i as usize];
            if let Some(op) = c.op {
                if choice == 0 {
                    state.ops.insert(op.to_string(), true);
                }
                return Ok(());
            }
            match c.k {
                Some("complainTake") => {
                    if choice == 0 {
                        state.take = state.take.saturating_sub(1).max(1);
                    } else {
                        for d in state.drivers.iter_mut() {
                            d.morale = (d.morale - 12).clamp(0, 100);
                        }
                    }
                    Ok(())
                }
                Some("media") => {
                    if choice == 0 {
                        state.users += 60;
                        // 原型 rate(5, .03)
                        let r = state.rating as f64 / 10.0;
                        let r2 = ((r + (5.0 - r) * 0.03).clamp(1.0, 5.0) * 10.0).round() as i64;
                        state.rating = r2;
                    }
                    Ok(())
                }
                _ => Ok(()), // 其余卡片（license / 对手事件卡）第 4 章起才会出现
            }
        }
        MorningCard::PriceWar { rival_id, .. } => {
            match choice {
                0 => {
                    // 跟降：车费打折，散客不掉
                    state.price_war_strategy = Some(0);
                }
                1 => {
                    // 不跟，拼服务（默认）：口碑 >= 4.6 商圈 0.94，其余 0.88
                    state.price_war_strategy = Some(1);
                }
                2 => {
                    // 补贴老客：会员/召回客人不掉单，每单补贴 loyal_sub。未开会员且未开召回时不可选
                    let has_member = state.ops.get("member").copied().unwrap_or(false);
                    let has_recall = state.ops.get("recall").copied().unwrap_or(false);
                    if !has_member && !has_recall {
                        return Err(CmdError::OpLocked);
                    }
                    state.price_war_strategy = Some(2);
                }
                _ => return Err(CmdError::BadStrategy),
            }
            state.price_war_rival_id = Some(rival_id.clone());
            Ok(())
        }
        MorningCard::PoachWave {
            rival_id,
            targets,
            ..
        } => {
            let c = &crate::config::cfg().rivals;
            match choice {
                0 => {
                    // 加留人奖：每人 retain_bonus（300元），全留，士气 +5
                    let cost = targets.len() as i64 * c.retain_bonus;
                    if state.cash < cost {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Retain, -cost);
                    for &tid in targets {
                        if let Some(d) = state.drivers.iter_mut().find(|d| d.id == tid) {
                            d.morale = (d.morale + 5).min(100);
                        }
                    }
                }
                1 => {
                    // 只留王牌：花 retain_bonus（300元）留星级最高的 1 人，其余按概率走
                    let cost = c.retain_bonus;
                    if state.cash < cost {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Retain, -cost);

                    let ace_id = targets
                        .iter()
                        .filter_map(|&tid| state.drivers.iter().find(|d| d.id == tid))
                        .max_by(|a, b| {
                            a.stars
                                .partial_cmp(&b.stars)
                                .unwrap_or(std::cmp::Ordering::Equal)
                                .then_with(|| a.orders.cmp(&b.orders))
                                .then_with(|| a.last_earn.cmp(&b.last_earn))
                        })
                        .map(|d| d.id);

                    if let Some(aid) = ace_id {
                        if let Some(d) = state.drivers.iter_mut().find(|d| d.id == aid) {
                            d.morale = (d.morale + 5).min(100);
                        }
                    }

                    let other_ids: Vec<u32> = targets
                        .iter()
                        .copied()
                        .filter(|&tid| Some(tid) != ace_id)
                        .collect();

                    apply_poach_departures(state, rival_id, &other_ids);
                }
                2 => {
                    // 不留（默认）：每人按概率走
                    apply_poach_departures(state, rival_id, targets);
                }
                _ => return Err(CmdError::BadStrategy),
            }
            Ok(())
        }
        MorningCard::PlatformWar { .. } => {
            match choice {
                0 => {
                    // 跟着烧：每单烧 burn_per_order 对贴，叛逃率减半
                    state.platform_strategy = Some(0);
                }
                1 => {
                    // 守大客户（默认）：护城河用户和单不受影响，签约商户返佣升一档
                    state.platform_strategy = Some(1);
                    state.partner_rebate = (state.partner_rebate + 1).min(2);
                    if let Some(rn) = state.partner_rebate_night.as_mut() {
                        *rn = (*rn + 1).min(2);
                    }
                }
                // 「接入平台」选项已删（D7：聚合入口随服务商合同重做，任务 11）
                2 => {
                    // 合纵抱团：需有活跃盟友，叛逃率 -1/3，散客少掉 1/3，背叛概率 ally_betray_mult 翻倍
                    let has_ally = state.rivals.iter().any(|r| r.allied && !r.acquired);
                    if !has_ally {
                        return Err(CmdError::OpLocked);
                    }
                    state.platform_strategy = Some(3);
                }
                _ => return Err(CmdError::BadStrategy),
            }
            Ok(())
        }
        MorningCard::Chapter2Fork => {
            // 第 2 章「三条路」（历史线任务 15）：三选一，可以多选；选过的不能再选，「都不选」收卡
            let f = &cfg().chapter_events.fork;
            match choice {
                0 => {
                    // 自己做 App：付 app_cost，market_walkin_mult 回补一部分
                    if state.own_app {
                        return Err(CmdError::AlreadyOwned);
                    }
                    if state.cash < f.app_cost {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Events, -f.app_cost);
                    state.own_app = true;
                    state.fork_done |= 0b0001;
                }
                1 => {
                    // 接共享订单：免结盟费送一个同城盟友（取第一个还能结盟的对手，确定性）
                    if state.fork_done & 0b0010 != 0 {
                        return Err(CmdError::AlreadyOwned);
                    }
                    let ri = state
                        .rivals
                        .iter()
                        .position(|r| !r.allied && !r.acquired && !r.retired)
                        .ok_or(CmdError::BadRival)?;
                    let plan = state.fare_plan.min(2);
                    let r = &mut state.rivals[ri];
                    r.allied = true;
                    r.ally.since = state.day;
                    r.fare_plan = plan;
                    r.price_cut_days = 0;
                    r.squat_zones.clear();
                    let rname = r.name.clone();
                    let rid = r.id.clone();
                    state.rival_news.insert(
                        0,
                        format!(
                            "第{}天：【合纵结盟】与「{rname}」达成同盟：共享溢出订单、统一价格不打价格战。",
                            state.day
                        ),
                    );
                    state.rival_news.truncate(12);
                    let boss = crate::rules::characters::rival_boss_name(&rid);
                    crate::rules::characters::record_memory(
                        state,
                        &format!("rival:{rid}"),
                        &format!("{boss}（{rname}）"),
                        "对手老板",
                        25,
                        format!("第{}天合纵结盟", state.day),
                        "「咱们把价格稳住、溢出单互相兜着，别让大平台看笑话。」",
                    );
                    state.fork_done |= 0b0010;
                }
                2 => {
                    // 守住商户和老客：餐饮街、酒吧街一起签下来（免首次签约，按单返佣照旧）
                    if state.fork_done & 0b0100 != 0 {
                        return Err(CmdError::AlreadyOwned);
                    }
                    state.ops.insert("partner_food".into(), true);
                    state.ops.insert("partner_night".into(), true);
                    state.fork_done |= 0b0100;
                }
                3 => {
                    // 都不选：这张卡以后不再出
                    state.fork_done |= 0b1000;
                }
                _ => return Err(CmdError::BadEvent),
            }
            // 还有没定夺的选项就把卡放回队尾，可以接着选（PickCard 会先弹掉队首这张）
            let all_taken = state.own_app && (state.fork_done & 0b0110) == 0b0110;
            if choice != 3 && !all_taken {
                state.morning_q.push(MorningCard::Chapter2Fork);
            }
            Ok(())
        }
        MorningCard::ContractScore { .. } => {
            // 月度考核结果卡只读（历史线任务 13）：确认即收卡
            let _ = choice;
            Ok(())
        }
        MorningCard::ContractNotice { .. } => {
            // 规则通知卡（历史线任务 14）：choice 0 接受 / 1 拒绝（解约，保证金不退）
            crate::rules::contract::answer_notice(state, choice == 0)
        }
        MorningCard::Condolence => {
            // 全城事故慰问拍板卡（历史线任务 18）：0 慰问金 / 1 按平台流程 / 2 全员加意外险
            let f = &cfg().chapter_events.fatal;
            match choice {
                0 => {
                    // 给家属慰问金：公司出钱，全员士气涨，口碑不动
                    if state.cash < f.condolence_amount {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::Events, -f.condolence_amount);
                    for d in &mut state.drivers {
                        d.morale = (d.morale + f.morale_gain).clamp(0, 100);
                    }
                }
                1 => {
                    // 按平台保险流程走：公司不出钱，全员士气跌，口碑和 paper_mentions 不动
                    for d in &mut state.drivers {
                        d.morale = (d.morale - f.morale_loss).clamp(0, 100);
                    }
                }
                2 => {
                    // 给全体司机加意外险：一份一个月的按人包月，当场付，包月计划生效
                    if state.ins_dropped {
                        return Err(CmdError::InsDropped);
                    }
                    let premium = cfg().insurance.monthly_per_head * state.drivers.len() as i64;
                    if state.cash < premium {
                        return Err(CmdError::NotEnoughCash);
                    }
                    state.record_day_cash(crate::ledger::CashCat::InsPremium, -premium);
                    state.ins_premium_month += premium;
                    state.ins_plan = crate::types::InsPlan::MonthlyPerHead;
                }
                _ => return Err(CmdError::BadEvent),
            }
            Ok(())
        }
        MorningCard::DelistNotice => {
            // 平台单方下线通知卡（历史线任务 19）：0 花钱协商 / 1 接受。
            // 协商用 day_rng 派生的确定性随机数，不进夜间随机流。
            let mut rng = day_rng(state.day);
            crate::rules::contract::answer_delist(state, choice == 0, &mut rng)
        }
    }
}

fn apply_poach_departures(state: &mut State, rival_id: &str, target_ids: &[u32]) {
    for &tid in target_ids {
        if let Some(pos) = state.drivers.iter().position(|d| d.id == tid) {
            let p = crate::rules::rivals::calc_poach_leave_prob(state, &state.drivers[pos]);
            let mut rng = Rng::new(
                state.day.wrapping_mul(0x9E37_79B9) ^ tid.wrapping_mul(0x85EB_CA6B) ^ 0xC0FF_EE01,
            );
            if rng.frac() < p {
                let departed = state.drivers.remove(pos);
                if let Some(r) = state.rivals.iter_mut().find(|r| r.id == rival_id) {
                    r.drivers += 1;
                    r.rating = (r.rating + 1).min(50);
                }
                crate::rules::characters::record_departed_driver(
                    state,
                    &departed,
                    crate::rules::characters::DepartureReason::Poached,
                );
                if let Some(last) = state.departed_drivers.last_mut() {
                    last.rival_id = Some(rival_id.to_string());
                    last.joined_rival_day = Some(state.day);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::new_state;

    #[test]
    fn hire_without_cash_returns_not_enough_cash() {
        let mut s = new_state();
        s.cash = hire_cost(s.take) - 1;
        let before = s.clone();
        assert_eq!(
            apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }),
            Err(CmdError::NotEnoughCash)
        );
        assert_eq!(s, before, "state must be unchanged on error");
    }

    #[test]
    fn senior_hire_costs_flat_price_even_during_free_take() {
        let mut s = new_state();
        s.take = 0; // 免佣期：普招 ¥200，熟招仍 ¥1,500
        s.cash = 1_500;
        apply_command(&mut s, &Command::Hire { senior: true, deposit: false, training: false }).unwrap();
        assert_eq!(s.cash, 0);
        let d = s.drivers.last().unwrap();
        assert!((d.stars - 4.85).abs() < 1e-9);
        assert!((d.skill - 1.05).abs() < 1e-9);
        assert_eq!(d.morale, 75);
        // 普招走免佣半价：现金 0 时招不了（反向断言）
        assert_eq!(
            apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }),
            Err(CmdError::NotEnoughCash)
        );
    }

    #[test]
    fn senior_hire_without_cash_is_rejected() {
        let mut s = new_state();
        s.cash = 1_499;
        let before = s.clone();
        assert_eq!(
            apply_command(&mut s, &Command::Hire { senior: true, deposit: false, training: false }),
            Err(CmdError::NotEnoughCash)
        );
        assert_eq!(s, before);
        s.cash = 600;
        assert_eq!(
            apply_command(&mut s, &Command::Hire { senior: true, deposit: false, training: false }),
            Err(CmdError::NotEnoughCash),
            "¥600 够普招不够熟招"
        );
    }

    #[test]
    fn plain_hire_attributes_and_free_take_discount() {
        let mut s = new_state();
        s.take = 0;
        s.cash = 10_000;
        apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
        assert_eq!(s.cash, 10_000 - 200, "免佣期普招半价");
        let d = s.drivers.last().unwrap();
        assert!((d.stars - 4.7).abs() < 1e-9);
        assert_eq!(d.skill, 1.0);
        assert_eq!(d.morale, 70);
        s.take = 2;
        apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
        assert_eq!(s.cash, 10_000 - 200 - 600);
    }

    #[test]
    fn hire_has_no_driver_cap() {
        let mut s = new_state();
        s.cash = 1_000_000;
        for _ in 0..30 {
            apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
        }
        assert!(s.drivers.len() > cfg().economy.max_drivers);
        // 名字用完后叫「司机N」，id 不重复
        let mut ids: Vec<u32> = s.drivers.iter().map(|d| d.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), s.drivers.len());
        assert!(s.drivers.iter().any(|d| d.name.starts_with("司机")));
    }

    #[test]
    fn set_shift_toggles_rest_and_rejects_unknown_driver() {
        let mut s = new_state();
        let id = s.drivers[1].id;
        apply_command(&mut s, &Command::SetShift { driver: id, off: true }).unwrap();
        assert!(s.drivers[1].shift_off);
        // 再点一次取消
        apply_command(&mut s, &Command::SetShift { driver: id, off: false }).unwrap();
        assert!(!s.drivers[1].shift_off);
        // 非法参数：不存在的司机
        assert_eq!(
            apply_command(&mut s, &Command::SetShift { driver: 999, off: true }),
            Err(CmdError::BadDriver)
        );
    }

    #[test]
    fn hire_json_without_senior_field_is_backward_compatible() {
        let h: Command = serde_json::from_str(r#"{"type":"hire"}"#).unwrap();
        assert_eq!(h, Command::Hire { senior: false, deposit: false, training: false });
        let s: Command = serde_json::from_str(r#"{"type":"hire","senior":true}"#).unwrap();
        assert_eq!(s, Command::Hire { senior: true, deposit: false, training: false });
    }

    #[test]
    fn buy_upgrade_without_cash_returns_not_enough_cash() {
        let mut s = new_state();
        s.ch = 1;
        s.cash = 100;
        assert_eq!(
            apply_command(&mut s, &Command::BuyUpgrade { key: "heat".into() }),
            Err(CmdError::NotEnoughCash)
        );
        assert!(!s.up.heat);
    }

    #[test]
    fn removed_upgrades_are_no_longer_for_sale() {
        // 自动派单改版：auto/center 不再是商品；DS-170：ebike 不再是公司升级。
        let mut s = new_state();
        s.cash = 100_000;
        for key in ["auto", "center", "ebike"] {
            assert_eq!(
                apply_command(&mut s, &Command::BuyUpgrade { key: key.into() }),
                Err(CmdError::UnknownUpgrade)
            );
        }
    }

    #[test]
    fn buy_dashcam_costs_800_and_enables_it() {
        // W3 行车记录仪：买一次扣 ¥800，重复买/钱不够都拒绝
        let mut s = new_state();
        apply_command(&mut s, &Command::BuyUpgrade { key: "dashcam".into() }).unwrap();
        assert!(s.up.dashcam);
        assert_eq!(s.cash, 3000 - 800);
        assert_eq!(
            apply_command(&mut s, &Command::BuyUpgrade { key: "dashcam".into() }),
            Err(CmdError::AlreadyOwned)
        );
        let mut poor = new_state();
        poor.cash = 799;
        assert_eq!(
            apply_command(&mut poor, &Command::BuyUpgrade { key: "dashcam".into() }),
            Err(CmdError::NotEnoughCash)
        );
        assert!(!poor.up.dashcam);
    }

    #[test]
    fn hire_spends_cash_and_adds_driver() {
        let mut s = new_state();
        let n = s.drivers.len();
        apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
        assert_eq!(s.drivers.len(), n + 1);
        assert_eq!(s.cash, 3000 - hire_cost(s.take));
    }

    /// 司管：开岗 → 雇人 → 辞退，管理半径跟着人数走（DS-284）。
    #[test]
    fn manager_post_hire_fire_and_cover() {
        let mut s = new_state();
        s.ch = 1;
        s.cash = 100_000;
        // 没开岗不能直接雇
        assert_eq!(apply_command(&mut s, &Command::HireManager), Err(CmdError::ManagerPostClosed));
        // 开岗一次性扣费，含第 1 名，覆盖 8 人
        apply_command(&mut s, &Command::BuyUpgrade { key: "manager".into() }).unwrap();
        assert!(s.staff.manager_post);
        assert_eq!(s.staff.managers, 1);
        assert_eq!(s.cash, 100_000 - cfg().staff.manager_setup_cost);
        assert_eq!(s.manager_cover(), cfg().staff.manager_span as usize);
        // 重复开岗被拒
        assert_eq!(
            apply_command(&mut s, &Command::BuyUpgrade { key: "manager".into() }),
            Err(CmdError::AlreadyOwned)
        );
        // 再雇一名：扣招聘费，覆盖翻倍
        apply_command(&mut s, &Command::HireManager).unwrap();
        assert_eq!(s.staff.managers, 2);
        assert_eq!(s.cash, 100_000 - cfg().staff.manager_setup_cost - cfg().staff.manager_hire_cost);
        assert_eq!(s.manager_cover(), 2 * cfg().staff.manager_span as usize);
        // 辞退到 0：不退钱，但岗位保留
        apply_command(&mut s, &Command::FireManager).unwrap();
        apply_command(&mut s, &Command::FireManager).unwrap();
        assert_eq!(s.staff.managers, 0);
        assert!(s.staff.manager_post);
        assert_eq!(apply_command(&mut s, &Command::FireManager), Err(CmdError::NoManager));
        // 岗位还在：再雇不用重新开岗
        let cash = s.cash;
        apply_command(&mut s, &Command::HireManager).unwrap();
        assert_eq!(s.staff.managers, 1);
        assert_eq!(s.cash, cash - cfg().staff.manager_hire_cost);
    }

    /// 客服人数：增加按人扣招聘费，减少不退钱（DS-285）。
    #[test]
    fn set_cs_charges_only_when_growing() {
        let mut s = new_state();
        s.cash = 100_000;
        apply_command(&mut s, &Command::SetCs { n: 2 }).unwrap();
        assert_eq!(s.staff.cs, 2);
        assert_eq!(s.cash, 100_000 - 2 * cfg().staff.cs_hire_cost);
        // 减少不退钱
        apply_command(&mut s, &Command::SetCs { n: 1 }).unwrap();
        assert_eq!(s.staff.cs, 1);
        assert_eq!(s.cash, 100_000 - 2 * cfg().staff.cs_hire_cost);
        // 再加回来按新增的一名收费
        apply_command(&mut s, &Command::SetCs { n: 2 }).unwrap();
        assert_eq!(s.cash, 100_000 - 3 * cfg().staff.cs_hire_cost);
        // 钱不够：拒绝且人数不变
        s.cash = 0;
        assert_eq!(apply_command(&mut s, &Command::SetCs { n: 3 }), Err(CmdError::NotEnoughCash));
        assert_eq!(s.staff.cs, 2);
    }

    /// 旧档迁移：up.manager = true → 岗位已开、司管 1 人（DS-284）。
    #[test]
    fn legacy_up_manager_migrates_to_post() {
        let mut v = serde_json::to_value(new_state()).unwrap();
        v.as_object_mut().unwrap().remove("staff");
        v["up"]["manager"] = serde_json::json!(true);
        let mut st: State = serde_json::from_value(v).unwrap();
        assert!(!st.staff.manager_post);
        assert_eq!(st.staff.managers, 0);
        assert!(st.migrate_legacy());
        assert!(st.staff.manager_post);
        assert_eq!(st.staff.managers, 1);
        assert!(!st.up.manager);
        // 迁移幂等
        assert!(!st.migrate_legacy());
    }

    #[test]
    fn pick_buff_without_offer_is_rejected() {
        let mut s = new_state();
        assert_eq!(
            apply_command(&mut s, &Command::PickBuff { i: 0 }),
            Err(CmdError::NoBuffOffer)
        );
    }

    #[test]
    fn command_json_shape() {
        let c: Command = serde_json::from_str(r#"{"type":"buyUpgrade","key":"heat"}"#).unwrap();
        assert_eq!(c, Command::BuyUpgrade { key: "heat".into() });
        let h: Command = serde_json::from_str(r#"{"type":"hire"}"#).unwrap();
        assert_eq!(h, Command::Hire { senior: false, deposit: false, training: false });
    }

    #[test]
    fn set_focus_replaces_whole_table_and_validates() {
        let mut s = new_state();
        apply_command(&mut s, &Command::SetFocus { slots: vec![3, 7] }).unwrap();
        assert_eq!(s.focus, vec![3, 7]);
        // 整表替换：传空表 = 全部取消
        apply_command(&mut s, &Command::SetFocus { slots: vec![] }).unwrap();
        assert!(s.focus.is_empty());
        apply_command(&mut s, &Command::SetFocus { slots: vec![5] }).unwrap();
        assert_eq!(s.focus, vec![5], "换重点不用先取消");
        // 最多 2 个、下标 < 12
        assert_eq!(
            apply_command(&mut s, &Command::SetFocus { slots: vec![1, 2, 3] }),
            Err(CmdError::BadFocus)
        );
        assert_eq!(
            apply_command(&mut s, &Command::SetFocus { slots: vec![12] }),
            Err(CmdError::BadFocus)
        );
        assert_eq!(s.focus, vec![5], "被拒时不变");
    }

    #[test]
    fn dispatch_settings_commands_validate_and_persist() {
        let mut s = new_state();
        assert_eq!(s.dispatch_strategy, "nearest");
        assert_eq!(s.surge_cap, cfg().dispatch.surge_cap_default);

        apply_command(&mut s, &Command::SetDispatchStrategy { key: "idle".into() }).unwrap();
        assert_eq!(s.dispatch_strategy, "idle");
        assert_eq!(
            apply_command(&mut s, &Command::SetDispatchStrategy { key: "fastest".into() }),
            Err(CmdError::BadStrategy)
        );
        assert_eq!(s.dispatch_strategy, "idle", "被拒时不变");

        apply_command(&mut s, &Command::SetSurgeCap { pct: 150 }).unwrap();
        assert_eq!(s.surge_cap, 1.5);
        assert_eq!(apply_command(&mut s, &Command::SetSurgeCap { pct: 140 }), Err(CmdError::BadSurgeCap));

        let id = s.drivers[0].id;
        apply_command(&mut s, &Command::SetDriverNoRemote { driver: id, on: true }).unwrap();
        assert!(s.drivers[0].no_remote);
        assert_eq!(
            apply_command(&mut s, &Command::SetDriverNoRemote { driver: 9999, on: true }),
            Err(CmdError::BadDriver)
        );
    }

    #[test]
    fn old_saves_default_dispatch_fields() {
        // 去掉新字段的旧存档也能读，读出默认值
        let mut v = serde_json::to_value(new_state()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("dispatchStrategy");
        o.remove("surgeCap");
        for d in o.get_mut("drivers").unwrap().as_array_mut().unwrap() {
            d.as_object_mut().unwrap().remove("noRemote");
        }
        let s: State = serde_json::from_value(v).unwrap();
        assert_eq!(s.dispatch_strategy, "nearest");
        assert_eq!(s.surge_cap, cfg().dispatch.surge_cap_default);
        assert!(s.drivers.iter().all(|d| !d.no_remote));
    }

    #[test]
    fn ebike_buy_prob_rises_with_hourly_wage() {
        assert!(ebike_buy_prob(12.0) < ebike_buy_prob(25.0));
        assert!(ebike_buy_prob(25.0) < ebike_buy_prob(45.0));

        // 在连续 100 天里，高时薪司机买车次数显著高于低时薪司机
        let mut low_buys = 0u32;
        let mut high_buys = 0u32;
        for day in 1..=100 {
            let mut s = new_state();
            crate::night::tests_support::set_night(&mut s, day);
            s.drivers.truncate(2);
            s.drivers[0].nights = cfg().economy.ebike_min_nights;
            s.drivers[1].nights = cfg().economy.ebike_min_nights;
            s.drivers[0].last_earn = 100; // 10 元/小时
            s.drivers[1].last_earn = 450; // 45 元/小时
            apply_command(&mut s, &Command::RecommendEbike { force: false }).unwrap();
            if s.drivers[0].ebike {
                low_buys += 1;
            }
            if s.drivers[1].ebike {
                high_buys += 1;
            }
        }
        assert!(high_buys > low_buys, "高时薪购买次数 {high_buys} 应大于低时薪 {low_buys}");
    }

    #[test]
    fn recommend_ebike_pays_30_percent_commission_and_does_not_sell_twice() {

        let mut s = new_state();
        let cash0 = s.cash;
        // 已有 2 人有车；其余司机够资历、挣得多，愿意买
        s.drivers[0].ebike = true;
        s.drivers[1].ebike = true;
        for d in &mut s.drivers {
            d.nights = cfg().economy.ebike_min_nights + 10;
            d.last_earn = 2000;
        }

        // 强制配车不开放：拒绝且什么都不变
        assert_eq!(apply_command(&mut s, &Command::RecommendEbike { force: true }), Err(CmdError::OpLocked));
        assert_eq!(s.cash, cash0);

        // 自愿购买：一天推荐一次，直到全员有车；每卖一台公司收 30%
        let mut days = 0;
        while !s.drivers.iter().all(|d| d.ebike) && days < 60 {
            s.day += 1;
            days += 1;
            apply_command(&mut s, &Command::RecommendEbike { force: false }).unwrap();
        }
        assert!(s.drivers.iter().all(|d| d.ebike), "60 天内应该都愿意买");
        let sold = (s.drivers.len() - 2) as i64;
        let expected_comm = sold * (cfg().economy.ebike_price * 30 / 100);
        assert_eq!(s.cash, cash0 + expected_comm);
        assert_eq!(s.ebike_comm, expected_comm);

        // 再次推荐全员有车时拒绝，现金不变（不重复卖）
        assert_eq!(
            apply_command(&mut s, &Command::RecommendEbike { force: false }),
            Err(CmdError::AlreadyOwned)
        );
        assert_eq!(s.cash, cash0 + expected_comm);
    }

    #[test]
    fn per_driver_spd_bike_gives_35_percent_boost_only_to_ebike_owner() {
        let base = crate::night::driver::spd_bike(false, 1.0, 1.0, 0.0);
        let fast = crate::night::driver::spd_bike(true, 1.0, 1.0, 0.0);
        assert!((fast - base * 1.35).abs() < 1e-9);
    }

    #[test]
    fn set_tier_take_updates_tier_and_respects_free_days() {
        let mut s = crate::types::new_state();
        assert!(apply_command(&mut s, &Command::SetTierTake { tier: DriverTier::Bronze, i: 3 }).is_ok());
        assert_eq!(s.effective_take(DriverTier::Bronze), 3);
        assert_eq!(s.effective_take(DriverTier::Gold), s.take);

        assert_eq!(
            apply_command(&mut s, &Command::SetTierTake { tier: DriverTier::Silver, i: 4 }),
            Err(CmdError::BadTake)
        );
        crate::night::tests_support::set_night(&mut s, cfg().economy.free_days + 1);
        assert_eq!(
            apply_command(&mut s, &Command::SetTierTake { tier: DriverTier::Gold, i: 0 }),
            Err(CmdError::TakeLocked)
        );
    }
}

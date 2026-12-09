//! 三种平衡机器人（历史线计划 Task 22 / D13，待确认 #8）：Default（现有的新手策略，按章加难度）、
//! Careless（白天什么都不做，只开夜）、Contract（Default + 第 3、5 章签服务商合同并守约）。
//! 机器人的招人、装备、培训、价格、返佣、签约策略都住这里；sim_balance.rs 只管跑种子和汇总。
//! 策略是「一次写死」的：任务 23 调平衡只动配置数值，不改这里（改策略 = 改机器人，得回计划改）。

use std::collections::BTreeMap;

use daijia::command::{apply_command, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::chapters;
use daijia::rules::contract;
use daijia::rules::equipment::{up_cost, UPS};
use daijia::types::{InsPlan, MorningCard, NightCtx, State};

/// 机器人花钱的现金安全垫（留够 CUSHION 才花）。
const CUSHION: i64 = 1200;
/// 签服务商合同额外留的安全垫（第 2、3 笔固定费还在后面）。
const SIGN_CUSHION: i64 = 8000;
/// 机器人自己的扩军目标（按章 0 基；游戏本身不设人数上限）。
const FLEET_TARGET: [usize; 5] = [8, 10, 12, 14, 16];
/// 早间待办一轮最多处理多少条（防死循环；正常一天远用不满）。
const MORNING_ROUNDS: usize = 60;

/// 机器人类型（D13）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BotKind {
    /// 现有的新手策略，按章加难度。
    Default,
    /// 白天什么都不做，只开夜（规格 §4「倒闭是常态」的反面教材）。
    Careless,
    /// Default + 第 3、5 章签服务商合同、关招揽手段（守约）。
    Contract,
}

impl BotKind {
    pub fn name(self) -> &'static str {
        match self {
            BotKind::Default => "Default",
            BotKind::Careless => "Careless",
            BotKind::Contract => "Contract",
        }
    }
}

/// 一章打完（含倒闭提前收场）的结果。
#[derive(Debug, Clone)]
pub struct ChapterOutcome {
    /// 0 基章号。
    pub ch: u32,
    /// 这一章以倒闭收场（AcceptBankrupt；机器人不重来）。
    pub bankrupt: bool,
    /// 章末复盘：每个目标是否达成（倒闭收场也按当时复盘算，jump 会清 stat 所以必须先抓）。
    pub goals_met: Vec<bool>,
    /// 章末复盘指标的全量值（任务 23 轮 1 按分布定门槛用；键 = rules::chapters::METRIC）。
    pub metrics: BTreeMap<String, f64>,
    pub cash_start: i64,
    pub cash_end: i64,
    pub drivers_start: usize,
    pub drivers_end: usize,
    pub nights: u32,
}

fn try_cmd(st: &mut State, cmd: Command) {
    let _ = apply_command(st, &cmd);
}

/// 按顺序试一串选项，选第一个能落地的（每种卡都有必成功的兜底项，见 `card_choices`）。
fn pick_card(st: &mut State, choices: &[u32]) {
    for &c in choices {
        if apply_command(st, &Command::PickCard { choice: c }).is_ok() {
            return;
        }
    }
}

/// 签着覆盖这些手段的服务商合同吗（Contract 机器人守约用；签了合同才禁招揽，计划 Task 22）。
fn under_solicit_contract(st: &State) -> bool {
    cfg().contracts.defs.iter().any(|d| {
        contract::signed(st, &d.key).is_some() && !d.solicit_ops.is_empty()
    })
}

/// 一张晨间卡的选项清单，按优先级排（第一个是 Default/Contract 机器人的首选）。
fn card_choices(st: &State, card: &MorningCard, kind: BotKind) -> Vec<u32> {
    match card {
        // 开业抽成：直接按正常 15% 开局（免佣省的钱抵不了没收入的窟窿）。
        MorningCard::Opening => vec![1, 0],
        MorningCard::Pool { i } => {
            // Contract 机器人签约前和 Default 一样接卡，签了合同才不碰禁的招揽手段（守约）。
            let avoid = kind == BotKind::Contract
                && under_solicit_contract(st)
                && daijia::rules::cards::CARDS.get(*i as usize).and_then(|c| c.op).is_some_and(|op| {
                    cfg().contracts.defs.iter().any(|d| d.solicit_ops.iter().any(|s| s == op))
                });
            if avoid { vec![1] } else { vec![0] }
        }
        // 价格战：不跟降价；有会员/召回且现金宽裕才补贴老客。
        MorningCard::PriceWar { .. } => {
            let has_loyal = st.ops.get("member").copied().unwrap_or(false)
                || st.ops.get("recall").copied().unwrap_or(false);
            if has_loyal && st.cash > 2000 { vec![2, 1] } else { vec![1] }
        }
        // 挖角潮：只留王牌；现金不够就放手（兜底，不要钱）。
        MorningCard::PoachWave { .. } => vec![1, 2],
        // 平台补贴战：守大客户，不跟烧（D6：补贴战随服务商合同重做）。
        MorningCard::PlatformWar { .. } => vec![1],
        // 第 2 章三条路：先守住商户和老客（免费），卡转回来再做 App；做不起就都不选收卡。
        MorningCard::Chapter2Fork => {
            let cost = cfg().chapter_events.fork.app_cost;
            if st.own_app {
                vec![3]
            } else if st.cash - cost > CUSHION {
                vec![2, 0, 3]
            } else {
                vec![2, 3]
            }
        }
        // 月度考核卡只读：确认收卡。
        MorningCard::ContractScore { .. } => vec![0],
        // 合同规则单方改：接受（计划 Task 22：Default / Contract 机器人都接受）。
        MorningCard::ContractNotice { .. } => vec![0],
        // 全城事故慰问：按剧本给慰问金；做不起就给全员加意外险，再不行按平台流程走。
        MorningCard::Condolence => {
            let amount = cfg().chapter_events.fatal.condolence_amount;
            let premium = cfg().insurance.monthly_per_head * st.drivers.len() as i64;
            if st.cash - amount > CUSHION {
                vec![0, 2, 1]
            } else if !st.ins_dropped && st.cash - premium > CUSHION {
                vec![2, 1]
            } else {
                vec![1]
            }
        }
        // 平台单方下线：现金宽裕就花钱协商一次，不然接受（兜底不要钱）。
        MorningCard::DelistNotice => {
            let cost = cfg()
                .contracts
                .defs
                .iter()
                .find_map(|d| d.delist.as_ref().map(|x| x.negotiate_cost))
                .unwrap_or(0);
            if st.cash - cost > CUSHION { vec![0, 1] } else { vec![1] }
        }
    }
}

/// 把早上的待办清完（跳年页 → 倒闭出路 → 复盘卡 → BUFF → 章首卡 → 晨间卡），按玩家的点击顺序。
pub fn morning(st: &mut State, kind: BotKind) {
    for _ in 0..MORNING_ROUNDS {
        if st.jump_report.is_some() {
            try_cmd(st, Command::AckJump);
            continue;
        }
        if st.bankrupt && !st.ch_done {
            // 三个机器人都不重来：接受本章提前结束（置 ch_done），复盘时按倒闭结转（计划 Task 22 Step 2）。
            // AcceptBankrupt 不清 bankrupt 标记（ReviewAck 里的跳年才清），所以这里必须让路给下面的 ch_done。
            // 自由经营（ch 出了 list）没有「接受倒闭」这条出路，留到 play_history 的循环条件收尾。
            if (st.ch as usize) < cfg().chapters.list.len() {
                try_cmd(st, Command::AcceptBankrupt);
                continue;
            }
            break;
        }
        if st.ch_done {
            try_cmd(st, Command::ReviewAck);
            continue;
        }
        if st.buff_offer.is_some() && kind != BotKind::Careless {
            try_cmd(st, Command::PickBuff { i: 0 });
            continue;
        }
        if st.ch_seen <= st.ch && (st.ch as usize) < cfg().chapters.list.len() {
            try_cmd(st, Command::AckChapter);
            continue;
        }
        if !st.morning_q.is_empty() && kind != BotKind::Careless {
            let card = st.morning_q.first().cloned().expect("队列非空");
            pick_card(st, &card_choices(st, &card, kind));
            continue;
        }
        break;
    }
}

/// 司管和客服人力（旧 sim_balance 的 staff_step，DS-287 的加减人判断照搬）。
fn staff_step(st: &mut State) {
    let s = &cfg().staff;
    // 车队超出覆盖就再雇司管；但要等培训收尾（全员 ★≥4.8）或现金很宽裕，别抢扩军/培训的预算。
    let trained = !st.drivers.is_empty() && st.drivers.iter().all(|d| d.stars >= 4.8);
    if st.staff.manager_post
        && st.drivers.len() > st.manager_cover()
        && st.cash - s.manager_hire_cost > CUSHION + 1_500
        && (trained || st.cash > 12_000)
    {
        try_cmd(st, Command::HireManager);
    }
    // 客服：近 7 晚日均明显超过处理能力才加人，远低于（一半以下）才减人。
    let avg = if st.case_history.is_empty() {
        0.0
    } else {
        st.case_history.iter().map(|&v| f64::from(v)).sum::<f64>() / st.case_history.len() as f64
    };
    let cap = f64::from(s.boss_cases + st.staff.cs * s.cs_cases);
    if st.ch >= 1 && avg >= cap && st.cash - s.cs_hire_cost > CUSHION + 1_000 {
        try_cmd(st, Command::SetCs { n: st.staff.cs + 1 });
    } else if st.staff.cs > 0 && avg < cap * 0.5 {
        try_cmd(st, Command::SetCs { n: st.staff.cs - 1 });
    }
}

/// 白天经营（来自旧 sim_balance 的白天段，按历史线的章节解锁改）。
/// Careless 直接返回：白天什么都不做。
pub fn bot_day(st: &mut State, kind: BotKind, ups_sorted: &[(&str, i64)], last_fares: &[i64]) {
    if kind == BotKind::Careless {
        return;
    }
    // 重点商圈按昨晚各商圈车费选 top2。
    if last_fares.len() == 12 {
        let mut slots: Vec<u32> = (0..12u32).collect();
        slots.sort_by_key(|&i| std::cmp::Reverse(last_fares[i as usize]));
        try_cmd(st, Command::SetFocus { slots: slots[..2].to_vec() });
    }
    try_cmd(st, Command::RecommendEbike { force: false });
    if st.lawsuits.iter().any(|l| l.strategy.is_none()) {
        try_cmd(st, Command::Lawsuit { choice: 1 });
    }
    // 运营手段按章开（历史线解锁表）：第 2 章商户返佣、第 5 章会员召回。
    // coupon/ground/referral 不主动开：Default 沿用旧机器人的稳健打法。
    // Contract 机器人签约前同 Default（含接卡开招揽手段），签了合同当天在下面关掉并保持关（守约）。
    if st.ch >= 1 {
        for op in ["partner_food", "partner_night"] {
            if !st.ops.get(op).copied().unwrap_or(false) {
                try_cmd(st, Command::ToggleOp { key: op.into() });
            }
        }
        try_cmd(st, Command::SetPartnerRebate { i: 1, partner: None });
    }
    if st.ch >= 4 && !(kind == BotKind::Contract && under_solicit_contract(st)) {
        for op in ["member", "recall"] {
            if !st.ops.get(op).copied().unwrap_or(false) {
                try_cmd(st, Command::ToggleOp { key: op.into() });
            }
        }
    }
    // 价格方案与抽成：第 2 章起尊享长途，抽成按车队压力回退。
    let rt = &cfg().retention;
    let fleet_h = daijia::rules::retention::fleet_hourly(st);
    let strained = fleet_h < rt.expect_hourly || daijia::rules::retention::at_risk(st) >= 2;
    if st.ch >= 1 {
        try_cmd(st, Command::SetFarePlan { i: 2 });
        try_cmd(st, Command::SetTake { i: if strained { 2 } else { 3 } });
    }
    // 招人：普招打底补到本章目标，中段起现金宽裕才用熟招（带押金和入职培训）。
    let target = FLEET_TARGET[(st.ch as usize).min(4)];
    let starving = fleet_h < rt.expect_hourly * 0.9;
    let plain_cost = if st.take == 0 { 200 } else { cfg().economy.hire_cost };
    if st.drivers.len() < target
        && !starving
        && st.cash - plain_cost > CUSHION
    {
        let senior = st.ch >= 2 && st.cash > 3500;
        try_cmd(st, Command::Hire { senior, deposit: st.ch >= 2, training: st.ch >= 2 });
    }
    // 装备：5 人起按价格从低到高买齐（锁着的 BuyUpgrade 自己会拒绝）。
    if st.drivers.len() >= 5 {
        for &(key, cost) in ups_sorted {
            if st.cash - cost > CUSHION {
                try_cmd(st, Command::BuyUpgrade { key: key.into() });
            }
        }
    }
    // 培训：6 人起把低星司机往 ★4.8 拉（口碑和成单都吃它）。
    if st.drivers.len() >= 6 {
        for dri in st.drivers.clone() {
            if dri.stars < 4.8 && st.cash - 300 > CUSHION + 500 {
                try_cmd(st, Command::Train { driver: dri.id });
            }
        }
    }
    staff_step(st);
    // 第 4 章（居间）：按单买代驾责任险，事故赔款走保险（章目标 accidentPaid）。
    if st.ch == 3 && st.ins_plan == InsPlan::None && !st.ins_dropped && st.cash > CUSHION {
        try_cmd(st, Command::SetInsurance { plan: InsPlan::PerOrder });
    }
    // Contract 机器人：合同开放且现金够就签；签完立刻关掉「不得招揽」清单里的手段（守约）。
    if kind == BotKind::Contract {
        for d in &cfg().contracts.defs {
            if contract::signed(st, &d.key).is_some() || st.contract_banned.iter().any(|k| k == &d.key) {
                continue;
            }
            let from = city::calendar::ordinal(d.offer_from.y, d.offer_from.m, d.offer_from.d).unwrap_or(0);
            let first = (d.fixed_fee as f64 * d.tranches[0]).round() as i64;
            if st.date >= from && st.ch <= d.offer_ch + 1 && st.cash - first - d.deposit > SIGN_CUSHION {
                try_cmd(st, Command::SignContract { key: d.key.clone() });
                for op in d.solicit_ops.clone() {
                    if st.ops.get(&op).copied().unwrap_or(false) {
                        try_cmd(st, Command::ToggleOp { key: op });
                    }
                }
            }
        }
    }
}

/// 一次完整历史线：从新档打到第 5 章收尾（自由经营不跑）。
/// 每章产出一条 [`ChapterOutcome`]，正常退出时正好 5 条。
pub fn play_history(seed: u32, kind: BotKind, base_json: &str) -> Vec<ChapterOutcome> {
    let ctx = NightCtx {
        owned_slots: Vec::new(),
        fare_bonus_pct: 0,
    };
    let mut ups_sorted: Vec<(&str, i64)> = UPS
        .iter()
        .map(|(k, _)| (*k, up_cost(k).expect("装备价格")))
        .collect();
    ups_sorted.sort_by_key(|&(_, cost)| cost);
    let debug = std::env::var("DEBUG_SEED").ok().and_then(|v| v.parse::<u32>().ok()) == Some(seed);
    let len = cfg().chapters.list.len();

    let mut st: State = serde_json::from_str(base_json).expect("new_state");
    let mut out = Vec::with_capacity(len);
    let mut last_fares: Vec<i64> = Vec::new();
    let mut cur_ch = u32::MAX;
    let (mut drivers_start, mut cash_start) = (0usize, 0i64);
    // 硬上限：五章窗口加起来 ~570 晚，正常打不完就是逻辑坏了——宁可炸出来也不空转。
    const NIGHT_CAP: u32 = 4000;
    let mut played = 0u32;

    while (st.ch as usize) < len {
        morning(&mut st, kind);
        if (st.ch as usize) >= len {
            break;
        }
        if st.ch != cur_ch {
            // 新章开局：抓跳年结转后的现金和司机数（D13 结转检查用）。
            cur_ch = st.ch;
            drivers_start = st.drivers.len();
            cash_start = st.cash;
        }
        bot_day(&mut st, kind, &ups_sorted, &last_fares);
        played += 1;
        assert!(played <= NIGHT_CAP, "{:?} 种子 {seed}：{played} 晚还没打完五章（章 {}，卡在无限循环）", kind, st.ch);
        let res = run_night(&st, &ctx, seed.wrapping_mul(100).wrapping_add(st.day), &[]);
        if debug {
            eprintln!(
                "[{}:{}] d={} ch={} cash={} drvs={} neg={} net={} end={:?}",
                kind.name(), seed, st.day, st.ch, st.cash, st.drivers.len(),
                st.negative_days, res.net, res.end
            );
        }
        last_fares = res.slot_fares.clone();
        st = res.state;
        // 章末（窗口走完）或倒闭：必须在 ReviewAck/jump 之前把复盘抓出来（jump 会清 stat）。
        if st.ch_done || st.bankrupt {
            let review = chapters::review(&st);
            let goals_met = review.goals.into_iter().map(|g| g.met).collect();
            out.push(ChapterOutcome {
                ch: st.ch,
                bankrupt: st.bankrupt,
                goals_met,
                metrics: review.metrics,
                cash_start,
                cash_end: st.cash,
                drivers_start,
                drivers_end: st.drivers.len(),
                nights: st.stat.nights,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use daijia::json::new_state_json;

    /// 冒烟：一个种子打完五章，产出正好 5 条、章号 0–4、目标数对得上配置。
    /// 只断言结构，不断言数值（数值随配置调参变，那是任务 23 的事）。
    #[test]
    fn play_history_yields_five_chapter_outcomes() {
        let base = new_state_json();
        for kind in [BotKind::Default, BotKind::Careless, BotKind::Contract] {
            let out = play_history(1, kind, &base);
            assert_eq!(out.len(), 5, "{:?}：一章一条复盘", kind);
            for (i, o) in out.iter().enumerate() {
                assert_eq!(o.ch, i as u32, "{:?}：章号要按顺序", kind);
                assert_eq!(o.goals_met.len(), cfg().chapters.list[i].goals.len(), "{:?}：目标数跟配置", kind);
                assert!(o.nights >= 1, "{:?}：每章至少打了一晚", kind);
            }
        }
    }
}

//! 服务商合同引擎（历史线任务 11 / D7、D8）：签约、三笔固定费、保证金、终止。
//! 快马合同和万象合同是同一套引擎的两份数据（`config.contracts.defs`）。
//! 本模块只有规则和纯函数：夜里怎么用这些数据在 `night` / `night::spawn` / `night::driver`。

use crate::command::CmdError;
use crate::config::{cfg, ContractDef};
use crate::ledger::CashCat;
use crate::types::MorningCard;
use crate::types::{ContractState, State};
use simcore::rng::Rng;

/// 按合同 key 找定义。
pub fn def(key: &str) -> Option<&'static ContractDef> {
    cfg().contracts.defs.iter().find(|d| d.key == key)
}

/// 找已签的合同。
pub fn signed<'a>(st: &'a State, key: &str) -> Option<&'a ContractState> {
    st.contracts.iter().find(|c| c.key == key)
}

/// 合同是否在导流（系统对接完成、保证金没欠着）。导流倍率、每晚固定费都按它。
pub fn effective(c: &ContractState) -> bool {
    c.tranches_paid >= 2 && c.topup_due.is_none()
}

/// 当前所有有效合同的导流总倍率：每份合同按考核档位加 `traffic_by_tier[tier]`
/// （该合同的补贴波停补后乘 `ebb_traffic_k`；补贴账户见底的，补贴那一半归零），
/// 叠加后乘进全城散客需求（历史线 D7 / 任务 19）。
pub fn traffic_mult(st: &State) -> f64 {
    let ebb_wave = if st.platform_phase == crate::rules::platform::PlatformPhase::Ebb {
        crate::rules::platform::active_wave(st).map(|w| w.key.as_str())
    } else {
        None
    };
    let add: f64 = st
        .contracts
        .iter()
        .filter(|c| effective(c))
        .map(|c| {
            let Some(d) = def(&c.key) else { return 0.0 };
            let mut t = d.traffic_by_tier[c.tier as usize];
            if ebb_wave == Some(c.key.as_str()) {
                t *= d.ebb_traffic_k; // 停补：导流降档（历史线任务 16）
            }
            if subsidy_dry(c, d) {
                t *= 0.5; // 补贴账户见底：补贴那一半导流停发（历史线任务 19）
            }
            t
        })
        .sum();
    1.0 + add
}

/// 补贴账户见底了吗：配了补贴账户、余额跌到停发线（第 7 条）。
pub fn subsidy_dry(c: &ContractState, d: &ContractDef) -> bool {
    d.subsidy_account
        .as_ref()
        .is_some_and(|s| c.subsidy_balance <= s.min_balance)
}

/// 一张平台单平台从补贴账户里扣的钱（元）：导流量的一半视为补贴单（任务 19）。
pub fn subsidy_burn_per_order(d: &ContractDef, tier: u8) -> i64 {
    d.subsidy_account
        .as_ref()
        .map(|s| (s.daily_burn_per_order as f64 * d.traffic_by_tier[tier as usize] * 0.5).round() as i64)
        .unwrap_or(0)
}

/// 平台补贴订单：从合同补贴账户里扣这一单的补贴（账户见底就扣到停发线为止）。
pub fn subsidy_burn(st: &mut State, contract_idx: u8, tier: u8) {
    let Some(c) = st.contracts.get_mut(contract_idx as usize) else { return };
    let Some(d) = def(&c.key) else { return };
    let burn = subsidy_burn_per_order(d, tier);
    if burn <= 0 {
        return;
    }
    let floor = d.subsidy_account.as_ref().map(|s| s.min_balance).unwrap_or(0);
    c.subsidy_balance = (c.subsidy_balance - burn).max(floor);
}

/// 平台服务费折扣后的附加费比例（第 7 条）：账户累计充值每满 1 万让
/// `fee_discount_per_10k`，封顶 `fee_discount_max`；没配补贴账户就是原值。
pub fn attach_rate_of(d: &ContractDef, c: &ContractState) -> f64 {
    let Some(s) = &d.subsidy_account else { return d.attach_rate };
    let steps = (c.subsidy_topup_total as f64 / 10_000.0).floor();
    let discount = (steps * s.fee_discount_per_10k).min(s.fee_discount_max);
    (d.attach_rate - discount).max(0.0)
}

/// 给补贴账户充值（第 7 条）：现金进平台的账户，公司现金减少。
/// 充给签了的、配了补贴账户的那份合同（同时只有万象有）。
pub fn topup_subsidy(st: &mut State, amount: i64) -> Result<(), CmdError> {
    if amount <= 0 {
        return Err(CmdError::BadPrice);
    }
    let idx = st
        .contracts
        .iter()
        .position(|c| def(&c.key).and_then(|d| d.subsidy_account.as_ref()).is_some())
        .ok_or(CmdError::ContractUnavailable)?;
    if st.cash < amount {
        return Err(CmdError::NotEnoughCash);
    }
    st.record_day_cash(CashCat::SubsidyTopUp, -amount);
    let c = &mut st.contracts[idx];
    c.subsidy_balance += amount;
    c.subsidy_topup_total += amount;
    Ok(())
}

/// 平台先赔追偿（第 9 条）：平台分账到账 `gross` 元时，把已签合同的待追偿额
/// （含 markup）从里面扣走，扣不够的留着下次。返回实际扣走的金额。
pub fn advance_recoup(st: &mut State, gross: i64) -> i64 {
    let mut left = gross;
    let mut take = 0i64;
    for c in st.contracts.iter_mut() {
        if left <= 0 || c.advance_owed <= 0 {
            continue;
        }
        let t = c.advance_owed.min(left);
        c.advance_owed -= t;
        left -= t;
        take += t;
    }
    take
}

/// 下线通知到日子就推卡（第 6 条）：`delist.date` 当天、合同已签、还没在等下线时，
/// 插 `DelistNotice` 到晨间队首，记答复期限。固定日期，不随机。
pub fn push_due_delist(st: &mut State) {
    for d in &cfg().contracts.defs {
        let Some(dl) = &d.delist else { continue };
        let Some(day) = city::calendar::ordinal(dl.date.y, dl.date.m, dl.date.d) else { continue };
        if st.date != day {
            continue;
        }
        let deadline = st.day + dl.notice_nights;
        let Some(c) = signed_mut(st, &d.key) else { continue };
        if c.pending_delist {
            continue;
        }
        c.pending_delist = true;
        c.delist_deadline = Some(deadline);
        st.morning_q.insert(0, MorningCard::DelistNotice);
    }
}

/// 夜末（第 6 条）：下线通知过了期限还没撤销 → 合同终止、本章禁签，通知卡一并摘掉。
pub fn delist_tick(st: &mut State) {
    let keys: Vec<String> = st
        .contracts
        .iter()
        .filter(|c| c.pending_delist)
        .map(|c| c.key.clone())
        .collect();
    for key in keys {
        let Some(c) = signed(st, &key) else { continue };
        let Some(deadline) = c.delist_deadline else { continue };
        if st.day < deadline {
            continue;
        }
        let name = def(&key).map(|d| d.name.as_str()).unwrap_or("合同").to_string();
        let deposit = c.deposit_held;
        // 平台下线不算违约：保证金按约处理（这里只摘合同、禁签，同「清退」的口子）
        on_heavy_accident(st, &key);
        st.morning_q.retain(|card| !matches!(card, MorningCard::DelistNotice));
        st.record_ledger_note(
            CashCat::ContractPenalty,
            0,
            format!("平台单方下线，{name}终止；保证金 {deposit} 元按约处理"),
        );
    }
}

/// 答复一张下线通知卡（第 6 条）：negotiate=true 花钱协商（成功撤销、失败钱不退），
/// false 接受（期限到就终止）。协商用 `rng`（白天用 day_rng 派生，不进夜间随机流）。
pub fn answer_delist(st: &mut State, negotiate: bool, rng: &mut Rng) -> Result<(), CmdError> {
    let key = st
        .contracts
        .iter()
        .find(|c| c.pending_delist)
        .map(|c| c.key.clone())
        .ok_or(CmdError::NoNotice)?;
    let (cost, p) = def(&key)
        .and_then(|d| d.delist.as_ref().map(|dl| (dl.negotiate_cost, dl.negotiate_p)))
        .ok_or(CmdError::NoNotice)?;
    if negotiate {
        if st.cash < cost {
            return Err(CmdError::NotEnoughCash);
        }
        st.record_day_cash(CashCat::Events, -cost);
        let ok = rng.frac() < p;
        if ok {
            let Some(c) = signed_mut(st, &key) else { return Ok(()) };
            c.pending_delist = false;
            c.delist_deadline = None;
            st.record_ledger_note(CashCat::Events, 0, format!("协商成功，{}撤回下线通知", def(&key).map(|d| d.name.as_str()).unwrap_or("平台")));
        } else {
            st.record_ledger_note(CashCat::Events, 0, format!("协商没成，{}的下线照走（钱不退）", def(&key).map(|d| d.name.as_str()).unwrap_or("平台")));
        }
    }
    // 卡由 PickCard 收走（白天命令）；夜末 delist_tick 的终止路径自己摘卡
    Ok(())
}

/// 已签合同每晚的固定费合计（签约期间照付；取代原「接入万象出行入口」的每晚 +20 新用户，D7）。
pub fn fixed_per_night(st: &State) -> i64 {
    st.contracts
        .iter()
        .map(|c| def(&c.key).map(|d| d.fixed_per_night).unwrap_or(0))
        .sum()
}

/// 官司转单层数里合同贡献的部分：有已签合同时取最大的 `layers - 1`（原「接入万象出行入口」的 +1）。
pub fn signed_layers(st: &State) -> u32 {
    st.contracts
        .iter()
        .filter_map(|c| def(&c.key).map(|d| d.layers.saturating_sub(1)))
        .max()
        .unwrap_or(0)
}

/// 签约条件：平台已开放（日期、章）、没签过、没被清退、钱够第一笔 + 保证金。
fn can_sign(st: &State, d: &ContractDef) -> Result<(), CmdError> {
    let from = city::calendar::ordinal(d.offer_from.y, d.offer_from.m, d.offer_from.d)
        .unwrap_or_else(|| panic!("validate 保证 contracts.defs[{}].offer_from 是合法日期", d.key));
    if st.date < from || st.ch > d.offer_ch + 1 {
        return Err(CmdError::ContractUnavailable);
    }
    if signed(st, &d.key).is_some() || st.contract_banned.iter().any(|k| k == &d.key) {
        return Err(CmdError::ContractUnavailable);
    }
    let first = (d.fixed_fee as f64 * d.tranches[0]).round() as i64;
    if st.cash < first + d.deposit {
        return Err(CmdError::NotEnoughCash);
    }
    Ok(())
}

/// 签约：当场付第一笔固定费 + 保证金（进 `CashCat::ContractFee`）；配置了筛司机就筛一遍（任务 16）。
pub fn sign(st: &mut State, key: &str) -> Result<(), CmdError> {
    let d = def(key).ok_or(CmdError::ContractUnavailable)?;
    can_sign(st, d)?;
    let first = (d.fixed_fee as f64 * d.tranches[0]).round() as i64;
    st.record_day_cash(CashCat::ContractFee, -(first + d.deposit));
    screen_drivers(st, d);
    st.contracts.push(ContractState {
        key: key.to_string(),
        signed_date: st.date,
        nights: 0,
        tranches_paid: 1,
        deposit_held: d.deposit,
        tier: 1,
        solicit_hits: 0,
        topup_due: None,
        month: Default::default(),
        pending_notice: None,
        notice_deadline: None,
        applied_rules: Vec::new(),
        commission_shift: 0.0,
        subsidy_balance: 0,
        subsidy_topup_total: 0,
        advance_owed: 0,
        pending_delist: false,
        delist_deadline: None,
    });
    Ok(())
}

/// 终止合同：合同摘除，保证金不退（退出不对等；钱在签约当天已扣走，这里只记一条去向说明）。
pub fn terminate(st: &mut State, key: &str) -> Result<(), CmdError> {
    let i = st
        .contracts
        .iter()
        .position(|c| c.key == key)
        .ok_or(CmdError::ContractUnavailable)?;
    let c = st.contracts.remove(i);
    st.record_ledger_note(
        CashCat::ContractPenalty,
        0,
        format!("终止{}，保证金 {} 元不退", def(key).map(|d| d.name.as_str()).unwrap_or("合同"), c.deposit_held),
    );
    Ok(())
}

/// 今晚到期的固定费分期：推进所有合同的夜数，把到点的第二、三笔加总返回（不记账）。
/// 白天/测试用 [`night_tick`]（走 `record_day_cash`）；夜里在 `night.rs` 用
/// `record_night_cash` 记进当晚现金流，保证守恒断言成立。
pub fn night_due(st: &mut State) -> i64 {
    let mut due = 0i64;
    for i in 0..st.contracts.len() {
        let Some(d) = def(&st.contracts[i].key) else { continue };
        st.contracts[i].nights += 1;
        let n = st.contracts[i].nights;
        for (k, at) in [(1usize, d.setup_nights), (2, d.open_nights)] {
            if n == at && st.contracts[i].tranches_paid as usize == k {
                due += (d.fixed_fee as f64 * d.tranches[k]).round() as i64;
                st.contracts[i].tranches_paid += 1;
            }
        }
    }
    due
}

/// 每晚收工时调（夜间流之外单独跑的时候用）：付第二、三笔固定费分期。
pub fn night_tick(st: &mut State) {
    let due = night_due(st);
    st.record_day_cash(CashCat::ContractFee, -due);
}

/// 抽今晚这一单是不是平台导流单：导流倍率里「多余需求」的占比抽签，
/// 中了再按各合同的导流量加权选一份合同（`Order.platform` 存它的下标）。
/// 没有合同导流时一次随机数都不吃，夜晚随机流与没有合同的历史版本完全一致（D12）。
pub fn roll_platform_order(st: &State, rng: &mut Rng) -> Option<u8> {
    // 和 spawn::demand_n 用同一个「总导流倍率」口径（含免单周三的 dem 倍率，任务 16），
    // 这样按占比抽出的平台单数才和需求账对得上。
    let m = traffic_mult(st) * crate::rules::platform::event_dem_mult(st);
    if m <= 1.0 {
        return None;
    }
    if rng.frac() >= 1.0 - 1.0 / m {
        return None;
    }
    let weights = |st: &State| -> Vec<(u8, f64)> {
        st.contracts
            .iter()
            .enumerate()
            .filter(|(_, c)| effective(c))
            .map(|(i, c)| (i as u8, def(&c.key).map(|d| d.traffic_by_tier[c.tier as usize]).unwrap_or(0.0)))
            .collect()
    };
    let w = weights(st);
    let total: f64 = w.iter().map(|(_, x)| *x).sum();
    if total <= 0.0 {
        return None;
    }
    let mut r = rng.frac() * total;
    let mut hit = None;
    for (i, weight) in &w {
        r -= weight;
        if r < 0.0 {
            hit = Some(i);
            break;
        }
    }
    hit.copied().or_else(|| w.last().map(|(i, _)| *i))
}

/// 平台单的分账结果（历史线 D8 #2）：平台先扣附加费、平台抽成、每单系统费，
/// 服务商拿佣金，司机拿剩下的。都不是当晚的公司现金——佣金 T+1 进应收。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waterfall {
    /// 附加费（占车费比例）。
    pub attach: f64,
    /// 平台抽成（占车费比例）。
    pub platform: f64,
    /// 每单系统费（元）。
    pub saas: f64,
    /// 服务商佣金（按考核档位的占车费比例）。
    pub commission: f64,
    /// 司机拿到的部分（平台先扣之后、佣金之外）。
    pub driver: f64,
}

/// 按合同定义和考核档位对一单平台车费分账。`attach_rate` 是折扣后的附加费比例
/// （补贴账户充值换的服务费折扣，第 7 条；没有折扣就传 `d.attach_rate`）。
pub fn waterfall(d: &ContractDef, tier: u8, fare: f64, attach_rate: f64) -> Waterfall {
    let attach = fare * attach_rate;
    let platform = fare * d.platform_take;
    let saas = d.saas_per_order;
    let commission = fare * d.commission_by_tier[tier as usize];
    let driver = fare - attach - platform - saas - commission;
    Waterfall { attach, platform, saas, commission, driver }
}

/// 日期跨月了吗：把 new_date 和 new_date - 1 的 DayInfo 月份比较（历史线任务 13，
/// 月边界按日历，不是每 30 晚）。夜里收工把 `st.date` +1 后传新日期。
pub fn month_boundary(st: &State, new_date: u32) -> bool {
    if new_date == 0 {
        return false;
    }
    let seed = st.map_seed;
    city::calendar::day(new_date, seed).month != city::calendar::day(new_date - 1, seed).month
}

/// 每晚收工累计月度考核的原始数（历史线任务 13）：晚数、完单总数、平台单数。
pub fn month_tick(st: &mut State, done: u32, platform_orders: u32) {
    for c in st.contracts.iter_mut() {
        c.month.nights += 1;
        c.month.done += done;
        c.month.orders += platform_orders;
    }
}

/// 平台单上的事故计入月度考核（安全项）。
pub fn month_accident(st: &mut State, contract_idx: u8) {
    if let Some(c) = st.contracts.get_mut(contract_idx as usize) {
        c.month.accidents += 1;
    }
}

/// 平台单上的客诉计入月度考核（客诉项）。
pub fn month_complaint(st: &mut State, contract_idx: u8) {
    if let Some(c) = st.contracts.get_mut(contract_idx as usize) {
        c.month.complaints += 1;
    }
}

/// 月度考核结账（历史线任务 13）：五类各判一次达标，达标数查 `tier_by_passed` 定档，
/// 清零月累计，考核结果卡插到明早晨间卡队首。
pub fn month_close(st: &mut State, key: &str) -> ScoreCard {
    let m = &cfg().contracts.monthly;
    let cover = st.manager_cover() as f64 / st.drivers.len().max(1) as f64;
    let i = st
        .contracts
        .iter()
        .position(|c| c.key == key)
        .unwrap_or_else(|| panic!("month_close：合同 {key} 没签"));
    // 规模线要叠加已接受的规则变化（任务 14：「考核提高规模目标」这类单方改）
    let scale_line = m.scale_min_daily_done + accepted_effects(st, key).scale_min_daily_done_add;
    let c = &mut st.contracts[i];
    let nights = c.month.nights.max(1) as f64;
    let items = [
        c.month.done as f64 / nights >= scale_line,
        c.month.accidents <= m.safety_max_accidents,
        cover >= m.gov_min_manager_cover,
        c.month.orders == 0 || (c.month.complaints as f64 / c.month.orders as f64) <= m.complaint_max_rate,
        c.month.solicit_hits == 0,
    ];
    let passed = items.iter().filter(|x| **x).count() as u8;
    let before = c.tier;
    c.tier = m.tier_by_passed[passed as usize];
    c.month = Default::default();
    let card = ScoreCard {
        key: key.to_string(),
        passed,
        items,
        tier_before: before,
        tier_after: c.tier,
    };
    st.morning_q.insert(
        0,
        MorningCard::ContractScore {
            key: card.key.clone(),
            passed: card.passed,
            items: card.items,
            tier_before: card.tier_before,
            tier_after: card.tier_after,
        },
    );
    card
}

/// 月度考核的一张结账卡（命令层与测试共用）。
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreCard {
    pub key: String,
    pub passed: u8,
    pub items: [bool; 5],
    pub tier_before: u8,
    pub tier_after: u8,
}

/// 平台单上发生伤人重事故：当场清退，本章不能再签（历史线 D8 #4）。
pub fn on_heavy_accident(st: &mut State, key: &str) {
    if !cfg().contracts.monthly.heavy_accident_expels {
        return;
    }
    st.contracts.retain(|c| c.key != key);
    if !st.contract_banned.iter().any(|k| k == key) {
        st.contract_banned.push(key.to_string());
    }
}

/// 一份合同当前生效的佣金比例：按考核档位 + 已接受的规则 + 跳年里直接生效的调整（任务 14）。
pub fn commission_of(st: &State, key: &str) -> Option<f64> {
    let c = signed(st, key)?;
    let d = def(key)?;
    Some(d.commission_by_tier[c.tier as usize] + c.commission_shift)
}

/// 已接受的规则变化叠加出的效果（考核规模线的加项等；任务 14）。
pub fn accepted_effects(st: &State, key: &str) -> crate::config::RuleEffect {
    let mut e = crate::config::RuleEffect::default();
    let Some(c) = signed(st, key) else { return e };
    for id in &c.applied_rules {
        if let Some(rc) = cfg().contracts.rule_changes.iter().find(|r| r.id == *id) {
            e.scale_min_daily_done_add += rc.effect.scale_min_daily_done_add;
        }
    }
    e
}

/// 到日子了就推通知卡（任务 14）：规则变化的 date 当天、合同已签时，
/// 插 `ContractNotice` 到晨间队首，记 `pending_notice` 和答复截止。
pub fn push_due_notices(st: &mut State) {
    let changes: Vec<(u32, String)> = cfg()
        .contracts
        .rule_changes
        .iter()
        .filter(|rc| st.date == city::calendar::ordinal(rc.date.y, rc.date.m, rc.date.d).unwrap_or(u32::MAX))
        .map(|rc| (rc.id, rc.contract.clone()))
        .collect();
    let deadline = st.day + cfg().contracts.notice_nights;
    for (id, key) in changes {
        let Some(c) = signed_mut(st, &key) else { continue };
        if c.pending_notice.is_some() {
            continue;
        }
        c.pending_notice = Some(id);
        c.notice_deadline = Some(deadline);
        st.morning_q.insert(0, MorningCard::ContractNotice { id });
    }
}

/// 夜末（任务 14）：通知过了答复截止还没答复 → 视为接受。
pub fn notice_tick(st: &mut State) {
    let Some(key) = signed_pending(st) else { return };
    let Some(deadline) = signed(st, &key).and_then(|c| c.notice_deadline) else { return };
    if st.day >= deadline {
        apply_notice(st, &key);
    }
}

/// 已签且等答复的合同 key；没有则 None。
fn signed_pending(st: &State) -> Option<String> {
    st.contracts.iter().find(|c| c.pending_notice.is_some()).map(|c| c.key.clone())
}

/// 处理一份合同待答复的通知（任务 14）：接受 = 效果记进 applied_rules；
/// 拒绝 = 解约（保证金不退），通知卡一并摘掉。
pub fn answer_notice(st: &mut State, accept: bool) -> Result<(), CmdError> {
    let key = signed_pending(st).ok_or(CmdError::NoNotice)?;
    if accept {
        apply_notice(st, &key);
    } else {
        terminate(st, &key)?;
        st.morning_q
            .retain(|card| !matches!(card, MorningCard::ContractNotice { .. }));
    }
    Ok(())
}

/// 接受一条待答复的规则：记进 applied_rules、清掉待答复状态和队列里的卡。
fn apply_notice(st: &mut State, key: &str) {
    let Some(c) = signed_mut(st, key) else { return };
    let Some(id) = c.pending_notice.take() else { return };
    c.notice_deadline = None;
    if !c.applied_rules.contains(&id) {
        c.applied_rules.push(id);
    }
    st.morning_q
        .retain(|card| !matches!(card, MorningCard::ContractNotice { .. }));
}

fn signed_mut<'a>(st: &'a mut State, key: &str) -> Option<&'a mut ContractState> {
    st.contracts.iter_mut().find(|c| c.key == key)
}

/// 签约时筛司机（历史线任务 16 / D8）：不新加年龄字段，按 `fnv1a64(driver.id, map_seed)`
/// 的确定性哈希排序取前 `floor(司机数 × reject_ratio)` 个，标记「被筛掉」——
/// 同一个存档永远筛同几个人。被筛的司机不接平台导流单，仍接自家电话单。
fn screen_drivers(st: &mut State, d: &ContractDef) {
    let Some(screen) = &d.screen else { return };
    let n = st.drivers.len();
    let k = ((n as f64) * screen.reject_ratio).floor() as usize;
    if k == 0 || n == 0 {
        return;
    }
    let seed = st.map_seed;
    let mut order: Vec<(u64, usize)> = st
        .drivers
        .iter()
        .enumerate()
        .map(|(i, drv)| (simcore::hash::fnv1a64(format!("screen:{}:{}", drv.id, seed).as_bytes()), i))
        .collect();
    order.sort_by_key(|(h, _)| *h);
    for &(_, i) in order.iter().take(k) {
        st.drivers[i].screened = true;
    }
}

/// 不得招揽的检查核心（任务 14 / D8 #8）：签了合同的运营商，`solicit_ops` 里有开着的
/// 运营手段就按 `solicit_detect_p` 摇一次。命中的记 hits 和月考核合规项；累计到
/// `solicit_max` 当场清退（本章不能再签）。**不记现金**——夜里由调用方走
/// `record_night_cash`。返回 (合同 key, 罚款额) 列表。
pub fn solicit_due(st: &mut State, rng: &mut Rng) -> Vec<(String, i64)> {
    let keys: Vec<String> = st.contracts.iter().map(|c| c.key.clone()).collect();
    let mut hits = Vec::new();
    for key in keys {
        let Some(d) = def(&key) else { continue };
        let soliciting = d.solicit_ops.iter().any(|op| st.ops.get(op).copied().unwrap_or(false));
        if !soliciting || rng.frac() >= d.solicit_detect_p {
            continue;
        }
        let (fine, max) = (d.solicit_fine, d.solicit_max);
        let Some(c) = signed_mut(st, &key) else { continue };
        c.solicit_hits += 1;
        c.month.solicit_hits += 1;
        let expelled = c.solicit_hits >= max;
        hits.push((key.clone(), fine));
        if expelled {
            on_heavy_accident(st, &key); // 清退（复用禁签逻辑）
        }
    }
    hits
}

/// 白天/测试用的不得招揽检查：直接按白天流水记罚款。命中返回 true。
pub fn solicit_check(st: &mut State, rng: &mut Rng) -> bool {
    let hits = solicit_due(st, rng);
    let caught = !hits.is_empty();
    for (_, fine) in hits {
        st.record_day_cash(CashCat::ContractPenalty, -fine);
    }
    caught
}

/// 比对/测试用：对已签合同再跑一遍筛司机（不检查钱和状态，直接筛）。
#[doc(hidden)]
pub fn screen_drivers_for_test(st: &mut State, key: &str) {
    if let Some(d) = def(key) {
        screen_drivers(st, d);
    }
}

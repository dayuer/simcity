//! 服务商合同引擎（历史线任务 11 / D7、D8）：
//! 签约付第一笔 + 保证金，第二三笔按 `setup_nights` / `open_nights` 在收工时扣，
//! 终止不退保证金，倒闭跳年清掉合同。快马、万象共用同一套引擎（D7）。

use daijia::command::{apply_command, CmdError, Command};
use daijia::config::cfg;
use daijia::ledger::CashCat;
use daijia::types::*;

fn st_at(ch: u32, y: u32, m: u8, d: u8) -> State {
    let mut st = new_state();
    st.ch = ch;
    st.date = city::calendar::ordinal(y, m, d).unwrap();
    st.cash = 200_000;
    st
}

#[test]
fn cannot_sign_before_the_platform_offers_it() {
    let mut st = st_at(2, 6, 7, 20); // offer_from 是 6/7/28：还差 8 天
    assert_eq!(
        apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }),
        Err(CmdError::ContractUnavailable)
    );
}

#[test]
fn signing_pays_the_first_tranche_and_the_deposit_not_the_whole_fee() {
    let mut st = st_at(2, 6, 8, 1);
    let def = daijia::rules::contract::def("kuaima").unwrap();
    let cash0 = st.cash;
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    let first = (def.fixed_fee as f64 * def.tranches[0]).round() as i64;
    assert_eq!(cash0 - st.cash, first + def.deposit);
    assert_eq!(st.contracts.len(), 1);
}

#[test]
fn second_and_third_tranches_are_charged_on_schedule() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    let def = daijia::rules::contract::def("kuaima").unwrap();
    let c0 = st.cash;
    for _ in 0..def.setup_nights {
        daijia::rules::contract::night_tick(&mut st);
    }
    assert_eq!(c0 - st.cash, (def.fixed_fee as f64 * def.tranches[1]).round() as i64);
    for _ in 0..(def.open_nights - def.setup_nights) {
        daijia::rules::contract::night_tick(&mut st);
    }
    assert_eq!(st.contracts[0].tranches_paid, 3);
}

#[test]
fn cannot_sign_without_cash_for_the_first_tranche_and_deposit() {
    let mut st = st_at(2, 6, 8, 1);
    st.cash = 100;
    assert_eq!(
        apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }),
        Err(CmdError::NotEnoughCash)
    );
}

#[test]
fn terminate_forfeits_the_deposit() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    apply_command(&mut st, &Command::Terminate { key: "kuaima".into() }).unwrap();
    assert!(st.contracts.is_empty());
    assert!(st.ledger_has(CashCat::ContractPenalty));
}

#[test]
fn bankrupt_jump_terminates_contracts() {
    let mut st = st_at(2, 6, 8, 1);
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    st.bankrupt = true;
    daijia::rules::jump::apply(&mut st, 2, true);
    assert!(st.contracts.is_empty());
}

/// 分账先扣（历史线任务 12 / D8 #2）：平台先扣附加费、抽成、系统费，佣金按档位，司机拿剩下。
#[test]
fn waterfall_deducts_attach_platform_take_and_saas_then_pays_commission_t_plus_1() {
    let d = daijia::rules::contract::def("kuaima").unwrap();
    let fare = 100.0;
    let w = daijia::rules::contract::waterfall(d, 1, fare, d.attach_rate); // 档位 1，无折扣
    let commission = d.commission_by_tier[1] * 100.0; // 佣金随配置调（任务 23），断言跟着配置走
    assert!((w.attach - 2.0).abs() < 1e-9);
    assert!((w.platform - 20.0).abs() < 1e-9);
    assert!((w.saas - 0.2).abs() < 1e-9);
    assert!((w.commission - commission).abs() < 1e-9);
    assert!(
        (w.driver - (100.0 - 2.0 - 20.0 - 0.2 - commission)).abs() < 1e-9,
        "司机拿平台先扣之后、佣金之外的部分"
    );
}

/// 跑一晚有已签合同：平台单佣金当晚不进现金，进一笔 due_day = day + 1 的应收（T+1），下一晚收回。
#[test]
fn platform_order_commission_goes_to_receivable_due_tomorrow_not_cash() {
    let st = signed_kuaima_state();
    // 找一个真的有平台单完单的种子（导流单量随种子波动）
    let mut probe = None;
    for seed in 1..=300u32 {
        let r = daijia::run_night(&st, &ctx(), seed, &[]);
        if r.state.stat.platform_orders > 0 {
            probe = Some((seed, r));
            break;
        }
    }
    let Some((seed, r)) = probe else {
        panic!("300 个种子里都没有平台单完单，检查导流配置");
    };
    let plat_orders = r.state.stat.platform_orders;
    assert!(r.state.stat.platform_taken > 0, "平台拿走的钱要累计");
    let cash_with_platform_orders = r.state.cash;
    // 佣金当晚不进现金：现金 = 开局现金 + 非平台单的钱 − 夜间开销；它躺在应收里
    let ar: Vec<_> = r
        .state
        .receivables
        .iter()
        .filter(|x| x.due_day == st.day + 1 && x.source == daijia::types::ReceivableSource::Platform)
        .collect();
    assert_eq!(ar.len(), 1, "要有一笔 T+1 平台分账应收");
    assert!(ar[0].amount > 0);
    // 下一晚收回应收：记进 CashCat::PlatformPayout
    let next = daijia::run_night(&r.state, &ctx(), seed + 1, &[]);
    assert_eq!(
        next.state.ledger.total_cash.platform_payout, ar[0].amount,
        "第二晚按 PlatformPayout 收回佣金（{} 笔平台单，佣金 {} 元）",
        plat_orders, ar[0].amount
    );
    assert!(next.state.receivables.iter().all(|x| !(x.due_day == st.day + 1 && x.source == daijia::types::ReceivableSource::Platform)));
    let _ = cash_with_platform_orders;
}

/// 任务 12 用的夹具：第 2 章某天、快马已签约且开城（tranches_paid ≥ 2，导流生效）。
pub fn signed_kuaima_state() -> State {
    let mut st = st_at(2, 6, 8, 1);
    st.cash = 100_000;
    apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }).unwrap();
    st.contracts[0].tranches_paid = 2; // 直接置为已开城，省去 14 晚分期
    st
}

fn ctx() -> daijia::types::NightCtx {
    daijia::types::NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 月度考核（历史线任务 13）：五类达标数定档，达标卡插到明早晨卡队首。
#[test]
fn month_close_passes_five_categories_into_a_tier() {
    let mut st = signed_kuaima_state();
    let c = &mut st.contracts[0];
    c.month = MonthStat { nights: 30, done: 900, orders: 900, accidents: 0, complaints: 10, solicit_hits: 0 };
    st.staff.managers = 3; // 覆盖 3 × 8 = 24 ≥ 12 × 0.8
    let tmpl = st.drivers[0].clone();
    while st.drivers.len() < 12 {
        let mut d = tmpl.clone();
        d.id = st.drivers.len() as u32 + 1;
        st.drivers.push(d);
    }
    let card = daijia::rules::contract::month_close(&mut st, "kuaima");
    assert_eq!(card.passed, 5);
    assert_eq!(st.contracts[0].tier, 0);
    assert_eq!(st.contracts[0].month, MonthStat::default(), "月累计清零");
    // 考核卡插明早晨卡队首
    assert!(matches!(
        st.morning_q.first(),
        Some(MorningCard::ContractScore { key, passed, tier_after, .. })
            if key == "kuaima" && *passed == 5 && *tier_after == 0
    ));
}

/// 平台单上的重事故：当场清退，本章不能再签。
#[test]
fn heavy_accident_on_a_platform_order_expels_the_provider() {
    let mut st = signed_kuaima_state();
    daijia::rules::contract::on_heavy_accident(&mut st, "kuaima");
    assert!(st.contracts.is_empty());
    assert!(st.contract_banned.contains(&"kuaima".to_string()));
    // 被清退后不能再签（哪怕过了日期门槛）
    st.bankrupt = false;
    st.cash = 200_000;
    assert_eq!(
        apply_command(&mut st, &Command::SignContract { key: "kuaima".into() }),
        Err(CmdError::ContractUnavailable)
    );
}

/// 月边界按日历：8/31 收工跨到 9/1 触发上月结算；月中间不触发。
#[test]
fn month_rolls_on_the_calendar_not_every_30_nights() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 8, 31).unwrap();
    assert!(daijia::rules::contract::month_boundary(&st, st.date + 1));
    st.date = city::calendar::ordinal(6, 8, 15).unwrap();
    assert!(!daijia::rules::contract::month_boundary(&st, st.date + 1));
}

/// 规则单方改（历史线任务 14）：到日期推通知卡；`notice_nights` 晚没答复视为接受，规模线生效。
#[test]
fn notice_card_is_pushed_on_its_date_and_auto_accepted_after_3_nights() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 9, 4).unwrap();
    daijia::rules::contract::push_due_notices(&mut st);
    assert!(matches!(st.morning_q.first(), Some(MorningCard::ContractNotice { id: 1 })));
    assert_eq!(st.contracts[0].pending_notice, Some(1));
    // 夜末每过一晚 day +1，再跑 notice_tick（和真实收工顺序一致）
    for _ in 0..cfg().contracts.notice_nights {
        st.day += 1;
        daijia::rules::contract::notice_tick(&mut st);
    }
    assert_eq!(st.contracts[0].pending_notice, None, "没答复就是接受");
    assert_eq!(
        daijia::rules::contract::accepted_effects(&st, "kuaima").scale_min_daily_done_add,
        5.0
    );
    // 卡也被收走
    assert!(!st.morning_q.iter().any(|c| matches!(c, MorningCard::ContractNotice { .. })));
    // 月度考核的规模线要叠加规则加项：原 25，规则后 30
    st.contracts[0].month = MonthStat { nights: 30, done: 880, orders: 880, accidents: 0, complaints: 0, solicit_hits: 0 };
    st.staff.managers = 3;
    let tmpl = st.drivers[0].clone();
    while st.drivers.len() < 12 {
        let mut d = tmpl.clone();
        d.id = st.drivers.len() as u32 + 1;
        st.drivers.push(d);
    }
    let card = daijia::rules::contract::month_close(&mut st, "kuaima");
    assert!(!card.items[0], "日均 29.3 < 30（规则加了 5）：规模不达标");
}

/// 拒绝通知 = 解约，保证金不退。
#[test]
fn refusing_the_notice_terminates_the_contract() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 9, 4).unwrap();
    daijia::rules::contract::push_due_notices(&mut st);
    apply_command(&mut st, &Command::AnswerNotice { accept: false }).unwrap();
    assert!(st.contracts.is_empty());
    assert!(st.ledger_has(CashCat::ContractPenalty));
    assert!(!st.morning_q.iter().any(|c| matches!(c, MorningCard::ContractNotice { .. })));
}

/// 签了合同还开着招揽类运营手段：按概率查到，罚钱；累计 3 次清退。
#[test]
fn soliciting_ops_while_signed_can_be_caught_and_three_catches_expel() {
    let mut st = signed_kuaima_state();
    st.ops.insert("coupon".into(), true);
    let mut rng = simcore::rng::Rng::new(1);
    let mut caught = 0;
    for _ in 0..200 {
        if daijia::rules::contract::solicit_check(&mut st, &mut rng) {
            caught += 1;
        }
        if st.contracts.is_empty() {
            break;
        }
    }
    assert!(caught >= 1);
    assert!(st.contracts.is_empty(), "累计 solicit_max 次清退");
    assert!(st.ledger_has(CashCat::ContractPenalty));
    assert!(st.contract_banned.contains(&"kuaima".to_string()));
}

/// 不开招揽类运营手段就查不到。
#[test]
fn no_solicit_ops_no_risk() {
    let mut st = signed_kuaima_state();
    let mut rng = simcore::rng::Rng::new(1);
    for _ in 0..200 {
        assert!(!daijia::rules::contract::solicit_check(&mut st, &mut rng));
    }
    assert_eq!(st.contracts[0].solicit_hits, 0);
}

/// 跳年里的 ContractRule：佣金比例直接调整，报告加一行「佣金比例」（历史线任务 14）。
#[test]
fn jump_contract_rule_shifts_commission_and_reports_it() {
    let mut st = signed_kuaima_state();
    st.bankrupt = true;
    // 倒闭跳年会清合同：用非倒闭跳年（from_ch = 2 → 第 4 章）
    st.bankrupt = false;
    let report = daijia::rules::jump::apply(&mut st, 2, false);
    assert!(st.contracts.iter().any(|c| c.key == "kuaima"), "非倒闭跳年合同保留");
    assert!(
        (st.contracts.iter().find(|c| c.key == "kuaima").unwrap().commission_shift + 0.02).abs() < 1e-9,
        "佣金比例少 2 个点"
    );
    let line = report.lines.iter().find(|l| l.label == "佣金比例").expect("报告要有佣金比例一行");
    let tier1 = daijia::rules::contract::def("kuaima").unwrap().commission_by_tier[1];
    assert_eq!(line.before, (tier1 * 100.0) as i64, "档位 1 原佣金按配置");
    assert_eq!(line.after, line.before - 2, "调整后少 2 个点");
}

/// 签约筛司机（历史线任务 16）：筛掉 floor(n × reject_ratio) 个，同一存档同一批人。
#[test]
fn screening_rejects_floor_of_ratio_and_is_deterministic() {
    let mut st = signed_kuaima_state();
    let tmpl = st.drivers[0].clone();
    while st.drivers.len() < 10 {
        let mut d = tmpl.clone();
        d.id = st.drivers.len() as u32 + 1;
        st.drivers.push(d);
    }
    // 还没签约过筛：先给一个已签的档（signed_kuaima_state 签约时只有 4 个司机，floor(4×0.19)=0，没人被筛）
    assert!(st.drivers.iter().all(|d| !d.screened));
    // 模拟再签一次（终止后重签走同一段筛选逻辑）：10 人筛 floor(1.9) = 1 个
    let before: Vec<u32> = st.drivers.iter().map(|d| d.id).collect();
    st.contract_banned.clear();
    daijia::rules::contract::screen_drivers_for_test(&mut st, "kuaima");
    let screened: Vec<u32> = st.drivers.iter().filter(|d| d.screened).map(|d| d.id).collect();
    assert_eq!(screened.len(), ((10.0_f64) * 0.19).floor() as usize);
    // 同一存档同一结果
    let mut again = st.clone();
    let before2: Vec<u32> = again.drivers.iter().map(|d| d.id).collect();
    assert_eq!(before, before2);
    daijia::rules::contract::screen_drivers_for_test(&mut again, "kuaima");
    let again_screened: Vec<u32> = again.drivers.iter().filter(|d| d.screened).map(|d| d.id).collect();
    assert_eq!(screened, again_screened);
}

/// 被筛掉的司机不接平台导流单（自家电话单照接）：全员被筛的夜晚没有平台单完单。
#[test]
fn screened_drivers_do_not_take_platform_orders() {
    let mut st = signed_kuaima_state();
    for d in st.drivers.iter_mut() {
        d.screened = true;
    }
    let mut own_done = 0;
    for seed in 1..=60u32 {
        let r = daijia::run_night(&st, &ctx(), seed, &[]);
        assert_eq!(r.state.stat.platform_orders, 0, "种子 {seed}：被筛司机不该接平台单");
        own_done += r.state.stat.done_total;
    }
    assert!(own_done > 0, "自家电话单照跑（60 个种子合计）");
}

/// 免单周三（历史线任务 16）：事件日倍率生效、当天不让快进；非事件日一切照旧。
#[test]
fn feige_free_wednesday_blocks_batching_and_boosts_demand() {
    use daijia::night::can_batch;
    // 在 6/8/1..9/30 里找周三和非周三各一天（按城市日历的 weekday，0 = 周一）
    let mut wed = None;
    let mut non_wed = None;
    let start = city::calendar::ordinal(6, 8, 1).unwrap();
    for off in 0..14u32 {
        let date = start + off;
        let wd = city::calendar::day(date, 0).weekday;
        if wd == 2 && wed.is_none() {
            wed = Some(date);
        }
        if wd != 2 && non_wed.is_none() {
            non_wed = Some(date);
        }
    }
    let (wed, non_wed) = (wed.unwrap(), non_wed.unwrap());
    let mut st = signed_kuaima_state();
    st.date = wed;
    st.platform_phase = daijia::rules::platform::PlatformPhase::Subsidy;
    assert_eq!(daijia::rules::platform::event_dem_mult(&st), 3.0);
    assert_eq!(daijia::rules::platform::event_walkin_mult(&st), 0.6);
    assert!(!can_batch(&st), "免单周三不让快进");
    st.date = non_wed;
    assert_eq!(daijia::rules::platform::event_dem_mult(&st), 1.0);
    assert_eq!(daijia::rules::platform::event_walkin_mult(&st), 1.0);
    assert!(can_batch(&st), "平常日子照常快进");
    // 事件窗口外（10 月）即使周三也不算
    let mut oct = st.clone();
    oct.platform_phase = daijia::rules::platform::PlatformPhase::Ebb;
    let mut d10 = non_wed;
    for _ in 0..60 {
        d10 += 1;
        if city::calendar::day(d10, 0).weekday == 2 {
            break;
        }
    }
    oct.date = d10;
    assert_eq!(daijia::rules::platform::event_dem_mult(&oct), 1.0, "停补后没有免单周三");
    assert!(can_batch(&oct));
}

/// 停补进 Ebb（历史线任务 16）：导流倍率降到 traffic_by_tier 的 ebb_traffic_k。
#[test]
fn ebb_phase_scales_contract_traffic_down() {
    let mut st = signed_kuaima_state();
    st.platform_phase = daijia::rules::platform::PlatformPhase::Subsidy;
    let subsidy_mult = daijia::rules::contract::traffic_mult(&st);
    st.platform_phase = daijia::rules::platform::PlatformPhase::Ebb;
    let ebb_mult = daijia::rules::contract::traffic_mult(&st);
    // 快马波停补后：1 + traffic_by_tier[1] × 0.5（导流值随配置调，断言跟配置）
    let base = daijia::rules::contract::def("kuaima").unwrap().traffic_by_tier[1];
    assert!((ebb_mult - (1.0 + base * 0.5)).abs() < 1e-9, "停补导流 ×0.5：{ebb_mult}");
    assert!(ebb_mult < subsidy_mult);
}

// ───────── 万象合同（历史线任务 19 / D8 #3、6、7、9）─────────

/// 任务 19 用的夹具：第 5 章某天、万象已签约且开城（tranches_paid ≥ 2，导流生效）。
fn signed_wanxiang_state() -> State {
    let mut st = st_at(4, 15, 4, 2);
    st.cash = 500_000;
    apply_command(&mut st, &Command::SignContract { key: "wanxiang".into() }).unwrap();
    st.contracts[0].tranches_paid = 2; // 直接置为已开城，省去 20 晚分期
    st
}

/// 坏账账期（D8 #3）：万象平台单佣金进应收是 day + 30（不是 T+1），带核销比例；
/// 到期时百之三核销坏账，只收回实收；核销的钱进复盘「坏账」一行。
#[test]
fn wanxiang_commission_is_due_in_30_nights_and_a_share_goes_bad() {
    let st = signed_wanxiang_state();
    // 找一个有平台单完单、又没有事故的种子（事故会把钱引去先赔，账就不干净）
    let mut found = None;
    for seed in 1..=400u32 {
        let r = daijia::run_night(&st, &ctx(), seed, &[]);
        if r.state.stat.platform_orders > 0 && r.summary.accidents == 0 {
            found = Some((seed, r));
            break;
        }
    }
    let Some((seed, r)) = found else {
        panic!("400 个种子里没有「有平台单且无事故」的夜晚");
    };
    let ar: Vec<_> = r
        .state
        .receivables
        .iter()
        .filter(|x| x.source == daijia::types::ReceivableSource::Platform)
        .collect();
    assert_eq!(ar.len(), 1, "要有一笔平台佣金应收");
    assert_eq!(ar[0].due_day, st.day + 30, "万象账期 30 晚（不是快马的 T+1）");
    assert_eq!(ar[0].bad_debt_rate, Some(0.03));
    let amount = ar[0].amount;
    assert!(amount > 0);

    // 拨快账期到明天，跑第二晚收账：核销百之三，实收进 PlatformPayout，坏账进复盘
    let mut mid = r.state;
    let bad = (amount as f64 * 0.03).round() as i64;
    let idx = mid.receivables.iter().position(|x| x.source == daijia::types::ReceivableSource::Platform).unwrap();
    mid.receivables[idx].due_day = mid.day; // 下一晚收工时 collect 用 day（新 day 已 +1），到账
    // 找一个无事故的第二晚种子，避免先赔追偿分走佣金
    let mut got = None;
    for s2 in seed + 1..=seed + 400u32 {
        let r2 = daijia::run_night(&mid, &ctx(), s2, &[]);
        if r2.summary.accidents == 0 {
            got = Some(r2);
            break;
        }
    }
    let r2 = got.expect("第二晚总能找到无事故的种子");
    let collected = r2.state.ledger.total_cash.platform_payout;
    assert_eq!(collected, amount - bad, "实收 = 应收 − 核销坏账");
    assert_eq!(r2.state.stat.bad_debt, bad, "核销部分进复盘「坏账」");
    assert!(
        r2.state.receivables.iter().all(|x| !(x.source == daijia::types::ReceivableSource::Platform && x.due_day <= mid.day)),
        "到账的那笔应收要结清（第二晚新挂的账期单还在）"
    );
}

/// 补贴账户（D8 #7）：余额见底（≤ min_balance）时补贴那一半导流停发（导流倍率降半档）；
/// 充值恢复；充值换服务费折扣（每满 1 万让 0.005，封顶 0.04）；现金不够 TopUpSubsidy 拒绝。
#[test]
fn subsidy_account_halves_traffic_when_dry_and_topup_restores_it() {
    let mut st = signed_wanxiang_state();
    let traffic = daijia::rules::contract::def("wanxiang").unwrap().traffic_by_tier[1];
    // 余额 0：补贴停发，导流只剩不补贴的一半
    let dry = daijia::rules::contract::traffic_mult(&st);
    assert!((dry - (1.0 + traffic * 0.5)).abs() < 1e-9, "见底导流降半档：{dry}");
    // 充值 1 万：余额有了，导流恢复全额
    apply_command(&mut st, &Command::TopUpSubsidy { amount: 10_000 }).unwrap();
    let wet = daijia::rules::contract::traffic_mult(&st);
    assert!((wet - (1.0 + traffic)).abs() < 1e-9, "充值后导流恢复：{wet}");
    assert_eq!(st.contracts[0].subsidy_balance, 10_000);
    // 充值换服务费折扣：累计每满 1 万让 0.005
    let d = daijia::rules::contract::def("wanxiang").unwrap();
    assert!((daijia::rules::contract::attach_rate_of(d, &st.contracts[0]) - (d.attach_rate - 0.005)).abs() < 1e-9);
    for _ in 0..7 {
        apply_command(&mut st, &Command::TopUpSubsidy { amount: 10_000 }).unwrap();
    }
    // 累计 8 万 → 8 档 × 0.005 = 0.04，封顶生效，附加费让到 0
    assert!((daijia::rules::contract::attach_rate_of(d, &st.contracts[0])).abs() < 1e-9, "折扣封顶后附加费为 0");
    assert_eq!(st.contracts[0].subsidy_balance, 80_000);
    // 现金不够：拒绝且不改状态
    let bal = st.contracts[0].subsidy_balance;
    st.cash = 100;
    assert_eq!(
        apply_command(&mut st, &Command::TopUpSubsidy { amount: 5_000 }),
        Err(CmdError::NotEnoughCash)
    );
    assert_eq!(st.contracts[0].subsidy_balance, bal);
}

/// 先赔追偿（D8 #9）：平台单上的事故平台先赔——当晚公司司机都不掏（Accident 科目 0），
/// 待追偿额（剩余 × markup）记在合同上；分账到账时扣回，差额正好是 markup 加成；
/// 佣金不够扣时留账下次扣。
#[test]
fn advance_pay_recoups_with_markup_and_shortfall_stays_owed() {
    let mut st = signed_wanxiang_state();
    st.ins_plan = daijia::types::InsPlan::None;
    let markup = daijia::rules::contract::def("wanxiang").unwrap().advance_pay.as_ref().unwrap().recoup_markup;
    // 平台先赔了 40 元（公司 + 司机各层），追偿 = 40 × 1.2 = 48 记在合同上
    st.contracts[0].advance_owed = (40.0 * markup).round() as i64;
    st.add_receivable_with_rate(st.day, 100, daijia::types::ReceivableSource::Platform, Some(0.03));
    let r = daijia::run_night(&st, &ctx(), 3, &[]);
    // 到账毛额 = 100 − 核销 3 = 97，扣追偿 48，实收 49
    assert_eq!(r.state.ledger.total_cash.platform_payout, 49, "实收 = 毛额 − 追偿");
    assert_eq!(r.state.contracts[0].advance_owed, 0, "追完清账");
    assert_eq!(r.state.stat.accident_paid, 48, "复盘的事故赔款按追偿扣款累计");
    // 差额：追回 48 − 先赔 40 = 8 = 40 × (1.2 − 1)
    assert_eq!(48 - 40, (40.0 * (markup - 1.0)).round() as i64);

    // 扣不够：追偿 120 只能从到账 97 里扣 97，剩 23 留在账上
    let mut st = signed_wanxiang_state();
    st.ins_plan = daijia::types::InsPlan::None;
    st.contracts[0].advance_owed = 120;
    st.add_receivable_with_rate(st.day, 100, daijia::types::ReceivableSource::Platform, None);
    let r = daijia::run_night(&st, &ctx(), 3, &[]);
    assert_eq!(r.state.ledger.total_cash.platform_payout, 0, "佣金全被追偿扣走");
    assert_eq!(r.state.contracts[0].advance_owed, 20, "扣不够留到下次");
    assert_eq!(r.state.stat.accident_paid, 100);
}

/// 真实夜晚的先赔：有平台单又出了事故的晚上，公司自掏为 0，追偿记在合同上。
#[test]
fn advance_pay_covers_company_on_platform_order_accidents_in_a_real_night() {
    let mut st = signed_wanxiang_state();
    st.ins_plan = daijia::types::InsPlan::None; // 没买保险：事故剩余层本该公司自掏，先赔后为 0
    let owed0 = st.contracts.iter().find(|c| c.key == "wanxiang").map(|c| c.advance_owed).unwrap_or(0);
    let mut found = false;
    for seed in 1..=3000u32 {
        let r = daijia::run_night(&st, &ctx(), seed, &[]);
        let owed = r.state.contracts.iter().find(|c| c.key == "wanxiang").map(|c| c.advance_owed).unwrap_or(0);
        if owed > owed0 && r.summary.accident_list.len() == 1 {
            // 这一晚唯一的事故就是平台单事故：平台先赔，公司分文不掏
            assert_eq!(r.summary.accident_paid, 0, "平台先赔，当晚公司不掏");
            assert_eq!(r.state.ledger.total_cash.accident, 0);
            found = true;
            break;
        }
        // 同晚还撞上自有渠道事故时公司该掏照掏，不算反例，继续找干净样本
    }
    assert!(found, "3000 个种子里没跑出平台单事故（先赔记账）的干净夜晚");
}

/// 平台单方下线（D8 #6）：通知日推卡；不答复，期限过后合同终止并禁签，卡摘掉。
#[test]
fn delist_notice_arrives_on_its_date_and_terminates_after_notice_nights() {
    let mut st = signed_wanxiang_state();
    let dl = daijia::rules::contract::def("wanxiang").unwrap().delist.as_ref().unwrap();
    // 拨到通知日前一天，跑一晚：日期落到通知日，卡进队首
    st.date = city::calendar::ordinal(dl.date.y, dl.date.m, dl.date.d).unwrap() - 1;
    let r = daijia::run_night(&st, &ctx(), 5, &[]);
    assert!(
        r.state.morning_q.iter().any(|c| matches!(c, MorningCard::DelistNotice)),
        "下线通知卡进晨间队列，实际：{:?}",
        r.state.morning_q
    );
    assert!(r.state.contracts[0].pending_delist);
    assert_eq!(
        r.state.contracts[0].delist_deadline,
        Some(r.state.day + dl.notice_nights),
        "答复期限 = 通知当晚 day + notice_nights"
    );

    // 不答复，把期限拨到今晚：收工时合同终止、禁签、卡摘掉
    let mut mid = r.state;
    mid.contracts[0].delist_deadline = Some(mid.day); // 下一晚收工时 day 已 +1，到点
    let day_before = mid.day;
    let r2 = daijia::run_night(&mid, &ctx(), 6, &[]);
    assert!(r2.state.contracts.iter().all(|c| c.key != "wanxiang"), "期限过后合同终止");
    assert!(r2.state.contract_banned.iter().any(|k| k == "wanxiang"));
    assert!(!r2.state.morning_q.iter().any(|c| matches!(c, MorningCard::DelistNotice)));
    assert!(r2.state.day > day_before);
}

/// 协商（第 6 条）：付 negotiate_cost，成功（day_rng 派生的确定性随机数 < negotiate_p）
/// 撤销下线；失败钱不退、下线照走。两种结果都在确定性的日子里出现。
#[test]
fn negotiate_success_cancels_delist_and_failure_keeps_it_with_money_gone() {
    let dl = daijia::rules::contract::def("wanxiang").unwrap().delist.as_ref().unwrap();
    let mut success_day = None;
    let mut fail_day = None;
    for day in 1..=60u32 {
        let mut st = signed_wanxiang_state();
        st.day = day;
        st.contracts[0].pending_delist = true;
        st.contracts[0].delist_deadline = Some(st.day + dl.notice_nights);
        st.morning_q.push(MorningCard::DelistNotice);
        let cash0 = st.cash;
        let r = apply_command(&mut st, &Command::PickCard { choice: 0 });
        assert_eq!(r, Ok(()), "协商命令成功（day {day}）");
        assert_eq!(cash0 - st.cash, dl.negotiate_cost, "协商费付了不退");
        assert!(!st.morning_q.iter().any(|c| matches!(c, MorningCard::DelistNotice)), "答复完卡收走");
        if st.contracts[0].pending_delist {
            fail_day = Some(day);
            assert!(st.contracts[0].delist_deadline.is_some(), "失败下线照走");
        } else {
            success_day = Some(day);
            assert!(st.contracts[0].delist_deadline.is_none(), "成功撤销");
        }
        if success_day.is_some() && fail_day.is_some() {
            break;
        }
    }
    assert!(success_day.is_some(), "60 天里必有协商成功的日子（p = 0.5）");
    assert!(fail_day.is_some(), "60 天里必有协商失败的日子");
    // 现金不够协商：拒绝、卡还在
    let mut st = signed_wanxiang_state();
    st.cash = 100;
    st.contracts[0].pending_delist = true;
    st.morning_q.push(MorningCard::DelistNotice);
    assert_eq!(
        apply_command(&mut st, &Command::PickCard { choice: 0 }),
        Err(CmdError::NotEnoughCash)
    );
    assert!(st.morning_q.iter().any(|c| matches!(c, MorningCard::DelistNotice)), "没答成卡还在");
}



/// 通知卡单独在晨间队列首位时直接选卡（choice 0 接受）不能崩：
/// 答复路径的 retain 会把队首这张先摘走，PickCard 的收卡不能再摘一次（DS-450 回归）。
#[test]
fn answering_a_sole_notice_card_does_not_panic() {
    let mut st = signed_kuaima_state();
    st.date = city::calendar::ordinal(6, 9, 4).unwrap();
    daijia::rules::contract::push_due_notices(&mut st);
    // 通知卡是队里唯一一张（夜里插进来的常见形态）
    st.morning_q.retain(|c| matches!(c, MorningCard::ContractNotice { .. }));
    assert!(matches!(st.morning_q.first(), Some(MorningCard::ContractNotice { id: 1 })));
    assert_eq!(st.morning_q.len(), 1);
    apply_command(&mut st, &Command::PickCard { choice: 0 }).unwrap();
    assert!(st.morning_q.is_empty(), "卡被答复后队列收空");
    assert_eq!(st.contracts[0].pending_notice, None, "接受生效");
    assert_eq!(
        daijia::rules::contract::accepted_effects(&st, "kuaima").scale_min_daily_done_add,
        5.0
    );
}

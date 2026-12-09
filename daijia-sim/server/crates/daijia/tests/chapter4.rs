//! 第 4 章固定日期的全城事故、慰问拍板卡与保险月度在真实夜晚里的衔接
//! （历史线任务 18；第 4 章按江城九年，日期 9 月 12 日是史料锚点）。
//! 保险计费与免责的完整用例在 tests/insurance.rs。

use daijia::command::{apply_command, CmdError, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::{insurance, jump};
use daijia::types::{new_state, InsPlan, MorningCard, NightCtx};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

fn fatal_ordinal() -> u32 {
    let f = &cfg().chapter_events.fatal;
    city::calendar::ordinal(f.date.y, f.date.m, f.date.d).expect("fatal.date 是合法的江城日期")
}

/// 出事日凌晨属于前一晚：那晚收工（date +1 到出事日）后，慰问拍板卡插到晨间卡队首。
/// 换个日期跑同一片种子，不出卡——事故只钉在江城九年 9 月 12 日。
#[test]
fn the_fatal_night_queues_the_condolence_card() {
    let day = fatal_ordinal();
    let mut st = new_state();
    st.ch = 3; // 第 4 章「居间」
    st.date = day - 1;
    let r = run_night(&st, &ctx(), 7, &[]);
    assert_eq!(r.state.date, day);
    assert!(
        matches!(r.state.morning_q.first(), Some(MorningCard::Condolence)),
        "出事那晚收工后应插慰问拍板卡，实际队首：{:?}",
        r.state.morning_q.first()
    );
    // 卡进队列（同一天可能和别的卡并排，顺序由插入先后定）

    // 别的日期不出卡
    let mut st2 = new_state();
    st2.ch = 3;
    st2.date = day - 2;
    let r2 = run_night(&st2, &ctx(), 7, &[]);
    assert_ne!(r2.state.date, day);
    assert!(!r2.state.morning_q.iter().any(|c| matches!(c, MorningCard::Condolence)));
}

/// 慰问拍板卡的三个选项（历史线任务 18 的表）：慰问金花钱涨士气、按平台流程掉士气、
/// 全员加意外险付一份包月并生效。钱不够时拒绝且卡还在，可以改选。
#[test]
fn condolence_card_options_pay_and_move_morale() {
    let f = &cfg().chapter_events.fatal;
    let day = fatal_ordinal();
    let mut st = new_state();
    st.date = day; // 出事那晚收工后的早上
    insurance::maybe_fatal(&mut st);
    assert!(matches!(st.morning_q.first(), Some(MorningCard::Condolence)));
    let morale0: Vec<i64> = st.drivers.iter().map(|d| d.morale).collect();

    // 选项 1「按平台保险流程走」：不出钱，全员士气跌
    let cash0 = st.cash;
    assert_eq!(apply_command(&mut st, &Command::PickCard { choice: 1 }), Ok(()));
    assert!(st.morning_q.iter().all(|c| !matches!(c, MorningCard::Condolence)), "选完收卡");
    for (d, m0) in st.drivers.iter().zip(&morale0) {
        assert_eq!(d.morale, (m0 - f.morale_loss).clamp(0, 100));
    }
    assert_eq!(st.cash, cash0);

    // 选项 0「给家属慰问金」：出 condolence_amount，全员士气涨，口碑不动
    let mut st = new_state();
    st.cash = 50_000;
    st.date = day;
    let cash0 = st.cash;
    let rating0 = st.rating;
    insurance::maybe_fatal(&mut st);
    assert_eq!(apply_command(&mut st, &Command::PickCard { choice: 0 }), Ok(()));
    assert_eq!(st.cash, cash0 - f.condolence_amount);
    assert_eq!(st.ledger.total_cash.events, -f.condolence_amount);
    for (d, m0) in st.drivers.iter().zip(&morale0) {
        assert_eq!(d.morale, (m0 + f.morale_gain).clamp(0, 100));
    }
    assert_eq!(st.rating, rating0, "慰问金不动口碑");

    // 选项 2「给全体司机加意外险」：付一份一个月的按人包月，包月计划生效
    let mut st = new_state();
    st.cash = 50_000;
    st.date = day;
    let cash0 = st.cash;
    insurance::maybe_fatal(&mut st);
    assert_eq!(apply_command(&mut st, &Command::PickCard { choice: 2 }), Ok(()));
    let premium = cfg().insurance.monthly_per_head * st.drivers.len() as i64;
    assert_eq!(st.cash, cash0 - premium);
    assert_eq!(st.ledger.total_cash.ins_premium, -premium);
    assert_eq!(st.ins_premium_month, premium, "包月保费进当月保费账");
    assert_eq!(st.ins_plan, InsPlan::MonthlyPerHead);
    assert!(st.drivers.iter().all(|d| insurance::covers(&st, d.id)), "全体司机在保");
}

/// 保险的其他口子走命令：SetInsurance 买/换/停；解约后买不了；跳年换保险方清掉解约
/// （历史线任务 18 的验收项：跳年清 ins_dropped）。
#[test]
fn set_insurance_command_and_jump_clear_the_drop() {
    let mut st = new_state();
    // 买按单 / 换包月 / 停保
    assert_eq!(apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::PerOrder }), Ok(()));
    assert_eq!(st.ins_plan, InsPlan::PerOrder);
    assert_eq!(
        apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::MonthlyPerHead }),
        Ok(())
    );
    assert_eq!(st.ins_plan, InsPlan::MonthlyPerHead);
    assert_eq!(apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::None }), Ok(()));
    assert_eq!(st.ins_plan, InsPlan::None);

    // 解约后买不了
    st.ins_dropped = true;
    assert_eq!(
        apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::PerOrder }),
        Err(CmdError::InsDropped)
    );
    assert_eq!(st.ins_plan, InsPlan::None, "被拒的命令不改状态");

    // 跳年：保险方换了一家，解约清掉、月账清零（出险次数跟司机留档）
    st.ins_claims_month = 999;
    st.ins_premium_month = 888;
    st.ins_bad_months = 2;
    let ch = st.ch;
    let report = jump::apply(&mut st, ch, false);
    assert!(report.years >= 1);
    assert!(!st.ins_dropped, "跳年清 ins_dropped：保险方换了一家");
    assert_eq!((st.ins_claims_month, st.ins_premium_month, st.ins_bad_months), (0, 0, 0));
    assert_eq!(apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::PerOrder }), Ok(()));
}

/// 月度衔接：把存档拨到月末开一晚，跨月时包月保费进公司现金账（InsPremium 科目），
/// 按单计划月结不收钱（保费单晚逐单代扣）。
#[test]
fn monthly_premium_crosses_the_month_boundary_in_a_real_night() {
    // 月末：出事日的前一天是 9 月 11 日，不是月末；找个确定的月末——10 月 31 日
    let Some(eom) = city::calendar::ordinal(9, 10, 31) else { panic!("合法日期") };
    assert_ne!(
        city::calendar::day(eom, city::MAP_SEED).month,
        city::calendar::day(eom + 1, city::MAP_SEED).month,
        "10 月 31 日过完夜应跨月"
    );
    let mut st = new_state();
    st.ch = 3;
    st.date = eom;
    st.ins_plan = InsPlan::MonthlyPerHead;
    let cash0 = st.cash;
    let r = run_night(&st, &ctx(), 11, &[]);
    let premium = cfg().insurance.monthly_per_head * r.state.drivers.len() as i64;
    assert_eq!(r.state.ledger.total_cash.ins_premium, -premium, "跨月收包月保费");
    assert_eq!(r.summary.flow.ins_premium, -premium, "保费记在当晚现金流里");
    // 现金守恒：保费在 flow 里，从公司现金里扣（含在 flow.net() 中）
    assert_eq!(r.state.cash, cash0 + r.summary.flow.net());
    assert_eq!(r.state.ins_premium_month, premium, "保费进了新月账");

    // 按单计划：跨月不收公司保费；这一晚代扣的保费随旧月一起结掉，新月账从 0 起
    let mut st = new_state();
    st.ch = 3;
    st.date = eom;
    st.ins_plan = InsPlan::PerOrder;
    let r = run_night(&st, &ctx(), 11, &[]);
    assert_eq!(r.state.ledger.total_cash.ins_premium, 0);
    assert_eq!(r.state.ins_premium_month, 0, "旧月的保费账随跨月结清");

    // 不跨月的普通一晚：按单保费逐单进当月账（月底拿它和理赔算赔付率）
    let mut st = new_state();
    st.ch = 3;
    st.ins_plan = InsPlan::PerOrder;
    let r = run_night(&st, &ctx(), 11, &[]);
    assert_ne!(r.done, 0);
    assert_eq!(r.state.ins_premium_month, i64::from(r.done) * cfg().insurance.per_order,
        "按单保费逐单进当月账");
    assert_eq!(r.summary.ins, r.state.ins_premium_month, "结算行的保险数就是当月代扣合计");
}

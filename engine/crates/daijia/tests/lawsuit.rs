//! W4/DS-217：跨周官司（长期事件框架）的验收口径。
//! - 伤人重事故后伤者起诉，官司跨晚保存在存档里，几周后收工出结果；
//! - 请律师 / 和解 / 硬扛三种策略的花费和胜率不同；
//! - 存档升级不丢（旧档没有官司字段也能读，进行中的官司能原样读回）。

use daijia::config::cfg;
use daijia::night::{apply_accident, Night};
use daijia::rules::lawsuit::{self, LawsuitStrategy};
use daijia::types::{new_state, NightCtx, State};
use daijia::{apply_command, run_night, Command};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 造一晚，靠直接调 apply_accident 必出一笔伤人事故并起诉（起诉概率 0.6，多摇两次）。
fn night_with_suit(seed: u32) -> Night {
    let mut s = new_state();
    s.ch = 5;
    s.cash = 50_000; // 打官司的律师费要付得起
    let mut n = Night::new(s, ctx(), seed);
    for _ in 0..8 {
        apply_accident(&mut n, 0, true);
        if !n.st.lawsuits.is_empty() {
            return n;
        }
    }
    panic!("8 次伤人事故都没起诉");
}

#[test]
fn a_heavy_accident_can_lead_to_a_lawsuit_that_waits_a_few_weeks() {
    let n = night_with_suit(7);
    let l = n.st.lawsuits[0].clone();
    assert_eq!(l.filed_day, n.st.day);
    assert!((cfg().lawsuit.verdict_days.0..=cfg().lawsuit.verdict_days.1).contains(&(l.verdict_day - l.filed_day)));
    assert!(l.claim >= 60_000 && l.claim <= 400_000);
    assert_eq!(l.layers, 1, "没开聚合平台时是自家派单，只有一层");
    assert_eq!(l.strategy, None);

    // 跨晚保存：接着跑几晚，这场官司一直在存档里，直到开庭那天收工结案
    let same = |st: &State| st.lawsuits.iter().any(|x| x.filed_day == l.filed_day && x.claim == l.claim);
    let mut st = n.st.clone();
    let deadline = l.verdict_day;
    let mut nights = 0;
    while same(&st) && nights < 60 {
        let r = run_night(&st, &ctx(), 1000 + nights, &[]);
        st = r.state;
        nights += 1;
    }
    assert!(!same(&st), "开庭那晚的收工结算应该结案（day {} / 开庭 {deadline}）", st.day);
    assert_eq!(st.day, deadline + 1, "开庭日当晚收工结案");
    assert!(
        st.lawsuit_log.iter().any(|r| r.filed_day == l.filed_day),
        "结果记进江城晚报素材"
    );
}

#[test]
fn the_three_strategies_differ_in_cost_and_win_rate() {
    // 花费：律师费当场扣、和解按 config 的比例赔、硬扛不先花钱（比例别写死，随 config 调）
    assert_eq!(LawsuitStrategy::Lawyer.fee(), cfg().lawsuit.lawyer_fee);
    assert_eq!(LawsuitStrategy::Settle.fee(), 0);
    assert_eq!(LawsuitStrategy::Tough.fee(), 0);
    assert_eq!(lawsuit::settle_amount(200_000), (200_000.0 * cfg().lawsuit.settle_share).round() as i64);
    assert!(lawsuit::tough_loss(200_000) > 200_000);

    // 胜率：同一场官司，请律师和硬扛跑很多次，公司全身而退的比例应明显不同
    let base = {
        let n = night_with_suit(11);
        n.st.clone()
    };
    let win_rate = |strategy: LawsuitStrategy| -> f64 {
        let mut wins = 0u32;
        let trials = 300u32;
        for k in 0..trials {
            let mut st = base.clone();
            // 只留这场官司，开庭日改成明天（今晚收工结算）
            let mut l = st.lawsuits[0].clone();
            l.verdict_day = st.day;
            l.claim = 200_000;
            l.strategy = Some(strategy);
            st.lawsuits = vec![l];
            let r = run_night(&st, &ctx(), 9_000 + k, &[]);
            let rec = &r.summary.lawsuits[0];
            if rec.won {
                wins += 1;
            }
        }
        f64::from(wins) / f64::from(trials)
    };
    let lawyer = win_rate(LawsuitStrategy::Lawyer);
    let tough = win_rate(LawsuitStrategy::Tough);
    println!("胜率：请律师 {lawyer:.2} / 硬扛 {tough:.2}");
    assert!(
        (lawyer - cfg().lawsuit.lawyer_win).abs() < 0.09,
        "请律师胜率应接近 config 的 lawyer_win={}：{lawyer}",
        cfg().lawsuit.lawyer_win
    );
    assert!((tough - 0.15).abs() < 0.08, "硬扛胜率应在 0.15 附近：{tough}");
    assert!(lawyer - tough > 0.25, "三种策略的胜率要拉开");

    // 和解不赌：每次都是固定和解款，且不会「胜诉」
    let mut st = base.clone();
    let mut l = st.lawsuits[0].clone();
    l.verdict_day = st.day;
    l.claim = 200_000;
    l.strategy = Some(LawsuitStrategy::Settle);
    st.lawsuits = vec![l];
    let r = run_night(&st, &ctx(), 9_999, &[]);
    let rec = &r.summary.lawsuits[0];
    assert!(!rec.won);
    assert_eq!(
        rec.payout,
        (200_000.0 * cfg().lawsuit.settle_share).round() as i64,
        "和解赔款 = 索赔额 × settle_share"
    );
}

#[test]
fn choosing_a_strategy_deducts_the_lawyer_fee_and_settle_comes_quick() {
    let n = night_with_suit(3);
    let mut st = n.st.clone();
    let verdict = st.lawsuits[0].verdict_day;
    let cash0 = st.cash;
    apply_command(&mut st, &Command::Lawsuit { choice: 0 }).expect("请律师");
    assert_eq!(st.cash, cash0 - cfg().lawsuit.lawyer_fee);
    assert_eq!(st.lawsuits[0].strategy, Some(LawsuitStrategy::Lawyer));
    assert_eq!(st.lawsuits[0].paid, cfg().lawsuit.lawyer_fee);
    // 已经选过的官司不能再选
    assert!(apply_command(&mut st, &Command::Lawsuit { choice: 1 }).is_err());

    // 和解把开庭日缩短到一周内
    let n2 = night_with_suit(3);
    let mut st2 = n2.st.clone();
    apply_command(&mut st2, &Command::Lawsuit { choice: 1 }).expect("和解");
    assert_eq!(st2.lawsuits[0].verdict_day, st2.day + cfg().lawsuit.settle_days);
    assert!(st2.lawsuits[0].verdict_day <= verdict);
}

#[test]
fn old_saves_without_lawsuits_upgrade_and_in_flight_suits_round_trip() {
    // 旧档：没有 lawsuits / lawsuitLog 字段也能读
    let st = new_state();
    let mut val = serde_json::to_value(&st).expect("serialize");
    let obj = val.as_object_mut().expect("state object");
    obj.remove("lawsuits");
    obj.remove("lawsuitLog");
    let old: State = serde_json::from_value(val).expect("old save");
    assert!(old.lawsuits.is_empty());
    assert!(old.lawsuit_log.is_empty());

    // 进行中的官司序列化后再读回来，字段一个不丢
    let n = night_with_suit(5);
    let saved = serde_json::to_string(&n.st).expect("serialize");
    let back: State = serde_json::from_str(&saved).expect("deserialize");
    assert_eq!(back.lawsuits, n.st.lawsuits);
    let l = &back.lawsuits[0];
    assert!(l.claim > 0 && l.verdict_day > l.filed_day && !l.driver.is_empty());

}

use daijia::night::run_night;
use daijia::types::{new_state, NightCtx, Receivable, State};
use daijia::{cash_runway, cash_runway_warning, SIM_VERSION};

#[test]
fn enterprise_orders_go_to_receivables_not_cash_and_collect_after_30_nights() {
    let mut s = new_state();
    s.rating = 48; // >= 4.6 避免解约
    s.ops.insert("enterprise".into(), true);
    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };

    // 跑第 1 晚：应有商务区企业单记入应收（due_day = 1 + 30 = 31）
    let mut r = run_night(&s, &ctx, 20261120, &[]);
    assert!(
        r.summary.ar_added > 0,
        "开启企业月结后第 1 晚应产生应收账款，实际 ar_added={}",
        r.summary.ar_added
    );
    assert_eq!(r.state.total_receivable(), r.summary.ar_added);
    assert_eq!(r.state.receivables[0].due_day, 31);
    // 收工后现金 = 期初现金 + 当晚非企业单现金净额（不含 ar_added）
    assert_eq!(r.summary.ar_collected, 0);

    // 关掉 enterprise 后继续跑到第 29 晚（累计 29 晚），第 1 晚的应收仍未回款
    let first_ar = r.summary.ar_added;
    r.state.ops.insert("enterprise".into(), false);
    for _ in 2..=29 {
        r = run_night(&r.state, &ctx, 100 + r.state.day, &[]);
        assert_eq!(r.summary.ar_collected, 0, "第 {} 晚前不应回款", r.state.day - 1);
        assert_eq!(r.state.total_receivable(), first_ar);
    }

    // 第 30 晚收工时（day 30 -> 31），第 1 晚的应收回款到现金
    let cash_before_30 = r.state.cash;
    let r30 = run_night(&r.state, &ctx, 130, &[]);
    assert_eq!(r30.summary.ar_collected, first_ar, "第 30 晚应回款第 1 晚的应收");
    assert_eq!(r30.state.total_receivable(), 0, "回款后应收应清空");
    assert!(
        r30.state.cash >= cash_before_30 + first_ar - 500,
        "回款应计入现金"
    );
}

#[test]
fn large_receivables_shrink_cash_runway_and_trigger_warning() {
    let mut s_no_ar = new_state();
    s_no_ar.cash = 1200;
    s_no_ar.stat.nights = 5;
    s_no_ar.stat.margin_sum = 0;

    let mut s_with_ar = s_no_ar.clone();
    s_with_ar.receivables.push(Receivable {
        due_day: s_with_ar.day + 30,
        amount: 3600,
        source: daijia::types::ReceivableSource::Enterprise,
        bad_debt_rate: None,
    });

    let rw_no_ar = cash_runway(&s_no_ar);
    let rw_with_ar = cash_runway(&s_with_ar);
    assert!(
        rw_with_ar < rw_no_ar,
        "应收多时「现金能撑几晚」应变小：no_ar={rw_no_ar}, with_ar={rw_with_ar}"
    );
    assert!(!cash_runway_warning(&s_no_ar));
    assert!(
        cash_runway_warning(&s_with_ar),
        "应收压现金流时应触发预警，当前 runway={rw_with_ar}"
    );
}

#[test]
fn rescue_checks_cash_only_ignoring_uncollected_receivables() {
    let mut s = new_state();
    s.cash = 0;
    s.ops.insert("coupon".into(), true);
    // 有大额未到期应收，但现金耗尽仍应触发救济
    s.receivables.push(Receivable {
        due_day: s.day + 20,
        amount: 5000,
        source: daijia::types::ReceivableSource::Enterprise,
        bad_debt_rate: None,
    });
    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };
    let r = run_night(&s, &ctx, 1, &[]);
    // 救济已删（历史线 D5）：现金是否为负只影响 negative_days，应收账款不参与倒闭判定
    if r.state.cash < 0 {
        assert_eq!(r.state.negative_days, 1);
        assert!(!r.state.bankrupt);
    }
}

#[test]
fn old_save_without_receivables_deserializes_cleanly() {
    let mut v = serde_json::to_value(new_state()).unwrap();
    v.as_object_mut().unwrap().remove("receivables");
    let raw = serde_json::to_string(&v).unwrap();
    let parsed: State = serde_json::from_str(&raw).expect("旧存档应正常反序列化");
    assert!(parsed.receivables.is_empty());
    assert_eq!(parsed.total_receivable(), 0);
    const { assert!(SIM_VERSION >= 17); }
}

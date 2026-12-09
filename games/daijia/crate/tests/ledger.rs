//! 经营账本（v45 起步，v57 统一全盘现金流）：单笔清算口径、小时/每日快照及全生命周期现金守恒。

use daijia::command::{apply_command, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::platform::PlatformPhase;
use daijia::types::{new_state, Lawsuit, NightCtx, NightEnd, State};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![1, 3], fare_bonus_pct: 5 }
}

/// 开着冲单奖励（补贴）、商户合作（渠道成本）跑几晚，账本各项都有数。
fn busy_state() -> State {
    let mut s = new_state();
    s.day = 20; // 过了免佣期，抽成不是 0
    s.take = 2;
    for k in ["peak", "partner_food", "partner_night"] {
        s.ops.insert(k.into(), true);
    }
    s
}

#[test]
fn order_split_adds_up_to_gross_and_company_income() {
    let mut s = busy_state();
    for seed in [7u32, 42, 777] {
        let r = run_night(&s, &ctx(), seed, &[]);
        let d = r.state.ledger.days.last().expect("收工后应有每日快照");
        let b = &d.book;
        assert_eq!(d.day, s.day, "快照记的是今晚");
        assert!(b.done > 0 && b.gross > 0 && b.commission > 0);
        assert!(b.subsidy > 0, "冲单奖励时段的完单应记补贴");
        assert!(b.reserve > 0, "默认开着每单保险，应记风险准备金");
        assert!(b.channel > 0, "商户合作的完单应记渠道成本");
        // 订单总额 = 抽佣 + 司机净收入 + 准备金 − 补贴（精确整数 0 误差）
        let rebuilt = b.commission + b.driver_net + b.reserve - b.subsidy;
        assert_eq!(rebuilt, b.gross, "拆账必须严格等于订单总额：{rebuilt} vs {}", b.gross);
        // 公司毛利 = 抽佣 − 司机补贴 − 老客补贴 − 渠道成本 + 盟友分账，和夜报一致
        assert_eq!(b.company_margin(), r.summary.company, "公司毛利应与夜报 company 精确一致");
        assert_eq!(r.summary.book, *b);
        assert_eq!(b.done, r.summary.done);
        assert_eq!(b.lost, r.summary.lost);
        assert_eq!(b.gross, r.summary.gross);
        assert_eq!(b.driver_net, r.summary.pay);
        assert_eq!(d.net, r.summary.net);
        assert_eq!(d.cash_open + d.day_flow.net() + d.night_flow.net(), d.cash_close);
        assert_eq!(d.night_flow.net(), d.net);
        s = r.state;
    }
}

#[test]
fn hour_snapshots_sum_to_the_night() {
    let s = busy_state();
    let r = run_night(&s, &ctx(), 20261121, &[]);
    let l = &r.state.ledger;
    let n = &cfg().night;
    assert_eq!(l.last_night.len() as i32, (n.night_end - n.night_start) / 60);
    assert_eq!(l.last_night[0].t0 as i32, n.night_start);
    let d = l.days.last().unwrap();
    let done: u32 = l.last_night.iter().map(|h| h.book.done).sum();
    let lost: u32 = l.last_night.iter().map(|h| h.book.lost).sum();
    let gross: i64 = l.last_night.iter().map(|h| h.book.gross).sum();
    assert_eq!(done, d.book.done);
    assert_eq!(lost, d.book.lost);
    assert_eq!(gross, d.book.gross, "整数清算后小时总额必须严格等于整晚订单总额");
    for h in &l.last_night {
        assert_eq!(h.zone_orders.len(), 9);
        assert!(h.idle_min + h.busy_min <= h.online_min + 1, "空驶 + 载客不超过在线时间");
        let zone_done: u32 = h.zone_done.iter().sum();
        assert_eq!(zone_done, h.book.done, "热力图的完单数和小时完单数一致");
    }
    assert!(d.online_min > 0 && d.idle_min > 0 && d.busy_min > 0);
    let spawned: u32 = l.last_night.iter().flat_map(|h| h.zone_orders.iter()).sum();
    assert!(spawned >= d.book.done, "新单数不少于完单数");
}

#[test]
fn full_lifecycle_cashflow_reconciles_to_the_yuan() {
    let mut s = new_state();
    s.record_day_cash(daijia::ledger::CashCat::TurfReward, 50_000);
    let assert_conserved = |st: &State, tag: &str| {
        assert_eq!(
            st.ledger.initial_cash + st.ledger.total_cash.net(),
            st.cash,
            "{tag}: initial({}) + total_cash.net({}) != cash({})",
            st.ledger.initial_cash,
            st.ledger.total_cash.net(),
            st.cash
        );
        for d in &st.ledger.days {
            assert_eq!(
                d.cash_open + d.day_flow.net() + d.night_flow.net(),
                d.cash_close,
                "{tag} day {}: cash_open({}) + day({}) + night({}) != cash_close({})",
                d.day,
                d.cash_open,
                d.day_flow.net(),
                d.night_flow.net(),
                d.cash_close
            );
            assert_eq!(d.night_flow.net(), d.net, "{tag} day {}: night flow net != net", d.day);
        }
    };
    assert_conserved(&s, "initial + turf");

    // 1. 白天经营指令：招人、买装备、设司管/客服、投广告、推荐电动车
    s.ch = 4;
    s.day = 25;
    s.take = 2;
    apply_command(&mut s, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
    apply_command(&mut s, &Command::BuyUpgrade { key: "heat".into() }).unwrap();
    apply_command(&mut s, &Command::BuyUpgrade { key: "manager".into() }).unwrap();
    apply_command(&mut s, &Command::SetCs { n: 1 }).unwrap();
    apply_command(&mut s, &Command::Ads).unwrap();
    for d in &mut s.drivers {
        d.nights = cfg().economy.ebike_min_nights + 10;
        d.last_earn = 800;
    }
    apply_command(&mut s, &Command::RecommendEbike { force: false }).unwrap();
    assert_conserved(&s, "after day commands");

    // 2. 跑 1 晚（含高峰补贴 + 价格战老客补贴 promo_subsidy + 商户返佣 + 企业月结 + 官司 + 平台跟烧）
    for k in ["peak", "partner_food", "member", "enterprise"] {
        s.ops.insert(k.into(), true);
    }
    s.rivals[0].in_price_war = true;
    s.price_war_strategy = Some(2);
    // 预设一笔将在下晚（day+1）到期的应收，以及一笔今晚开庭的官司
    s.add_receivable(s.day + 1, 888, daijia::types::ReceivableSource::Enterprise);
    s.lawsuits.push(Lawsuit {
        filed_day: s.day - 7,
        verdict_day: s.day,
        claim: 4000,
        driver: s.drivers[0].name.clone(),
        layers: 1,
        strategy: None,
        paid: 0,
    });
    apply_command(&mut s, &Command::Lawsuit { choice: 0 }).unwrap();
    // 开启平台补贴战「跟着烧」
    s.platform_phase = PlatformPhase::Subsidy;
    s.platform_strategy = Some(0);

    let r1 = run_night(&s, &ctx(), 2026, &[]);
    s = r1.state;
    assert_conserved(&s, "after night 1");
    let d1 = s.ledger.days.last().unwrap();
    assert_eq!(d1.book.commission + d1.book.driver_net + d1.book.reserve - d1.book.subsidy, d1.book.gross);
    assert!(d1.book.promo_subsidy > 0, "老客补贴应独立记入 promo_subsidy");
    assert_eq!(d1.night_flow.ar_collected, 888, "到期应收应入 ar_collected");
    assert!(d1.night_flow.war_burn < 0, "跟烧应记入 war_burn");

    // 3. 现金为负不再救济（历史线 D5）：连续负现金直接走向倒闭，现金流依然严格守恒
    s.record_day_cash(daijia::ledger::CashCat::Events, -(s.cash + 5000));
    s.platform_strategy = None;
    s.negative_days = cfg().chapters.bankrupt_days - 1;
    let r2 = run_night(&s, &ctx(), 2027, &[]);
    assert_eq!(r2.summary.end, NightEnd::Bankrupt, "连续负现金应倒闭");
    s = r2.state;
    assert!(s.bankrupt);
    assert_conserved(&s, "after bankrupt night");
}

#[test]
fn totals_accumulate_and_history_is_capped() {
    let keep = cfg().ledger.history_days;
    let mut s = busy_state();
    let mut done = 0u32;
    let nights = keep + 3;
    for i in 0..nights {
        let r = run_night(&s, &ctx(), 1000 + i as u32, &[]);
        done += r.summary.done;
        s = r.state;
        if s.bankrupt {
            break;
        }
    }
    let l = &s.ledger;
    assert_eq!(l.total.done, done, "总账是每晚完单的累加");
    assert!(l.days.len() <= keep, "只保留最近 {keep} 晚");
    let days: Vec<u32> = l.days.iter().map(|d| d.day).collect();
    assert!(days.windows(2).all(|w| w[1] == w[0] + 1), "旧的在前、按天连续：{days:?}");
    assert_eq!(*days.last().unwrap(), s.day - 1);
}

#[test]
fn old_saves_without_ledger_still_load() {
    let s = new_state();
    let mut v = serde_json::to_value(&s).unwrap();
    v.as_object_mut().unwrap().remove("ledger");
    let back: State = serde_json::from_value(v).expect("没有 ledger 字段的旧存档应能读");
    assert!(back.ledger.days.is_empty());
}

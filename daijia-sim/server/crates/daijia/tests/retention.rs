//! 司机留存与招募广告（v46）：收入、空驶对士气的影响，低收入长期拖着会退网，招募广告按车队时薪来人。

use daijia::command::{apply_command, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::retention::{idle_morale, income_morale, night_update, recruit_p};
use daijia::types::{new_state, Driver, NightCtx, State};
use daijia::CmdError;

fn ctx() -> NightCtx {
    NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    }
}

#[test]
fn income_and_idle_terms_follow_the_city_expectation() {
    let r = &cfg().retention;
    assert_eq!(income_morale(r.expect_hourly), 0, "刚好达到预期不加不减");
    assert!(income_morale(r.expect_hourly * 1.2) > 0);
    assert_eq!(
        income_morale(r.expect_hourly * 3.0),
        r.income_morale_max,
        "加分有上限"
    );
    assert!(income_morale(r.expect_hourly * 0.8) < 0);
    assert_eq!(income_morale(0.0), r.income_morale_min, "扣分有下限");
    assert_eq!(idle_morale(r.idle_tol), 0, "空驶率在容忍线以内不扣");
    assert!(idle_morale(r.idle_tol + 0.2) < 0);
    assert_eq!(idle_morale(1.0), r.idle_morale_min.max(idle_morale(1.0)));
    assert!(idle_morale(1.0) >= r.idle_morale_min);
}

#[test]
fn night_update_starts_from_the_first_night_then_smooths() {
    let r = &cfg().retention;
    let mut d = Driver::default();
    // 在线不到下限：不更新
    assert_eq!(
        night_update(&mut d, 500.0, r.min_online_min - 1.0, 10.0, 10.0),
        0
    );
    assert_eq!(d.income_ema, 0.0);
    // 第一晚：12 小时挣 720 → 60/小时，空驶 300/600 = 0.5
    night_update(&mut d, 720.0, 720.0, 300.0, 300.0);
    assert!((d.income_ema - 60.0).abs() < 1e-9);
    assert!((d.idle_ema - 0.5).abs() < 1e-9);
    // 第二晚挣 0：滑动平均只往下挪 ema_w
    night_update(&mut d, 0.0, 720.0, 600.0, 0.0);
    assert!((d.income_ema - 60.0 * (1.0 - r.ema_w)).abs() < 1e-9);
    assert!((d.idle_ema - (0.5 + 0.5 * r.ema_w)).abs() < 1e-9);
}

/// 同一份开局，车队规模不同：人多单少的车队空驶高、时薪低，跑一段时间离职的更多。
fn quits_after(drivers: usize, take: u32, nights: u32) -> (u32, State) {
    let mut s = new_state();
    s.day = 10;
    s.take = take;
    s.cash = 50_000;
    for _ in 4..drivers {
        let d = daijia::command::new_plain_driver(&s, 70);
        s.drivers.push(d);
    }
    let mut quits = 0;
    for i in 0..nights {
        // 像一个不解决根本问题的玩家：有罢工风险就「分化」（给老手加钱，不停工）
        if s.is_strike_risk() {
            let _ = apply_command(
                &mut s,
                &Command::ResolveDriverEvent { kind: "strike".into(), choice: 2, driver_id: None },
            );
        }
        let r = run_night(&s, &ctx(), 4000 + i, &[]);
        quits += r.summary.quits.len() as u32;
        s = r.state;
    }
    (quits, s)
}

#[test]
fn an_overstaffed_high_take_fleet_bleeds_drivers() {
    let (lean, lean_st) = quits_after(5, 1, 40);
    let (fat, fat_st) = quits_after(30, 3, 40);
    assert!(fat_st.drivers.len() < 30, "人多单少的车队会缩水");
    assert!(lean_st.drivers.len() >= 4, "精简车队基本留得住人：剩 {}", lean_st.drivers.len());
    assert!(fat > lean, "人多抽成高的车队离职更多：{fat} vs {lean}");
    assert!(fat > 0, "低收入长期拖着应该有人退网");
}

#[test]
fn recruit_ad_costs_cash_runs_for_nights_and_brings_drivers() {
    let r = &cfg().retention;
    let mut s = new_state();
    s.cash = r.recruit_cost * 10;
    let cash0 = s.cash;
    apply_command(&mut s, &Command::RecruitAd).unwrap();
    assert_eq!(s.cash, cash0 - r.recruit_cost);
    assert_eq!(s.recruit_left, r.recruit_nights);
    while s.recruit_left + r.recruit_nights <= r.recruit_max_left {
        apply_command(&mut s, &Command::RecruitAd).unwrap();
    }
    assert_eq!(
        apply_command(&mut s, &Command::RecruitAd),
        Err(CmdError::RecruitFull)
    );

    let n0 = s.drivers.len();
    let left0 = s.recruit_left;
    let mut came = Vec::new();
    for i in 0..left0 {
        let res = run_night(&s, &ctx(), 77 + i, &[]);
        came.extend(res.summary.recruits.clone());
        for name in &res.summary.recruits {
            let d = res
                .state
                .drivers
                .iter()
                .find(|d| &d.name == name)
                .expect("新人进了车队");
            assert_eq!(d.nights, 0);
        }
        s = res.state;
    }
    assert_eq!(s.recruit_left, 0, "投放晚数用完");
    assert!(!came.is_empty(), "投了 {left0} 晚广告应该来人");
    assert!(
        s.drivers.len() + 4 >= n0 + came.len(),
        "来的人进了车队（扣掉可能的离职）"
    );

    let mut poor = new_state();
    poor.cash = r.recruit_cost - 1;
    assert_eq!(
        apply_command(&mut poor, &Command::RecruitAd),
        Err(CmdError::NotEnoughCash)
    );
}

#[test]
fn recruit_chance_follows_fleet_income() {
    let r = &cfg().retention;
    let mut s = new_state();
    for d in &mut s.drivers {
        d.income_ema = r.expect_hourly;
    }
    let at_par = recruit_p(&s);
    assert!((at_par - r.recruit_base_p).abs() < 1e-9);
    for d in &mut s.drivers {
        d.income_ema = r.expect_hourly / 2.0;
    }
    assert!(recruit_p(&s) < at_par, "车队挣得少，广告招不来人");
    for d in &mut s.drivers {
        d.income_ema = r.expect_hourly * 10.0;
    }
    assert_eq!(recruit_p(&s), r.recruit_p_max, "有上限");
}

#[test]
fn old_saves_without_retention_fields_still_load() {
    let s = new_state();
    let mut v = serde_json::to_value(&s).unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("recruitLeft");
    for d in o["drivers"].as_array_mut().unwrap() {
        let d = d.as_object_mut().unwrap();
        d.remove("incomeEma");
        d.remove("idleEma");
    }
    let back: State = serde_json::from_value(v).expect("旧存档应能读");
    assert_eq!(back.recruit_left, 0);
    assert_eq!(back.drivers[0].income_ema, 0.0);
}


use daijia::types::{new_state, State};
use daijia::{
    apply_command, compute_fare, fare_tier_of, CmdError, Command, SIM_VERSION,
};

#[test]
fn standard_plan_follows_edaijia_tiered_pricing() {
    let plan = &daijia::config::cfg().fare.plans[1]; // 标准 = e代驾 价目：39 / 59 / 79 / 99 含 10km，超程每 10km +20，免等 10 分后 ¥1/分
    assert_eq!(plan.base, [39, 59, 79, 99]);
    let at = |h: f64, m: f64| h * 60.0 + m;

    // 起步价按下单时段分四档（夜里跨零点继续累加：00:30 = 24:30）
    assert_eq!(compute_fare(plan, 5.0, at(21.0, 59.0), false, 0.0).total, 39.0);
    assert_eq!(compute_fare(plan, 5.0, at(22.0, 0.0), false, 0.0).total, 59.0);
    assert_eq!(compute_fare(plan, 5.0, at(23.0, 30.0), false, 0.0).total, 79.0);
    assert_eq!(compute_fare(plan, 5.0, at(24.0, 30.0), false, 0.0).total, 99.0);
    assert_eq!(compute_fare(plan, 5.0, at(27.0, 0.0), false, 0.0).total, 99.0);

    // 起步含 10km；超出每 10km 一段 +¥20，不足一段按一段
    assert_eq!(compute_fare(plan, 10.0, at(20.0, 0.0), false, 0.0).extra_km, 0.0);
    assert_eq!(compute_fare(plan, 10.5, at(20.0, 0.0), false, 0.0).extra_km, 20.0);
    assert_eq!(compute_fare(plan, 20.0, at(20.0, 0.0), false, 0.0).extra_km, 20.0);
    assert_eq!(compute_fare(plan, 20.1, at(20.0, 0.0), false, 0.0).extra_km, 40.0);

    // 等候：免费 10 分钟，超出 ¥1/分（等 14 分钟收 ¥4）
    let wait = compute_fare(plan, 3.0, at(20.0, 0.0), false, 14.0);
    assert_eq!(wait.wait_fee, 4.0);
    assert_eq!(wait.total, 43.0);

    // 长途（45km，00:30 下单）：99 + 4 段 × 20 = 179，返程 +25%
    let long = compute_fare(plan, 45.0, at(24.0, 30.0), true, 0.0);
    assert_eq!(long.base, 99.0);
    assert_eq!(long.extra_km, 80.0);
    assert_eq!(long.return_fee, 179.0 * 0.25);
}

#[test]
fn fare_tiers_are_ordered_and_every_plan_rises_through_the_night() {
    assert_eq!(fare_tier_of(18.0 * 60.0), 0);
    assert_eq!(fare_tier_of(22.0 * 60.0), 1);
    assert_eq!(fare_tier_of(23.0 * 60.0), 2);
    assert_eq!(fare_tier_of(26.0 * 60.0), 3);
    assert_eq!(daijia::config::cfg().fare.tier_labels.len(), daijia::config::cfg().fare.tier_from_min.len());
    for p in daijia::config::cfg().fare.plans.iter() {
        assert!(p.base.windows(2).all(|w| w[0] < w[1]), "{} 的起步价要越晚越贵", p.n);
    }
    // 实惠 < 标准 < 尊享（同一时段同一里程）
    for tier in 0..4 {
        assert!(daijia::config::cfg().fare.plans[0].base[tier] < daijia::config::cfg().fare.plans[1].base[tier]);
        assert!(daijia::config::cfg().fare.plans[1].base[tier] < daijia::config::cfg().fare.plans[2].base[tier]);
    }
}

#[test]
fn fare_plan_demand_and_command_validation() {
    assert!(daijia::config::cfg().fare.plans[0].dem > daijia::config::cfg().fare.plans[1].dem);
    assert!(daijia::config::cfg().fare.plans[1].dem > daijia::config::cfg().fare.plans[2].dem);

    let mut s = new_state();
    assert_eq!(s.fare_plan, 1);
    assert_eq!(apply_command(&mut s, &Command::SetFarePlan { i: 2 }), Ok(()));
    assert_eq!(s.fare_plan, 2);
    assert_eq!(
        apply_command(&mut s, &Command::SetFarePlan { i: 9 }),
        Err(CmdError::BadPrice)
    );
}

#[test]
fn old_save_price_tiers_map_to_corresponding_fare_plans() {
    for tier in 0..3u32 {
        let mut v = serde_json::to_value(new_state()).unwrap();
        let obj = v.as_object_mut().unwrap();
        obj.remove("farePlan");
        obj.insert("price".into(), serde_json::json!(tier));
        let raw = serde_json::to_string(&v).unwrap();
        let parsed: State = serde_json::from_str(&raw).expect("旧档 price 应映射到 fare_plan");
        assert_eq!(parsed.fare_plan, tier);
        assert_eq!(parsed.effective_fare_plan().n, daijia::config::cfg().fare.plans[tier as usize].n);
    }
    const { assert!(SIM_VERSION >= 23); }
}

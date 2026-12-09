use daijia::night::run_night;
use daijia::types::{new_state, NightCtx, State};
use daijia::{
    calendar::day_info, driver_hourly_yuan, driver_online_prob, expected_online_drivers,
    SIM_VERSION,
};

/// 天气是城市事实（map_seed + 日期决定）：调 map_seed 把测试钉在想要的天气上。
/// 雪只出现在 12–2 月，所以雪天用例把日期换到冬天。
fn state_with_weather(mut s: State, night: u32, want: &str) -> State {
    s.day = night;
    // day 和 date 同步推（跳年前一一对应；历史线任务 2 起 day_info 读 st.date）
    s.date = city::calendar::ordinal(2, 5, 2).expect("开局日合法") + night - 1;
    for seed in 0..5000u32 {
        s.map_seed = seed;
        if day_info(&s).weather == want {
            return s;
        }
    }
    panic!("5000 个地图种子里第 {night} 晚没有 {want} 天气");
}

#[test]
fn online_rate_increases_with_hourly_wage_and_drops_in_bad_weather() {
    assert!(driver_online_prob(28.0, false) > driver_online_prob(12.0, false));
    assert!(driver_online_prob(20.0, true) < driver_online_prob(20.0, false));

    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };

    // 高时薪 vs 低时薪（跑 20 个不同种子统计出勤总人次）
    let mut s_low = new_state();
    let mut s_high = new_state();
    for d in &mut s_low.drivers {
        d.nights = 3;
        d.last_earn = 80; // ¥8/h
    }
    for d in &mut s_high.drivers {
        d.nights = 3;
        d.last_earn = 320; // ¥32/h
    }
    let mut on_low = 0usize;
    let mut on_high = 0usize;
    for seed in 1..=20u32 {
        on_low += run_night(&s_low, &ctx, seed, &[]).summary.drivers.len();
        on_high += run_night(&s_high, &ctx, seed, &[]).summary.drivers.len();
    }
    assert!(
        on_high > on_low,
        "高时薪出勤总人次应大于低时薪：low={on_low}, high={on_high}"
    );
}

#[test]
fn shift_off_never_goes_online_and_expected_matches_rounded_sum() {
    let mut s = state_with_weather(new_state(), 1, "sun");
    for (i, d) in s.drivers.iter_mut().enumerate() {
        d.nights = 2;
        d.last_earn = 150 + i as i64 * 40;
    }
    s.drivers[0].shift_off = true; // 轮休强制不上线

    let expected_sum: f64 = s
        .drivers
        .iter()
        .filter(|d| !d.shift_off)
        .map(|d| driver_online_prob(driver_hourly_yuan(&s, d), false))
        .sum();
    assert_eq!(expected_online_drivers(&s), expected_sum.round() as u32);

    // 雨雪天预计上线人数应 <= 晴天：换到冬天的一个雪夜（第 238 晚，2011-12-25）
    let sun_est = expected_online_drivers(&s);
    let snowy = state_with_weather(s.clone(), 238, "snow");
    let snow_est = expected_online_drivers(&snowy);
    assert!(snow_est <= sun_est, "雪夜预计上线 {snow_est} 应不多于晴天 {sun_est}");

    // 轮休司机（drivers[0]）任何种子下都不会出现在出工花名册里
    let rested_name = s.drivers[0].name.clone();
    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };
    for seed in 1..=10u32 {
        let r = run_night(&s, &ctx, seed, &[]);
        assert!(
            r.summary.drivers.iter().all(|d| d.name != rested_name),
            "轮休司机不应上线"
        );
    }
    const { assert!(SIM_VERSION >= 20); }
}

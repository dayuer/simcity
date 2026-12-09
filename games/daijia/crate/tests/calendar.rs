//! 真实日历上的代驾反应（计划任务 4 的 9 条用例）。
//! 日期用江城纪年的真实日期把存档钉住（历史线任务 2 起 `day_info` 读 `st.date`，
//! `day` 只是单调晚号）：开局是江城二年五月二日（2011-05-02，周一）。

use city::Zone;
use daijia::calendar::{day_info, demand_dow, react, zone_mult};
use daijia::night::spawn::{demand_n, zone_lambda};
use daijia::night::{run_night, Night};
use daijia::rules::demand::curve_for_context;
use daijia::rules::{accident, demand};
use daijia::types::{new_state, NightCtx, State};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 江城纪年日期 → 序号（测试钉真实日期用）。
fn ord(y: u32, m: u8, d: u8) -> u32 {
    city::calendar::ordinal(y, m, d).expect("测试用的日期必须合法")
}

/// 开局日的城市日期序号（江城二年五月二日）。
fn start() -> u32 {
    ord(2, 5, 2)
}

/// 把存档挪到「第 night 晚」＝真实日期序列里的第 night 天（day 与 date 同步推，跳年前一一对应）。
fn st_on(night: u32) -> State {
    let mut st = new_state();
    st.day = night;
    st.date = start() + night - 1;
    st
}

/// 把存档挪到某年某月某日。
fn st_at(y: u32, m: u8, d: u8) -> State {
    st_on(ord(y, m, d) - start() + 1)
}

fn mk_night_at(y: u32, m: u8, d: u8) -> Night {
    Night::new(st_at(y, m, d), ctx(), 101)
}

/// 没有政策冲击（商务区倍率不受政策干扰）。
fn policy_free_at(y: u32, m: u8, d: u8) -> bool {
    !day_info(&st_at(y, m, d)).events.contains(&"policy_shock")
}

/// 除天气外的总倍率（react.dem 里天气和节日相乘，把天气除掉好比较节日本身）。
fn dem_without_weather_at(y: u32, m: u8, d: u8) -> f64 {
    let info = day_info(&st_at(y, m, d));
    let r = react(&info);
    let wx = daijia::config::cfg()
        .calendar
        .weather_react
        .get(info.weather)
        .map(|w| w.dem)
        .unwrap_or(1.0);
    r.dem / wx
}

/// 1. 江城三年除夕（2012-01-22，春节假期第 1 天 + 除夕节点）：需求比前一周同一星期
///    （2012-01-15，平常周日）高出一截，曲线按节日形状后移。
#[test]
fn chuxi_eve_doubles_demand_and_shifts_peak_earlier() {
    let info = day_info(&st_at(3, 1, 22));
    assert_eq!(info.holiday.map(|h| h.key), Some("chunjie"), "除夕是春节假期第 1 天");
    assert!(info.festivals.contains(&"chuxi"), "除夕也是节点");
    assert!(react(&info).is_hol);

    // 天气归一后，节日倍率 = 春节 1.2 × 除夕 2.0 = 2.4 ≥ 1.8
    let ratio = dem_without_weather_at(3, 1, 22) / dem_without_weather_at(3, 1, 15);
    assert!(ratio >= 1.8, "除夕单量（除天气）应是平常周日的 1.8 倍以上：{ratio}");

    // 节日曲线：高峰后移 holiday_dc、曲线加宽
    let dow = demand_dow(&info);
    let base = curve_for_context(Zone::Food, dow, false, false);
    let hol = curve_for_context(Zone::Food, dow, false, true);
    assert!((hol.c - (base.c + daijia::config::cfg().demand.holiday_dc)).abs() < 1e-9);
    assert!(hol.s > base.s);
}

/// 2. 2011 年国庆：爆单只放第一天（on: "first"），第三天没有。
#[test]
fn guoqing_bursts_only_on_the_first_day() {
    let i1 = day_info(&st_at(2, 10, 1));
    assert_eq!(i1.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("guoqing", true, 1, 7)));
    assert!(!react(&i1).bursts.is_empty(), "国庆第一天有爆单");
    let r3 = react(&day_info(&st_at(2, 10, 3)));
    assert!(r3.bursts.is_empty(), "国庆第三天不该有爆单：{:?}", r3.bursts);
    // 放假日不出赛事夜（城市事实），所以第三天的爆单列表就是空
    assert!(!day_info(&st_at(2, 10, 3)).events.contains(&"match_night"));
}

/// 3. 腊月里的上班日商务区有年宴加成；正月里的上班日没有。
#[test]
fn layue_workday_boosts_cbd_but_the_first_month_does_not() {
    // 江城二年腊月（2011-12-25 起）：12-28 是周三上班日；同月周末 12-24（周六）
    let info = day_info(&st_at(2, 12, 28));
    assert_eq!(info.lunar.month, 12, "12-28 在腊月");
    assert!(info.is_workday);
    assert_eq!(info.weekday, 2, "2011-12-28 是周三上班日");

    // 同月周末（12-24，周六放假日）没有腊月上班日加成
    let wi = day_info(&st_at(2, 12, 24));
    assert!(!wi.is_workday && wi.weekday == 5);

    if policy_free_at(2, 12, 28) && policy_free_at(2, 12, 24) {
        let k = zone_mult(&react(&info), Zone::Cbd);
        let wk = zone_mult(&react(&wi), Zone::Cbd);
        assert!(
            k > wk * 1.2,
            "腊月上班日商务区 {k} 应比同月周末 {wk} 高两成以上（1.25 倍的年宴加成）"
        );
    }

    // 正月里的上班日（2012-01-31，周二）：没有腊月加成
    let zi = day_info(&st_at(3, 1, 31));
    assert_eq!(zi.lunar.month, 1, "1-31 在正月");
    assert!(zi.is_workday);
    if policy_free_at(3, 1, 31) {
        let k = zone_mult(&react(&zi), Zone::Cbd);
        let winter_only = daijia::config::cfg()
            .calendar
            .season_react
            .get("winter")
            .and_then(|s| s.zone.get("cbd"))
            .copied()
            .unwrap_or(1.0);
        assert!(
            (k - winter_only).abs() < 1e-9,
            "正月上班日商务区 {k} 应只有季节倍率 {winter_only}（无年宴加成）"
        );
    }
}

/// 4. 调休上班的周六（2011-10-08）：需求星期取 shifted_workday_dow（周四），曲线和周四相同。
#[test]
fn shifted_saturday_uses_workday_curve() {
    let info = day_info(&st_at(2, 10, 8));
    assert!(info.is_workday && info.weekday == 5, "调休上班的周六");
    let dow = demand_dow(&info);
    assert_eq!(dow, 3, "调休周六按周四取");
    for z in [Zone::Food, Zone::Night, Zone::Cbd] {
        assert_eq!(
            curve_for_context(z, dow, false, false),
            curve_for_context(z, 3, false, false),
            "{z} 的曲线要和周四相同"
        );
    }
    // 出单用的也是同一条曲线
    let n = mk_night_at(2, 10, 8);
    assert_eq!(daijia::calendar::demand_dow(&n.info), 3);
}

/// 5. 落在周三的法定假日放假日（2011-10-05，国庆中段）：需求曲线和周六相同。
#[test]
fn midweek_holiday_uses_saturday_curve() {
    let info = day_info(&st_at(2, 10, 5));
    assert!(!info.is_workday && info.weekday == 2, "周三的放假日");
    let dow = demand_dow(&info);
    assert_eq!(dow, 5, "工作日里的放假日按周六取");
    for z in [Zone::Food, Zone::Night] {
        assert_eq!(
            curve_for_context(z, dow, false, true),
            curve_for_context(z, 5, false, true),
            "{z} 的曲线要和周六相同"
        );
    }
}

/// 6. 开局晚是周一；第七晚（周日）收工触发周结算的节奏；下周一收工时 weekly 清零。
#[test]
fn week_boundaries_follow_real_weekdays() {
    assert_eq!(day_info(&new_state()).weekday, 0, "开局晚是周一");
    assert_eq!(day_info(&st_at(2, 5, 8)).weekday, 6, "江城二年五月八日是周日");

    // 周日晚收工：date 推进到周一 → 周清零
    let mut s = st_at(2, 5, 8); // 周日
    s.weekly_praises = 5;
    s.weekly_complaints = 3;
    let res = run_night(&s, &ctx(), 7, &[]);
    assert_eq!(res.state.date, ord(2, 5, 9), "收工后已是周一");
    assert_eq!(res.state.weekly_praises, 0, "新的一周（周一）清零");
    assert_eq!(res.state.weekly_complaints, 0);

    // 周六晚收工：date 推进到周日 → 不清零
    let s = st_at(2, 5, 7); // 周六
    let mut s = s;
    s.weekly_praises = 4;
    let res = run_night(&s, &ctx(), 7, &[]);
    assert_eq!(res.state.date, ord(2, 5, 8));
    assert_eq!(res.state.weekly_praises, 4, "周日收工不清零（周一才清）");
}

/// 7. 同一存档、同一晚，天气和 city::day(st.date, map_seed) 一致；换夜晚种子天气不变。
#[test]
fn weather_is_city_fact_not_night_seed() {
    for (y, m, d) in [(2u32, 5u8, 2u8), (2, 5, 3), (2, 6, 1), (2, 10, 1), (2, 12, 30)] {
        let st = st_at(y, m, d);
        let via_daijia = day_info(&st);
        let via_city = city::calendar::day(st.date, st.map_seed);
        assert_eq!(via_daijia, via_city, "{}年{}月{}日的 DayInfo 应和 city::day 一致", y, m, d);
    }
    // 夜晚种子不同（同一天）：天气、气温、事件都不变
    let a = mk_night_at(2, 5, 2);
    let b = Night::new(st_at(2, 5, 2), ctx(), 202);
    assert_eq!(a.info.weather, b.info.weather);
    assert_eq!(a.info.temp, b.info.temp);
    assert_eq!(a.info.events, b.info.events);
    assert_eq!(a.react.dem, b.react.dem);
}

/// 8. 赛事夜：酒吧街倍率等于 match_night_zone_mult，当晚有爆单事件。
#[test]
fn match_night_bursts_night_zone() {
    // 找一个晴天（天气不带酒吧街倍率）的赛事夜
    let mut probe = new_state();
    let picked = (1..=3000u32).find(|&night| {
        probe.date = start() + night - 1;
        let info = day_info(&probe);
        info.events.contains(&"match_night") && info.weather == "sun"
    });
    let night = picked.expect("前 3000 晚里应有晴天的赛事夜");
    let st = st_on(night);
    let info = day_info(&st);
    let mult = daijia::config::cfg().calendar.match_night_zone_mult;
    let got = zone_mult(&react(&info), Zone::Night);
    assert!(
        (got - mult).abs() < 1e-9,
        "晴天赛事夜的酒吧街倍率应是 match_night_zone_mult {mult}，得到 {got}"
    );
    // 当晚的爆单事件已推入（msg 取自 match_react.bursts）
    let n = Night::new(st, ctx(), 101);
    let msgs: Vec<String> = daijia::config::cfg().calendar.match_react.bursts.iter().map(|b| b.msg.clone()).collect();
    assert!(
        n.events.iter().any(|e| matches!(&e.kind, daijia::night::EvKind::Burst { msg, .. } if msgs.contains(msg))),
        "赛事夜应有爆单事件"
    );
}

/// 9. 雨天的事故系数等于 city.jsonc 里 rain 的 acc；所有天气都从 city 配置取。
#[test]
fn accident_weather_factor_reads_city_config() {
    let city = city::config::cfg();
    for w in &city.weather {
        assert_eq!(
            accident::weather_k(&w.key),
            w.acc,
            "weather_k({}) 应读 city.jsonc 的 acc",
            w.key
        );
    }
    // 钉一个真实雨夜：那天的事故概率用的就是配置系数
    let mut probe = new_state();
    let rainy = (1..=3000u32)
        .find(|&night| {
            probe.date = start() + night - 1;
            day_info(&probe).weather == "rain"
        })
        .expect("前 3000 晚里应有雨天");
    assert_eq!(accident::weather_k(day_info(&st_on(rainy)).weather), 1.6);
}

/// 渗透率（挪进 demand 组）每周上升、封顶。
#[test]
fn penetration_grows_weekly_and_caps() {
    assert!((demand::penetration_mult(1) - 1.0).abs() < 1e-9);
    let yr1 = demand::penetration_mult(52 * 7 + 1);
    assert!((yr1 - 1.08).abs() < 1e-6, "一年后渗透率应约 1.08，得到 {yr1}");
    assert!(demand::penetration_mult(u32::MAX / 2) <= daijia::config::cfg().demand.penetration_cap + 1e-9);
}

/// 需求星期驱动 demand_n：调休周六（需求星期 3 = 周四）和真实周四除掉星期档和渗透率后一致；
/// 除夕（周日）按周日档走，不是按 day 序号的周一档。
#[test]
fn demand_n_uses_demand_dow() {
    // 除掉 dow_mult×penetration×react.dem 后剩下的全是存档因子（口碑、价格方案、增长……），
    // 同一存档里任何两晚都应该相等——除非两晚取了同一档星期。
    let normalized = |st: &State, night: u32| {
        let n = Night::new(st.clone(), ctx(), 101);
        let dow = demand_dow(&n.info);
        let c = daijia::config::cfg();
        demand_n(&n) / (c.economy.dow_mult[dow] * demand::penetration_mult(night) * n.react.dem)
    };
    // 调休周六 2011-10-08（需求星期 3）vs 普通周四 2011-10-13（星期档同为 3；
    // 归一式已把两晚的渗透率差和天气差除掉，剩下的星期档必须一致）
    let sat = st_at(2, 10, 8);
    let thu = st_at(2, 10, 13);
    assert_eq!(demand_dow(&day_info(&sat)), 3);
    assert_eq!(demand_dow(&day_info(&thu)), 3);
    let sat_n = normalized(&sat, sat.day);
    let thu_n = normalized(&thu, thu.day);
    assert!(
        (sat_n - thu_n).abs() < 1e-9,
        "调休周六应和周四走同一档：{} vs {}",
        sat_n,
        thu_n
    );

    // 除夕（2012-01-22，周日）：若按旧 (day-1)%7 会取周一档，按需求星期取周日档。
    // 平台补贴按天数进入（D8 保留原样），两晚的平台倍率也一并除掉。
    let cny = st_at(3, 1, 22);
    let mon = st_at(2, 5, 2);
    let cny_info = day_info(&cny);
    let mon_info = day_info(&mon);
    let platform = |st: &State| daijia::rules::platform::platform_walkin_mult_with_state(st);
    let ratio = (demand_n(&Night::new(cny.clone(), ctx(), 101)) / react(&cny_info).dem)
        / (demand_n(&Night::new(mon.clone(), ctx(), 101)) / react(&mon_info).dem);
    let c = daijia::config::cfg();
    let expect = c.economy.dow_mult[demand_dow(&cny_info)] / c.economy.dow_mult[demand_dow(&mon_info)]
        * (demand::penetration_mult(cny.day) / demand::penetration_mult(mon.day))
        * (platform(&cny) / platform(&mon));
    assert_eq!(demand_dow(&cny_info), 6, "除夕是周日");
    assert_eq!(demand_dow(&mon_info), 6, "开局晚是劳动节假期最后一天，按周日档取");
    assert!(
        (ratio - expect).abs() < 1e-9,
        "除夕 demand_n 的星期档应按需求星期取（{expect}），得到 {ratio}"
    );
}

/// zone_lambda 用需求星期和节日曲线（is_hol）：端到端核对。
#[test]
fn zone_lambda_follows_demand_dow_and_holiday_curve() {
    // 放假日（2011-10-05，国庆中段）：key 配置了 → 节日曲线；数值加成被 on: first 关掉
    let n = mk_night_at(2, 10, 5);
    let lam = zone_lambda(&n, Zone::Night, 24.0 * 60.0);
    let dow = demand_dow(&n.info);
    let is_summer = n.info.season == city::calendar::Season::Summer;
    let is_hol = n.react.is_hol;
    assert!(is_hol, "国庆中段仍是假期曲线");
    assert!((n.react.dem - weather_dem(&n)).abs() < 1e-9, "on: first 只放第一天，第 3 天没有节日加成");
    let g = daijia::rules::demand::g_for_context(Zone::Night, 24.0 * 60.0, dow, is_summer, is_hol);
    let gz = daijia::rules::demand::gz_for_context(dow, is_summer, is_hol);
    let expect = n.n_demand * g / gz * zone_mult(&n.react, Zone::Night);
    assert!((lam - expect).abs() < 1e-9 * lam.max(1.0), "zone_lambda 要用需求星期和节日曲线");
}

/// 只把天气倍率从 react.dem 里拿出来（测试用：本用例的两天没有别的 key 生效）。
fn weather_dem(n: &Night) -> f64 {
    daijia::config::cfg()
        .calendar
        .weather_react
        .get(n.info.weather)
        .map(|w| w.dem)
        .unwrap_or(1.0)
}

/// 13. 真实除夕夜（江城三年 2012-01-22）的爆单和结算：年夜饭散场爆单要在 21–23 点
///     （游戏分钟 1260–1380，DS-391 把它从守岁钟声的 1448 提前到 1320），整晚跑完结算正常。
#[test]
fn chuxi_night_burst_fires_in_dinner_exit_window() {
    let st = st_at(3, 1, 22);
    // 爆单事件在当晚事件表里，时刻落在散场窗口，单数和商圈照配置。
    let n = Night::new(st.clone(), ctx(), 101);
    let hit = n.events.iter().find_map(|e| match &e.kind {
        daijia::night::EvKind::Burst { n, msg, .. } => Some((e.at, msg.clone(), *n)),
        _ => None,
    });
    let (at, msg, total) = hit.expect("除夕夜应有年夜饭散场爆单事件");
    assert_eq!(msg, "年夜饭陆续散场，满城叫代驾");
    assert_eq!(total, 18);
    assert!((1260.0..=1380.0).contains(&at), "散场爆单应在 21–23 点（1260–1380），得到 {at}");
    // 整晚跑完：不救济不破产，有完单、公司有流水（结算面板的数字齐）。
    let res = run_night(&st, &ctx(), 101, &[]);
    assert!(
        !matches!(res.end, daijia::types::NightEnd::Bankrupt),
        "除夕夜不该破产：{:?}",
        res.end
    );
    assert!(res.done > 0, "除夕夜应有完单");
    assert!(res.summary.company > 0, "除夕夜公司应有流水");
}

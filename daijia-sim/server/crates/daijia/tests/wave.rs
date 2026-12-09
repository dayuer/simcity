//! 补贴波与市场台阶按日期生效（历史线计划任务 6；D6、待确认 #7）。

use daijia::config::cfg;
use daijia::rules::platform::{market_poach_p, market_walkin_mult, market_step, snatch_p, sync_platform_phase, PlatformPhase};
use daijia::types::{new_state, MorningCard};

fn at(ch: usize, y: u32, m: u8, d: u8) -> daijia::types::State {
    let mut st = new_state();
    st.ch = ch as u32;
    st.date = city::calendar::ordinal(y, m, d).unwrap();
    st
}

/// 飞鸽的市场台阶从进场日生效，之前完全不作用。
#[test]
fn feige_market_step_applies_from_its_date_and_not_before() {
    let before = at(0, 4, 12, 31);
    let after = at(1, 5, 1, 1);
    assert!(market_step(&before).is_none());
    assert_eq!(market_walkin_mult(&before), 1.0);
    assert_eq!(market_poach_p(&before), 0.0);
    // 台阶数值随任务 23 调（轮 4：0.62），断言「进城后明显下降 + 等于配置首档」
    assert!(market_walkin_mult(&after) < 0.8, "飞鸽进城后散客单大幅下降");
    let step0 = daijia::config::cfg().platform.market[0].walkin_mult;
    assert!((market_walkin_mult(&after) - step0).abs() < 1e-9);
    assert!(market_poach_p(&after) > 0.0, "飞鸽常驻挖人");
}

/// 江城八年飞鸽抽成 15% → 20%，挖人概率相应降低。
#[test]
fn feige_take_rises_to_20_percent_in_jiangcheng_year_8() {
    let y6 = market_step(&at(2, 6, 7, 1)).unwrap();
    let y8 = market_step(&at(2, 8, 4, 1)).unwrap();
    assert!((y6.take - 0.15).abs() < 1e-9);
    assert!((y8.take - 0.20).abs() < 1e-9);
    assert!(market_poach_p(&at(2, 8, 4, 1)) < market_poach_p(&at(2, 6, 7, 1)));
}

/// 快马波江城六年 7/28 进场（出拍板卡）、10/1 停补。
#[test]
fn kuaima_wave_enters_on_july_28_year_6_and_stops_subsidy_in_october() {
    let mut st = at(2, 6, 7, 27);
    let (mut ev, mut nt) = (vec![], vec![]);
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::PreEntry);
    st.date = city::calendar::ordinal(6, 7, 28).unwrap();
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::Subsidy);
    assert!(matches!(st.morning_q.first(), Some(MorningCard::PlatformWar { .. })));
    st.date = city::calendar::ordinal(6, 10, 1).unwrap();
    sync_platform_phase(&mut st, &mut ev, &mut nt);
    assert_eq!(st.platform_phase, PlatformPhase::Ebb);
}

/// 抢单概率只在补贴波窗口里非零。
#[test]
fn snatching_p_is_zero_before_the_wave_and_positive_during() {
    assert_eq!(snatch_p(&at(2, 6, 7, 20)), 0.0);
    let mut st = at(2, 6, 8, 20);
    st.platform_phase = PlatformPhase::Subsidy;
    assert!(snatch_p(&st) > 0.0);
    // 停补之后不再抢单
    st.platform_phase = PlatformPhase::Ebb;
    assert_eq!(snatch_p(&st), 0.0);
    // 万象波（第 5 章）是低价内卷，不抢单
    let mut wx = at(4, 15, 4, 10);
    wx.platform_phase = PlatformPhase::Subsidy;
    assert_eq!(snatch_p(&wx), 0.0, "万象波 snatch_p = 0");
}

/// 结盟按章解锁（第 2 章起），不再看平台是否进城。
#[test]
fn alliance_unlocks_by_chapter_not_by_platform() {
    let mut st = at(1, 5, 4, 1);
    st.users = cfg().alliance.min_users;
    let tmpl = st.drivers[0].clone();
    while st.drivers.len() < cfg().alliance.min_drivers as usize {
        let mut d = tmpl.clone();
        d.id = 1000 + st.drivers.len() as u32;
        st.drivers.push(d);
    }
    assert!(daijia::rules::alliance::alliance_unlocked(&st));
    st.ch = 0;
    assert!(!daijia::rules::alliance::alliance_unlocked(&st), "第 1 章不解锁结盟");
}

/// 第 2 章「三条路」：自己做 App 要先有钱，做了以后回补一部分飞鸽的散客倍率（历史线任务 15）。
#[test]
fn chapter2_fork_app_option_needs_cash_and_softens_feige() {
    use daijia::command::{apply_card, CmdError};
    let mut st = at(1, 5, 4, 1); // 第 2 章第一天，飞鸽台阶已生效（5/1/1 起 0.45）
    st.cash = 100;
    assert_eq!(
        apply_card(&mut st, &MorningCard::Chapter2Fork, 0),
        Err(CmdError::NotEnoughCash)
    );
    st.cash = 100_000;
    let before = market_walkin_mult(&st);
    apply_card(&mut st, &MorningCard::Chapter2Fork, 0).unwrap();
    assert_eq!(st.cash, 100_000 - cfg().chapter_events.fork.app_cost);
    assert!(st.own_app);
    assert!(
        market_walkin_mult(&st) > before,
        "做了 App 要回补散客倍率：{} → {}",
        before,
        market_walkin_mult(&st)
    );
    assert!(market_walkin_mult(&st) <= 1.0);
    // 重复选同一个选项要被拒
    assert_eq!(
        apply_card(&mut st, &MorningCard::Chapter2Fork, 0),
        Err(CmdError::AlreadyOwned)
    );
}

/// 「都不选」之后这张卡不再出（roll_morning_queue 不再挂它）。
#[test]
fn chapter2_fork_stops_coming_back_after_declining() {
    use daijia::command::{apply_card, roll_morning_queue};
    let mut st = at(1, 5, 4, 1);
    apply_card(&mut st, &MorningCard::Chapter2Fork, 3).unwrap();
    assert_eq!(st.fork_done & 0b1000, 0b1000);
    roll_morning_queue(&mut st);
    assert!(
        !st.morning_q.iter().any(|c| matches!(c, MorningCard::Chapter2Fork)),
        "「都不选」之后不再出三条路卡"
    );
}

/// 进了第 2 章早上会挂出三条路卡；第 1 章不挂。
#[test]
fn chapter2_fork_appears_on_the_chapter2_morning_only() {
    use daijia::command::roll_morning_queue;
    let mut ch2 = at(1, 5, 4, 1);
    ch2.ch_seen = 2;
    ch2.opened = true;
    roll_morning_queue(&mut ch2);
    assert!(
        ch2.morning_q.first().is_some_and(|c| matches!(c, MorningCard::Chapter2Fork)),
        "第 2 章第一天早上要出三条路卡"
    );
    let mut ch1 = at(0, 2, 5, 2);
    ch1.ch_seen = 1;
    ch1.opened = true;
    roll_morning_queue(&mut ch1);
    assert!(!ch1.morning_q.iter().any(|c| matches!(c, MorningCard::Chapter2Fork)));
}

/// 飞鸽挖走司机时夜报有一句白描（历史线任务 15）；平台新闻和计数照旧。
#[test]
fn poached_by_feige_leaves_a_narrator_line_in_the_night_report() {
    use simcore::rng::Rng;
    let mut st = at(1, 5, 6, 1);
    st.cash = 50_000;
    for _ in 0..6 {
        daijia::command::apply_command(&mut st, &daijia::command::Command::Hire { senior: false, deposit: false, training: false }).unwrap();
    }
    for d in st.drivers.iter_mut() {
        d.morale = 10; // 士气压到线下（poach_morale_below 38），只等概率抽中
    }
    let names0: Vec<String> = st.drivers.iter().map(|d| d.name.clone()).collect();
    let template = cfg().narrative.narrator.poach_feige.clone();
    assert!(template.contains("{name}"));
    for seed in 1..=5000u32 {
        let mut probe = st.clone();
        let mut rng = Rng::new(seed);
        let (news, narr) = daijia::rules::platform::step_platform_night(&mut probe, &mut rng);
        if probe.drivers.len() < st.drivers.len() {
            let taken = names0.iter().find(|n| !probe.drivers.iter().any(|d| d.name == **n)).unwrap();
            assert_eq!(probe.stat.poached, 1, "复盘计数 poached 要 +1");
            assert!(news.iter().any(|s| s.contains("挖走") && s.contains(taken.as_str())), "平台新闻照旧：{news:?}");
            assert!(
                narr.len() == 1 && narr[0] == template.replace("{name}", taken),
                "夜报白描一句带司机名：{narr:?}"
            );
            return;
        }
    }
    panic!("5000 个种子里都没抽中飞鸽挖人，检查概率配置");
}

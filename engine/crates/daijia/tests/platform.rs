//! 大平台按日期进场（历史线 D6）：
//! - 快马波江城六年 7/28 进场、10/1 停补；补贴期散客单掉一截、有抢单，停补后回流
//! - 飞鸽市场台阶从江城五年元旦起压散客、常驻挖人
//! - 进场与停补触发全城新闻；「跟着烧」烧钱、护城河保用户

use daijia::config::cfg;
use daijia::night::{run_night, spawn::demand_n, Night};
use daijia::rules::platform::{market_walkin_mult, platform_walkin_mult_with_state, PlatformPhase};
use daijia::types::{new_state, NightCtx};

fn ctx() -> NightCtx {
    NightCtx {
        owned_slots: Vec::new(),
        fare_bonus_pct: 0,
    }
}

/// 把存档挪到某年某月某日（day 同步推，从开局起算）。
fn at(y: u32, m: u8, d: u8) -> daijia::types::State {
    let mut st = new_state();
    let start = city::calendar::ordinal(2, 5, 2).unwrap();
    st.date = city::calendar::ordinal(y, m, d).unwrap();
    st.day = st.date.saturating_sub(start) + 1;
    st
}

/// 换用例（进场 / 停补发新闻、PlatformWar 卡）不再依赖周数，改按日期直接推进（DS-393 同因）。
#[test]
fn wave_entry_and_ebb_emit_news_and_war_card() {
    let mut st = at(6, 7, 27); // 快马进场前一天
    let r_entry = run_night(&st, &ctx(), 404, &[]);
    st = r_entry.state;
    assert_eq!(st.platform_phase, PlatformPhase::Subsidy);
    assert_eq!(st.platform_wave, "kuaima");
    assert!(
        matches!(st.morning_q.first(), Some(daijia::types::MorningCard::PlatformWar { .. })),
        "进场日早上要出拍板卡"
    );
    assert!(
        st.platform_news.iter().any(|s| s.contains("快马代驾")),
        "should emit entry news: {:?}",
        st.platform_news
    );
    assert!(r_entry.summary.platform_events.iter().any(|s| s.contains("快马代驾")));

    st.date = city::calendar::ordinal(6, 9, 30).unwrap(); // 停补前一天
    let r_ebb = run_night(&st, &ctx(), 405, &[]);
    assert_eq!(r_ebb.state.platform_phase, PlatformPhase::Ebb);
    assert!(
        r_ebb.state.platform_news.iter().any(|s| s.contains("退潮")),
        "should emit ebb news: {:?}",
        r_ebb.state.platform_news
    );
}

/// 补贴期散客单比波前低一截，停补后回升（需求归一到天气后比较）。
#[test]
fn subsidy_drops_walkin_and_ebb_rebounds() {
    use daijia::calendar::{day_info, react};

    let base = new_state();
    let start = city::calendar::ordinal(2, 5, 2).unwrap();
    let clean = |st: &daijia::types::State| {
        let info = day_info(st);
        !info.events.contains(&"match_night") && !info.events.contains(&"policy_shock")
    };
    // 三晚都无赛事夜、无政策冲击；间隔整 7 天（真实星期几相同，潮汐曲线形状一致）
    let mut probe = base.clone();
    let picked = (16u32..=24)
        .find(|&off| {
            for k in [0u32, 14, 63] {
                probe.date = city::calendar::ordinal(6, 7, 12).unwrap() + off + k;
                if !clean(&probe) {
                    return false;
                }
            }
            true
        })
        .expect("应有一组三晚都干净的补贴对比日");
    let dem_of = |st: &daijia::types::State| react(&day_info(st)).dem;

    let mk = |off: u32, phase: PlatformPhase| {
        let mut s = base.clone();
        s.date = city::calendar::ordinal(6, 7, 12).unwrap() + off;
        s.day = s.date - start + 1;
        s.platform_wave = "kuaima".into();
        s.platform_phase = phase;
        let dem = demand_n(&Night::new(s.clone(), ctx(), 101)) / dem_of(&s);
        let mult = platform_walkin_mult_with_state(&s);
        (dem, mult)
    };
    // 波前（7/12+16 = 7/28 前两天，PreEntry 只算市场台阶）；补贴中段（+30 → 8/11，约第 2 周）；
    // 停补后（+65 → 10/5，进 Ebb 且和补贴日隔五周同星期，去掉星期几的噪声）
    let (pre_dem, pre_mult) = mk(picked, PlatformPhase::PreEntry);
    let (sub_dem, sub_mult) = mk(picked + 30, PlatformPhase::Subsidy);
    let (ebb_dem, ebb_mult) = mk(picked + 65, PlatformPhase::Ebb);
    // 台阶/波线数值随任务 23 调（轮 4：台阶 0.62、波地板 0.78），断言读配置不再写死
    let step = cfg().platform.market[0].walkin_mult;
    let floor = cfg().platform.waves.iter().find(|w| w.key == "kuaima").map(|w| w.walkin_mult_by_week[2]).expect("kuaima 波");
    let expected = step * floor;
    assert!(
        (sub_mult - expected).abs() < 1e-9,
        "补贴期散客倍率 = 台阶 × 波地板（{step} × {floor}）：{sub_mult}"
    );
    assert!(sub_mult < 1.0, "补贴期散客倍率应低于 1：{sub_mult}");
    assert!(sub_mult < pre_mult, "补贴期应比波前低：{sub_mult} vs {pre_mult}");
    assert!(ebb_mult > sub_mult, "停补后应回升：{ebb_mult} vs {sub_mult}");
    assert!(sub_dem < pre_dem, "补贴期需求应比波前低：{sub_dem} vs {pre_dem}");
    assert!(ebb_dem > sub_dem, "停补后需求应回升：{ebb_dem} vs {sub_dem}");
}

// 聚合入口换成服务商合同（历史线任务 11 / D7）：导流单量与抽成改由 tests/contract.rs
// 和 rules::contract 按合同数据管，原「接入万象出行入口」运营手段的夜晚对比测试随之删除。

/// 「跟着烧」硬拼：现金被跟烧消耗，散客持续叛逃，份额下跌；停补后只有部分回流。
#[test]
fn burn_hard_loses_cash_and_share_drops_to_low() {
    let mut base_st = at(6, 9, 20); // 补贴末段，跑 13 晚到停补之后
    base_st.cash = 20_000;
    base_st.users = 800;
    base_st.player_share = 0.35;
    while base_st.drivers.len() < 12 {
        let mut d = base_st.drivers[0].clone();
        d.id = base_st.drivers.len() as u32 + 1;
        base_st.drivers.push(d);
    }
    base_st.platform_wave = "kuaima".into();
    base_st.platform_phase = PlatformPhase::Subsidy;
    base_st.platform_strategy = Some(0); // 跟着硬拼烧钱
    base_st.moat_users = 0; // 无护城河，全为散客

    let initial_cash = base_st.cash;
    let initial_share = base_st.player_share;
    let initial_users = base_st.users;

    let mut st = base_st;
    let mut max_wanxiang_users = 0i64;
    for d in 0..13 {
        let r = run_night(&st, &ctx(), 500 + d, &[]);
        if r.state.wanxiang_users > max_wanxiang_users {
            max_wanxiang_users = r.state.wanxiang_users;
        }
        st = r.state;
    }

    assert!(st.cash < initial_cash, "硬拼烧钱导致现金消耗: {} < {}", st.cash, initial_cash);
    assert!(st.player_share < initial_share, "散客流失导致份额下跌: {} < {}", st.player_share, initial_share);
    assert!(max_wanxiang_users > 0, "补贴期间平台抢占了用户: {}", max_wanxiang_users);
    assert_eq!(st.platform_phase, PlatformPhase::Ebb, "跑到 10 月应已停补");
    assert!(st.users < initial_users, "停补后仅部分回流，用户总数永久下降: {} < {}", st.users, initial_users);
}

/// 护城河（会员、企业月结、商户返佣、盟友）守住用户，停补后大批基础用户还在。
#[test]
fn moat_strategy_survives_and_recovers_partially() {
    let mut st = at(6, 9, 20);
    st.cash = 20_000;
    st.users = 600;
    st.platform_wave = "kuaima".into();
    st.platform_phase = PlatformPhase::Subsidy;
    st.platform_strategy = Some(1); // 守大客户（默认）

    st.ops.insert("member".into(), true);
    st.ops.insert("enterprise".into(), true);
    st.partner_rebate = 1;
    st.rivals[0].allied = true;

    let initial_users = st.users;

    for d in 0..13 {
        let r = run_night(&st, &ctx(), 600 + d, &[]);
        st = r.state;
    }

    assert_eq!(st.platform_phase, PlatformPhase::Ebb, "跑到 10 月应已停补");
    assert!(st.users < initial_users, "部分散客永久留在平台，用户数回不到开战前");
    assert!(st.users >= 100, "但依靠护城河保住了大批基础用户，未被彻底归零: {}", st.users);
}

/// 平台战哪怕被打垮，只要未现金断裂，绝不会立即游戏结束。
#[test]
fn platform_defeat_never_instantly_ends_game() {
    let mut st = at(6, 8, 20);
    st.cash = 8_000; // 现金充足未破产
    st.platform_wave = "kuaima".into();
    st.platform_phase = PlatformPhase::Subsidy;
    st.platform_strategy = Some(1);
    st.users = 100; // 规模很小被打垮

    let r = run_night(&st, &ctx(), 707, &[]);
    assert_eq!(r.end, daijia::types::NightEnd::Normal, "平台战哪怕被打垮，只要未现金断裂，绝不会立即游戏结束");
}

/// 飞鸽市场台阶：进城日起散客倍率 < 1，且随日期取最近一档（walkin 单测的日期版）。
#[test]
fn market_step_applies_by_date_and_compounds_into_demand() {
    let before = at(2, 4, 30);
    let after = at(5, 4, 1); // 飞鸽进场日（江城五年元旦）
    assert_eq!(market_walkin_mult(&before), 1.0, "飞鸽进城前没有市场台阶");
    // 台阶数值随任务 23 调（轮 4：0.62 / 0.78），断言读配置
    let m0 = cfg().platform.market[0].walkin_mult;
    let m2 = cfg().platform.market[2].walkin_mult;
    assert!((market_walkin_mult(&after) - m0).abs() < 1e-9);
    let late = at(8, 2, 1);
    assert!((market_walkin_mult(&late) - m2).abs() < 1e-9, "江城八年取第三档");
    let _ = cfg(); // 保持 cfg 导入（台阶数字来自配置）
}

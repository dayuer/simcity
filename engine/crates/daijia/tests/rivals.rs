//! W5/DS-220 对手公司模型与份额单测：
//! - 3 家对手公司（含江北快跑）与初始份额加总 = 100%
//! - 每周结算后份额加总 = 100%
//! - 对手降价时你的散客单下降
//! - 对手抢签成功时该商圈你的单量下降

use daijia::night::{run_night, spawn::{demand_n, zone_lambda}, Night};
use city::Zone;
use daijia::rules::rivals::RivalStyle;
use daijia::types::{new_state, NightCtx};

fn ctx() -> NightCtx {
    NightCtx {
        owned_slots: Vec::new(),
        fare_bonus_pct: 0,
    }
}

#[test]
fn initial_rivals_and_share_sum_100() {
    let st = new_state();
    assert_eq!(st.rivals.len(), 3);
    assert!(st.rivals.iter().any(|r| r.name == "江北快跑" && r.style == RivalStyle::Merchant));
    assert!(st.rivals.iter().any(|r| r.style == RivalStyle::Price));
    assert!(st.rivals.iter().any(|r| r.style == RivalStyle::Service));

    let total = st.player_share + st.rivals.iter().map(|r| r.share).sum::<f64>();
    assert!((total - 1.0).abs() < 1e-9, "initial share sum = {total}");
}

#[test]
fn weekly_share_update_sums_to_100_and_resets_week_orders() {
    let mut st = new_state();
    let prev_player = st.player_share;
    for d in 1..=7 {
        st.day = d;
        let res = run_night(&st, &ctx(), 100 + d, &[]);
        st = res.state;
    }
    let total = st.player_share + st.rivals.iter().map(|r| r.share).sum::<f64>();
    assert!((total - 1.0).abs() < 1e-9, "weekly share sum = {total}");
    assert_eq!(st.player_week_orders, 0);
    assert!(st.rivals.iter().all(|r| r.week_orders == 0));
    assert_ne!(st.player_share, prev_player);
}

#[test]
fn rival_price_cut_reduces_player_walkin_orders() {
    let base_st = new_state();
    let mut cut_st = new_state();
    cut_st.rivals[1].price_cut_days = 3;

    let n_base = Night::new(base_st.clone(), ctx(), 42);
    let n_cut = Night::new(cut_st.clone(), ctx(), 42);
    assert!(
        demand_n(&n_cut) < demand_n(&n_base),
        "demand_n should drop when rival cuts price: {} vs {}",
        demand_n(&n_cut),
        demand_n(&n_base)
    );

    // 实际单量按 20 个种子求和比：对手降价只让需求期望掉一点，单个种子下派单、溢价的随机波动会盖过它
    // （v48 批处理派单改了随机数的消耗顺序后，种子 42 单晚就是降价那晚反而多）。
    // 单量 = 完成 + 丢单 + 被商圈溢价劝退。
    let total = |st: &daijia::types::State| -> u32 {
        (0..20u32)
            .map(|k| {
                let r = run_night(st, &ctx(), 42 + k, &[]);
                r.done + r.lost + r.summary.surge_quit
            })
            .sum()
    };
    let tot_base = total(&base_st);
    let tot_cut = total(&cut_st);
    assert!(
        tot_cut < tot_base,
        "player total orders should drop when rival cuts price: {tot_cut} vs {tot_base}"
    );
}

#[test]
fn rival_signed_zone_reduces_player_zone_orders() {
    let base_st = new_state();
    let mut sign_st = new_state();
    sign_st.rivals[0].signed_zones.push("food".into());

    let n_base = Night::new(base_st.clone(), ctx(), 77);
    let n_sign = Night::new(sign_st.clone(), ctx(), 77);
    let lam_base = zone_lambda(&n_base, Zone::Food, 21.0 * 60.0);
    let lam_sign = zone_lambda(&n_sign, Zone::Food, 21.0 * 60.0);
    assert!(
        lam_sign < lam_base,
        "food zone_lambda should drop when rival signs food: {lam_sign} vs {lam_base}"
    );

    // 非抢签商圈不受此影响
    let lam_night_base = zone_lambda(&n_base, Zone::Night, 23.0 * 60.0);
    let lam_night_sign = zone_lambda(&n_sign, Zone::Night, 23.0 * 60.0);
    assert!((lam_night_sign - lam_night_base).abs() < 1e-9);
}

#[test]
fn rival_squat_reduces_player_zone_orders() {
    let base_st = new_state();
    let mut squat_st = new_state();
    squat_st.rivals[0].squat_zones.push("night".into());

    let n_base = Night::new(base_st, ctx(), 88);
    let n_squat = Night::new(squat_st, ctx(), 88);
    let lam_base = zone_lambda(&n_base, Zone::Night, 23.0 * 60.0);
    let lam_squat = zone_lambda(&n_squat, Zone::Night, 23.0 * 60.0);
    assert!(lam_squat < lam_base, "squatting should reduce zone_lambda");
}

#[test]
fn rival_actions_trigger_deterministically_over_weeks() {
    let run_seq = || {
        let mut st = new_state();
        let mut news_seen = 0usize;
        for d in 1..=21 {
            st.day = d;
            let res = run_night(&st, &ctx(), 500 + d, &[]);
            news_seen += res.summary.rival_events.len();
            st = res.state;
        }
        (st, news_seen)
    };
    let (s1, ev1) = run_seq();
    let (s2, ev2) = run_seq();
    assert_eq!(s1, s2, "rival AI must be deterministic");
    assert_eq!(ev1, ev2);
    assert!(ev1 > 0, "expected rival events over 21 days");
    assert!(!s1.rival_news.is_empty(), "expected rival_news to be populated");
    let has_action = s1.rivals.iter().any(|r| {
        !r.signed_zones.is_empty() || !r.squat_zones.is_empty() || r.price_cut_days > 0
    });
    assert!(has_action, "expected rivals to sign/squat/cut prices over 21 days");
}

#[test]
fn rival_poach_can_steal_low_morale_driver_or_shake_morale() {
    use simcore::Rng;
    use daijia::rules::rivals::step_rivals_night;

    let mut st = new_state();
    st.day = 10;
    // 加到 5 人，且把第 5 个司机士气降到 20，确保挖角条件成立
    let mut extra = st.drivers[0].clone();
    extra.id = 5;
    extra.name = "阿强".into();
    extra.morale = 20;
    st.drivers.push(extra);

    let mut poached = false;
    let mut shaken = false;
    for seed in 1..=200 {
        let mut s = st.clone();
        let mut rng = Rng::new(seed);
        let evs = step_rivals_night(&mut s, &mut rng);
        if s.drivers.len() == 4 && evs.iter().any(|e| e.contains("挖走了")) {
            poached = true;
            break;
        }
    }
    assert!(poached, "expected at least one seed to trigger driver poach");

    // 士气 >= 35 时不会直接挖走，而是动摇士气
    let mut st_ok = st.clone();
    st_ok.drivers[4].morale = 60;
    for seed in 1..=200 {
        let mut s = st_ok.clone();
        let mut rng = Rng::new(seed);
        let evs = step_rivals_night(&mut s, &mut rng);
        if evs.iter().any(|e| e.contains("动心")) {
            assert_eq!(s.drivers.len(), 5);
            assert_eq!(s.drivers[4].morale, 55);
            shaken = true;
            break;
        }
    }
    assert!(shaken, "expected at least one seed to shake morale");
}

#[test]
fn threat_calc_and_act_prob_at_boundary_shares() {
    let c = daijia::config::cfg();
    // 份额 0.22（未排第一）：威胁度 = 0，出招概率等于 act_p
    let threat_low = c.rivals.calc_threat(0.22, false);
    assert_eq!(threat_low, 0.0);
    let act_p_low = c.rivals.calc_act_p(threat_low);
    assert_eq!(act_p_low, c.rivals.act_p);

    // 份额 0.45 且排第一：威胁度 = 1.0，出招概率封顶为 0.95
    let threat_high = c.rivals.calc_threat(0.45, true);
    assert_eq!(threat_high, 1.0);
    let act_p_high = c.rivals.calc_act_p(threat_high);
    assert_eq!(act_p_high, 0.95);
}

#[test]
fn threat_targeting_lands_in_most_profitable_zone() {
    use simcore::Rng;
    use daijia::rules::rivals::{step_rivals_night, top_profitable_zones};

    let mut st = new_state();
    st.day = 10;
    // 设为高份额第一名，让 threat >= 0.6
    st.player_share = 0.45;
    for r in &mut st.rivals {
        r.share = (1.0 - 0.45) / 3.0;
        r.signed_zones.clear();
        r.squat_zones.clear();
    }
    // 设置 slot_fares：CBD (slot 8) 赚最多 (8000)，Snack (slot 6) 次之 (4000)，其他为 0
    let mut fares = vec![0i64; 12];
    fares[8] = 8000;
    fares[6] = 4000;
    st.slot_fares = fares;

    let tops = top_profitable_zones(&st);
    assert_eq!(tops[0], "cbd", "最赚钱商圈应为 cbd");
    assert_eq!(tops[1], "snack", "第二赚钱商圈应为 snack");

    // 找到一个触发抢商户（action == 2）的种子
    let mut signed_cbd = false;
    for seed in 1..=500 {
        let mut s = st.clone();
        let mut rng = Rng::new(seed);
        let evs = step_rivals_night(&mut s, &mut rng);
        if evs.iter().any(|e| e.contains("抢签了")) {
            // 对手签下的商圈应是玩家最赚钱的商圈之一（cbd 或 snack）
            for r in &s.rivals {
                if r.signed_zones.contains(&"cbd".to_string()) {
                    signed_cbd = true;
                    break;
                }
            }
        }
        if signed_cbd {
            break;
        }
    }
    assert!(signed_cbd, "threat >= 0.6 时抢签应落在玩家最赚钱的商圈 cbd");
}

#[test]
fn state_has_threat_field_and_serializes_to_json() {
    let mut st = new_state();
    st.threat = 0.75;
    let json_str = serde_json::to_string(&st).expect("serialize state");
    assert!(json_str.contains("\"threat\":0.75"), "JSON 应包含 threat 字段：{json_str}");

    let restored: daijia::types::State = serde_json::from_str(&json_str).expect("deserialize state");
    assert_eq!(restored.threat, 0.75);

    // new_state_json 也包含 threat
    let new_json = daijia::json::new_state_json();
    assert!(new_json.contains("\"threat\":"), "new_state_json 应包含 threat：{new_json}");
}

#[test]
fn price_war_three_strategies_fare_and_demand_mults() {
    use daijia::command::apply_card;
    use daijia::rules::rivals::{price_war_fare_mult, price_war_walkin_mult};
    use daijia::types::MorningCard;

    let mut st = new_state();
    st.rivals[0].in_price_war = true;
    st.zone_rep = vec![4.8, 4.2, 4.5, 4.6, 4.7, 4.0, 4.5, 4.5, 4.5];

    let card = MorningCard::PriceWar {
        rival_id: st.rivals[0].id.clone(),
        rival_name: st.rivals[0].name.clone(),
    };

    // 应对 0: 跟降
    st.morning_q = vec![card.clone()];
    apply_card(&mut st, &card, 0).expect("apply choice 0");
    assert_eq!(st.price_war_strategy, Some(0));
    assert!((price_war_fare_mult(&st) - 0.88).abs() < 1e-9, "跟降车费打 0.88 折");
    assert!((price_war_walkin_mult(&st, None) - 1.0).abs() < 1e-9, "跟降散客单不掉（倍率 1.0）");
    assert!((price_war_walkin_mult(&st, Some(Zone::Food)) - 1.0).abs() < 1e-9);
    assert!((price_war_walkin_mult(&st, Some(Zone::Night)) - 1.0).abs() < 1e-9);

    // 应对 1: 不跟，拼服务（默认）
    apply_card(&mut st, &card, 1).expect("apply choice 1");
    assert_eq!(st.price_war_strategy, Some(1));
    assert!((price_war_fare_mult(&st) - 1.0).abs() < 1e-9, "拼服务车费不打折");
    // Zone::Food 口碑 4.8 >= 4.6，散客单只掉一半（倍率 0.94）
    assert!((price_war_walkin_mult(&st, Some(Zone::Food)) - 0.94).abs() < 1e-9, "高口碑商圈倍率 0.94");
    // Zone::Night 口碑 4.2 < 4.6，散客单照掉（倍率 0.88）
    assert!((price_war_walkin_mult(&st, Some(Zone::Night)) - 0.88).abs() < 1e-9, "低口碑商圈倍率 0.88");

    // 应对 2: 补贴老客（没开会员且没开召回时不可选）
    st.ops.clear();
    let err = apply_card(&mut st, &card, 2).unwrap_err();
    assert_eq!(err, daijia::command::CmdError::OpLocked, "未开会员或召回时不可选补贴老客");

    // 开通会员后可选
    st.ops.insert("member".into(), true);
    apply_card(&mut st, &card, 2).expect("apply choice 2 with member");
    assert_eq!(st.price_war_strategy, Some(2));
    assert!((price_war_fare_mult(&st) - 1.0).abs() < 1e-9, "补贴老客车费不打折");
    assert!((price_war_walkin_mult(&st, Some(Zone::Food)) - 0.88).abs() < 1e-9, "散客单照掉（倍率 0.88）");
}

#[test]
fn price_war_burns_cash_and_exits_to_cooldown() {
    let mut st = new_state();
    st.day = 5;
    // 设对手现金为 1100 元（exit 线为 1000 元，每晚烧 400 元，单量回血约 200+ 元，净烧后跌破 1000 元）
    st.rivals[0].cash = 1100;
    st.rivals[0].in_price_war = true;
    st.rivals[0].price_war_days = 0;
    st.price_war_strategy = Some(1);
    st.price_war_rival_id = Some(st.rivals[0].id.clone());

    // 跑一晚
    let res = run_night(&st, &ctx(), 42, &[]);
    st = res.state;

    // 对手净消耗后现金降到 1000 以下，价格战结束
    assert!(!st.rivals[0].in_price_war, "价格战应结束");
    assert_eq!(st.rivals[0].price_war_cooldown, 14, "进入 14 晚冷却");
    assert_eq!(st.price_war_strategy, None, "玩家价格战策略重置");
    assert_eq!(st.price_war_rival_id, None, "发起对手 id 重置");

    // 再跑一晚，冷却时间递减
    st.day = 6;
    let res2 = run_night(&st, &ctx(), 43, &[]);
    assert_eq!(res2.state.rivals[0].price_war_cooldown, 13, "冷却倒计时减 1");
}

#[test]
fn price_war_batch_run_defaults_to_service() {
    let mut st = new_state();
    st.day = 5;
    st.rivals[0].in_price_war = true;
    st.morning_q = vec![daijia::types::MorningCard::PriceWar {
        rival_id: st.rivals[0].id.clone(),
        rival_name: st.rivals[0].name.clone(),
    }];

    // 批量跑未手动选卡，直接 run_night
    let n = Night::new(st, ctx(), 100);
    assert_eq!(n.st.price_war_strategy, Some(1), "批量跑/超时应自动走默认项 1（不跟，拼服务）");
    assert!(n.st.morning_q.is_empty(), "晨间卡队列中的价格战卡已被自动消费");
}

#[test]
fn poach_wave_three_strategies_costs_and_retention() {
    use daijia::command::apply_card;
    use daijia::types::MorningCard;

    let init_st = || {
        let mut st = new_state();
        st.cash = 2000;
        st.day = 10;
        // 确保有至少 5 位司机
        while st.drivers.len() < 5 {
            let mut d = st.drivers[0].clone();
            d.id = st.drivers.len() as u32 + 1;
            st.drivers.push(d);
        }
        st.drivers[0].last_earn = 500;
        st.drivers[0].stars = 4.9; // 王牌
        st.drivers[0].morale = 80;

        st.drivers[1].last_earn = 400;
        st.drivers[1].stars = 4.2;
        st.drivers[1].morale = 60;

        st.drivers[2].last_earn = 300;
        st.drivers[2].stars = 3.8;
        st.drivers[2].morale = 50;
        st
    };

    let target_ids = vec![1, 2, 3];
    let card = MorningCard::PoachWave {
        rival_id: "jbkp".into(),
        rival_name: "江北快跑".into(),
        targets: target_ids.clone(),
    };

    // 1. 应对 0：加留人奖（每人 300，共 900，全留，士气 +5）
    {
        let mut st = init_st();
        let m0 = st.drivers[0].morale;
        let m1 = st.drivers[1].morale;
        let m2 = st.drivers[2].morale;
        apply_card(&mut st, &card, 0).expect("apply choice 0");
        assert_eq!(st.cash, 2000 - 900, "扣除 900 元留人奖");
        assert_eq!(st.drivers.len(), 5, "全员留下");
        assert_eq!(st.drivers[0].morale, (m0 + 5).min(100));
        assert_eq!(st.drivers[1].morale, (m1 + 5).min(100));
        assert_eq!(st.drivers[2].morale, (m2 + 5).min(100));
    }

    // 2. 应对 1：只留王牌（花 300 留星级最高的 1 人，即 driver 1）
    {
        let mut st = init_st();
        apply_card(&mut st, &card, 1).expect("apply choice 1");
        assert_eq!(st.cash, 2000 - 300, "扣除 300 元王牌留人奖");
        assert!(
            st.drivers.iter().any(|d| d.id == 1),
            "星级最高的王牌司机必然留下"
        );
    }

    // 3. 应对 2：不留（默认，花 0 元）
    {
        let mut st = init_st();
        apply_card(&mut st, &card, 2).expect("apply choice 2");
        assert_eq!(st.cash, 2000, "不花留人奖");
    }

    // 4. 批量跑自动走默认项 2（不留）
    {
        let mut st = init_st();
        st.morning_q = vec![card.clone()];
        let n = Night::new(st, ctx(), 100);
        assert_eq!(n.st.cash, 2000, "批量跑不留，不花钱");
        assert!(n.st.morning_q.is_empty(), "晨间卡队列已被自动消费");
    }
}

#[test]
fn poach_leave_prob_gold_vs_bronze() {
    use daijia::rules::rivals::calc_poach_leave_prob;
    use daijia::types::Driver;

    let st = new_state();

    let gold_driver = Driver {
        id: 101,
        name: "黄金老周".into(),
        stars: 4.8,
        orders: 150, // 达到黄金等级 (>=4.6星 且 >=80单)
        morale: 90,
        last_earn: 600,
        deposit: 0,
        ..st.drivers[0].clone()
    };

    let bronze_driver = Driver {
        id: 102,
        name: "青铜新人".into(),
        stars: 3.5,
        orders: 10,
        morale: 40,
        last_earn: 100,
        deposit: 0,
        ..st.drivers[0].clone()
    };

    let p_gold = calc_poach_leave_prob(&st, &gold_driver);
    let p_bronze = calc_poach_leave_prob(&st, &bronze_driver);

    // 黄金 + 士气90：0.5 - (90-50)*0.01 - 0.1 = 0.0 -> clamped to 0.1
    // 青铜 + 士气40：0.5 - (40-50)*0.01 - 0.0 = 0.6 -> clamped to 0.6
    assert!((p_gold - 0.1).abs() < 1e-9, "黄金士气90离职概率应为 0.1");
    assert!((p_bronze - 0.6).abs() < 1e-9, "青铜士气40离职概率应为 0.6");
    assert!(p_gold < p_bronze, "黄金老司机离职概率显著低于青铜新人");
}

#[test]
fn poached_driver_recorded_in_memories() {
    use daijia::command::apply_card;
    use daijia::rules::characters::DepartureReason;
    use daijia::types::MorningCard;

    let mut st = new_state();
    st.day = 15;
    st.cash = 2000;
    let initial_rival_drivers = st.rivals[0].drivers;
    let initial_rival_rating = st.rivals[0].rating;

    // 构造一个士气极低（10分）的青铜司机，离职概率 0.5 - (10-50)*0.01 = 0.9 -> clamp 0.8，极易被挖走
    let mut d = st.drivers[0].clone();
    d.id = 999;
    d.name = "摇摆司机".into();
    d.morale = 0;
    d.stars = 3.0;
    d.orders = 5;
    d.last_earn = 500;
    st.drivers.push(d);

    let card = MorningCard::PoachWave {
        rival_id: st.rivals[0].id.clone(),
        rival_name: st.rivals[0].name.clone(),
        targets: vec![999],
    };

    // 选不留（choice: 2）
    apply_card(&mut st, &card, 2).expect("apply choice 2");

    // 验证司机被移除、人物记忆与离队档案
    assert!(!st.drivers.iter().any(|d| d.id == 999), "司机已被挖走");
    assert_eq!(st.rivals[0].drivers, initial_rival_drivers + 1, "对手司机增加 1");
    assert!(st.rivals[0].rating >= initial_rival_rating, "对手评级微升");

    let dep = st.departed_drivers.iter().find(|d| d.id == 999).expect("在离队司机档案中有记录");
    assert_eq!(dep.reason, DepartureReason::Poached);
    assert_eq!(dep.rival_id.as_deref(), Some(st.rivals[0].id.as_str()));

    let mem = st.memories.get("driver:999").expect("在人物记忆中有记录");
    assert_eq!(mem.role, "离队司机");
    assert!(mem.affinity < 0, "好感度下降");
    assert!(mem.tags.iter().any(|t| t.contains("被同行挖走")), "包含被同行挖走标签");
}

#[test]
fn entrant_arrives_six_weeks_after_acquisition_with_promo() {
    use daijia::types::MorningCard;

    let mut st = new_state();
    // 前 10 晚正常运行
    for d in 1..=10 {
        st.day = d;
        let res = run_night(&st, &ctx(), 1000 + d, &[]);
        st = res.state;
    }
    assert_eq!(st.rivals.len(), 3);
    assert_eq!(st.rivals.iter().filter(|r| !r.acquired && !r.retired).count(), 3);

    // 第 10 晚玩家吞并了第 1 家对手，排定 6 周（42 天）后新对手进城（11 + 42 = 53）
    st.rivals[0].acquired = true;
    st.rivals[0].share = 0.0;
    st.next_entrant_day = Some(st.day + 42); // 11 + 42 = 53

    // 从第 11 晚运行至第 52 晚（共 42 晚，第 52 晚结束时尚未达到 53 晚收工检查）
    for d in 11..=52 {
        st.day = d;
        let res = run_night(&st, &ctx(), 1000 + d, &[]);
        st = res.state;
        assert_eq!(
            st.rivals.len(),
            3,
            "第 {d} 晚新对手尚未进城（需满 6 周 / 42 天）"
        );
    }

    // 第 53 晚（整整 6 周 42 天后）收工
    st.day = 53;
    let res = run_night(&st, &ctx(), 1000 + 53, &[]);
    st = res.state;

    // 验证新对手进城
    assert_eq!(st.rivals.len(), 4, "第 6 周新对手正式进城，对手总数变为 4");
    let active_rivals: Vec<_> = st.rivals.iter().filter(|r| !r.acquired && !r.retired).collect();
    assert_eq!(active_rivals.len(), 3, "在场独立活跃对手恢复为 3 家");

    let entrant = st.rivals.last().expect("新对手在末尾");
    assert!(!entrant.acquired && !entrant.retired);
    assert!(
        entrant.cash >= 20000 && entrant.cash <= 40000,
        "新对手携带 2 万~4 万元初始资金：{}",
        entrant.cash
    );
    assert!(entrant.in_price_war, "新对手进城带有开业大促（等同价格战）");
    assert_eq!(entrant.price_cut_days, 4, "开业大促持续 4 晚");

    // 验证晨间拍板卡入列
    assert!(
        st.morning_q.iter().any(|c| matches!(c, MorningCard::PriceWar { rival_id, .. } if rival_id == &entrant.id)),
        "开业大促应向玩家推送 PriceWar 晨间拍板卡"
    );

    // 验证晚报报道
    assert!(
        st.rival_news.iter().any(|n| n.contains(&entrant.name) && n.contains("进驻江城代驾市场")),
        "江城晚报应报道新对手进城新闻"
    );
}

#[test]
fn independent_rivals_remain_between_2_and_4_in_long_run() {
    let mut st = new_state();
    for d in 1..=300 {
        st.day = d;
        // 在第 30 晚人为让一家对手资金断裂退出，测试系统的自动补充与容错
        if d == 30 {
            st.rivals[0].cash = -10000;
        }
        let res = run_night(&st, &ctx(), 2000 + d, &[]);
        st = res.state;

        let active = st.rivals.iter().filter(|r| !r.acquired && !r.retired).count();
        assert!(
            (2..=4).contains(&active),
            "第 {d} 晚独立在场对手数量 {active} 不在 2 到 4 家之间"
        );
    }
}

#[test]
fn rival_news_contains_entry_and_retirement_stories() {
    let mut st = new_state();

    // 运行至第 10 晚
    for d in 1..=10 {
        st.day = d;
        let res = run_night(&st, &ctx(), 3000 + d, &[]);
        st = res.state;
    }

    // 第 11 晚：第一家对手资金链断裂退出（负资金确保回血后仍退出）
    st.day = 11;
    st.rivals[0].cash = -10000;
    let res = run_night(&st, &ctx(), 3000 + 11, &[]);
    st = res.state;

    // 验证晚报有退出新闻
    let has_retired_news = st.rival_news.iter().any(|n| n.contains("退出江城代驾市场"));
    assert!(has_retired_news, "晚报必须包含退出新闻：{:?}", st.rival_news);

    // 继续运行 42 晚直到新对手进城（11 + 42 = 53）
    for d in 12..=53 {
        st.day = d;
        let res = run_night(&st, &ctx(), 3000 + d, &[]);
        st = res.state;
    }

    // 验证晚报有进城新闻
    let has_entry_news = st.rival_news.iter().any(|n| n.contains("进驻江城代驾市场") || n.contains("开业大促"));
    assert!(has_entry_news, "晚报必须包含进城新闻：{:?}", st.rival_news);
}


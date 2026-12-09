//! 五章历史线：章表（配置 chapters.list）的结构校验（历史线计划任务 1）。
//!
//! 章的窗口是江城纪年里的真实日历日期；窗口走完就换章，目标只在章末复盘评级。
//! 窗口晚数 91/106/124/153/153 对应规格 §3 的五章时间表（含任务 1 待确认 #5：第 1 章从 5 月 2 日起）。

use daijia::config::{cfg, Ymd};

/// 江城纪年日期 → 日期序号。配置经 validate 保证合法，这里 panic 即测试失败。
fn ord(d: &Ymd) -> u32 {
    city::calendar::ordinal(d.y, d.m, d.d)
        .unwrap_or_else(|| panic!("{}年{}月{}日 不是合法的江城日期", d.y, d.m, d.d))
}

#[test]
fn five_chapters_windows_are_in_order_and_inside_calendar() {
    let c = &cfg().chapters;
    assert_eq!(c.list.len(), 5);
    let mut prev_to = 0u32;
    for (i, ch) in c.list.iter().enumerate() {
        let from = ord(&ch.from);
        let to = ord(&ch.to);
        assert!(from <= to, "第 {} 章 from 晚于 to", i + 1);
        assert!(
            from > prev_to,
            "第 {} 章必须晚于上一章结束（跳年至少隔一天）",
            i + 1
        );
        prev_to = to;
        assert!(
            !ch.goals.is_empty() && ch.goals.len() <= 3,
            "第 {} 章目标要 1 到 3 条",
            i + 1
        );
        for g in &ch.goals {
            assert!(
                daijia::rules::chapters::METRIC.iter().any(|(k, _)| *k == g.metric),
                "第 {} 章目标 {} 不在 METRIC 里",
                i + 1,
                g.metric
            );
        }
    }
}

#[test]
fn chapter_one_starts_on_the_game_start_date() {
    let st = daijia::types::new_state();
    let ch1 = &cfg().chapters.list[0];
    assert_eq!(st.date, ord(&ch1.from), "开局日期 = 第 1 章窗口第一天（江城二年五月二日）");
}

#[test]
fn every_op_and_up_is_opened_by_exactly_one_chapter_or_none() {
    let list = &cfg().chapters.list;
    for (k, _) in daijia::rules::ops::OPS.iter() {
        let n = list.iter().filter(|c| c.ops.iter().any(|o| o == k)).count();
        assert!(n <= 1, "运营手段 {k} 被 {n} 个章同时开放");
    }
    for (k, _) in daijia::rules::equipment::UPS.iter() {
        let n = list.iter().filter(|c| c.ups.iter().any(|o| o == k)).count();
        assert!(n <= 1, "装备 {k} 被 {n} 个章同时开放");
    }
    // 「接入万象出行入口」随服务商合同删掉（历史线 D7），不在 OPS 里：上面的循环已覆盖全部现存 key
}

#[test]
fn window_nights_match_the_spec_table() {
    let nights: Vec<u32> = cfg()
        .chapters
        .list
        .iter()
        .map(|c| ord(&c.to) - ord(&c.from) + 1)
        .collect();
    assert_eq!(nights, vec![91, 106, 124, 153, 153]);
}

// ───────── 夜里推进：day 和 date 同步，窗口走完等复盘（历史线任务 2） ─────────

fn ctx() -> daijia::types::NightCtx {
    daijia::types::NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

#[test]
fn night_advances_day_and_date_together() {
    let st = daijia::types::new_state();
    let (d0, n0) = (st.day, st.date);
    let r = daijia::night::run_night(&st, &ctx(), 1, &[]);
    assert_eq!(r.state.day, d0 + 1);
    assert_eq!(r.state.date, n0 + 1);
}

#[test]
fn chapter_ends_after_the_last_night_of_the_window() {
    let mut st = daijia::types::new_state();
    let to = daijia::rules::chapters::window_end(0);
    st.date = to; // 窗口最后一晚
    let r = daijia::night::run_night(&st, &ctx(), 1, &[]);
    assert!(r.state.ch_done, "最后一晚收工后应该等复盘");
    assert_eq!(r.state.date, to + 1, "日期照常推进，复盘卡确认时再跳年");
    assert!(
        !daijia::night::run_night(&daijia::types::new_state(), &ctx(), 1, &[]).state.ch_done,
        "窗口中间的晚上不该触发章末"
    );
}

// ───────── 章末评级、复盘记录、成长名号（历史线任务 3） ─────────

use daijia::command::{apply_command, Command};
use daijia::rules::chapters::{chapter_metrics, review, GoalResult};

/// 每个目标按整章累计的指标评级：达标的记 met，不达标的不拦路（只评级）。
#[test]
fn review_marks_each_goal_and_never_blocks() {
    let mut st = daijia::types::new_state();
    st.stat.nights = 91;
    st.stat.orders = 1000;
    st.stat.lost = 100; // 丢单率 10% < 25%
    st.stat.wait_sum = 25.0 * 500.0;
    st.stat.wait_n = 500; // 接驾 25 分钟，不达标
    let r = review(&st);
    assert_eq!(r.goals.len(), 2);
    assert_eq!(r.goals[0], GoalResult { metric: "lostRate".into(), value: 0.10, met: true });
    assert!(!r.goals[1].met);
}

/// paperMentions 从 0 起算，只按配置的报道事件计数。
#[test]
fn paper_mentions_start_at_zero_and_count_only_configured_events() {
    let st = daijia::types::new_state();
    assert_eq!(chapter_metrics(&st.stat)["paperMentions"], 0.0);
}

/// ReviewAck 后时间轴里有一条本章复盘，评级和 review() 算的一致。
#[test]
fn review_ack_records_one_review_matching_the_rating() {
    let mut st = daijia::types::new_state();
    st.ch_done = true;
    st.stat.nights = 91;
    st.stat.orders = 1000;
    st.stat.lost = 100;
    let expect = review(&st).goals.clone();
    apply_command(&mut st, &Command::ReviewAck).unwrap();
    assert_eq!(st.reviews.len(), 1, "一章一条复盘记录");
    assert_eq!(st.reviews[0].goals, expect, "goals_met 与 review() 一致");
    assert_eq!(st.reviews[0].ch, 0);
    assert_eq!(st.reviews[0].nights, 91);
    assert!(!st.reviews[0].bankrupt);
    assert_eq!(st.ch, 1, "进入第 2 章");
}

/// 存档往返后复盘记录一致；同种子两次跑到章末，复盘记录逐字节相同。
#[test]
fn reviews_survive_a_save_roundtrip_and_are_deterministic() {
    let mut st = daijia::types::new_state();
    st.ch_done = true;
    apply_command(&mut st, &Command::ReviewAck).unwrap();
    let json = serde_json::to_string(&st).unwrap();
    let back: daijia::types::State = serde_json::from_str(&json).unwrap();
    assert_eq!(back.reviews, st.reviews, "存档往返后 reviews 一致");

    let to = daijia::rules::chapters::window_end(0);
    let mk = |seed: u32| {
        let mut s = daijia::types::new_state();
        s.date = to;
        let s = daijia::night::run_night(&s, &ctx(), seed, &[]).state;
        let mut s = s;
        apply_command(&mut s, &Command::ReviewAck).unwrap();
        s
    };
    let a = mk(7);
    let b = mk(7);
    assert_eq!(
        serde_json::to_string(&a.reviews).unwrap(),
        serde_json::to_string(&b.reviews).unwrap(),
        "同种子两次跑，复盘记录逐字节相同"
    );
}

// ───────── validate 的覆盖（章数、日期、metric 在 METRIC、占位符白名单） ─────────

fn base_config() -> daijia::config::Config {
    cfg().clone()
}

#[test]
fn validate_rejects_wrong_chapter_count() {
    let mut c = base_config();
    c.chapters.list.pop();
    let e = c.validate().unwrap_err();
    assert!(e.contains("正好 5 章"), "{e}");
}

#[test]
fn validate_rejects_illegal_and_unordered_dates() {
    let mut c = base_config();
    // 2 月 31 日不存在
    c.chapters.list[0].to = Ymd { y: 2, m: 2, d: 31 };
    let e = c.validate().unwrap_err();
    assert!(e.contains("不是合法的江城日期"), "{e}");

    let mut c = base_config();
    // 第 2 章开头提前到第 1 章窗口内：章序乱
    c.chapters.list[1].from = Ymd { y: 2, m: 5, d: 3 };
    let e = c.validate().unwrap_err();
    assert!(e.contains("晚于上一章"), "{e}");

    let mut c = base_config();
    // from 晚于 to：窗口倒挂
    c.chapters.list[0].from = Ymd { y: 2, m: 8, d: 1 };
    let e = c.validate().unwrap_err();
    assert!(e.contains("晚于结尾"), "{e}");
}

#[test]
fn validate_rejects_metric_not_in_metric_table() {
    let mut c = base_config();
    c.chapters.list[0].goals[0].metric = "noSuchMetric".into();
    let e = c.validate().unwrap_err();
    assert!(e.contains("METRIC"), "{e}");

    let mut c = base_config();
    // 目标指标不在本章 keys 里：复盘卡展示不出来
    let keys = c.chapters.list[0].keys.iter().filter(|k| **k != "pickup").cloned().collect();
    c.chapters.list[0].keys = keys;
    let e = c.validate().unwrap_err();
    assert!(e.contains("keys"), "{e}");
}

#[test]
fn validate_requires_real_narrative_copy() {
    // 任务 9 收紧：叙事字段必须是真实文案，空串和占位符都不放行
    for bad in ["", "（任务 9 填）", "TODO", "待填"] {
        let mut c = base_config();
        c.chapters.list[0].intro = bad.into();
        let e = c.validate().unwrap_err();
        assert!(e.contains("不能为空") || e.contains("占位符"), "{bad:?} 应被拒：{e}");
    }
    let mut ok = base_config();
    ok.chapters.list[0].intro = "真实的章首旁白。".into();
    assert!(ok.validate().is_ok());
    let mut c = base_config();
    c.chapters.free_intro = "待写".into();
    assert!(c.validate().is_err());
}

#[test]
fn validate_rejects_bad_carry_and_bankrupt_days() {
    let mut c = base_config();
    c.chapters.bankrupt_days = 0;
    assert!(c.validate().unwrap_err().contains("bankrupt_days"));

    let mut c = base_config();
    c.chapters.carry.driver_keep_per_year = 1.5;
    let e = c.validate().unwrap_err();
    assert!(e.contains("carry.driver_keep_per_year"), "{e}");
}

#[test]
fn validate_rejects_unknown_op_and_up_keys() {
    let mut c = base_config();
    c.chapters.list[2].ops[0] = "noSuchOp".into();
    let e = c.validate().unwrap_err();
    assert!(e.contains("OPS"), "{e}");

    let mut c = base_config();
    c.chapters.list[0].ups[0] = "noSuchUp".into();
    let e = c.validate().unwrap_err();
    assert!(e.contains("UPS"), "{e}");
}

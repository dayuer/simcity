//! DS-42：白天命令、晨间卡队列、BUFF 与章节推进。

use daijia::config::cfg;
use daijia::command::{roll_morning_queue, Command};
use daijia::night::run_night;
use daijia::types::NightCtx;
use daijia::types::{MorningCard, State};

fn new_st() -> State {
    // 新开一家 → 先看第 1 章开场，再选开局卡（和原型的顺序一致）
    let mut st: State = serde_json::from_str(&daijia::json::new_state_json()).unwrap();
    daijia::apply_command(&mut st, &Command::AckChapter).unwrap();
    daijia::apply_command(&mut st, &Command::PickCard { choice: 1 }).unwrap();
    st
}

fn ctx() -> NightCtx {
    NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    }
}

fn run(state: &State, seed: u32) -> State {
    run_night(state, &ctx(), seed, &[]).state
}

#[test]
fn day1_shows_chapter_intro_then_opening_card() {
    let fresh: State = serde_json::from_str(&daijia::json::new_state_json()).unwrap();
    assert!(fresh.morning_q.is_empty(), "先看第 1 章开场，队列里还没有卡");
    assert!(fresh.ch_seen <= fresh.ch);
    let mut st = fresh.clone();
    daijia::apply_command(&mut st, &Command::AckChapter).unwrap();
    assert_eq!(st.morning_q, vec![MorningCard::Opening]);
}

#[test]
fn opening_free_take_then_locked_after_free_days() {
    let mut st: State = serde_json::from_str(&daijia::json::new_state_json()).unwrap();
    daijia::apply_command(&mut st, &Command::AckChapter).unwrap();
    daijia::apply_command(&mut st, &Command::PickCard { choice: 0 }).unwrap();
    assert_eq!(st.take, 0, "选左边是开业免佣");
    // 免佣招人便宜（原型 hireCost：免佣 200）
    assert_eq!(st.morning_q.len(), 0, "开局只有一张卡");

    // 过了 6 晚就不能再切回免佣
    st.day = 7;
    assert_eq!(
        daijia::apply_command(&mut st, &Command::SetTake { i: 0 }),
        Err(daijia::CmdError::TakeLocked)
    );
    daijia::apply_command(&mut st, &Command::SetTake { i: 1 }).unwrap();
    assert_eq!(st.take, 1);
}

#[test]
fn day2_morning_offers_only_pool_cards() {
    // 自动派单改版：小周第 1 晚起就是调度员，不再有「第 2 天送智能派单」的卡。
    let st = new_st();
    let st = run(&st, 11);
    assert_eq!(st.day, 2);
    assert_eq!(st.morning_q.len(), 1, "第 2 天单卡（只有池卡）");
    assert!(matches!(st.morning_q[0], MorningCard::Pool { .. }));
}

#[test]
fn ops_and_ups_unlock_by_stage() {
    // W7：每升一级解锁新经营手段与装备，低阶段不能开高阶段手段
    let mut st = new_st();
    st.cash = 50_000;
    daijia::apply_command(&mut st, &Command::ToggleOp { key: "coupon".into() }).unwrap();
    assert_eq!(st.ops.get("coupon").copied(), Some(true));
    daijia::apply_command(&mut st, &Command::ToggleOp { key: "coupon".into() }).unwrap();
    assert_eq!(st.ops.get("coupon").copied(), Some(false), "再点一下是关");
    // 未升到小车队（ch=1）前不能开商户签约和热区预测
    assert_eq!(
        daijia::apply_command(&mut st, &Command::ToggleOp { key: "partner_food".into() }),
        Err(daijia::CmdError::OpLocked)
    );
    assert_eq!(
        daijia::apply_command(&mut st, &Command::BuyUpgrade { key: "heat".into() }),
        Err(daijia::CmdError::OpLocked)
    );
    // 升到江城巨头（ch=4）后解锁 shuttle
    st.ch = 4;
    daijia::apply_command(&mut st, &Command::ToggleOp { key: "shuttle".into() }).unwrap();
    assert_eq!(st.ops.get("shuttle").copied(), Some(true));
}

#[test]
fn ads_costs_and_fills() {
    let mut st = new_st();
    st.cash = 600;
    daijia::apply_command(&mut st, &Command::Ads).unwrap();
    assert_eq!(st.cash, 100);
    assert_eq!(st.ads_left, 3);
    // 到 6 晚上限就不能再投
    st.ads_left = 6;
    assert_eq!(
        daijia::apply_command(&mut st, &Command::Ads),
        Err(daijia::CmdError::AdsFull)
    );
}

#[test]
fn train_caps_at_495() {
    let mut st = new_st();
    st.cash = 10_000;
    let id = st.drivers[0].id;
    st.drivers[0].stars = 4.9;
    daijia::apply_command(&mut st, &Command::Train { driver: id }).unwrap();
    assert_eq!(st.drivers[0].stars, 5.0);
    assert_eq!(
        daijia::apply_command(&mut st, &Command::Train { driver: id }),
        Err(daijia::CmdError::TrainMaxed)
    );
}

#[test]
fn chapter1_completes_and_review_gives_free_buff() {
    let mut st = new_st();
    // 人为造一晚完成 30+ 单不现实；直接构造达成态验证推进逻辑
    st.ch_done = true;
    let offer_before = st.buff_offer.clone();
    assert!(offer_before.is_none());
    daijia::apply_command(&mut st, &Command::ReviewAck).unwrap();
    assert_eq!(st.ch, 1, "进入第 2 章");
    assert!(!st.ch_done);
    assert_eq!(st.stat.nights, 0, "换章清零统计");
    // 历史线任务 5：先确认跳年页，才有 BUFF 和开场
    assert!(st.jump_report.is_some(), "ReviewAck 后挂着跳年报告");
    assert!(st.morning_q.is_empty());
    daijia::apply_command(&mut st, &Command::AckJump).unwrap();
    assert!(st.jump_report.is_none());
    assert!(st.buff_offer.is_some(), "章节奖励送一次 BUFF 三选一");
    assert!(st.buff_free, "免费的，不看里程碑");
    // 选一个
    daijia::apply_command(&mut st, &Command::PickBuff { i: 0 }).unwrap();
    assert!(st.buff_offer.is_none());
    assert_eq!(st.ms_idx, 0, "免费的不动里程碑游标");
    // 看完开场
    daijia::apply_command(&mut st, &Command::AckChapter).unwrap();
    assert_eq!(st.ch_seen, 2);
    assert!(!st.morning_q.is_empty(), "接着出晨间卡");
}

#[test]
fn night_summary_carries_settlement_numbers() {
    let st = new_st();
    let r = run_night(&st, &ctx(), 20261120, &[]);
    let s = &r.summary;
    assert_eq!(s.day, 1);
    assert_eq!(s.done + s.lost, r.done + r.lost);
    assert_eq!(s.net, r.net);
    assert_eq!(s.cash0, 3000);
    assert_eq!(s.ins, i64::from(s.done) * cfg().insurance.per_order);
    assert_eq!(s.users0, 400);
    assert_eq!(s.users1, r.state.users);
    assert_eq!(s.rating0, 4.5);
    // 换章前统计在累计
    assert_eq!(r.state.stat.nights, 1);
    assert!(r.state.stat.work_t > 0.0, "在岗时间有记账");
    // 第二天早上有卡（改版后只有开局卡和池卡）
    assert!(!r.state.morning_q.is_empty());
    // 结算页的司机花名册（DS-184 按上线率出工，非轮休司机人数 <= 总人数）
    assert!(!s.drivers.is_empty() && s.drivers.len() <= st.drivers.len());
    let total_trips: u32 = s.drivers.iter().map(|d| d.trips).sum();
    assert_eq!(total_trips, s.done, "花名册单数之和等于完成单数");
}

#[test]
fn auto_dispatch_is_on_from_the_first_night() {
    // 改版验收口径：新公司第 1 晚空日志跑完，自动派单把单派出去（见 night.rs 的同名单测）。
    let st = new_st();
    let r = run_night(&st, &ctx(), 7, &[]);
    assert!(r.done > 0, "第 1 晚不操作也要有完成单，得到 {}", r.done);
    assert_eq!(r.summary.drivers.iter().map(|d| d.trips).sum::<u32>(), r.done);
}

#[test]
fn morning_queue_is_deterministic() {
    let mut a = new_st();
    let mut b = a.clone();
    a.day = 5;
    b.day = 5;
    // 过了章节开场的门槛（ch_seen = ch + 1）
    a.ch_seen = a.ch + 1;
    b.ch_seen = b.ch + 1;
    a.morning_q.clear();
    b.morning_q.clear();
    roll_morning_queue(&mut a);
    roll_morning_queue(&mut b);
    assert_eq!(a.morning_q, b.morning_q);
    assert!(!a.morning_q.is_empty(), "开场看过才发卡");
    // 第 2 章解锁 5 个运营手段卡，池子够大：双卡日（day%3==0）应该多一张
    a.ch = 1;
    a.ch_seen = 2;
    a.take = 1;
    b.ch = 1;
    b.ch_seen = 2;
    b.take = 1;
    a.morning_q.clear();
    b.morning_q.clear();
    roll_morning_queue(&mut a);
    roll_morning_queue(&mut b);
    assert_eq!(a.morning_q, b.morning_q);
    // 第 2 章还有「三条路」没定夺：卡挂在队首，后面跟当天的池子卡（历史线任务 15）
    assert!(matches!(a.morning_q.first(), Some(MorningCard::Chapter2Fork)));
    assert_eq!(a.morning_q.len(), 2, "第 5 天单卡 + 三条路卡");
    // 「都不选」收卡之后恢复原来的节奏
    a.fork_done |= 0b1000;
    a.morning_q.clear();
    roll_morning_queue(&mut a);
    assert_eq!(a.morning_q.len(), 1, "第 5 天单卡（改版后没有小周卡；三条路已收）");
    let mut c = a.clone();
    c.day = 6;
    c.morning_q.clear();
    roll_morning_queue(&mut c);
    assert_ne!(a.morning_q, c.morning_q, "第 6 天是双卡日，多一张");
    assert_eq!(c.morning_q.len(), 2);
}

// 历史线任务 3：旧的「连续 4 周份额第一通关」测试随 NightLast/逐晚判达标一起删除；
// 夺冠与降级语义整体移除，换章改由日期驱动。

#[test]
fn legacy_save_without_new_fields_is_rejected() {
    // 历史线 D10：新字段不写 serde default——旧档反序列化必须失败，走一次性重置工具，不悄悄续玩
    for missing in ["reviews", "date"] {
        let st = new_st();
        let mut val = serde_json::to_value(&st).unwrap();
        val.as_object_mut().unwrap().remove(missing);
        assert!(
            serde_json::from_value::<daijia::State>(val).is_err(),
            "缺 {missing} 的旧档要被拒绝反序列化"
        );
    }
}

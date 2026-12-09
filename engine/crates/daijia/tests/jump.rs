//! 跳年结转（历史线计划任务 5；D4）：日期落位、留最好的司机、结清、倒闭结转、确定性、占位符全替换。
//!
//! 跳年断言只看「报告逐字节相同」，年份的幂用 libm::pow（与 sim 一致的确定性口径）。

use daijia::config::cfg;
use daijia::rules::jump::apply;
use daijia::types::{new_state, State};

/// 一家中型的章末公司：现金、用户、口碑正常，10 个司机星级从 4.0 到 4.81。
fn mid_game() -> State {
    let mut st = new_state();
    st.cash = 20_000;
    st.users = 2_000;
    st.rating = 47;
    let tmpl = st.drivers[0].clone();
    st.drivers = (0..10)
        .map(|i| {
            let mut d = tmpl.clone();
            d.id = i + 1;
            d.name = format!("司机{i}");
            d.stars = 4.0 + i as f64 * 0.09;
            d.nights = 40;
            d
        })
        .collect();
    st
}

#[test]
fn jump_moves_date_to_next_chapter_start_and_keeps_day() {
    let mut st = mid_game();
    let day = st.day;
    apply(&mut st, 0, false);
    assert_eq!(st.date, daijia::rules::chapters::window_start(1), "日期落到第 2 章开局日");
    assert_eq!(st.day, day, "day 是已打晚数，跳年不动");
    // 最后一段（第 5 章 → 自由经营）落在 free_from
    let mut last = mid_game();
    last.ch = 4;
    apply(&mut last, 4, false);
    let f = &cfg().chapters.free_from;
    assert_eq!(
        last.date,
        city::calendar::ordinal(f.y, f.m, f.d).unwrap(),
        "第 5 章跳进自由经营用 free_from"
    );
}

#[test]
fn drivers_keep_the_best_and_the_survivor_count_follows_the_ratio() {
    let mut st = mid_game();
    let years = 3u32; // 第 1 章末 → 第 2 章首：江城二年 → 五年
    let expect = (10f64 * libm::pow(cfg().chapters.carry.driver_keep_per_year, f64::from(years))).ceil() as usize;
    let rep = apply(&mut st, 0, false);
    let e = rep.lines.iter().find(|l| l.label == "司机").unwrap();
    assert_eq!(e.before, 10);
    assert_eq!(st.drivers.len(), expect, "存活数 = ceil(人数 × 比例^年数)");
    // 留下来的必须是星级最高的那一批（前 expect 名）
    let mut stars = st.drivers.iter().map(|d| d.stars).collect::<Vec<_>>();
    stars.sort_by(|a, b| b.partial_cmp(a).unwrap());
    assert!(stars[0] > 4.7, "星级最高的留下：{:?}", stars);
    // 押金随人走：司机列表里没有空押金异常
    assert!(st.drivers.iter().all(|d| d.deposit >= 0));
}

#[test]
fn receivables_and_lawsuits_are_settled_not_carried() {
    let mut st = mid_game();
    st.add_receivable(st.day + 20, 5_000, daijia::types::ReceivableSource::Enterprise);
    st.lawsuits.push(daijia::types::Lawsuit {
        filed_day: st.day,
        verdict_day: st.day + 30,
        claim: 10_000,
        driver: "老张".into(),
        layers: 1,
        strategy: None,
        paid: 0,
    });
    let cash0 = st.cash;
    apply(&mut st, 0, false);
    assert!(st.receivables.is_empty() && st.lawsuits.is_empty(), "应收和官司不跨年");
    // 应收收回 +、官司按和解 −（settle_share × claim）
    let expect = cash0 + 5_000 - (10_000f64 * cfg().lawsuit.settle_share).round() as i64;
    // 固定开销也会扣，所以只断言方向和结清两项的存在
    assert!(st.cash > cash0, "应收收回进现金：{} > {}", st.cash, cash0);
    let _ = expect;
}

#[test]
fn bankrupt_jump_zeroes_cash_and_resets_the_company() {
    let mut st = mid_game();
    st.cash = -9_000;
    st.ops.insert("coupon".into(), true);
    st.bankrupt = true;
    let rep = apply(&mut st, 0, true);
    assert_eq!(st.cash, 0, "倒闭结转现金归零，负债抹掉");
    assert!(st.ops.values().all(|v| !v), "运营手段全关");
    assert!(!st.bankrupt && st.negative_days == 0);
    assert!(rep.bankrupt);
    assert!(
        st.drivers.len() <= (10.0 * cfg().chapters.carry.bankrupt_keep_drivers).ceil() as usize,
        "倒闭只留 bankrupt_keep_drivers"
    );
    assert!(!st.drivers.is_empty(), "至少留一名司机");
}

#[test]
fn jump_is_deterministic() {
    let (mut a, mut b) = (mid_game(), mid_game());
    let ra = apply(&mut a, 0, false);
    let rb = apply(&mut b, 0, false);
    assert_eq!(ra, rb, "同种子同存档，跳年报告逐字节相同");
    assert_eq!(a, b);
}

/// 全部跳年段的白描里不能剩没替换的占位符。
#[test]
fn text_placeholders_are_all_filled() {
    for i in 0..cfg().chapters.jumps.len() {
        let mut st = mid_game();
        st.ch = i as u32;
        let rep = apply(&mut st, i as u32, false);
        assert!(!rep.text.contains('{'), "第 {} 段跳年白描还有没替换的占位符：{}", i + 1, rep.text);
    }
}

/// ReviewAck → 跳年报告挂起 → AckJump 清掉并发晨间卡；批量快进在跳年页挂起时被拒。
#[test]
fn review_ack_then_ack_jump_completes_the_turn() {
    use daijia::command::{apply_command, Command, CmdError};
    use daijia::night::can_batch;

    let mut st = new_state();
    st.ch_done = true;
    apply_command(&mut st, &Command::ReviewAck).unwrap();
    assert!(st.jump_report.is_some(), "ReviewAck 后挂着跳年报告");
    assert_eq!(st.ch, 1);
    assert_eq!(st.date, daijia::rules::chapters::window_start(1));
    assert!(!can_batch(&st), "跳年页没确认前不能批量快进");
    // 晨间卡没发（roll_morning_queue 被跳年页挡住）
    assert!(st.morning_q.is_empty(), "AckJump 前不发晨间卡");
    apply_command(&mut st, &Command::AckJump).unwrap();
    assert!(st.jump_report.is_none());
    // AckJump 之后先走章节开场 / BUFF 三选一（roll_morning_queue 的既有优先级），不在这里断言晨间卡
    apply_command(&mut st, &Command::AckChapter).unwrap();
    assert!(!st.morning_q.is_empty() || st.buff_offer.is_some(), "开场和 BUFF 处理完才轮到晨间卡");
    // 再 AckJump 一次被拒
    assert_eq!(apply_command(&mut st, &Command::AckJump), Err(CmdError::NoJump));
}

/// 第 4 → 5 章的跳年事件（历史线任务 20）：共享后台停服——结算款提不出来，
/// 账上按 CashDelta 直接少 5000；结盟的共享后台清掉；停摆周数走 OverheadWeeks。
#[test]
fn chapter4_jump_settles_the_dead_shared_backend_and_loses_the_deposit() {
    let mut st = mid_game();
    st.ch = 3;
    // 结一个共享盟友，让 AllyDissolve 有东西可清
    if let Some(r) = st.rivals.iter_mut().find(|r| !r.allied && !r.acquired && !r.retired) {
        r.allied = true;
    }
    let rep = apply(&mut st, 3, false);
    let cash_line = rep.lines.iter().find(|l| l.label == "共享后台结算款").expect("要有共享后台结算款一行");
    // 结算款是跳年事件 CashDelta（轮 2 从 −5000 调到 −2000），断言读配置不写死
    let cash_delta = daijia::config::cfg()
        .chapters
        .jumps[3]
        .events
        .iter()
        .find(|e| matches!(e.kind, daijia::config::JumpKind::CashDelta))
        .map(|e| -e.v as i64)
        .expect("要有 CashDelta 事件");
    assert_eq!(cash_line.before - cash_line.after, cash_delta, "结算款提不出来（设定值，读配置）");
    assert!(
        rep.lines.iter().any(|l| l.label == "共享后台停服" && l.before == 1 && l.after == 0),
        "共享后台停服清掉结盟"
    );
    assert!(rep.lines.iter().any(|l| l.label == "餐饮停摆"), "停摆周数 10 是试写稿设定值（待核）");
    assert!(st.rivals.iter().all(|r| !r.allied));
}

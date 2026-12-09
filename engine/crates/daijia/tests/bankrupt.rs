//! 连续负现金倒闭、章首快照、重来（历史线计划任务 4；D3/D5）。

use daijia::command::{apply_command, Command, CmdError};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::types::{new_state, NightCtx, NightEnd, State};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 一晚救不回来的现金坑：每晚收工现金仍为负，negative_days 一路涨。
fn broke() -> State {
    let mut st = new_state();
    st.cash = -50_000;
    st
}

/// 从 broke() 连跑 `n` 晚（同种子序列，结果确定）。
fn run_broke_nights(n: u32) -> State {
    let mut st = broke();
    for i in 1..=n {
        st = run_night(&st, &ctx(), i, &[]).state;
    }
    st
}

#[test]
fn bankrupt_after_n_consecutive_negative_nights_not_before() {
    let n = cfg().chapters.bankrupt_days;
    let mut st = broke();
    for i in 1..=n {
        let r = run_night(&st, &ctx(), i, &[]);
        st = r.state;
        assert_eq!(st.negative_days, i, "第 {i} 晚");
        assert_eq!(st.bankrupt, i == n, "第 {i} 晚：满 bankrupt_days 才倒闭");
        assert_eq!(r.end, if i == n { NightEnd::Bankrupt } else { NightEnd::Normal });
    }
}

#[test]
fn positive_cash_resets_the_counter() {
    let mut st = broke();
    st.negative_days = 2;
    st.cash = 100_000;
    let r = run_night(&st, &ctx(), 1, &[]);
    assert_eq!(r.state.negative_days, 0, "现金转正清零");
    assert!(!r.state.bankrupt);
}

#[test]
fn restart_chapter_restores_the_snapshot_and_keeps_it() {
    let mut st = new_state();
    let first = st.clone();
    st = run_night(&st, &ctx(), 1, &[]).state;
    st.bankrupt = true;
    apply_command(&mut st, &Command::RestartChapter).unwrap();
    assert!(!st.bankrupt);
    assert_eq!((st.day, st.date, st.cash), (first.day, first.date, first.cash));
    assert!(st.chapter_start.is_some(), "快照要重新装回去，才能再重来");
    // 快照不嵌套
    assert!(st.chapter_start.as_ref().unwrap().chapter_start.is_none());
}

#[test]
fn restart_is_refused_when_not_bankrupt() {
    let mut st = new_state();
    assert_eq!(apply_command(&mut st, &Command::RestartChapter), Err(CmdError::NotBankrupt));
    assert_eq!(apply_command(&mut st, &Command::AcceptBankrupt), Err(CmdError::NotBankrupt));
}

#[test]
fn accept_bankrupt_ends_the_chapter_early() {
    let mut st = new_state();
    st.bankrupt = true;
    apply_command(&mut st, &Command::AcceptBankrupt).unwrap();
    assert!(st.ch_done);
    assert!(st.bankrupt, "复盘卡要知道是倒闭收场，ReviewAck 时按倒闭结转");
}

#[test]
fn only_restart_accept_and_acks_work_while_bankrupt() {
    let mut st = new_state();
    st.bankrupt = true;
    assert_eq!(apply_command(&mut st, &Command::Ads), Err(CmdError::Bankrupt));
    assert_eq!(apply_command(&mut st, &Command::Hire { senior: false, deposit: false, training: false }), Err(CmdError::Bankrupt));
    // 四条出路命令能走通
    assert!(apply_command(&mut st, &Command::AckChapter).is_ok());
    st.bankrupt = true;
    assert!(apply_command(&mut st, &Command::AcceptBankrupt).is_ok());
}

#[test]
fn bankrupt_in_free_play_only_allows_restart() {
    let mut st = new_state();
    st.ch = cfg().chapters.list.len() as u32;
    st.bankrupt = true;
    assert_eq!(apply_command(&mut st, &Command::AcceptBankrupt), Err(CmdError::NotBankrupt));
    assert!(apply_command(&mut st, &Command::RestartChapter).is_ok());
}

/// 同一章重来两次再 ReviewAck：复盘记录 restarts == 2，且一章只有一条记录
/// （restarts 不被快照回滚清零；历史线任务 4 验收）。
#[test]
fn restart_twice_then_ack_records_restarts() {
    let n = cfg().chapters.bankrupt_days;
    // 同一条存档链：打到倒闭 → 重来（继续在这条链上打到倒闭）→ 再重来 → 接受倒闭并复盘
    let mut st = broke();
    for round in 1..=3u32 {
        for i in 1..=n {
            st = run_night(&st, &ctx(), round * 10 + i, &[]).state;
        }
        assert!(st.bankrupt, "第 {round} 轮收尾应倒闭");
        if round < 3 {
            apply_command(&mut st, &Command::RestartChapter).unwrap();
            assert!(!st.bankrupt);
            st.cash = -50_000; // 重来后接着乱打：重新把现金挖穿（day/date/restarts 保持在这条链上）
        }
    }
    apply_command(&mut st, &Command::AcceptBankrupt).unwrap();
    apply_command(&mut st, &Command::ReviewAck).unwrap();
    assert_eq!(st.reviews.len(), 1, "同一章重来多次也只有一条复盘记录");
    assert_eq!(st.reviews.last().unwrap().restarts, 2, "两次重来都要记上，快照回滚不清零");
    assert!(st.reviews.last().unwrap().bankrupt);
}

/// 接受倒闭后的 ReviewAck：复盘记录要标 bankrupt == true。
#[test]
fn accept_bankrupt_then_ack_records_bankrupt_review() {
    let mut st = run_broke_nights(cfg().chapters.bankrupt_days);
    apply_command(&mut st, &Command::AcceptBankrupt).unwrap();
    apply_command(&mut st, &Command::ReviewAck).unwrap();
    assert_eq!(st.reviews.len(), 1);
    assert!(st.reviews.last().unwrap().bankrupt);
    // bankrupt 标记由任务 5 的跳年（jump::apply(bankrupt=true)）在结转时清掉
}

/// 实测含章首快照的存档体积（D3）：跑了 91 晚（第 1 章整窗）后 ≤ 300 KB。
/// 超了就把快照里能重建的大块（ledger.days、news 等）裁掉再量。
#[test]
fn snapshot_keeps_save_json_under_300kb() {
    let mut st = new_state();
    for i in 1..=91u32 {
        st = run_night(&st, &ctx(), i, &[]).state;
        if st.bankrupt {
            break;
        }
    }
    let bytes = serde_json::to_vec(&st).unwrap();
    println!("state_json_bytes_with_snapshot={}", bytes.len());
    assert!(
        bytes.len() <= 300 * 1024,
        "含快照的存档 {} 字节，超过 300 KB（D3 判据）",
        bytes.len()
    );
    // 快照不嵌套
    let snap = st.chapter_start.as_ref().expect("新开局就有章首快照");
    assert!(snap.chapter_start.is_none());
}

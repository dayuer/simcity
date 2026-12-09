use daijia::{apply_command, new_state, Command};

#[test]
fn praise_event_announcement_vs_bonus() {
    let mut st1 = new_state();
    st1.pending_praise_driver = Some(st1.drivers[0].id);
    let m0 = st1.drivers[0].morale;
    let m1 = st1.drivers[1].morale;
    let mut st2 = st1.clone();

    apply_command(
        &mut st1,
        &Command::ResolveDriverEvent {
            kind: "praise".into(),
            choice: 0,
            driver_id: None,
        },
    )
    .expect("praise announce");
    assert_eq!(st1.drivers[0].morale, m0 + 8);
    assert_eq!(st1.drivers[1].morale, m1 - 2);
    assert_eq!(st1.pending_praise_driver, None);

    let cash_before = st2.cash;
    apply_command(
        &mut st2,
        &Command::ResolveDriverEvent {
            kind: "praise".into(),
            choice: 1,
            driver_id: None,
        },
    )
    .expect("praise bonus");
    assert_eq!(st2.cash, cash_before - 50);
    assert_eq!(st2.drivers[0].morale, m0 + 15);
    assert_eq!(st2.drivers[1].morale, m1);
}

#[test]
fn strike_three_choices_have_distinct_morale_quit_and_long_term_effects() {
    let mut base = new_state();
    base.cash = 5000;
    base.drivers[0].discontent = 1;
    base.drivers[1].discontent = 1;
    base.drivers[2].discontent = 1;
    base.drivers[3].orders = 50; // 老手
    assert!(base.is_strike_risk());

    // 1) 谈（让步）：全员士气上升、不清退、不停工、concession_habit +1
    let mut s_talk = base.clone();
    apply_command(
        &mut s_talk,
        &Command::ResolveDriverEvent {
            kind: "strike".into(),
            choice: 0,
            driver_id: None,
        },
    )
    .expect("strike talk");
    assert_eq!(s_talk.drivers.len(), 4);
    assert!(s_talk.drivers.iter().all(|d| d.discontent == 0 && d.morale > base.drivers[0].morale));
    assert_eq!(s_talk.strike_days, 0);
    assert_eq!(s_talk.concession_habit, 1);

    // 2) 硬（开除带头 + 扣押金 + 停工一晚）：少 1 人、其余士气下降、hardline_rep +1
    let mut s_hard = base.clone();
    apply_command(
        &mut s_hard,
        &Command::ResolveDriverEvent {
            kind: "strike".into(),
            choice: 1,
            driver_id: None,
        },
    )
    .expect("strike hard");
    assert_eq!(s_hard.drivers.len(), 3);
    assert!(s_hard.drivers.iter().all(|d| d.morale < base.drivers[0].morale));
    assert_eq!(s_hard.strike_days, 1);
    assert_eq!(s_hard.hardline_rep, 1);

    // 3) 分化（给老手加钱）：不减员、不停工、老手士气升、其他人降
    let mut s_div = base.clone();
    apply_command(
        &mut s_div,
        &Command::ResolveDriverEvent {
            kind: "strike".into(),
            choice: 2,
            driver_id: None,
        },
    )
    .expect("strike divide");
    assert_eq!(s_div.drivers.len(), 4);
    assert_eq!(s_div.strike_days, 0);
    assert!(s_div.drivers[3].morale > base.drivers[3].morale);
    assert!(s_div.drivers[0].morale < base.drivers[0].morale);
}

#[test]
fn complain_poach_mentor_and_leave_events_work() {
    let mut st = new_state();
    st.cash = 5000;
    // day 27 同时满足老带新（%5==2）和请假（%4==3，轮到 drivers[2]）的档期
    st.day = 27;
    st.drivers[0].discontent = 1;
    st.drivers[0].low_order_streak = 3;
    st.drivers[0].orders = 2;
    st.drivers[1].orders = 30;
    st.drivers[2].orders = 10;
    st.drivers[3].orders = 10;
    let id0 = st.drivers[0].id;
    let id2 = st.drivers[2].id;

    // 抱怨安抚（司机 0 真的在抱怨：低单量连续 + 轻度不满）
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "complain_streak".into(),
            choice: 0,
            driver_id: Some(id0),
        },
    )
    .expect("complain appease");
    assert_eq!(st.drivers[0].discontent, 0);
    assert_eq!(st.drivers[0].low_order_streak, 0);

    // 老带新（队里同时有 >=22 单的老手和 <10 单的新人）
    let stars0 = st.drivers[0].stars;
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "mentor".into(),
            choice: 0,
            driver_id: None,
        },
    )
    .expect("mentor");
    assert!(st.drivers[0].stars > stars0);

    // 请假（day%4==3 轮到 drivers[2]，还没在休息）
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "driver_leave".into(),
            choice: 0,
            driver_id: Some(id2),
        },
    )
    .expect("leave");
    assert!(st.drivers[2].shift_off);

    // 被挖角：放人（目标司机 3 极度不满，discontent >= 2）
    st.drivers[3].discontent = 2;
    let id3 = st.drivers[3].id;
    let before = st.drivers.len();
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "poach_high".into(),
            choice: 2,
            driver_id: Some(id3),
        },
    )
    .expect("poach let go");
    assert_eq!(st.drivers.len(), before - 1);
}

/// DS-250：没有对应状态时每种事件都返回 BadEvent，且状态一点没动。
#[test]
fn driver_events_without_real_state_are_rejected() {
    let mk = |kind: &str, id: Option<u32>| Command::ResolveDriverEvent {
        kind: kind.into(),
        choice: 0,
        driver_id: id,
    };
    // 一份「什么都没发生」的普通状态：没有 pending 表扬、没有不满、没有档期
    let base = new_state();
    let snapshot = |st: &daijia::State| serde_json::to_string(st).unwrap();
    for (kind, id) in [
        ("praise", Some(1)),
        ("praise", None),
        ("complain_streak", Some(1)),
        ("strike", None),
        ("poach_high", Some(1)),
        ("mentor", None),
        ("driver_leave", Some(1)),
    ] {
        let mut st = base.clone();
        let before = snapshot(&st);
        assert_eq!(
            apply_command(&mut st, &mk(kind, id)),
            Err(daijia::CmdError::BadEvent),
            "{kind} 没有真实事件时应拒绝"
        );
        assert_eq!(snapshot(&st), before, "{kind} 被拒后状态不变");
    }

    // 有 pending 表扬但提交了别人：拒绝
    let mut st = base.clone();
    st.pending_praise_driver = Some(st.drivers[0].id);
    let wrong_id = st.drivers[1].id;
    assert_eq!(
        apply_command(&mut st, &mk("praise", Some(wrong_id))),
        Err(daijia::CmdError::BadEvent)
    );
    // 挖角对象不是极度不满、也不是 periodic 挖角的目标：拒绝
    let mut st = base.clone();
    st.day = 6; // %6==0 的 periodic 挖角日
    // 让 1 号星最高（排头唯一），2 号既不满也不够格
    st.drivers[1].stars = 4.9;
    let not_top_id = st.drivers[2].id;
    assert_eq!(
        apply_command(&mut st, &mk("poach_high", Some(not_top_id))),
        Err(daijia::CmdError::BadEvent),
        "periodic 挖角只认排头那位"
    );
}

/// DS-250：同一种事件一天只处理一次；第二天条件还在就再受理。
#[test]
fn driver_events_once_per_day() {
    let mut st = new_state();
    st.cash = 5000;
    st.day = 27;
    st.drivers[0].discontent = 1;
    st.drivers[0].low_order_streak = 3;
    let cmd = Command::ResolveDriverEvent {
        kind: "complain_streak".into(),
        choice: 1, // 先画饼拖着：不清不满，条件还在
        driver_id: Some(st.drivers[0].id),
    };
    apply_command(&mut st, &cmd).expect("第一次受理");
    assert_eq!(apply_command(&mut st, &cmd), Err(daijia::CmdError::BadEvent), "同一天第二次拒绝");
    st.day += 1;
    apply_command(&mut st, &cmd).expect("第二天条件还在，再受理");
}

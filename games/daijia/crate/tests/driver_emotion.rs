use daijia::{new_state, run_night, NightCtx, State};

fn empty_ctx() -> NightCtx {
    NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    }
}

#[test]
fn old_save_without_emotion_fields_deserializes_with_defaults() {
    let st = new_state();
    let mut val = serde_json::to_value(&st).expect("serialize");
    let obj = val.as_object_mut().expect("state object");
    obj.remove("weeklyPraises");
    obj.remove("strikeDays");
    obj.remove("concessionHabit");
    obj.remove("hardlineRep");
    for d in obj
        .get_mut("drivers")
        .and_then(|v| v.as_array_mut())
        .expect("drivers array")
    {
        let dobj = d.as_object_mut().expect("driver object");
        dobj.remove("lowOrderStreak");
        dobj.remove("discontent");
        dobj.remove("unresolvedNights");
        dobj.remove("praiseCount");
        dobj.remove("lastTrips");
    }
    let decoded: State = serde_json::from_value(val).expect("deserialize old save");
    assert_eq!(decoded.weekly_praises, 0);
    assert_eq!(decoded.strike_days, 0);
    assert_eq!(decoded.drivers[0].low_order_streak, 0);
    assert_eq!(decoded.drivers[0].discontent, 0);
    assert_eq!(decoded.drivers[0].speed_mult(), 1.0);
}

#[test]
fn three_low_order_nights_trigger_discontent_and_two_more_lower_efficiency() {
    // 2 名司机：1 号速度极慢（skill = 0.05）几乎接不到单，2 号正常+电动车抢单。
    // 事故摇骰会挪动随机流，所以逐个种子试，找一段稳定低单量的夜晚，
    // 验证「连续低单量 → 不满 1 级 → 不处理 2 晚 → 2 级降效」整条链。
    for base in 1..=200u32 {
        let mut st = new_state();
        st.drivers.truncate(2);
        st.drivers[0].skill = 0.05;
        st.drivers[1].ebike = true;
        st.drivers[1].skill = 1.08;
        st.cash = 10_000;
        st.users = 2000;
        let (mut saw3, mut saw1) = (false, false);
        for night in 1..=7u32 {
            st.drivers[0].morale = 75;
            st.drivers[1].morale = 75;
            st.drivers[0].last_earn = 300;
            st.drivers[1].last_earn = 300;
            let res = run_night(&st, &empty_ctx(), base * 100 + night, &[]);
            st = res.state;
            if st.drivers[0].low_order_streak >= 3 {
                saw3 = true;
            }
            if saw3 && st.drivers[0].discontent == 1 {
                saw1 = true;
            }
            if saw1 && st.drivers[0].discontent == 2 {
                assert_eq!(st.drivers[0].speed_mult(), 0.80, "2 级不满应降效 0.8×");
                return;
            }
        }
    }
    panic!("200 组种子里都没走完「低单量 → 不满 1 级 → 2 级降效」");
}

#[test]
fn strike_risk_and_strike_days_keep_drivers_off_duty() {
    let mut st = new_state();
    assert!(!st.is_strike_risk());
    // 4 名司机里 3 名不满（超过一半）
    st.drivers[0].discontent = 1;
    st.drivers[1].discontent = 1;
    st.drivers[2].morale = 30;
    assert!(st.is_strike_risk(), "4 人中 3 人不满应触发停工风险");

    st.strike_days = 1;
    let res = run_night(&st, &empty_ctx(), 42, &[]);
    assert_eq!(res.done, 0, "集体停工当晚不应有成单");
    assert_eq!(res.summary.drivers.len(), 0, "停工当晚无人出工");
    assert_eq!(res.state.strike_days, 0, "停工 1 晚结束后应清零");
}

#[test]
fn weekly_praises_resets_on_monday() {
    let mut st = new_state();
    // 第 7 晚是周日（江城二年五月八日）；收工后进入周一（历史线任务 2：清零按真实星期）
    st.day = 7;
    st.date = city::calendar::ordinal(2, 5, 2).expect("开局日合法") + 6;
    st.weekly_praises = 5;
    let res = run_night(&st, &empty_ctx(), 7, &[]);
    assert_eq!(res.state.day, 8);
    assert_eq!(res.state.weekly_praises, 0);
}

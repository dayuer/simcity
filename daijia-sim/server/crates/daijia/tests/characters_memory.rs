//! W8 / DS-233 人物与记忆单测：
//! - 人物记忆跨周保存
//! - 被开除的司机在之后几周出现在对手的事件里
//! - 帮过的饭店在双周续约时给优惠

use daijia::config::cfg;
use daijia::rules::characters::{step_departed_drivers_to_rivals, step_merchant_renewal, DepartureReason, DriverTemper};
use daijia::{apply_command, new_state, run_night, Command, NightCtx, State};
use simcore::Rng;

fn empty_ctx() -> NightCtx {
    NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    }
}

#[test]
fn character_memories_persist_across_weeks() {
    let mut st = new_state();
    assert!(st.memories.contains_key("zhou"));
    assert!(st.memories.contains_key("merchant:jufu"));
    assert!(st.memories.contains_key("rival:jbkp"));
    assert_eq!(st.drivers[0].temper, DriverTemper::Steady);
    assert_eq!(st.drivers[1].temper, DriverTemper::Sharp);
    assert_eq!(st.drivers[2].temper, DriverTemper::Hothead);
    assert_eq!(st.drivers[3].temper, DriverTemper::Warm);

    // 第 1 天表扬司机 1（发 ¥50 奖金）
    st.pending_praise_driver = Some(1);
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "praise".into(),
            choice: 1,
            driver_id: Some(1),
        },
    )
    .expect("praise ok");

    // 跑过两周（14 晚），验证跨周后记忆仍在
    for seed in 1..=14u32 {
        let res = run_night(&st, &empty_ctx(), seed, &[]);
        st = res.state;
    }
    assert!(st.day >= 15, "应已跨入第 3 周");

    let zhou = st.memories.get("zhou").expect("zhou memory kept");
    assert!(zhou.affinity >= 12);
    assert!(zhou.tags.iter().any(|t| t.contains("表扬")));

    let d1 = st.memories.get("driver:1").expect("driver:1 memory kept");
    assert!(d1.affinity >= 18);
    assert!(d1.tags.iter().any(|t| t.contains("¥50")));
}

#[test]
fn fired_driver_joins_rival_weeks_later_in_events() {
    let mut st = new_state();
    // 让过半司机不满以触发集体停工对话
    for d in &mut st.drivers {
        d.morale = 30;
        d.discontent = 2;
    }
    let fired_name = st.drivers[0].name.clone();
    let total_rival_drivers_before: u32 = st.rivals.iter().map(|r| r.drivers).sum();

    // 硬气处理：开除带头停工的司机
    apply_command(
        &mut st,
        &Command::ResolveDriverEvent {
            kind: "strike".into(),
            choice: 1,
            driver_id: None,
        },
    )
    .expect("strike fire ok");

    assert_eq!(st.departed_drivers.len(), 1);
    assert_eq!(st.departed_drivers[0].reason, DepartureReason::Fired);
    assert_eq!(st.departed_drivers[0].name, fired_name);
    assert!(st.departed_drivers[0].rival_id.is_none());

    // 未满两周前不会立刻去对手家
    st.day = 1 + cfg().characters.fired_to_rival_days - 1;
    let mut rng = Rng::new(99);
    let early = step_departed_drivers_to_rivals(&mut st, &mut rng);
    assert!(early.is_empty());

    // 满两周后（第 15 天），被开除的司机出现在对手事件里
    st.day = 1 + cfg().characters.fired_to_rival_days;
    let events = step_departed_drivers_to_rivals(&mut st, &mut rng);
    assert_eq!(events.len(), 1);
    assert!(events[0].contains(&fired_name));
    assert!(events[0].contains("旧将倒戈"));

    let total_rival_drivers_after: u32 = st.rivals.iter().map(|r| r.drivers).sum();
    assert_eq!(total_rival_drivers_after, total_rival_drivers_before + 1);
    let rid = st.departed_drivers[0]
        .rival_id
        .clone()
        .expect("rival assigned");
    assert!(st.rival_news[0].contains(&fired_name));
    assert!(st
        .memories
        .get(&format!("rival:{rid}"))
        .expect("rival memory")
        .tags
        .iter()
        .any(|t| t.contains(&fired_name)));
}

#[test]
fn helped_merchant_gives_renewal_discount() {
    let mut st = new_state();
    st.ops.insert("partner_food".into(), true);
    st.merchant_helped = 2;
    st.day = 14;
    let cash0 = st.cash;

    let msg = step_merchant_renewal(&mut st).expect("should give renewal discount");
    assert!(msg.contains("聚福楼陈老板"));
    assert!(st.cash > cash0);
    assert_eq!(st.cash - cash0, 300);
    assert!(st
        .memories
        .get("merchant:jufu")
        .unwrap()
        .tags
        .iter()
        .any(|t| t.contains("续约优惠")));
}

#[test]
fn legacy_save_without_memory_fields_deserializes() {
    let st = new_state();
    let mut val = serde_json::to_value(&st).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("memories");
    obj.remove("departedDrivers");
    obj.remove("merchantHelped");
    let parsed: State = serde_json::from_value(val).expect("legacy save should deserialize");
    assert!(parsed.memories.is_empty());
    assert!(parsed.departed_drivers.is_empty());
    assert_eq!(parsed.merchant_helped, 0);
}

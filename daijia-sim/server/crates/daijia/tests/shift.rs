//! 排班（轮休）的夜内口径测试（DS-159，rw-spec 2026-11-20 §3）：
//! 休息的司机当晚不出工、不交保险、没有收入、不计 shift、nights 不 +1、不摇离职；
//! 收工士气按 +8 结算（不吃挣得多少/疲劳惩罚，仍吃抽成档 dm）。

use daijia::config::cfg;
use daijia::command::{apply_command, Command};
use daijia::night::run_night;
use daijia::types::{NightCtx, State};

fn new_st() -> State {
    serde_json::from_str(&daijia::json::new_state_json()).unwrap()
}

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

#[test]
fn resting_driver_skips_work_insurance_and_shift_accounting() {
    let mut st = new_st();
    apply_command(&mut st, &Command::SetShift { driver: 4, off: true }).unwrap();
    let rested = st.drivers[3].clone();
    let shifts0 = st.stat.driver_shifts;

    let r = run_night(&st, &ctx(), 20261120, &[]);

    // 保险按完成单数计算（与出工人数无关）
    assert_eq!(
        r.summary.ins,
        i64::from(r.done) * cfg().insurance.per_order,
        "保险按完成单数计算"
    );
    // 结算页花名册不含轮休司机（未轮休司机按上线率出工，DS-184）
    assert!(r.summary.drivers.len() <= 3);
    assert!(r.summary.drivers.iter().all(|d| d.name != rested.name));
    // 计班只算实际出工人数
    assert_eq!(r.state.stat.driver_shifts, shifts0 + r.summary.drivers.len() as u32);
    // 轮休司机 nights 不 +1、士气 = dm + 8（15% 抽成档 dm=+1，见 TAKE_MORALE）
    let after = r.state.drivers.iter().find(|d| d.id == rested.id).unwrap();
    assert_eq!(after.nights, rested.nights, "轮休不计上工晚数");
    assert_eq!(after.morale, (rested.morale + 1 + 8).clamp(0, 100), "+8 且吃抽成档 dm");
    // 轮休的人还活着（没有对他摇离职）
    assert!(r.summary.quits.iter().all(|q| q != &rested.name));
}

#[test]
fn resting_driver_still_pays_the_take_morale_when_negative() {
    // 20% 抽成档 dm = -4：轮休司机士气 = -4 + 8 = +4（不吃疲劳/档位惩罚之外的额外减项）
    let mut st = new_st();
    st.take = 3;
    apply_command(&mut st, &Command::SetShift { driver: 1, off: true }).unwrap();
    let m0 = st.drivers[0].morale;
    let r = run_night(&st, &ctx(), 7, &[]);
    let after = &r.state.drivers[0];
    assert_eq!(after.morale, (m0 - 4 + 8).clamp(0, 100), "dm=-4、轮休 +8");
}

#[test]
fn resting_drivers_do_not_take_orders() {
    // 全队轮休：没有司机出工，完成单为 0，保险为 0，也不破产（现金 3000 足够扛一晚）
    let mut st = new_st();
    let ids: Vec<u32> = st.drivers.iter().map(|d| d.id).collect();
    for id in ids {
        apply_command(&mut st, &Command::SetShift { driver: id, off: true }).unwrap();
    }
    let r = run_night(&st, &ctx(), 42, &[]);
    assert_eq!(r.done, 0, "没人出工就没有完成单");
    assert_eq!(r.summary.ins, 0);
    assert_eq!(r.summary.drivers.len(), 0);
    assert!(r.lost > 0, "单全丢了");
    assert_ne!(r.end, daijia::types::NightEnd::Bankrupt);
}

#[test]
fn un_resting_brings_the_driver_back() {
    // 取消轮休后下一晚正常出工
    let mut st = new_st();
    apply_command(&mut st, &Command::SetShift { driver: 2, off: true }).unwrap();
    let r1 = run_night(&st, &ctx(), 7, &[]);
    let mut st2 = r1.state;
    apply_command(&mut st2, &Command::SetShift { driver: 2, off: false }).unwrap();
    let r2 = run_night(&st2, &ctx(), 7, &[]);
    assert_eq!(
        r2.summary.ins,
        i64::from(r2.done) * cfg().insurance.per_order,
        "取消轮休后保险仍按完成单数计算"
    );
    assert!(r2.summary.drivers.len() <= 4);
}

//! 代驾责任险三种计费与免责的口径（历史线任务 18，D8 第 10 条缩小版）。
//! 承保/出险次数/月度结账的纯函数在 src/rules/insurance.rs；
//! 这里写完整用例：构造状态、按真实夜晚或月度序列驱动、断言赔付分层和账目。
//! 真夜里事故分层的口径在 tests/accident.rs。

use daijia::command::{apply_command, CmdError, Command};
use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::{accident, insurance};
use daijia::types::{new_state, InsPlan, NightCtx};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 历史线任务 18 的第 1 条：同一司机累计出险满 `max_strikes`（2）次后不再承保。
/// 前两次在保：代驾责任险那一层照赔（车主只有交强险，缺口它补）；第三次不在保：
/// 那一层为 0，剩余全落公司和司机头上，也不再记出险。
#[test]
fn third_claim_for_the_same_driver_is_not_covered() {
    let mut st = new_state();
    st.ins_plan = InsPlan::PerOrder;
    let id = st.drivers[0].id;

    // 第 1 次出险：在保，车主两层只有交强险，缺口由代驾责任险补
    let mut covered = insurance::covers(&st, id);
    assert!(covered);
    let mut l = accident::settle(15_000, false, false, covered);
    assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (2_000, 0, 13_000, 0));
    insurance::claim(&mut st, id, l.chauffeur);
    assert_eq!(st.ins_strikes.get(&id), Some(&1));
    assert_eq!(st.ins_claims_month, 13_000);

    // 出满 max_strikes 次（配置随任务 23 调过，按配置驱动）：每次都还在保，理赔进当月账
    let max = cfg().insurance.max_strikes;
    for k in 2..=max {
        covered = insurance::covers(&st, id);
        assert!(covered, "出险 {} 次的司机还在保（max_strikes = {max}）", k - 1);
        l = accident::settle(15_000, false, false, covered);
        assert_eq!(l.chauffeur, 13_000);
        insurance::claim(&mut st, id, l.chauffeur);
        assert_eq!(st.ins_strikes.get(&id), Some(&k));
    }
    assert_eq!(st.ins_claims_month, 13_000 * max as i64);

    // 再出险：累计出险满 max_strikes，保险方不再承保——第三层为 0，公司自掏
    covered = insurance::covers(&st, id);
    assert!(!covered, "同一司机累计出险 {max} 次后不再承保");
    l = accident::settle(15_000, false, false, covered);
    assert_eq!((l.jqx, l.biz, l.chauffeur), (2_000, 0, 0));
    assert_eq!(l.rest, 13_000);
    let (company, driver) = accident::split_rest(l.rest);
    assert_eq!(company + driver, 13_000);
    // 不在保的出险不记次数、不进理赔账
    assert_eq!(st.ins_strikes.get(&id), Some(&max));
    assert_eq!(st.ins_claims_month, 13_000 * max as i64);
}

/// 历史线任务 18 的第 2 条：赔付率（当月理赔 ÷ 保费）连续 `bad_months_drop`（3）个月
/// 超过 `bad_ratio`（2.0），保险方解约；中间有一个好月份就重新数。解约后这个局
/// 买不了（`SetInsurance` 拒绝），包月保费也不再收。
#[test]
fn three_bad_months_in_a_row_drop_the_insurer() {
    let mut st = new_state();
    st.ins_plan = InsPlan::MonthlyPerHead;
    let premium_per_month = cfg().insurance.monthly_per_head * st.drivers.len() as i64;
    let over_ratio_claims =
        (cfg().insurance.bad_ratio * premium_per_month as f64).ceil() as i64 + 1;

    // 第 1 个月结账：上个月没理赔，费率正常；收当月包月保费
    let (charged, dropped) = insurance::month_close(&mut st);
    assert_eq!(charged, premium_per_month);
    assert!(!dropped);
    assert_eq!(st.ins_premium_month, premium_per_month);

    // 第 2 个月结账：本月理赔远超保费 → 赔付率过高 1 个月
    st.ins_claims_month = over_ratio_claims;
    let (charged, dropped) = insurance::month_close(&mut st);
    assert_eq!(charged, premium_per_month);
    assert!(!dropped);
    assert_eq!(st.ins_bad_months, 1);

    // 第 3 个月：理赔正常 → 好月份清零重新数
    st.ins_claims_month = 0;
    let (_, dropped) = insurance::month_close(&mut st);
    assert!(!dropped);
    assert_eq!(st.ins_bad_months, 0);

    // 连续 3 个月过高：第 4、5 个月各累计 1，第 6 个月到线，保险方解约
    for expect_bad in 1..=3 {
        st.ins_claims_month = over_ratio_claims;
        let (charged, dropped) = insurance::month_close(&mut st);
        assert_eq!(st.ins_bad_months, expect_bad);
        if expect_bad < 3 {
            assert!(!dropped);
            assert_eq!(charged, premium_per_month, "没解约就照收包月保费");
        } else {
            assert!(dropped, "连续 {} 个月赔付率过高应解约", cfg().insurance.bad_months_drop);
            assert!(st.ins_dropped);
            assert_eq!(charged, 0, "解约后不再收包月保费");
            assert_eq!(st.ins_premium_month, 0);
        }
    }

    // 解约后：承保全部拒绝，再买保险被拒（跳年换保险方后才能再买）
    let id = st.drivers[0].id;
    assert!(!insurance::covers(&st, id));
    let err = apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::PerOrder });
    assert_eq!(err, Err(CmdError::InsDropped));
    // 停保（None）随时可以
    assert_eq!(apply_command(&mut st, &Command::SetInsurance { plan: InsPlan::None }), Ok(()));
}

/// 历史线任务 18 的第 3 条：私了不赔（免责 `private_settle`）。拍板里「息事宁人」
/// 的钱是公司直接掏（Events 科目），不走保险：不进理赔账、不记出险次数。
/// 用真实夜晚驱动：扫种子找一个「只发生一次拍板支出、金额正好是私了安抚费、
/// 且没有真事故」的夜晚（诬赖剐蹭拍了默认项 0 = 息事宁人）。
#[test]
fn private_settlement_is_never_covered() {
    let mut st = new_state();
    st.ins_plan = InsPlan::PerOrder;
    let hush = cfg().incident.scratch_hush;
    let mut found = false;
    for seed in 1..=2000u32 {
        // 每个种子都从同一份新档独立跑一晚（不推进 st）：链条式推进会在房租下早早上倒闭冻结，
        // 扫不到样本；独立夜晚只看「这一晚」的指纹，种子换了事件牌堆也换。
        let r = run_night(&st, &ctx(), seed, &[]);
        // 指纹：全晚唯一一笔拍板支出是私了安抚费，且没有真事故（保险没有别的出险口）；
        // 固定开销里房租每晚照付（DS-451 机制），所以 ops_cost = 房租 + 安抚费
        if r.summary.accidents == 0 && r.summary.ops_cost == hush + cfg().economy.rent_per_night {
            assert_eq!(r.state.ins_claims_month, 0, "私了的钱不进保险理赔账");
            assert!(r.state.ins_strikes.is_empty(), "私了不记出险次数");
            assert!(r.state.ledger.total_cash.events <= -hush, "私了的钱公司直接掏（Events）");
            found = true;
            break;
        }
    }
    assert!(found, "2000 个种子里没跑出私了息事宁人的夜晚");
}

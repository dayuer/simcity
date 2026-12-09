//! W4/DS-216：事故与保险分层赔付在真实夜晚里的口径（江城第一 §3.3）。
//! 纯函数的分层顺序单测在 src/rules/accident.rs；
//! 这里验证：跑真夜时每笔事故的各层加起来等于定损、公司只付剩余层，
//! 以及没买代驾责任险（InsPlan::None）后同一笔事故公司自付更多。
//! 保险的承保/出险次数/月度账单测在 tests/insurance.rs。

use daijia::config::cfg;
use daijia::night::run_night;
use daijia::rules::accident;
use daijia::types::{new_state, InsPlan, NightCtx, NightResult};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

/// 跑若干晚（同一个存档接着跑），返回第一晚「恰好一起事故」的结果。
/// 只要一起：出险满 max_strikes 的分层和按单保费的口径只在单事故夜里好断言。
fn night_with_accident(plan: InsPlan) -> NightResult {
    let mut s = new_state();
    s.ins_plan = plan;
    s.ch = 5; // 事故不看章锁（按单摇），这里只是让章节不干扰
    for seed in 1..=400u32 {
        let r = run_night(&s, &ctx(), seed, &[]);
        if r.summary.accidents == 1 {
            return r;
        }
        s = r.state;
    }
    panic!("400 个种子里没跑出只带一起事故的夜晚");
}

#[test]
fn each_accident_layers_add_up_to_the_claim_and_company_pays_only_the_rest() {
    let r = night_with_accident(InsPlan::PerOrder);
    assert_eq!(r.summary.accidents, 1);
    assert_eq!(r.summary.accident_list.len(), 1);
    assert_eq!(r.state.total_accidents, 1);
    assert_eq!(r.state.heavy_accidents, r.summary.accident_heavy);
    let a = &r.summary.accident_list[0];
    // 四层加起来正好是定损
    assert_eq!(
        a.jqx + a.biz + a.chauffeur + a.company + a.driver_paid,
        a.claim,
        "事故各层加起来应等于定损"
    );
    // 按单买了代驾责任险时，公司只在四层吃满后才掏钱
    let expected = accident::settle(a.claim, a.heavy, a.owner_biz, true);
    assert_eq!((a.jqx, a.biz, a.chauffeur), (expected.jqx, expected.biz, expected.chauffeur));
    let (co, dr) = accident::split_rest(expected.rest);
    assert_eq!((a.company, a.driver_paid), (co, dr));
    assert_eq!(r.summary.accident_paid, a.company);
    assert_eq!(r.state.accident_paid_total, a.company);
    // 在保出险记一次，理赔金额进当月账
    let driver_id = r.state.drivers.iter().find(|d| d.name == a.driver).map(|d| d.id);
    assert_eq!(
        driver_id.map(|id| r.state.ins_strikes.get(&id).copied().unwrap_or(0)),
        Some(1),
        "在保司机出险一次记一次"
    );
    assert_eq!(r.state.ins_claims_month, a.chauffeur);
    // 事故写进了夜报notes
    assert!(r.summary.notes.iter().any(|n| n.contains("定损")));
}

#[test]
fn without_insurance_the_company_pays_the_rest() {
    let on = night_with_accident(InsPlan::PerOrder);
    let off = night_with_accident(InsPlan::None);
    // 没买保险不改变随机流：同一晚同种子，事故和定损完全一样
    assert_eq!(on.summary.accident_list.len(), off.summary.accident_list.len());
    let (a, b) = (&on.summary.accident_list[0], &off.summary.accident_list[0]);
    assert_eq!((a.claim, a.heavy), (b.claim, b.heavy), "同种子定损应一致");
    assert_eq!(a.jqx, b.jqx, "车主交强险不随公司买不买变化");
    assert_eq!(a.biz, b.biz, "车主商业三者险不随公司买不买变化");
    assert_eq!(b.chauffeur, 0, "没买代驾责任险后这一层为 0");
    // 没买后剩余层 = 定损 - 车主两层，全归公司和司机
    assert_eq!(b.company + b.driver_paid, b.claim - b.jqx - b.biz);
    if a.claim > a.jqx + a.biz {
        assert!(b.company > a.company, "没买代驾责任险后公司自付更多");
    }
    assert!(off.summary.accident_paid >= on.summary.accident_paid);
}

#[test]
fn no_insurance_premium_is_charged_when_the_policy_is_off() {
    let on = night_with_accident(InsPlan::PerOrder);
    let off = night_with_accident(InsPlan::None);
    // 按单买：每位司机整晚在保（只一起事故，出险一次仍在保），每单代扣一份
    assert_eq!(on.summary.ins, i64::from(on.summary.done) * cfg().insurance.per_order);
    // 没买：司机不再按单交保费，公司也不垫
    assert_eq!(off.summary.ins, 0);
    assert_eq!(off.state.ins_premium_month, 0);
}

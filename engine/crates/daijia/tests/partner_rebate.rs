use daijia::night::run_night;
use city::Zone;
use daijia::types::{new_state, NightCtx, State};
use daijia::{apply_command, CmdError, Command, SIM_VERSION};

#[test]
fn set_partner_rebate_rejected_when_not_signed_and_invalid_tier() {
    let mut s = new_state();
    // 未签约任何商户时设置返佣被拒
    let err = apply_command(&mut s, &Command::SetPartnerRebate { i: 1, partner: None }).unwrap_err();
    assert_eq!(err, CmdError::PartnerNotSigned);

    // 签约餐饮楼后可设置 0/1/2
    s.ops.insert("partner_food".into(), true);
    assert_eq!(apply_command(&mut s, &Command::SetPartnerRebate { i: 2, partner: None }), Ok(()));
    assert_eq!(s.partner_rebate, 2);
    assert_eq!(s.partner_rebate_yen(Zone::Food), 8);

    // 超出范围档位被拒
    let err = apply_command(&mut s, &Command::SetPartnerRebate { i: 3, partner: None }).unwrap_err();
    assert_eq!(err, CmdError::BadRebate);
}

#[test]
fn higher_rebate_increases_partner_orders_and_lowers_margin_per_order() {
    let mut base = new_state();
    base.day = 5;
    for id in 5..=8 {
        let mut d = base.drivers[0].clone();
        d.id = id;
        d.name = format!("司机{id}");
        base.drivers.push(d);
    }
    for d in &mut base.drivers {
        d.nights = 1;
        d.last_earn = 400;
    }
    base.ops.insert("partner_food".into(), true);
    base.ops.insert("partner_night".into(), true);
    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };

    let mut s_low = base.clone();
    s_low.partner_rebate = 0; // ¥3
    s_low.partner_rebate_night = Some(0);
    let r_low = run_night(&s_low, &ctx, 20261120, &[]);

    let mut s_high = base;
    s_high.partner_rebate = 2; // ¥8
    s_high.partner_rebate_night = Some(2);
    let r_high = run_night(&s_high, &ctx, 20261120, &[]);

    // 单量 = 完成 + 丢单 + 被商圈溢价劝退（v48 调度撮合起，需求多了溢价会升档，多出来的单可能被价格劝退，
    // 不进完成也不进丢单；返佣带来的是需求，劝退的也要算上）。
    let orders_low = r_low.summary.done + r_low.summary.lost + r_low.summary.surge_quit;
    let orders_high = r_high.summary.done + r_high.summary.lost + r_high.summary.surge_quit;
    assert!(
        orders_high > orders_low,
        "返佣越高同种子下商户单带动的单量应越多：low={orders_low}, high={orders_high}"
    );

    let margin_low = r_low.summary.company as f64 / r_low.summary.done.max(1) as f64;
    let margin_high = r_high.summary.company as f64 / r_high.summary.done.max(1) as f64;
    assert!(
        margin_high < margin_low,
        "返佣越高每单毛利应越低：low={margin_low:.2}, high={margin_high:.2}"
    );
}

#[test]
fn old_save_without_partner_rebate_defaults_to_zero() {
    let mut v = serde_json::to_value(new_state()).unwrap();
    v.as_object_mut().unwrap().remove("partnerRebate");
    let raw = serde_json::to_string(&v).unwrap();
    let parsed: State = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed.partner_rebate, 0);
    assert_eq!(parsed.partner_rebate_yen(Zone::Food), 3);
    const { assert!(SIM_VERSION >= 18); }
}

#[test]
fn food_and_bar_rebates_are_set_separately() {
    let mut s = new_state();
    s.ops.insert("partner_food".into(), true);
    // 只签了餐饮：设酒吧被拒
    assert_eq!(
        apply_command(&mut s, &Command::SetPartnerRebate { i: 1, partner: Some("night".into()) }),
        Err(CmdError::PartnerNotSigned)
    );
    s.ops.insert("partner_night".into(), true);
    apply_command(&mut s, &Command::SetPartnerRebate { i: 2, partner: Some("food".into()) }).unwrap();
    apply_command(&mut s, &Command::SetPartnerRebate { i: 0, partner: Some("night".into()) }).unwrap();
    assert_eq!(s.partner_rebate_yen(Zone::Food), 8);
    assert_eq!(s.partner_rebate_yen(Zone::Night), 3);
    assert!(s.partner_rebate_mult(Zone::Food) > s.partner_rebate_mult(Zone::Night));
    // 不认识的商户名被拒
    assert_eq!(
        apply_command(&mut s, &Command::SetPartnerRebate { i: 1, partner: Some("hotel".into()) }),
        Err(CmdError::BadRebate)
    );
    // 旧客户端不带 partner：两家一起设
    apply_command(&mut s, &Command::SetPartnerRebate { i: 1, partner: None }).unwrap();
    assert_eq!(s.partner_rebate_yen(Zone::Food), 5);
    assert_eq!(s.partner_rebate_yen(Zone::Night), 5);
    // JSON 里旧格式 {type, i} 照样能解析
    let old: Command = serde_json::from_str(r#"{"type":"setPartnerRebate","i":2}"#).unwrap();
    assert_eq!(old, Command::SetPartnerRebate { i: 2, partner: None });
}

#[test]
fn old_save_with_one_shared_rebate_keeps_it_for_both_partners() {
    let mut s = new_state();
    s.partner_rebate = 2;
    let mut v = serde_json::to_value(&s).unwrap();
    v.as_object_mut().unwrap().remove("partnerRebateNight");
    let old: State = serde_json::from_value(v).unwrap();
    assert_eq!(old.partner_rebate_night, None);
    assert_eq!(old.partner_rebate_yen(Zone::Food), 8);
    assert_eq!(old.partner_rebate_yen(Zone::Night), 8);
    const { assert!(SIM_VERSION >= 23); }
}

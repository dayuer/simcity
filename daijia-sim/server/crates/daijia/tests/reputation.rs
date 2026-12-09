//! 区域口碑（v49）：每个商圈按等车、取消、司机星级打服务分，口碑决定这个商圈的新单量。

use daijia::config::cfg;
use daijia::ledger::{ZoneAcc, ZONE_KEYS};
use daijia::night::run_night;
use city::Zone;
use daijia::rules::reputation::{close_night, mult_of, service_score, zone_mult, zone_rep};
use daijia::types::{new_state, NightCtx, State};

fn ctx() -> NightCtx {
    NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
}

fn acc(orders: u32, lost: u32, wait: f64, stars: f64) -> ZoneAcc {
    let n = orders - lost;
    ZoneAcc { orders, lost, wait_sum: wait * f64::from(n), stars_sum: stars * f64::from(n), wait_n: n }
}

#[test]
fn service_score_rewards_short_waits_few_cancels_and_good_drivers() {
    let good = service_score(&acc(30, 0, 4.0, 4.9)).unwrap();
    let slow = service_score(&acc(30, 0, 25.0, 4.9)).unwrap();
    let cancels = service_score(&acc(30, 12, 4.0, 4.9)).unwrap();
    let weak = service_score(&acc(30, 0, 4.0, 3.5)).unwrap();
    assert!(good > 4.8, "等得短、不丢单、司机好：接近满分 {good}");
    assert!(slow < good && cancels < good && weak < good);
    let none_served = service_score(&acc(10, 10, 0.0, 0.0)).unwrap();
    assert!(none_served < 3.0, "一单都没接到：很差 {none_served}");
    assert!(service_score(&ZoneAcc::default()).is_none(), "没人下单不打分");
}

#[test]
fn multiplier_is_neutral_at_the_neutral_point_and_clamped() {
    let r = &cfg().reputation;
    assert!((mult_of(r.neutral) - 1.0).abs() < 1e-12);
    assert!(mult_of(r.neutral + 0.3) > 1.0);
    assert!(mult_of(r.neutral - 0.3) < 1.0);
    assert_eq!(mult_of(5.0), r.mult_max.min(mult_of(5.0)));
    assert_eq!(mult_of(1.0), r.mult_min);
    // 旧档没有区域口碑：按初始值
    let s = new_state();
    assert!(s.zone_rep.is_empty());
    assert_eq!(zone_rep(&s, Zone::Food), r.start);
}

#[test]
fn close_night_moves_busy_zones_more_than_quiet_ones() {
    let r = &cfg().reputation;
    let mut s = new_state();
    let mut zs = [ZoneAcc::default(); ZONE_KEYS.len()];
    let busy = ZONE_KEYS.iter().position(|&z| z == Zone::Night).unwrap();
    let quiet = ZONE_KEYS.iter().position(|&z| z == Zone::Cbd).unwrap();
    zs[busy] = acc((r.full_orders as u32) * 2, 15, 22.0, 4.7);
    zs[quiet] = acc(2, 1, 22.0, 4.7);
    let scores = close_night(&mut s, &zs);
    assert_eq!(s.zone_rep.len(), ZONE_KEYS.len());
    assert!(scores[busy].is_some() && scores[0].is_none());
    let d_busy = r.start - s.zone_rep[busy];
    let d_quiet = r.start - s.zone_rep[quiet];
    assert!(d_busy > 0.0 && d_quiet > 0.0, "服务差，口碑往下走");
    assert!(d_busy > d_quiet * 3.0, "单多的商圈动得多：{d_busy} vs {d_quiet}");
    assert_eq!(s.zone_rep[0], r.start, "没单的商圈不动");
    assert!(zone_mult(&s, Zone::Night) < 1.0, "口碑掉了，新单少");
}

/// 同一份开局只给 1 个司机：接不过来、等得久、丢单多，有单的商圈口碑掉下来；
/// 收工快照写进账本，和存档里的口碑一致。
fn run(drivers: usize, nights: u32) -> State {
    let mut s = new_state();
    s.cash = 50_000;
    s.drivers.truncate(drivers);
    for _ in s.drivers.len()..drivers {
        let d = daijia::command::new_plain_driver(&s, 70);
        s.drivers.push(d);
    }
    for i in 0..nights {
        s = run_night(&s, &ctx(), 9100 + i, &[]).state;
    }
    s
}

#[test]
fn an_understaffed_company_loses_zone_reputation() {
    let thin = run(1, 8);
    let full = run(6, 8);
    let r = &cfg().reputation;
    assert_eq!(thin.ledger.zones.len(), ZONE_KEYS.len());
    for (i, z) in thin.ledger.zones.iter().enumerate() {
        assert_eq!(z.zone, ZONE_KEYS[i].as_str());
        assert_eq!(z.rep, thin.zone_rep[i]);
        assert!((z.mult - mult_of(z.rep)).abs() < 1e-3);
    }
    let avg = |s: &State| {
        let act: Vec<f64> = s.ledger.zones.iter().filter(|z| z.orders > 0).map(|z| z.rep).collect();
        act.iter().sum::<f64>() / act.len() as f64
    };
    assert!(avg(&thin) < r.start, "人手不够，口碑往下走：{}", avg(&thin));
    assert!(avg(&full) > avg(&thin), "人手够的口碑更好：{} vs {}", avg(&full), avg(&thin));
}

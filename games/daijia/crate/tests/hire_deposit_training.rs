//! DS-191：招人可选收 ¥300 押金与可选入职培训。

use daijia::config::cfg;
use daijia::command::{apply_command, Command};
use daijia::night::run_night;

use daijia::types::{new_state, Driver, NightCtx, State};

#[test]
fn hire_deposit_is_held_not_spendable_and_refunded_on_quit() {
    let mut st = new_state();
    st.cash = 1000;
    st.take = 2; // 普招 ¥600
    apply_command(
        &mut st,
        &Command::Hire {
            senior: false,
            deposit: true,
            training: false,
        },
    )
    .unwrap();

    // 现金：1000 - 600 = 400（押金代管，不进现金）；押金余额：300
    assert_eq!(st.cash, 400);
    assert_eq!(st.total_deposit(), cfg().economy.hire_deposit);
    let hired = st.drivers.last().unwrap();
    assert_eq!(hired.deposit, cfg().economy.hire_deposit);
    assert!(!hired.training);

    // 找一个能让该低士气司机离职的种子，验证离职时退还 ¥300 押金。
    // 陪跑一名健康司机：单人不满会构成罢工风险（DS-252 自动停工），离职就轮不到了。
    let hired_id = hired.id;
    let mut base = new_state();
    base.take = 3; // 20% 抽成，dm = -4
    let healthy = base.drivers[1].clone();
    base.drivers = vec![
        Driver {
            morale: 5,
            deposit: cfg().economy.hire_deposit,
            ..hired.clone()
        },
        healthy,
    ];
    base.cash = 5000;
    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };

    let mut refunded = false;
    for seed in 1..100u32 {
        let res = run_night(&base, &ctx, seed, &[]);
        if res.state.drivers.iter().all(|d| d.id != hired_id) {
            // 离职了：确认退还 ¥300 押金（净收入 = (cash - 5000)，且 total_deposit 归 0）
            assert_eq!(res.state.total_deposit(), 0);
            assert!(
                res.summary.quits.iter().any(|n| n == &hired.name),
                "离职名单应包含该司机"
            );
            // 对比同种子无押金：押金不进现金，所以退还也不动现金，两边现金一样
            let mut no_dep = base.clone();
            no_dep.drivers[0].deposit = 0;
            let res_no_dep = run_night(&no_dep, &ctx, seed, &[]);
            if res_no_dep.state.drivers.iter().all(|d| d.id != hired_id) {
                assert_eq!(res.state.cash, res_no_dep.state.cash, "退押金不动公司现金");
                refunded = true;
                break;
            }
        }
    }
    assert!(refunded, "应在 100 个种子内触发一次有/无押金同离职对照");
}

#[test]
fn deposit_reduces_driver_attrition_rate() {
    // 同上：留一名健康司机陪跑，判离职按「目标司机不在册」而不是「全员空」
    let mut base_no_dep = new_state();
    base_no_dep.take = 3;
    let healthy = base_no_dep.drivers[1].clone();
    base_no_dep.drivers = vec![base_no_dep.drivers[0].clone(), healthy];
    base_no_dep.drivers[0].morale = 5;
    base_no_dep.drivers[0].deposit = 0;
    let target_id = base_no_dep.drivers[0].id;

    let mut base_dep = base_no_dep.clone();
    base_dep.drivers[0].deposit = cfg().economy.hire_deposit;

    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };
    let mut quits_no_dep = 0u32;
    let mut quits_dep = 0u32;
    for seed in 1..=200u32 {
        if run_night(&base_no_dep, &ctx, seed, &[]).state.drivers.iter().all(|d| d.id != target_id) {
            quits_no_dep += 1;
        }
        if run_night(&base_dep, &ctx, seed, &[]).state.drivers.iter().all(|d| d.id != target_id) {
            quits_dep += 1;
        }
    }
    assert!(
        quits_dep < quits_no_dep,
        "收押金后离职次数应明显低于无押金（dep={quits_dep}, no_dep={quits_no_dep}）"
    );
}

#[test]
fn onboarding_training_skips_first_night_and_adds_stars() {
    let mut st = new_state();
    st.cash = 5000;
    st.drivers.clear();
    apply_command(
        &mut st,
        &Command::Hire {
            senior: false,
            deposit: false,
            training: true,
        },
    )
    .unwrap();

    assert_eq!(st.drivers.len(), 1);
    let d = &st.drivers[0];
    assert!(d.training);
    assert!((d.stars - 4.8).abs() < 1e-9, "普通司机培训后星级应为 4.7+0.1=4.8，实际 {}", d.stars);
    assert_eq!(daijia::expected_online_drivers(&st), 0, "培训当晚预计上线应为 0");

    let ctx = NightCtx {
        owned_slots: vec![],
        fare_bonus_pct: 0,
    };
    let r1 = run_night(&st, &ctx, 1, &[]);
    assert!(
        r1.summary.drivers.is_empty(),
        "培训司机第一晚不应上线，实际 {:?}",
        r1.summary.drivers
    );
    assert!(!r1.state.drivers[0].training, "第一晚结束后培训标记应清零");
    assert_eq!(r1.state.drivers[0].nights, 0, "第一晚未出工，上工晚数仍为 0");

    // 第二晚恢复正常上线
    let r2 = run_night(&r1.state, &ctx, 2, &[]);
    assert_eq!(r2.summary.drivers.len(), 1, "第二晚应正常上线");
    assert_eq!(r2.state.drivers[0].nights, 1);
}

#[test]
fn old_save_deserializes_with_default_deposit_and_training() {
    let st = new_state();
    let mut val = serde_json::to_value(&st).unwrap();
    // 模拟旧存档：去掉每个司机身上的 deposit 和 training 字段
    for d in val["drivers"].as_array_mut().unwrap() {
        let obj = d.as_object_mut().unwrap();
        obj.remove("deposit");
        obj.remove("training");
    }
    let restored: State = serde_json::from_value(val).expect("旧存档应正常反序列化");
    for d in &restored.drivers {
        assert_eq!(d.deposit, 0);
        assert!(!d.training);
    }
    assert_eq!(restored.total_deposit(), 0);
}

#[test]
fn old_save_drivers_without_orders_keep_vip_and_long_access() {
    // 等级上线前的旧档：司机没有 orders 字段。按黄金门槛补，不让老司机掉成青铜
    let mut v = serde_json::to_value(new_state()).unwrap();
    for d in v["drivers"].as_array_mut().unwrap() {
        d.as_object_mut().unwrap().remove("orders");
    }
    let old: State = serde_json::from_value(v).unwrap();
    for d in &old.drivers {
        assert_eq!(d.orders, daijia::config::cfg().tiers.senior_init_orders());
        if d.stars >= 4.7 {
            assert!(d.tier() >= daijia::rules::tiers::DriverTier::Gold, "{} ★{} 应能接 VIP/长途", d.name, d.stars);
        }
    }
    // 新开的档、新招的司机仍从 0 单开始
    let mut fresh = new_state();
    apply_command(&mut fresh, &Command::Hire { senior: false, deposit: false, training: false }).unwrap();
    assert_eq!(fresh.drivers.last().unwrap().orders, 0);
}

//! W6/DS-226 连横、合纵与吞并单测：
//! - 连横：签约保险/银行/4S店/酒企，提升全城或对应商圈单量
//! - 合纵：结盟后溢出订单转给盟友并分账（overflow_orders > 0, overflow_income > 0），统一价格
//! - 吞并：仅当对手现金流断裂（cash <= 1000）时可收购，接收对方司机与商户合同

use daijia::command::{apply_command, CmdError, Command};
use daijia::config::cfg;
use daijia::night::{run_night, spawn::{demand_n, zone_lambda}, Night};
use daijia::rules::alliance::{acquire_cost, alliance_unlocked, channels_unlocked};
use daijia::types::State;
use city::Zone;
use daijia::types::{new_state, NightCtx};

fn ctx() -> NightCtx {
    NightCtx {
        owned_slots: Vec::new(),
        fare_bonus_pct: 0,
    }
}

/// 把存档推到第 2 章起（结盟按章解锁，待确认 #7），并把用户、司机规模补到指定值（测试夹具）。
fn grow(st: &mut State, users: i64, drivers: usize) {
    st.ch = 1;
    st.users = users;
    let tmpl = st.drivers[0].clone();
    while st.drivers.len() < drivers {
        let mut d = tmpl.clone();
        d.id = 1000 + st.drivers.len() as u32;
        st.drivers.push(d);
    }
}

#[test]
fn alliance_and_channels_locked_until_platform_enters_and_scale_reached() {
    let a = &cfg().alliance;
    let mut st = new_state();
    st.cash = 50_000;
    st.users = a.channel_min_users;
    // 规模够了但万象还没进城：全部锁住
    let tmpl = st.drivers[0].clone();
    while (st.drivers.len() as u32) < a.channel_min_drivers {
        let mut d = tmpl.clone();
        d.id = 1000 + st.drivers.len() as u32;
        st.drivers.push(d);
    }
    assert!(!alliance_unlocked(&st) && !channels_unlocked(&st));
    let locked = Err(CmdError::AllianceLocked);
    assert_eq!(apply_command(&mut st, &Command::FormAlliance { rival_id: "jbkp".into() }), locked);
    assert_eq!(apply_command(&mut st, &Command::SignChannel { channel: "bank".into() }), locked);
    assert_eq!(apply_command(&mut st, &Command::AcquireRival { rival_id: "jbkp".into() }), locked);
    assert_eq!(st.cash, 50_000);

    // 进城后，用户刚到结盟门槛、司机刚到结盟门槛：能结盟，渠道合作还不行
    let mut st = new_state();
    st.cash = 50_000;
    grow(&mut st, a.min_users, a.min_drivers as usize);
    assert!(alliance_unlocked(&st) && !channels_unlocked(&st));
    assert_eq!(apply_command(&mut st, &Command::SignChannel { channel: "bank".into() }), locked);
    apply_command(&mut st, &Command::FormAlliance { rival_id: "jbkp".into() }).unwrap();

    // 用户差一个就不行
    let mut st = new_state();
    grow(&mut st, a.min_users - 1, a.channel_min_drivers as usize);
    assert!(!alliance_unlocked(&st));

    // 渠道门槛：用户和司机都要够
    let mut st = new_state();
    grow(&mut st, a.channel_min_users, a.channel_min_drivers as usize - 1);
    assert!(alliance_unlocked(&st) && !channels_unlocked(&st));
    grow(&mut st, a.channel_min_users, a.channel_min_drivers as usize);
    assert!(channels_unlocked(&st));
}

#[test]
fn sign_channels_boost_demand_and_zone_orders() {
    let mut st = new_state();
    st.cash = 30_000;
    grow(&mut st, cfg().alliance.channel_min_users, cfg().alliance.channel_min_drivers as usize);
    let base_dem = demand_n(&Night::new(st.clone(), ctx(), 11));
    let base_cbd = zone_lambda(&Night::new(st.clone(), ctx(), 11), Zone::Cbd, 20.8 * 60.0);

    apply_command(&mut st, &Command::SignChannel { channel: "insurance".into() }).unwrap();
    apply_command(&mut st, &Command::SignChannel { channel: "bank".into() }).unwrap();
    apply_command(&mut st, &Command::SignChannel { channel: "dealer4s".into() }).unwrap();
    apply_command(&mut st, &Command::SignChannel { channel: "liquor".into() }).unwrap();

    // 重复签约或未知渠道应被拒绝
    assert_eq!(
        apply_command(&mut st, &Command::SignChannel { channel: "insurance".into() }),
        Err(CmdError::BadChannel)
    );
    assert_eq!(
        apply_command(&mut st, &Command::SignChannel { channel: "unknown".into() }),
        Err(CmdError::BadChannel)
    );

    let after_dem = demand_n(&Night::new(st.clone(), ctx(), 11));
    let after_cbd = zone_lambda(&Night::new(st.clone(), ctx(), 11), Zone::Cbd, 20.8 * 60.0);
    assert!(after_dem > base_dem * 1.15, "channels should boost demand_n");
    assert!(after_cbd > base_cbd * 1.25, "bank+channels should boost cbd zone_lambda");
}

#[test]
fn alliance_transfers_overflow_orders_to_ally_and_splits_income() {
    let mut base_st = new_state();
    base_st.cash = 5_000;
    grow(&mut base_st, cfg().alliance.min_users, cfg().alliance.min_drivers as usize);

    let mut allied_st = base_st.clone();
    apply_command(
        &mut allied_st,
        &Command::FormAlliance {
            rival_id: "jbkp".into(),
        },
    )
    .unwrap();
    // 结盟后只留 1 名司机，必然产生大量溢出订单
    base_st.drivers.truncate(1);
    allied_st.drivers.truncate(1);
    assert_eq!(allied_st.cash, 5_000 - cfg().alliance.alliance_fee);
    assert!(allied_st.rivals[0].allied);

    let r_base = run_night(&base_st, &ctx(), 505, &[]);
    let r_allied = run_night(&allied_st, &ctx(), 505, &[]);

    assert!(r_base.lost > 0, "base should have lost/overflow orders");
    assert!(
        r_allied.summary.overflow_orders > 0,
        "allied should transfer overflow orders: {:?}",
        r_allied.summary.overflow_orders
    );
    assert!(
        r_allied.summary.overflow_income > 0,
        "allied should receive overflow split income"
    );
    // 单个种子上两晚的轨迹不同（结盟会改变出单），丢单数谁多谁少有噪声；看 10 个种子的总数。
    let lost = |st: &daijia::types::State| -> u32 { (500..510).map(|seed| run_night(st, &ctx(), seed, &[]).lost).sum() };
    let (allied_lost, base_lost) = (lost(&allied_st), lost(&base_st));
    assert!(allied_lost < base_lost, "转给盟友的单子不再全算丢单：{allied_lost} vs {base_lost}");
    assert!(r_allied.state.rivals[0].week_orders > 0);
}

/// 三家都结盟、只留 1 名司机（必然大量溢出）的一晚。
fn three_allies_night(rating: Option<i64>) -> (daijia::types::State, daijia::types::NightResult) {
    three_allies_night_seeded(rating, 505)
}

fn three_allies_night_seeded(rating: Option<i64>, seed: u32) -> (daijia::types::State, daijia::types::NightResult) {
    let mut st = new_state();
    st.cash = 20_000;
    grow(&mut st, cfg().alliance.min_users, cfg().alliance.min_drivers as usize);
    for id in ["jbkp", "jisu", "xingtu"] {
        apply_command(&mut st, &Command::FormAlliance { rival_id: id.into() }).unwrap();
    }
    if let Some(r) = rating {
        for rv in &mut st.rivals {
            rv.rating = r;
        }
    }
    st.drivers.truncate(1);
    let res = run_night(&st, &ctx(), seed, &[]);
    (st, res)
}

#[test]
fn overflow_orders_rotate_across_all_allies_up_to_capacity() {
    let (st, res) = three_allies_night(None);
    let s = &res.summary;
    let cap: u32 = st.rivals.iter().map(|r| r.drivers * cfg().alliance.overflow_cap_per_driver).sum();
    assert!(s.overflow_orders > 0 && s.overflow_orders <= cap, "转出 {} 单，上限 {cap}", s.overflow_orders);
    assert!(s.overflow_full > 0, "只有 1 名司机，盟友应该接满：{s:?}", s = s.overflow_full);
    // 每家盟友都分到了跑成的单：现金增量（加回补贴期每晚烧掉的钱）为正
    let burn = cfg().rivals.subsidy_burn_allied;
    for (b, a) in st.rivals.iter().zip(&res.state.rivals) {
        assert!(a.cash - b.cash + burn > 0, "{} 没分到溢出单：{} → {}", a.name, b.cash, a.cash);
    }
}

#[test]
fn ally_ledger_tracks_fees_orders_and_income() {
    let (st, res) = three_allies_night(None);
    let fee = cfg().alliance.alliance_fee;
    for r in &st.rivals {
        assert_eq!(r.ally.fees, fee);
        assert_eq!(r.ally.since, st.day);
    }
    let after = &res.state.rivals;
    let sent: u32 = after.iter().map(|r| r.ally.sent).sum();
    let failed: u32 = after.iter().map(|r| r.ally.failed).sum();
    let income: i64 = after.iter().map(|r| r.ally.income).sum();
    let complaints: u32 = after.iter().map(|r| r.ally.complaints).sum();
    assert_eq!(sent, res.summary.overflow_orders);
    assert_eq!(failed, res.summary.overflow_failed);
    assert_eq!(income, res.summary.overflow_income);
    assert_eq!(complaints, res.summary.overflow_complaints);
    for r in after {
        assert_eq!(r.ally.done + r.ally.failed, r.ally.sent, "{}：跑成 + 失约 = 转单", r.name);
        assert_eq!((r.ally.last_sent, r.ally.last_done, r.ally.last_income), (r.ally.sent, r.ally.done, r.ally.income), "第一晚的「最近一晚」等于累计");
        assert!(r.ally.last_day > 0);
    }
}

#[test]
fn low_rated_allies_fail_and_draw_more_complaints() {
    // 投诉是概率事件：每晚只有约 13 单跑成，单个 seed 的投诉数常常是 0，所以按多个 seed 汇总比较。
    // 失约率每个 seed 都要满足（逐 seed 检查）；投诉的断言是 8 个 seed 的总和。
    const SEEDS: [u32; 8] = [505, 506, 507, 508, 509, 510, 511, 512];
    let fail_rate = |r: &daijia::types::NightResult| r.summary.overflow_failed as f64 / r.summary.overflow_orders.max(1) as f64;
    let (mut bad_total, mut good_total) = (0u32, 0u32);
    for seed in SEEDS {
        let (_, good) = three_allies_night_seeded(Some(50), seed);
        let (_, bad) = three_allies_night_seeded(Some(30), seed);
        assert!(fail_rate(&bad) > fail_rate(&good) + 0.15, "seed {seed}：★3.0 失约率 {} 应明显高于 ★5.0 的 {}", fail_rate(&bad), fail_rate(&good));
        assert!(bad.summary.notes.iter().any(|n| n.contains("失约")), "seed {seed}：结算备注写出失约：{:?}", bad.summary.notes);
        bad_total += bad.summary.overflow_complaints;
        good_total += good.summary.overflow_complaints;
    }
    assert!(bad_total > good_total, "低口碑盟友投诉更多（{} 个 seed 合计：★3.0 {bad_total}，★5.0 {good_total}）", SEEDS.len());
}

#[test]
fn acquire_rival_requires_low_cash_and_transfers_drivers_and_contracts() {
    let mut st = new_state();
    st.cash = 20_000;
    grow(&mut st, cfg().alliance.min_users, cfg().alliance.min_drivers as usize);
    // 现金充足时不可收购
    assert_eq!(
        apply_command(
            &mut st,
            &Command::AcquireRival {
                rival_id: "jbkp".into()
            }
        ),
        Err(CmdError::BadRival)
    );

    // 现金流断裂 + 持有商户合同
    st.rivals[0].cash = cfg().alliance.acquire_cash_threshold;
    st.rivals[0].signed_zones = vec!["food".into(), "cbd".into()];
    let prev_drivers = st.drivers.len();
    let rival_drivers = st.rivals[0].drivers as usize;
    let rival_share = st.rivals[0].share;
    let prev_share = st.player_share;
    let cost = acquire_cost(&st.rivals[0]);

    apply_command(
        &mut st,
        &Command::AcquireRival {
            rival_id: "jbkp".into(),
        },
    )
    .unwrap();

    assert_eq!(st.cash, 20_000 - cost);
    assert!(st.rivals[0].acquired);
    assert_eq!(st.rivals[0].drivers, 0);
    assert_eq!(st.rivals[0].share, 0.0);
    assert!((st.player_share - (prev_share + rival_share)).abs() < 1e-9);

    // 接收司机，士气处于磨合期
    assert_eq!(st.drivers.len(), prev_drivers + rival_drivers);
    for d in &st.drivers[prev_drivers..] {
        assert_eq!(d.morale, cfg().alliance.acquired_driver_morale);
    }

    // 接收商户合同
    assert_eq!(st.ops.get("partner_food").copied(), Some(true));
    assert_eq!(st.ops.get("enterprise").copied(), Some(true));
    assert!(st.acquired_zones.contains(&"food".to_string()));
    assert!(st.acquired_zones.contains(&"cbd".to_string()));
}

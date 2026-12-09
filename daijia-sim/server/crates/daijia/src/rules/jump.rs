//! 跳年（历史线 D4）：两章之间把公司状态结转到下一章。
//! 纯函数、不用随机数——同一个存档跳年得到同一个结果，重来再跳也一样。
//! 顺序固定：结清应收与官司 → 扣跳年固定开销 → 留司机 → 用户结转 → 口碑回归
//! → 倒闭清盘 → 时代事件 → 重置章内状态 → 按白描模板渲染报告。

use crate::config::{cfg, JumpKind};
use crate::rules::chapters::window_start;
use crate::types::{Driver, JumpLine, JumpReport, State};

/// 开着的运营手段的固定费 + 司管客服工资（每晚）。
pub fn nightly_overhead(st: &State) -> i64 {
    let ops: i64 = st
        .ops
        .iter()
        .filter(|(_, on)| **on)
        .map(|(k, _)| crate::rules::ops::op_fixed(k).unwrap_or(0))
        .sum();
    let s = &cfg().staff;
    ops + i64::from(st.staff.managers) * s.manager_wage + i64::from(st.staff.cs) * s.cs_wage
}

/// 留谁：星级降序、累计单数降序、id 升序，取前 keep 个。
fn keep_best(drivers: &mut Vec<Driver>, keep: usize) {
    drivers.sort_by(|a, b| {
        b.stars
            .partial_cmp(&a.stars)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.orders.cmp(&a.orders))
            .then(a.id.cmp(&b.id))
    });
    drivers.truncate(keep);
}

/// 比例存活人数（向上取整：一个都不能少算成零）。
fn survive(n: usize, ratio: f64) -> usize {
    ((n as f64) * ratio).ceil() as usize
}

/// 两章之间隔几年：下一章开局日的江城年 − 本章结束日的江城年（最后一段用自由经营开局日）。
pub fn year_gap(from_ch: u32) -> u32 {
    let c = &cfg().chapters;
    let a = c.list[from_ch as usize].to.y;
    match c.list.get(from_ch as usize + 1) {
        Some(n) => n.from.y.saturating_sub(a).max(1),
        None => c.free_from.y.saturating_sub(a).max(1),
    }
}

/// 第 from_ch + 1 章的开局日；自由经营（from_ch + 1 == list.len()）用 free_from。
fn next_start(from_ch: u32) -> u32 {
    let c = &cfg().chapters;
    if (from_ch as usize + 1) < c.list.len() {
        window_start(from_ch as usize + 1)
    } else {
        city::calendar::ordinal(c.free_from.y, c.free_from.m, c.free_from.d)
            .expect("validate 保证 free_from 是合法日期")
    }
}

/// 执行跳年：把 `st` 从第 `from_ch` 章末结转到下一章开头；`bankrupt` 为 true 时按倒闭结转。
pub fn apply(st: &mut State, from_ch: u32, bankrupt: bool) -> JumpReport {
    let c = &cfg().chapters;
    let def = &c.jumps[from_ch as usize];
    let years = year_gap(from_ch);
    let (cash0, drv0, usr0) = (st.cash, st.drivers.len() as i64, st.users);
    let mut lines: Vec<JumpLine> = Vec::new();

    // 1. 结清：应收账款当场收回进现金；未结官司按和解处理（settle_share × claim）
    let ar = st.receivables.iter().map(|r| r.amount).sum::<i64>();
    st.receivables.clear();
    st.cash += ar;
    let settle: i64 = st
        .lawsuits
        .iter()
        .map(|l| (l.claim as f64 * cfg().lawsuit.settle_share).round() as i64)
        .sum();
    st.lawsuits.clear();
    st.cash -= settle;

    // 2. 固定开销：跳过的年也要付房租工资（按 carry.overhead_share 折算）
    let overhead =
        (nightly_overhead(st) as f64 * 365.0 * f64::from(years) * c.carry.overhead_share).round() as i64;
    st.cash -= overhead;

    // 3–4. 司机、用户：按结转比例（倒闭用倒闭的比例）；用户先乘后加行情新增
    let (dk, uk) = if bankrupt {
        (
            c.carry.bankrupt_keep_drivers,
            c.carry.bankrupt_keep_users,
        )
    } else {
        // 确定性：不用 f64::powi（结果随平台浮点实现波动），用 libm::pow
        (
            libm::pow(c.carry.driver_keep_per_year, f64::from(years)),
            libm::pow(c.carry.user_keep_per_year, f64::from(years)),
        )
    };
    let keep = survive(st.drivers.len(), dk);
    keep_best(&mut st.drivers, keep);
    st.users = (st.users as f64 * uk).round() as i64 + def.market_new_users;

    // 6. 口碑回归：全局口碑和各商圈区域口碑一起向城市平均口碑靠
    let r = c.carry.rating_regress;
    let target = (c.carry.city_rating * 10.0).round();
    st.rating = (st.rating as f64 + (target - st.rating as f64) * r).round() as i64;
    for z in st.zone_rep.iter_mut() {
        *z += (c.carry.city_rating - *z) * r;
    }

    // 7. 已倒闭：现金归零（负债抹掉），运营手段、装备、岗位全清；服务商合同随之终止（历史线任务 11）
    if bankrupt {
        st.cash = 0;
        st.ops.values_mut().for_each(|v| *v = false);
        st.up = Default::default();
        st.staff = Default::default();
        st.contracts.clear();
        st.bankrupt = false;
    }

    // 8. 时代事件（配置里按顺序执行，每个一行）
    for e in def.events.iter() {
        let (before, after) = match e.kind {
            JumpKind::UsersMult => {
                let b = st.users;
                st.users = (b as f64 * e.v).round() as i64;
                (b, st.users)
            }
            JumpKind::DriversMult => {
                let b = st.drivers.len() as i64;
                let keep = survive(st.drivers.len(), e.v);
                keep_best(&mut st.drivers, keep);
                (b, st.drivers.len() as i64)
            }
            JumpKind::OverheadWeeks => {
                let b = st.cash;
                st.cash -= nightly_overhead(st) * 7 * e.v as i64;
                (b, st.cash)
            }
            JumpKind::CashDelta => {
                let b = st.cash;
                st.cash += e.v as i64;
                (b, st.cash)
            }
            JumpKind::AllyDissolve => {
                let b = st.rivals.iter().filter(|r| r.allied).count() as i64;
                st.rivals.iter_mut().for_each(|r| r.allied = false);
                (b, 0)
            }
            JumpKind::ContractRule => {
                // 平台在跳年里单方改合同规则（历史线任务 14）：佣金比例直接调整；
                // 报告行显示当前档位佣金百分比的前后对照（没签合同时按合同定义的 1 档口径写）。
                let key = e.contract.clone().unwrap_or_default();
                let d = crate::rules::contract::def(&key);
                let shift = e.v;
                if let Some(c) = st.contracts.iter_mut().find(|c| c.key == key) {
                    let before_pct = (crate::config::cfg()
                        .contracts
                        .defs
                        .iter()
                        .find(|x| x.key == key)
                        .map(|x| x.commission_by_tier[c.tier as usize] + c.commission_shift)
                        .unwrap_or(0.0)
                        * 100.0)
                        .round() as i64;
                    c.commission_shift += shift;
                    let after_pct = (crate::config::cfg()
                        .contracts
                        .defs
                        .iter()
                        .find(|x| x.key == key)
                        .map(|x| x.commission_by_tier[c.tier as usize] + c.commission_shift)
                        .unwrap_or(0.0)
                        * 100.0)
                        .round() as i64;
                    (before_pct, after_pct)
                } else {
                    let base = d.map(|x| x.commission_by_tier[1]).unwrap_or(0.0);
                    (
                        (base * 100.0).round() as i64,
                        ((base + shift) * 100.0).round() as i64,
                    )
                }
            }
        };
        lines.push(JumpLine { label: e.label.clone(), before, after });
    }

    // 9. 重置章内状态，日期直接落到下一章开局日（day 不动：它是已打晚数）
    st.stat = Default::default();
    st.morning_q.clear();
    st.negative_days = 0;
    st.ch_done = false;
    // 保险方换了一家（历史线任务 18）：解约和赔付率月账清零，出险次数跟司机留档
    st.ins_dropped = false;
    st.ins_claims_month = 0;
    st.ins_premium_month = 0;
    st.ins_bad_months = 0;
    st.date = next_start(from_ch);

    let mut head = vec![
        JumpLine { label: "现金".into(), before: cash0, after: st.cash },
        JumpLine { label: "司机".into(), before: drv0, after: st.drivers.len() as i64 },
        JumpLine { label: "用户".into(), before: usr0, after: st.users },
    ];
    head.extend(lines);
    let text = render(&def.text, &head, overhead, years);
    JumpReport { from_ch, years, bankrupt, text, lines: head }
}

/// 把白描模板里的占位符按结转结果替换掉。
/// 可用占位符：{cash_before} {cash_after} {drivers_before} {drivers_after}
/// {users_before} {users_after} {overhead_paid} {years} {event_N_before} {event_N_after}。
pub fn render(t: &str, lines: &[JumpLine], overhead: i64, years: u32) -> String {
    let get = |label: &str| lines.iter().find(|l| l.label == label);
    let mut s = t.to_string();
    for (k, label) in [("cash", "现金"), ("drivers", "司机"), ("users", "用户")] {
        if let Some(l) = get(label) {
            s = s
                .replace(&format!("{{{k}_before}}"), &l.before.to_string())
                .replace(&format!("{{{k}_after}}"), &l.after.to_string());
        }
    }
    s = s
        .replace("{overhead_paid}", &overhead.to_string())
        .replace("{years}", &years.to_string());
    for (i, l) in lines.iter().skip(3).enumerate() {
        s = s
            .replace(&format!("{{event_{}_before}}", i + 1), &l.before.to_string())
            .replace(&format!("{{event_{}_after}}", i + 1), &l.after.to_string());
    }
    s
}

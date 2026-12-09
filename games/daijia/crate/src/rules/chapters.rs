//! 五章历史线 + 自由经营。章的定义（时间窗、目标、开放清单、旁白）在配置 `chapters.list` 里，
//! 这里只做查表和开关判定。章的推进由日期驱动（`State.date`），目标只在章末复盘时评级。

use crate::config::{cfg, Cmp};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::types::{ChapterStat, State};

/// 第 `ch` 章（0 基）窗口第一天的城市日期序号。
pub fn window_start(ch: usize) -> u32 {
    let f = &cfg().chapters.list[ch].from;
    city::calendar::ordinal(f.y, f.m, f.d).expect("validate 保证 chapters 日期合法")
}

/// 第 `ch` 章（0 基）窗口最后一天（含）的城市日期序号。
pub fn window_end(ch: usize) -> u32 {
    let t = &cfg().chapters.list[ch].to;
    city::calendar::ordinal(t.y, t.m, t.d).expect("validate 保证 chapters 日期合法")
}

/// 某个运营手段 / 装备从第几章开放（1 基；不在任何章里的返回 list.len()+1，即永远不开）。
pub fn unlock_chapter(kind: &str, key: &str) -> u32 {
    let list = &cfg().chapters.list;
    list.iter()
        .position(|c| match kind {
            "ops" => c.ops.iter().any(|o| o == key),
            "ups" => c.ups.iter().any(|o| o == key),
            _ => false,
        })
        .map_or(list.len() as u32 + 1, |i| i as u32 + 1)
}

/// 一个运营手段在当前章（0 基 ch）是否已解锁；自由经营（ch == list.len()）全部开放。
pub fn op_open_at_ch(ch: u32, key: &str) -> bool {
    ch as usize >= cfg().chapters.list.len() || ch + 1 >= unlock_chapter("ops", key)
}

/// 一个装备在当前章（0 基 ch）是否已解锁；自由经营全部开放。
pub fn up_open_at_ch(ch: u32, key: &str) -> bool {
    ch as usize >= cfg().chapters.list.len() || ch + 1 >= unlock_chapter("ups", key)
}

/// 晨间卡是否该推荐这个运营手段：开放它的那一章已经打了 suggest_after 晚；更早的章开放的，直接推荐。
pub fn suggest_ready(st: &State, op: &str) -> bool {
    let uc = unlock_chapter("ops", op) as usize;
    let cur = st.ch as usize + 1;
    if uc < cur {
        return true;
    }
    let after = cfg().chapters.list.get(uc - 1).map_or(0, |c| c.suggest_after);
    st.stat.nights >= after
}

/// 一条复盘目标的评级结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GoalResult {
    pub metric: String,
    pub value: f64,
    pub met: bool,
}

/// 章末复盘（复盘卡的数据）：每个目标是否达成，加整章累计的指标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Review {
    pub ch: u32,
    pub nights: u32,
    pub goals: Vec<GoalResult>,
    pub metrics: BTreeMap<String, f64>,
}

/// 章末复盘：每个目标是否达成（整章累计的指标 vs 配置的门槛）。只评级，不挡路。
pub fn review(st: &State) -> Review {
    let metrics = chapter_metrics_for_state(st);
    let def = &cfg().chapters.list[st.ch as usize];
    let goals = def
        .goals
        .iter()
        .map(|g| {
            let value = metrics.get(&g.metric).copied().unwrap_or(0.0);
            let met = match g.cmp {
                Cmp::Lt => value < g.v,
                Cmp::Gt => value > g.v,
            };
            GoalResult { metric: g.metric.clone(), value, met }
        })
        .collect();
    Review { ch: st.ch, nights: st.stat.nights, goals, metrics }
}

/// 复盘卡指标（键与前端 tables.ts / morning.ts 一致）。
pub fn chapter_metrics(stat: &ChapterStat) -> BTreeMap<String, f64> {
    let mut m = BTreeMap::new();
    m.insert("nights".into(), stat.nights as f64);
    m.insert(
        "lostRate".into(),
        if stat.orders > 0 {
            stat.lost as f64 / stat.orders as f64
        } else {
            0.0
        },
    );
    m.insert(
        "cac".into(),
        if stat.new_users > 0 {
            stat.acq_spend as f64 / stat.new_users as f64
        } else {
            0.0
        },
    );
    m.insert(
        "keep".into(),
        if stat.nights > 0 {
            stat.keep_sum / stat.nights as f64
        } else {
            0.0
        },
    );
    m.insert(
        "pickup".into(),
        if stat.wait_n > 0 {
            stat.wait_sum / stat.wait_n as f64
        } else {
            0.0
        },
    );
    m.insert(
        "idleRide".into(),
        if stat.work_t > 0.0 {
            stat.bike_t / stat.work_t
        } else {
            0.0
        },
    );
    m.insert(
        "marginPerOrder".into(),
        if stat.done_total > 0 {
            stat.margin_sum as f64 / stat.done_total as f64
        } else {
            0.0
        },
    );
    let burn = if stat.nights > 0 && stat.margin_sum < 0 {
        (-stat.margin_sum as f64 / stat.nights as f64).max(1.0)
    } else {
        120.0
    };
    m.insert("cashRunway".into(), (stat.cash_last.max(0) as f64) / burn);
    m.insert("rating".into(), stat.rating_last);
    m.insert(
        "ownShare".into(),
        if stat.total_channel_orders > 0 {
            stat.own_orders as f64 / stat.total_channel_orders as f64
        } else {
            1.0
        },
    );
    m.insert(
        "driverPay".into(),
        if stat.driver_shifts > 0 {
            stat.driver_pay_sum as f64 / stat.driver_shifts as f64
        } else {
            0.0
        },
    );
    m.insert(
        "quitRate".into(),
        if stat.driver_shifts > 0 {
            stat.driver_quits as f64 / stat.driver_shifts as f64
        } else {
            0.0
        },
    );
    // 人力与系统成本（DS-288）：人工占收入、每单系统费。
    m.insert(
        "laborShare".into(),
        if stat.company_sum > 0 {
            stat.labor_sum as f64 / stat.company_sum as f64
        } else {
            0.0
        },
    );
    m.insert(
        "sysFeePerOrder".into(),
        if stat.done_total > 0 {
            stat.system_sum as f64 / stat.done_total as f64
        } else {
            0.0
        },
    );
    // 历史线新增三项（任务 3）：被挖走的司机、公司自掏的事故赔款、晚报提及。
    m.insert("poached".into(), f64::from(stat.poached));
    m.insert("accidentPaid".into(), stat.accident_paid as f64);
    m.insert("paperMentions".into(), f64::from(stat.paper_mentions));
    // 万象坏账（任务 19）：账期到期收不回、按约核销的部分。
    m.insert("badDebt".into(), stat.bad_debt as f64);
    m
}

/// 结合当前现金、近期每晚开销、未回款应收账款和未来回款节奏估算「现金能撑几晚」（DS-181）。
pub fn cash_runway(state: &State) -> f64 {
    if state.cash <= 0 {
        return 0.0;
    }
    let stat = &state.stat;
    // 日烧钱要算上网状固定开销（DS-286）：司管 + 客服工资，以及按昨晚单量估的系统服务费。
    // margin_sum 是历史净赚口径，可能为正是负；这三项单独加上，保证「现金能撑几晚」不会漏。
    let staff_extra = {
        let s = &cfg().staff;
        f64::from(state.staff.managers) * s.manager_wage as f64
            + f64::from(state.staff.cs) * s.cs_wage as f64
    };
    let system_extra = state.orders_30.last().map_or(0.0, |&done| {
        let total: u32 = state.orders_30.iter().sum();
        crate::rules::system::night_fee(done, state.up.heat, total)
    });
    let extra_burn = staff_extra + system_extra;
    let base_burn = if stat.nights > 0 && stat.margin_sum < 0 {
        ((-stat.margin_sum as f64 / stat.nights as f64).max(cfg().economy.runway_min_burn)) + extra_burn
    } else {
        cfg().economy.runway_min_burn + extra_burn
    };
    let mut c = state.cash as f64;
    let mut nights = 0.0;
    let mut remaining_ar: i64 = state.total_receivable();
    let ar_days = cfg().economy.receivable_days as f64;
    for k in 1..=cfg().economy.runway_horizon_nights {
        if remaining_ar <= 0 {
            return nights + c / base_burn;
        }
        let eff_burn = base_burn + (remaining_ar as f64) / ar_days;
        if c < eff_burn {
            return nights + c / eff_burn;
        }
        c -= eff_burn;
        nights += 1.0;
        let check_day = state.day + k;
        let collected: i64 = state
            .receivables
            .iter()
            .filter(|r| r.due_day > state.day + k - 1 && r.due_day <= check_day)
            .map(|r| r.amount)
            .sum();
        if collected > 0 {
            c += collected as f64;
            remaining_ar = (remaining_ar - collected).max(0);
        }
    }
    nights
}

/// 「现金能撑几晚」低于预警线时返回 true（DS-181）。
pub fn cash_runway_warning(state: &State) -> bool {
    cash_runway(state) < cfg().economy.cash_runway_warn_nights
}

/// 带完整 State（含应收账款与未来回款）的复盘指标（DS-181）。
pub fn chapter_metrics_for_state(state: &State) -> BTreeMap<String, f64> {
    let mut m = chapter_metrics(&state.stat);
    m.insert("cashRunway".into(), cash_runway(state));
    m
}



/// 一个复盘指标。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MetricDef {
    pub n: &'static str,
    pub d: &'static str,
}

/// 复盘指标表（前 5 项与原型 METRIC 一致，后 6 项为第 4–7 章新增，末尾 4 项是人力与系统成本，
/// 末 3 项是历史线新增）。poached / accidentPaid / paperMentions 的数值在任务 3 接上 ChapterStat。
pub const METRIC: [(&str, MetricDef); 19] = [
    ("lostRate", MetricDef { n: "丢单率", d: "每 100 个想叫你家代驾的客人里，有几个没等到司机就走了。" }),
    ("cac", MetricDef { n: "获客成本", d: "拉新花的钱 ÷ 新增的用户。每多一个新客人，你花了这么多。" }),
    ("keep", MetricDef { n: "老客留存", d: "今晚的老客人里，明晚还认你家的比例。" }),
    ("pickup", MetricDef { n: "平均接驾时间", d: "从客人下单到司机赶到，平均要多久。" }),
    ("idleRide", MetricDef { n: "空跑占比", d: "司机上工的时间里，有多少花在骑车赶路和回城上，没在挣钱。" }),
    ("marginPerOrder", MetricDef { n: "每单毛利", d: "本章公司净赚 ÷ 完成单数。每接一单，扣除全部开销后真正落袋多少钱。" }),
    ("cashRunway", MetricDef { n: "现金能撑几晚", d: "结合当前现金、近期每晚开销、未回款应收账款和未来 30 晚回款节奏估算；低于 7 晚会提前预警。" }),
    ("rating", MetricDef { n: "口碑", d: "这一章结束时，乘客对车队的综合评分。" }),
    ("ownShare", MetricDef { n: "自有渠道占比", d: "不靠万象出行等外部入口，来自老客、地推和签约商户的订单比例。" }),
    ("driverPay", MetricDef { n: "司机每晚到手", d: "平均每位司机每晚实得收入。挣得太少人心就散。" }),
    ("quitRate", MetricDef { n: "司机离职率", d: "这一章里离职的司机占上工总人次的百分比。" }),
    ("managerCoverage", MetricDef { n: "管理覆盖率", d: "车队里被司管覆盖的比例（每名司管能覆盖几人见 staff.manager_span）。覆盖率外的司机不会自动去歇，累了爱出事、爱离职。" }),
    ("caseBacklog", MetricDef { n: "客服积压", d: "还没办完的投诉和理赔件数。办不完每晚伤口碑，压够几天（staff.escalate_nights）还会升级。老板每晚能顺手办几件见 staff.boss_cases，多出来的要雇客服。" }),
    ("laborShare", MetricDef { n: "人工占收入", d: "司管 + 客服的工资 ÷ 公司从订单拿到的抽成，这一章累计。太高说明人养多了，太低说明人不够、口碑要吃亏。" }),
    ("sysFeePerOrder", MetricDef { n: "每单系统费", d: "这一章的系统服务费 ÷ 完成单数。按近 30 晚完成单量分档，单量上去单价就跳档。" }),
    ("poached", MetricDef { n: "被挖走的司机", d: "这一章里被大平台挖走的司机人数。" }),
    ("accidentPaid", MetricDef { n: "事故赔付", d: "这一章里公司自己掏的事故赔款，保险先赔的部分不算。" }),
    ("paperMentions", MetricDef { n: "晚报提到次数", d: "这一章里江城晚报提到夜鹰代驾的次数。" }),
    ("badDebt", MetricDef { n: "坏账", d: "这一章里平台佣金到账时按约核销的应收账款（万象账期 30 晚、百之三）。" }),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// 现金能撑几晚要算上司管工资、客服工资和按昨晚单量估的系统费（DS-286）。
    #[test]
    fn cash_runway_counts_labor_and_system_costs() {
        let mut s = crate::types::new_state();
        let base = cash_runway(&s);
        s.staff.managers = 2;
        let with_mgr = cash_runway(&s);
        assert!(with_mgr < base, "司管工资 {with_mgr} 应小于 {base}");
        s.staff.cs = 3;
        let with_cs = cash_runway(&s);
        assert!(with_cs < with_mgr, "客服工资 {with_cs} 应小于 {with_mgr}");
        s.orders_30.clear();
        s.orders_30.push(500); // 按昨晚 500 单、基础档 0.6 → 每晚估 ¥300
        let with_sys = cash_runway(&s);
        assert!(with_sys < with_cs, "系统费 {with_sys} 应小于 {with_cs}");
        let burn = cfg().economy.runway_min_burn
            + 2.0 * cfg().staff.manager_wage as f64
            + 3.0 * cfg().staff.cs_wage as f64
            + 500.0 * cfg().system.fee_tiers[0][1];
        assert!((with_sys - s.cash as f64 / burn).abs() < 1e-6, "runway = cash / burn");
    }

    /// 看板两项成本指标（DS-288）：人工占收入按本章累计算，每单系统费按完成单数摊。
    #[test]
    fn labor_share_and_system_fee_per_order_are_chapter_cumulative() {
        let mut s = crate::types::new_state();
        s.stat.labor_sum = 0;
        s.stat.system_sum = 0;
        s.stat.company_sum = 0;
        let m = chapter_metrics(&s.stat);
        assert_eq!(m["laborShare"], 0.0, "没收入时人工占比按 0 算，不除零");
        assert_eq!(m["sysFeePerOrder"], 0.0, "没完单时每单系统费按 0 算，不除零");

        s.stat.labor_sum = 1_200;
        s.stat.system_sum = 360;
        s.stat.company_sum = 4_000;
        s.stat.done_total = 120;
        let m = chapter_metrics(&s.stat);
        assert!((m["laborShare"] - 0.3).abs() < 1e-9, "1200 / 4000 = 30%");
        assert!((m["sysFeePerOrder"] - 3.0).abs() < 1e-9, "360 / 120 = ¥3");
    }

    #[test]
    fn chapters_unlock_progressively() {
        // 五章历史线的开放清单在配置 chapters.list 里（历史线任务 1）。
        assert_eq!(cfg().chapters.list.len(), 5);
        assert_eq!(unlock_chapter("ups", "dashcam"), 1);
        assert_eq!(unlock_chapter("ups", "heat"), 2);
        assert_eq!(unlock_chapter("ups", "station"), 2);
        assert_eq!(unlock_chapter("ups", "manager"), 2);
        assert_eq!(unlock_chapter("ops", "coupon"), 1);
        assert_eq!(unlock_chapter("ops", "partner_food"), 2);
        assert_eq!(unlock_chapter("ops", "enterprise"), 3);
        assert_eq!(unlock_chapter("ops", "surge"), 4);
        assert_eq!(unlock_chapter("ops", "member"), 5);
        assert_eq!(unlock_chapter("ops", "recall"), 5);
        assert_eq!(unlock_chapter("ops", "rush"), 5);
        assert_eq!(unlock_chapter("ops", "peak"), 5);
        assert_eq!(unlock_chapter("ops", "shuttle"), 5);
        // 「接入万象出行入口」被服务商合同取代（D7）：不在任何章里 → 永远不开（下面的 nope 同义）
        assert_eq!(unlock_chapter("ops", "nope"), 6);
        assert_eq!(unlock_chapter("nope", "coupon"), 6);
        // W7：按章解锁（ch=0 只开第 1 章的手段，进下一章解锁新手段）
        assert!(op_open_at_ch(0, "coupon") && !op_open_at_ch(0, "partner_food"));
        assert!(op_open_at_ch(1, "partner_food") && !op_open_at_ch(1, "enterprise"));
        assert!(op_open_at_ch(4, "shuttle") && !op_open_at_ch(3, "shuttle"));
        assert!(up_open_at_ch(0, "dashcam") && !up_open_at_ch(0, "heat"));
        assert!(up_open_at_ch(1, "heat") && up_open_at_ch(1, "manager"));
        assert!(up_open_at_ch(2, "manager"));
    }

    #[test]
    fn suggest_ready_follows_the_chapter_pace() {
        let mut st = crate::types::new_state();
        // 第 1 章开放的手段 suggest_after = 0：开局就推荐
        assert!(suggest_ready(&st, "coupon"));
        // 第 2 章开放的 partner_food（suggest_after = 5）：本章 stat.nights 没到就不推荐
        st.ch = 1;
        st.stat.nights = 4;
        assert!(!suggest_ready(&st, "partner_food"));
        st.stat.nights = 5;
        assert!(suggest_ready(&st, "partner_food"));
        // 更早的章开放的：进第 2 章后直接推荐
        st.stat.nights = 0;
        assert!(suggest_ready(&st, "coupon"));
        // 自由经营全部推荐
        st.ch = 5;
        assert!(suggest_ready(&st, "coupon") && suggest_ready(&st, "shuttle"));
    }
}

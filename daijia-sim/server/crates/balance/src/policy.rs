//! 带参数的白天经营机器人（规格 §4.1）。
//! 默认打法照搬 sim_balance 长局的 Default 机器人；体检要用到的决策做成字段。

use std::collections::BTreeMap;

use serde_json::Value;
use daijia::config::cfg;
use daijia::rules::equipment::{up_cost, UPS};
use daijia::types::{InsPlan, MorningCard, State};
use daijia::{apply_command, Command};

/// 运营手段的目标状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    pub take: Option<u32>,
    pub fare_plan: Option<u32>,
    pub fleet_extra: usize,
    pub deposit: Option<bool>,
    pub train_to: f64,
    pub dashcam: bool,
    pub ops: BTreeMap<String, Toggle>,
    pub insurance: bool,
    pub no_remote: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            take: None,
            fare_plan: None,
            fleet_extra: 0,
            deposit: None,
            train_to: 4.8,
            dashcam: true,
            ops: BTreeMap::new(),
            insurance: true,
            no_remote: false,
        }
    }
}

/// 机器人一天里的记账：招人、培训扣掉的现金，以及被设过的决策执行失败的原因。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DayLog {
    pub hire_spend: i64,
    pub train_spend: i64,
    pub lever_errors: Vec<String>,
}

/// 默认机器人花钱时留的现金安全垫（同 sim_balance 长局）。
const CUSHION: i64 = 1500;
/// 各章车队目标人数（同 sim_balance 长局，LONG_FLEET 默认 14）。
const FLEET_TARGET: [usize; 4] = [8, 10, 12, 14];

fn op_on(st: &State, key: &str) -> bool {
    st.ops.get(key).copied().unwrap_or(false)
}

impl Policy {
    /// 按字段名改一个决策（体检清单 lever 表里的一项）。
    pub fn set(&mut self, field: &str, v: &Value) -> Result<(), String> {
        let int = || v.as_u64().map(|x| x as u32).ok_or_else(|| format!("{field} 要整数，拿到 {v}"));
        let boolean = || v.as_bool().ok_or_else(|| format!("{field} 要 true / false，拿到 {v}"));
        match field {
            "take" => self.take = Some(int()?),
            "fare_plan" => self.fare_plan = Some(int()?),
            "fleet_extra" => self.fleet_extra = int()? as usize,
            "deposit" => self.deposit = Some(boolean()?),
            "train_to" => self.train_to = v.as_f64().ok_or_else(|| format!("train_to 要数字，拿到 {v}"))?,
            "dashcam" => self.dashcam = boolean()?,
            "insurance" => self.insurance = boolean()?,
            "no_remote" => self.no_remote = boolean()?,
            _ => {
                let Some(key) = field.strip_prefix("op:") else {
                    return Err(format!("Policy 没有字段 {field}"));
                };
                if !daijia::rules::ops::OPS.iter().any(|(k, _)| *k == key) {
                    return Err(format!("没有运营手段 {key}"));
                }
                let t = match v.as_str() {
                    Some("on") => Toggle::On,
                    Some("off") => Toggle::Off,
                    _ => return Err(format!("{field} 要 \"on\" / \"off\"，拿到 {v}")),
                };
                self.ops.insert(key.to_string(), t);
            }
        }
        Ok(())
    }

    /// 被设过的决策：命令失败要记原因。
    fn lever(&self, st: &mut State, cmd: Command, log: &mut DayLog) {
        if let Err(e) = apply_command(st, &cmd) {
            log.lever_errors.push(format!("{cmd:?} → {e:?}"));
        }
    }

    /// 晨间卡、章节确认、BUFF（同 sim_balance 长局 Default 机器人）；
    /// ops 里设过的手段，对应的卡按目标同意或拒绝。
    fn mornings(&self, st: &mut State) {
        for _ in 0..20 {
            if st.ch_done {
                let _ = apply_command(st, &Command::ReviewAck);
                continue;
            }
            if st.buff_offer.is_some() {
                let _ = apply_command(st, &Command::PickBuff { i: 0 });
                continue;
            }
            if st.ch_seen <= st.ch {
                let _ = apply_command(st, &Command::AckChapter);
                continue;
            }
            let Some(card) = st.morning_q.first() else { break };
            let choice = match card {
                MorningCard::PriceWar { .. } => {
                    if (op_on(st, "member") || op_on(st, "recall")) && st.cash > 2000 {
                        2
                    } else {
                        1
                    }
                }
                MorningCard::PoachWave { .. } | MorningCard::PlatformWar { .. } => 1,
                MorningCard::Pool { i } => {
                    let op = daijia::rules::cards::CARDS[*i as usize].op;
                    match op.and_then(|k| self.ops.get(k)) {
                        Some(Toggle::Off) => 1,
                        _ => 0,
                    }
                }
                _ => 0,
            };
            let _ = apply_command(st, &Command::PickCard { choice });
        }
    }

    /// 白天经营一整天。`last_fares` 是昨晚各商圈车费（`NightResult::slot_fares`），第一天传空。
    pub fn day(&self, st: &mut State, last_fares: &[i64], log: &mut DayLog) {
        self.mornings(st);

        if last_fares.len() == 12 {
            let mut slots: Vec<u32> = (0..12u32).collect();
            slots.sort_by_key(|&i| std::cmp::Reverse(last_fares[i as usize]));
            let _ = apply_command(st, &Command::SetFocus { slots: slots[..2].to_vec() });
        }
        let _ = apply_command(st, &Command::RecommendEbike { force: false });
        if st.lawsuits.iter().any(|l| l.strategy.is_none()) {
            let _ = apply_command(st, &Command::Lawsuit { choice: 1 });
        }

        // 默认的运营手段打法
        if st.cash < 35_000 && op_on(st, "referral") {
            let _ = apply_command(st, &Command::ToggleOp { key: "referral".into() });
        }
        if st.ch >= 1 {
            for op in ["partner_food", "partner_night"] {
                if !op_on(st, op) {
                    let _ = apply_command(st, &Command::ToggleOp { key: op.into() });
                }
            }
            let _ = apply_command(st, &Command::SetPartnerRebate { i: 1, partner: None });
        }
        if st.ch >= 3 {
            for op in ["member", "recall"] {
                if !op_on(st, op) {
                    let _ = apply_command(st, &Command::ToggleOp { key: op.into() });
                }
            }
        }
        // 设过的运营手段：拨到目标
        for (key, t) in &self.ops {
            if op_on(st, key) != (*t == Toggle::On) {
                self.lever(st, Command::ToggleOp { key: key.clone() }, log);
            }
        }

        // 价格方案、抽成
        let rt = &cfg().retention;
        let fleet_h = daijia::rules::retention::fleet_hourly(st);
        let strained = fleet_h < rt.expect_hourly || daijia::rules::retention::at_risk(st) >= 2;
        match self.fare_plan {
            Some(i) => self.lever(st, Command::SetFarePlan { i }, log),
            None if st.ch >= 2 => {
                let _ = apply_command(st, &Command::SetFarePlan { i: 2 });
            }
            None => {}
        }
        match self.take {
            Some(i) => self.lever(st, Command::SetTake { i }, log),
            None if st.ch >= 2 => {
                let _ = apply_command(st, &Command::SetTake { i: if strained { 2 } else { 3 } });
            }
            None => {}
        }

        // 保险（历史线任务 18：InsPlan 按单/包月二选一，机器人只用按单这一档）
        let target = if self.insurance { InsPlan::PerOrder } else { InsPlan::None };
        if st.ins_plan != target {
            self.lever(st, Command::SetInsurance { plan: target }, log);
        }

        // 招人：默认目标人数看「饿单」信号；fleet_extra 多招的人不看
        let deposit = self.deposit.unwrap_or(st.ch >= 2);
        let base = FLEET_TARGET[(st.ch as usize).min(3)];
        let starving = fleet_h < rt.expect_hourly * 0.9;
        let n = st.drivers.len();
        let want = (n < base && !starving) || (self.fleet_extra > 0 && n < base + self.fleet_extra);
        if want && st.cash > CUSHION + cfg().economy.senior_hire_cost {
            let senior = st.ch >= 2 && st.cash > 3500;
            let cash0 = st.cash;
            if apply_command(st, &Command::Hire { senior, deposit, training: st.ch >= 2 }).is_ok() {
                log.hire_spend += cash0 - st.cash;
            }
        }

        // 偏远单（放在招人之后，让当天新招司机也能同步状态）
        let ids: Vec<u32> = st.drivers.iter().filter(|d| d.no_remote != self.no_remote).map(|d| d.id).collect();
        for driver in ids {
            self.lever(st, Command::SetDriverNoRemote { driver, on: self.no_remote }, log);
        }

        // 装备：按价格从低到高；dashcam 看字段
        if st.drivers.len() >= 5 {
            let mut ups: Vec<(&str, i64)> = UPS.iter().map(|(k, _)| (*k, up_cost(k).expect("装备价格"))).collect();
            ups.sort_by_key(|&(_, c)| c);
            for (key, cost) in ups {
                if key == "dashcam" && !self.dashcam {
                    continue;
                }
                if st.cash - cost > CUSHION {
                    let _ = apply_command(st, &Command::BuyUpgrade { key: key.into() });
                }
            }
        }

        // 培训
        if st.ch >= 2 {
            let ids: Vec<u32> = st.drivers.iter().filter(|d| d.stars < self.train_to).map(|d| d.id).collect();
            for driver in ids {
                if st.cash - 300 > CUSHION {
                    let cash0 = st.cash;
                    if apply_command(st, &Command::Train { driver }).is_ok() {
                        log.train_spend += cash0 - st.cash;
                    }
                }
            }
        }

        staff_step(st);
    }
}

/// 司管、客服（同 sim_balance 的 staff_step，安全垫用 CUSHION）。
fn staff_step(st: &mut State) {
    let s = &cfg().staff;
    let trained = !st.drivers.is_empty() && st.drivers.iter().all(|d| d.stars >= 4.8);
    if st.staff.manager_post
        && st.drivers.len() > st.manager_cover()
        && st.cash - s.manager_hire_cost > CUSHION + 1_500
        && (trained || st.cash > 12_000)
    {
        let _ = apply_command(st, &Command::HireManager);
    }
    let avg = if st.case_history.is_empty() {
        0.0
    } else {
        st.case_history.iter().map(|&v| f64::from(v)).sum::<f64>() / st.case_history.len() as f64
    };
    let cap = f64::from(s.boss_cases + st.staff.cs * s.cs_cases);
    if st.ch >= 1 && avg >= cap && st.cash - s.cs_hire_cost > CUSHION + 1_000 {
        let _ = apply_command(st, &Command::SetCs { n: st.staff.cs + 1 });
    } else if st.staff.cs > 0 && avg < cap * 0.5 {
        let _ = apply_command(st, &Command::SetCs { n: st.staff.cs - 1 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fresh() -> State {
        let mut st: State = serde_json::from_str(&daijia::json::new_state_json()).expect("new_state");
        let _ = apply_command(&mut st, &Command::AckChapter);
        let _ = apply_command(&mut st, &Command::PickCard { choice: 1 });
        st
    }

    #[test]
    fn set_认识的字段() {
        let mut p = Policy::default();
        p.set("take", &json!(3)).unwrap();
        p.set("fare_plan", &json!(0)).unwrap();
        p.set("fleet_extra", &json!(6)).unwrap();
        p.set("deposit", &json!(true)).unwrap();
        p.set("train_to", &json!(4.0)).unwrap();
        p.set("dashcam", &json!(false)).unwrap();
        p.set("insurance", &json!(false)).unwrap();
        p.set("no_remote", &json!(true)).unwrap();
        p.set("op:surge", &json!("on")).unwrap();
        p.set("op:coupon", &json!("off")).unwrap();
        assert_eq!(p.take, Some(3));
        assert_eq!(p.fleet_extra, 6);
        assert_eq!(p.ops.get("surge"), Some(&Toggle::On));
        assert_eq!(p.ops.get("coupon"), Some(&Toggle::Off));
    }

    #[test]
    fn set_拒绝未知字段和错值() {
        let mut p = Policy::default();
        assert!(p.set("nope", &json!(1)).is_err());
        assert!(p.set("take", &json!("x")).is_err());
        assert!(p.set("op:不存在", &json!("on")).is_err());
        assert!(p.set("op:surge", &json!("maybe")).is_err());
    }

    #[test]
    fn 保险和偏远单拨到目标状态() {
        let mut st = fresh();
        let p = Policy { insurance: false, no_remote: true, ..Policy::default() };
        let mut log = DayLog::default();
        p.day(&mut st, &[], &mut log);
        assert_eq!(st.ins_plan, InsPlan::None);
        assert!(st.drivers.iter().all(|d| d.no_remote));
    }

    #[test]
    fn 运营手段拨到目标状态() {
        let mut st = fresh();
        let mut p = Policy::default();
        p.ops.insert("coupon".into(), Toggle::On);
        let mut log = DayLog::default();
        p.day(&mut st, &[], &mut log);
        // coupon 第 0 章就能开（CARDS 里 min_ch = 0）
        assert_eq!(st.ops.get("coupon").copied(), Some(true), "错误：{:?}", log.lever_errors);
    }

    #[test]
    fn 招人记账() {
        let mut st = fresh();
        st.cash = 100_000;
        let before = st.drivers.len();
        let mut log = DayLog::default();
        // 开局还没有时薪记录，默认目标会被「饿单」信号挡住；fleet_extra 多招的人不看这个信号
        let p = Policy { fleet_extra: 6, ..Policy::default() };
        p.day(&mut st, &[], &mut log);
        assert!(st.drivers.len() > before);
        assert!(log.hire_spend > 0);
    }
}

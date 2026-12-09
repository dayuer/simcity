//! 观察窗口内的指标累加（规格 §4.2）。指标都来自 sim 已有的 NightSummary 字段。

use crate::policy::DayLog;
use daijia::types::NightSummary;

/// 体检清单里能用的指标名。
pub const METRICS: [&str; 17] = [
    "done",
    "lost",
    "gross_per_order",
    "company_per_order",
    "quits",
    "users_new",
    "users_gone",
    "keep",
    "complaints",
    "accident_paid",
    "ins",
    "ops_cost",
    "starved",
    "stranded",
    "hire_spend",
    "train_spend",
    "net",
];

pub fn is_metric(key: &str) -> bool {
    METRICS.contains(&key)
}

/// 一个种子、一组（A 或 B）在窗口内的累计值。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    pub nights: u32,
    pub done: i64,
    pub lost: i64,
    pub gross: i64,
    pub company: i64,
    pub quits: i64,
    pub users_new: i64,
    pub users_gone: i64,
    pub keep_sum: f64,
    pub complaints: i64,
    pub accident_paid: i64,
    pub ins: i64,
    pub ops_cost: i64,
    pub starved: i64,
    pub stranded: i64,
    pub hire_spend: i64,
    pub train_spend: i64,
    pub net: i64,
}

impl Window {
    pub fn add_night(&mut self, s: &NightSummary) {
        self.nights += 1;
        self.done += i64::from(s.done);
        self.lost += i64::from(s.lost);
        self.gross += s.gross;
        self.company += s.company;
        self.quits += s.quits.len() as i64;
        self.users_new += s.users_new;
        self.users_gone += s.users_gone;
        self.keep_sum += s.keep;
        self.complaints += i64::from(s.complaints);
        self.accident_paid += s.accident_paid;
        self.ins += s.ins;
        self.ops_cost += s.ops_cost;
        self.starved += i64::from(s.starved);
        self.stranded += i64::from(s.stranded_off) + i64::from(s.stranded_refuse);
        self.net += s.net;
    }

    pub fn add_day(&mut self, log: &DayLog) {
        self.hire_spend += log.hire_spend;
        self.train_spend += log.train_spend;
    }

    /// 指标值；比值类指标分母为 0、或者一晚都没跑时返回 None。
    pub fn value(&self, key: &str) -> Option<f64> {
        let per_order = |x: i64| (self.done > 0).then(|| x as f64 / self.done as f64);
        Some(match key {
            "done" => self.done as f64,
            "lost" => self.lost as f64,
            "gross_per_order" => return per_order(self.gross),
            "company_per_order" => return per_order(self.company),
            "quits" => self.quits as f64,
            "users_new" => self.users_new as f64,
            "users_gone" => self.users_gone as f64,
            "keep" => return (self.nights > 0).then(|| self.keep_sum / f64::from(self.nights)),
            "complaints" => self.complaints as f64,
            "accident_paid" => self.accident_paid as f64,
            "ins" => self.ins as f64,
            "ops_cost" => self.ops_cost as f64,
            "starved" => self.starved as f64,
            "stranded" => self.stranded as f64,
            "hire_spend" => self.hire_spend as f64,
            "train_spend" => self.train_spend as f64,
            "net" => self.net as f64,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(done: u32, gross: i64, company: i64, keep: f64) -> NightSummary {
        let mut st: daijia::types::State =
            serde_json::from_str(&daijia::json::new_state_json()).expect("new_state");
        st.cash = 100_000;
        let ctx = daijia::types::NightCtx { owned_slots: Vec::new(), fare_bonus_pct: 0 };
        let mut s = daijia::night::run_night(&st, &ctx, 1, &[]).summary;
        s.done = done;
        s.gross = gross;
        s.company = company;
        s.keep = keep;
        s.quits = vec!["a".into(), "b".into()];
        s
    }

    #[test]
    fn 每个指标名都能取值() {
        let mut w = Window::default();
        w.add_night(&summary(10, 1000, 150, 0.9));
        w.add_day(&DayLog { hire_spend: 600, train_spend: 300, lever_errors: vec![] });
        for k in METRICS {
            assert!(w.value(k).is_some(), "{k} 取不到值");
        }
        assert!(w.value("不存在").is_none());
    }

    #[test]
    fn 比值按窗口总和算() {
        let mut w = Window::default();
        w.add_night(&summary(10, 1000, 100, 0.8));
        w.add_night(&summary(30, 2000, 500, 0.6));
        assert_eq!(w.value("gross_per_order"), Some(3000.0 / 40.0));
        assert_eq!(w.value("company_per_order"), Some(600.0 / 40.0));
        assert!((w.value("keep").unwrap() - 0.7).abs() < 1e-9);
        assert_eq!(w.value("quits"), Some(4.0));
    }

    #[test]
    fn 没有完成单时比值取不到() {
        let mut w = Window::default();
        w.add_night(&summary(0, 0, 0, 0.5));
        assert_eq!(w.value("gross_per_order"), None);
        assert_eq!(w.value("company_per_order"), None);
        assert_eq!(w.value("done"), Some(0.0));
    }
}

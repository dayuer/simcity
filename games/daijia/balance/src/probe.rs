//! 体检清单、配对运行和整条判定（规格 §5、§7）。

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde_json::Value;
use daijia::night::run_night;
use daijia::types::{NightCtx, NightSummary, State};
use daijia::{apply_command, Command};

use crate::metrics::{is_metric, Window};
use crate::policy::{DayLog, Policy};
use crate::stats::{diff_stat, probe_verdict, DiffStat, Dir, ProbeVerdict, Role};

/// 仓库里的体检清单。
pub const PROBES_JSONC: &str = include_str!("../probes.jsonc");

fn default_seeds() -> u32 {
    200
}

#[derive(Debug, Clone, Deserialize)]
pub struct Lever {
    pub a: BTreeMap<String, Value>,
    pub b: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Expect {
    pub metric: String,
    pub dir: Dir,
    pub role: Role,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Probe {
    pub id: String,
    pub title: String,
    pub source: String,
    pub lever: Lever,
    pub from_night: u32,
    pub window: u32,
    pub expect: Vec<Expect>,
    #[serde(default = "default_seeds")]
    pub seeds: u32,
}

/// 读清单并校验（规格 §9 清单校验）。
pub fn load(jsonc: &str) -> Result<Vec<Probe>, String> {
    let probes: Vec<Probe> = serde_json::from_str(&daijia::config::strip_comments(jsonc))
        .map_err(|e| format!("体检清单 JSON 格式错误（第 {} 行第 {} 列）：{e}", e.line(), e.column()))?;
    let mut seen = std::collections::HashSet::new();
    for p in &probes {
        let at = |m: String| format!("体检 {}：{m}", p.id);
        if !seen.insert(p.id.clone()) {
            return Err(at("id 重复".into()));
        }
        if p.from_night < 2 {
            return Err(at("from_night 至少是 2".into()));
        }
        if p.window == 0 || p.seeds == 0 {
            return Err(at("window 和 seeds 必须大于 0".into()));
        }
        for vals in [&p.lever.a, &p.lever.b] {
            let mut pol = Policy::default();
            for (k, v) in vals {
                pol.set(k, v).map_err(at)?;
            }
        }
        for e in &p.expect {
            if !is_metric(&e.metric) {
                return Err(at(format!("没有指标 {}", e.metric)));
            }
        }
        if !p.expect.iter().any(|e| e.role == Role::Cost) {
            return Err(at("至少要有一个 role = cost 的指标".into()));
        }
    }
    Ok(probes)
}

/// 一个种子上两组的结果。
#[derive(Debug, Clone, PartialEq)]
pub struct SeedRun {
    pub a: Window,
    pub b: Window,
    /// 两组窗口内每晚结算和花费都一样：决策没生效。
    pub not_applied: bool,
    /// B 组里被设过的决策执行失败的原因。
    pub errors: Vec<String>,
}

/// 夜间种子（同 sim_balance 长局）。
pub fn night_seed(s: u32, d: u32) -> u32 {
    s.wrapping_mul(1000).wrapping_add(d)
}

pub fn policy_with(vals: &BTreeMap<String, Value>) -> Policy {
    let mut p = Policy::default();
    for (k, v) in vals {
        p.set(k, v).expect("清单已校验");
    }
    p
}

/// 跑一个种子：前缀用默认打法跑一次，复制给 A、B 两组。
pub fn run_seed(p: &Probe, s: u32, base: &State) -> SeedRun {
    let ctx = NightCtx { owned_slots: Vec::new(), fare_bonus_pct: 0 };
    let def = Policy::default();
    let mut st = base.clone();
    let _ = apply_command(&mut st, &Command::AckChapter);
    let _ = apply_command(&mut st, &Command::PickCard { choice: 1 }); // 开业：稳健 15%，同 sim_balance 长局
    let mut fares: Vec<i64> = Vec::new();
    for d in 1..p.from_night {
        if d > 1 {
            def.day(&mut st, &fares, &mut DayLog::default());
        }
        let r = run_night(&st, &ctx, night_seed(s, d), &[]);
        fares = r.slot_fares;
        st = r.state;
        if st.bankrupt {
            break;
        }
    }

    let arm = |vals: &BTreeMap<String, Value>| -> (Window, Vec<String>, Vec<NightSummary>) {
        let pol = policy_with(vals);
        let mut st = st.clone();
        let mut fares = fares.clone();
        let mut w = Window::default();
        let mut errs = Vec::new();
        let mut sums = Vec::new();
        for d in p.from_night..p.from_night + p.window {
            if st.bankrupt {
                break;
            }
            let mut log = DayLog::default();
            pol.day(&mut st, &fares, &mut log);
            w.add_day(&log);
            errs.extend(log.lever_errors);
            let r = run_night(&st, &ctx, night_seed(s, d), &[]);
            w.add_night(&r.summary);
            sums.push(r.summary);
            fares = r.slot_fares;
            st = r.state;
        }
        (w, errs, sums)
    };
    let (a, _, sa) = arm(&p.lever.a);
    let (b, errors, sb) = arm(&p.lever.b);
    let not_applied = sa == sb && a.hire_spend == b.hire_spend && a.train_spend == b.train_spend;
    SeedRun { a, b, not_applied, errors }
}

#[derive(Debug, Clone)]
pub struct MetricResult {
    pub metric: String,
    pub dir: Dir,
    pub role: Role,
    pub stat: DiffStat,
    /// A 组平均值（算相对变化用）。
    pub base_mean: f64,
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub id: String,
    pub title: String,
    pub source: String,
    pub verdict: ProbeVerdict,
    pub seeds: usize,
    pub not_applied: usize,
    /// B 组最常见的失败原因（最多 3 条，带次数）。
    pub top_errors: Vec<(String, usize)>,
    pub metrics: Vec<MetricResult>,
}

pub fn judge(p: &Probe, runs: &[SeedRun]) -> ProbeResult {
    let applied: Vec<&SeedRun> = runs.iter().filter(|r| !r.not_applied).collect();
    let not_applied = runs.len() - applied.len();
    let share = if runs.is_empty() { 1.0 } else { not_applied as f64 / runs.len() as f64 };

    let metrics: Vec<MetricResult> = p
        .expect
        .iter()
        .map(|e| {
            let pairs: Vec<(f64, f64)> = applied
                .iter()
                .filter_map(|r| Some((r.a.value(&e.metric)?, r.b.value(&e.metric)?)))
                .collect();
            let diffs: Vec<f64> = pairs.iter().map(|(a, b)| b - a).collect();
            let base_mean = if pairs.is_empty() {
                0.0
            } else {
                pairs.iter().map(|(a, _)| a).sum::<f64>() / pairs.len() as f64
            };
            MetricResult {
                metric: e.metric.clone(),
                dir: e.dir,
                role: e.role,
                stat: diff_stat(&diffs, e.dir),
                base_mean,
            }
        })
        .collect();

    let mut counts: HashMap<String, usize> = HashMap::new();
    for r in runs {
        for e in &r.errors {
            *counts.entry(e.clone()).or_default() += 1;
        }
    }
    let mut top_errors: Vec<(String, usize)> = counts.into_iter().collect();
    top_errors.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
    top_errors.truncate(3);

    let pairs: Vec<(Role, crate::stats::Verdict)> = metrics.iter().map(|m| (m.role, m.stat.verdict)).collect();
    ProbeResult {
        id: p.id.clone(),
        title: p.title.clone(),
        source: p.source.clone(),
        verdict: probe_verdict(&pairs, share),
        seeds: runs.len(),
        not_applied,
        top_errors,
        metrics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> State {
        serde_json::from_str(&daijia::json::new_state_json()).expect("new_state")
    }

    fn small(a: &str, b: &str) -> Probe {
        let text = format!(
            r#"[{{"id":"t","title":"t","source":"t","lever":{{"a":{a},"b":{b}}},
               "from_night":3,"window":3,"seeds":4,
               "expect":[{{"metric":"done","dir":"down","role":"cost"}}]}}]"#
        );
        load(&text).unwrap().remove(0)
    }

    #[test]
    fn 仓库清单能通过校验() {
        let ps = load(PROBES_JSONC).unwrap();
        assert!(!ps.is_empty());
    }

    #[test]
    fn 校验拒绝坏清单() {
        let bad = |s: &str| load(s).unwrap_err();
        let ok_tail = r#""from_night":3,"window":3,"expect":[{"metric":"done","dir":"up","role":"cost"}]"#;
        assert!(bad(&format!(r#"[{{"id":"x","title":"","source":"","lever":{{"a":{{"nope":1}},"b":{{}}}},{ok_tail}}}]"#)).contains("nope"));
        assert!(bad(r#"[{"id":"x","title":"","source":"","lever":{"a":{},"b":{}},"from_night":3,"window":3,"expect":[{"metric":"不存在","dir":"up","role":"cost"}]}]"#).contains("不存在"));
        assert!(bad(r#"[{"id":"x","title":"","source":"","lever":{"a":{},"b":{}},"from_night":3,"window":3,"expect":[{"metric":"done","dir":"up","role":"benefit"}]}]"#).contains("cost"));
        assert!(bad(r#"[{"id":"x","title":"","source":"","lever":{"a":{},"b":{}},"from_night":1,"window":3,"expect":[{"metric":"done","dir":"up","role":"cost"}]}]"#).contains("from_night"));
        let one = format!(r#"{{"id":"x","title":"","source":"","lever":{{"a":{{}},"b":{{}}}},{ok_tail}}}"#);
        assert!(bad(&format!("[{one},{one}]")).contains("重复"));
    }

    #[test]
    fn 同一种子跑两次结果一样() {
        let p = small(r#"{"take":1}"#, r#"{"take":3}"#);
        let b = base();
        assert_eq!(run_seed(&p, 7, &b), run_seed(&p, 7, &b));
    }

    #[test]
    fn 两组相同时全部记为未施加() {
        let p = small(r#"{"take":1}"#, r#"{"take":1}"#);
        let b = base();
        let runs: Vec<SeedRun> = (1..=p.seeds).map(|s| run_seed(&p, s, &b)).collect();
        assert!(runs.iter().all(|r| r.not_applied));
        assert_eq!(judge(&p, &runs).verdict, ProbeVerdict::NotApplied);
    }

    #[test]
    fn 窗口晚数正确() {
        let p = small(r#"{}"#, r#"{"insurance":false}"#);
        let r = run_seed(&p, 1, &base());
        assert_eq!(r.a.nights, 3);
        assert_eq!(r.b.nights, 3);
    }
}

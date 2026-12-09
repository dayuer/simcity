//! 终端输出和 Markdown 报告（规格 §8）。

use crate::probe::{MetricResult, ProbeResult};
use crate::stats::{Dir, Role};

/// 报告头部信息。
pub struct Header<'a> {
    pub config_hash: &'a str,
    pub sim_version: u32,
}

fn arrow(d: Dir) -> &'static str {
    match d {
        Dir::Up => "↑",
        Dir::Down => "↓",
    }
}

fn role(r: Role) -> &'static str {
    match r {
        Role::Benefit => "收益",
        Role::Cost => "代价",
    }
}

fn rel(m: &MetricResult) -> String {
    if m.base_mean == 0.0 {
        "—".into()
    } else {
        format!("{:+.1}%", m.stat.mean / m.base_mean.abs() * 100.0)
    }
}

/// 终端里每条体检一行。
pub fn line(r: &ProbeResult) -> String {
    let ms: Vec<String> = r
        .metrics
        .iter()
        .map(|m| {
            format!(
                "{}{}({}) {} 均值 {:+.2} [{:+.2}, {:+.2}] 一致 {:.0}% 相对 {}",
                m.metric,
                arrow(m.dir),
                role(m.role),
                m.stat.verdict.label(),
                m.stat.mean,
                m.stat.lo,
                m.stat.hi,
                m.stat.agree * 100.0,
                rel(m)
            )
        })
        .collect();
    let mut s = format!(
        "[{}] {} {}（未施加 {}/{}）：{}",
        r.verdict.label(),
        r.id,
        r.title,
        r.not_applied,
        r.seeds,
        ms.join("；")
    );
    if let Some((e, n)) = r.top_errors.first() {
        s.push_str(&format!("；失败最多：{e} × {n}"));
    }
    s
}

/// 整份 Markdown 报告。`results` 顺序任意，函数内部按判定排序。
pub fn markdown(h: &Header<'_>, results: &[ProbeResult]) -> String {
    let mut rs: Vec<&ProbeResult> = results.iter().collect();
    rs.sort_by(|a, b| a.verdict.cmp(&b.verdict).then_with(|| a.id.cmp(&b.id)));
    let mut out = String::new();
    out.push_str("# 因果体检报告\n\n");
    out.push_str("由 `cargo run --release -p balance --bin sim_probe` 生成，不要手改。\n\n");
    out.push_str(&format!("- 配置哈希：`{}`\n- SIM_VERSION {}\n\n", h.config_hash, h.sim_version));
    out.push_str("## 汇总\n\n| 判定 | 体检 | 未施加 |\n|---|---|---|\n");
    for r in &rs {
        out.push_str(&format!("| {} | [{}](#{}) {} | {}/{} |\n", r.verdict.label(), r.id, r.id, r.title, r.not_applied, r.seeds));
    }
    for r in &rs {
        out.push_str(&format!("\n## {}\n\n**{}**：{}。出处：{}。\n\n", r.id, r.verdict.label(), r.title, r.source));
        out.push_str("| 指标 | 角色 | 预期 | 判定 | 均值差 | 95% 区间 | 方向一致 | 相对变化 |\n|---|---|---|---|---|---|---|---|\n");
        for m in &r.metrics {
            out.push_str(&format!(
                "| `{}` | {} | {} | {} | {:+.2} | [{:+.2}, {:+.2}] | {:.0}% | {} |\n",
                m.metric,
                role(m.role),
                arrow(m.dir),
                m.stat.verdict.label(),
                m.stat.mean,
                m.stat.lo,
                m.stat.hi,
                m.stat.agree * 100.0,
                rel(m)
            ));
        }
        out.push_str(&format!("\n未施加：{}/{} 个种子。\n", r.not_applied, r.seeds));
        if !r.top_errors.is_empty() {
            out.push_str("\nB 组最常见的失败：\n\n");
            for (e, n) in &r.top_errors {
                out.push_str(&format!("- `{e}` × {n}\n"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{DiffStat, ProbeVerdict, Verdict};

    fn result(id: &str, v: ProbeVerdict) -> ProbeResult {
        ProbeResult {
            id: id.into(),
            title: format!("标题{id}"),
            source: "K01".into(),
            verdict: v,
            seeds: 200,
            not_applied: 3,
            top_errors: vec![("SetTake → TakeLocked".into(), 5)],
            metrics: vec![MetricResult {
                metric: "quits".into(),
                dir: Dir::Up,
                role: Role::Cost,
                stat: DiffStat { n: 197, mean: 1.5, lo: 1.0, hi: 2.0, agree: 0.8, verdict: Verdict::Agree },
                base_mean: 3.0,
            }],
        }
    }

    #[test]
    fn 终端行含判定和指标() {
        let s = line(&result("a", ProbeVerdict::Agree));
        assert!(s.contains("符合"));
        assert!(s.contains("quits"));
        assert!(s.contains("+50.0%"));
        assert!(s.contains("失败最多：SetTake → TakeLocked × 5"));
    }

    #[test]
    fn 报告按判定排序并带头部() {
        let h = Header { config_hash: "abc123", sim_version: 58 };
        let md = markdown(&h, &[result("ok", ProbeVerdict::Agree), result("bad", ProbeVerdict::Reverse)]);
        assert!(md.contains("abc123"));
        assert!(md.contains("SIM_VERSION 58"));
        assert!(md.find("## bad").unwrap() < md.find("## ok").unwrap());
        assert!(md.contains("SetTake → TakeLocked"));
    }
}

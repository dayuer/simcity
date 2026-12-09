//! 配对差值的统计和判定（规格 §7）。

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Benefit,
    Cost,
}

/// 单个指标的判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Agree,
    Reverse,
    NotSig,
}

/// 整条体检的判定，排列顺序就是报告里的顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProbeVerdict {
    Reverse,
    NoCost,
    NotApplied,
    PartNotSig,
    Agree,
}

impl ProbeVerdict {
    pub fn label(self) -> &'static str {
        match self {
            ProbeVerdict::Reverse => "反向",
            ProbeVerdict::NoCost => "无代价",
            ProbeVerdict::NotApplied => "无法施加",
            ProbeVerdict::PartNotSig => "部分不显著",
            ProbeVerdict::Agree => "符合",
        }
    }
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Agree => "符合",
            Verdict::Reverse => "反向",
            Verdict::NotSig => "不显著",
        }
    }
}

/// 一组配对差值 d = B − A 的统计。
#[derive(Debug, Clone, PartialEq)]
pub struct DiffStat {
    pub n: usize,
    pub mean: f64,
    pub lo: f64,
    pub hi: f64,
    /// 方向和预期一致的种子占比（d = 0 不计入分母）；全是 0 时为 0。
    pub agree: f64,
    pub verdict: Verdict,
}

/// 未施加的种子占比超过它，整条判为无法施加（规格 §5.3）。
pub const MAX_NOT_APPLIED: f64 = 0.2;

pub fn diff_stat(diffs: &[f64], dir: Dir) -> DiffStat {
    let n = diffs.len();
    let sign = match dir {
        Dir::Up => 1.0,
        Dir::Down => -1.0,
    };
    let nonzero = diffs.iter().filter(|d| **d != 0.0).count();
    let agree = if nonzero == 0 {
        0.0
    } else {
        diffs.iter().filter(|d| **d * sign > 0.0).count() as f64 / nonzero as f64
    };
    if n < 2 {
        let mean = diffs.first().copied().unwrap_or(0.0);
        return DiffStat { n, mean, lo: mean, hi: mean, agree, verdict: Verdict::NotSig };
    }
    let mean = diffs.iter().sum::<f64>() / n as f64;
    let var = diffs.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    let half = 1.96 * var.sqrt() / (n as f64).sqrt();
    let (lo, hi) = (mean - half, mean + half);
    // 换成「预期方向为正」的坐标再判
    let (slo, shi) = if sign > 0.0 { (lo, hi) } else { (-hi, -lo) };
    let verdict = if slo > 0.0 {
        Verdict::Agree
    } else if shi < 0.0 {
        Verdict::Reverse
    } else {
        Verdict::NotSig
    };
    DiffStat { n, mean, lo, hi, agree, verdict }
}

/// `metrics`：每个指标的（角色，判定）。`not_applied_share`：未施加的种子占比。
pub fn probe_verdict(metrics: &[(Role, Verdict)], not_applied_share: f64) -> ProbeVerdict {
    if not_applied_share > MAX_NOT_APPLIED {
        return ProbeVerdict::NotApplied;
    }
    if metrics.iter().any(|(_, v)| *v == Verdict::Reverse) {
        return ProbeVerdict::Reverse;
    }
    let benefit_ok = metrics.iter().any(|(r, v)| *r == Role::Benefit && *v == Verdict::Agree);
    let costs_silent = metrics.iter().filter(|(r, _)| *r == Role::Cost).all(|(_, v)| *v == Verdict::NotSig);
    if benefit_ok && costs_silent {
        return ProbeVerdict::NoCost;
    }
    if metrics.iter().all(|(_, v)| *v == Verdict::Agree) {
        return ProbeVerdict::Agree;
    }
    ProbeVerdict::PartNotSig
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 方向一致且区间不含零_判符合() {
        let s = diff_stat(&[1.0, 2.0, 3.0, 2.0, 2.0], Dir::Up);
        assert_eq!(s.verdict, Verdict::Agree);
        assert_eq!(s.n, 5);
        assert!((s.mean - 2.0).abs() < 1e-9);
        assert!((s.agree - 1.0).abs() < 1e-9);
        let s = diff_stat(&[-1.0, -2.0, -3.0, -2.0], Dir::Down);
        assert_eq!(s.verdict, Verdict::Agree);
        assert!((s.agree - 1.0).abs() < 1e-9);
    }

    #[test]
    fn 区间整体在反方向_判反向() {
        let s = diff_stat(&[-1.0, -2.0, -3.0, -2.0], Dir::Up);
        assert_eq!(s.verdict, Verdict::Reverse);
        assert!((s.agree - 0.0).abs() < 1e-9);
        let s = diff_stat(&[1.0, 2.0, 3.0], Dir::Down);
        assert_eq!(s.verdict, Verdict::Reverse);
    }

    #[test]
    fn 区间跨零_判不显著() {
        let s = diff_stat(&[-3.0, 3.0, -2.0, 2.0, 1.0], Dir::Up);
        assert_eq!(s.verdict, Verdict::NotSig);
    }

    #[test]
    fn 样本不足两个_判不显著() {
        assert_eq!(diff_stat(&[5.0], Dir::Up).verdict, Verdict::NotSig);
        assert_eq!(diff_stat(&[], Dir::Up).verdict, Verdict::NotSig);
    }

    #[test]
    fn 全是零_判不显著() {
        let s = diff_stat(&[0.0, 0.0, 0.0], Dir::Up);
        assert_eq!(s.verdict, Verdict::NotSig);
        assert_eq!(s.agree, 0.0);
    }

    #[test]
    fn 整条判定的优先顺序() {
        use Role::*;
        use Verdict::*;
        // 未施加占比过高：其余都不看
        assert_eq!(probe_verdict(&[(Benefit, Reverse)], 0.5), ProbeVerdict::NotApplied);
        // 任一反向
        assert_eq!(probe_verdict(&[(Benefit, Agree), (Cost, Reverse)], 0.0), ProbeVerdict::Reverse);
        // 收益符合、代价全不显著：无代价
        assert_eq!(probe_verdict(&[(Benefit, Agree), (Cost, NotSig)], 0.0), ProbeVerdict::NoCost);
        // 全部符合
        assert_eq!(probe_verdict(&[(Benefit, Agree), (Cost, Agree)], 0.1), ProbeVerdict::Agree);
        // 其余：部分不显著
        assert_eq!(probe_verdict(&[(Benefit, NotSig), (Cost, Agree)], 0.0), ProbeVerdict::PartNotSig);
        // 只有代价、代价不显著：部分不显著（不是无代价，因为没有符合的收益）
        assert_eq!(probe_verdict(&[(Cost, NotSig)], 0.0), ProbeVerdict::PartNotSig);
    }
}

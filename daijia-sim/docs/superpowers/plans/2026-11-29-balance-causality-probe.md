# 平衡机器人 · 因果体检 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 新建 `server/crates/balance`：一次只改一个白天经营决策，用同一批种子跑 A、B 两组，判定结果方向是否符合真实运营，并输出报告 `docs/balance/causality-report.md`。

**Architecture:**
- `Policy`：带参数的白天经营机器人，默认打法照搬 `sim_balance` 长局的 Default 机器人。
- `Window`：把窗口内每晚的 `NightSummary` 累加成指标。
- `probe`：读 `probes.jsonc`，共享前缀只跑一次，再分 A/B 两组跑，统计配对差值并判定。
- `report`：输出终端行和 Markdown 报告。

不改 `sim` 的任何代码。

**Tech Stack:** Rust（workspace 已有的 serde / serde_json），`sim` crate 的公开接口，`std::thread::scope` 并行。

规格：`docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md`。

**工作约定：**
- 所有 cargo 命令都在 `server/` 目录下运行（`.cargo/config.toml`、`rust-toolchain.toml` 在这里）。
- workspace 的 clippy 用 `-D warnings`，每个任务结束都要让 `cargo clippy -p balance --all-targets -- -D warnings` 通过。
- 分支：`docs/balance-probe-spec`（已有规格提交），在它上面继续做。

---

## 文件结构

| 文件 | 职责 |
|---|---|
| `server/Cargo.toml` | workspace members 加 `crates/balance` |
| `server/crates/balance/Cargo.toml` | crate 定义 |
| `server/crates/balance/src/lib.rs` | 模块声明 |
| `server/crates/balance/src/policy.rs` | `Policy`、`Toggle`、`DayLog`；`Policy::set` 和 `Policy::day` |
| `server/crates/balance/src/metrics.rs` | `Window` 累加器、`METRICS` 指标名表 |
| `server/crates/balance/src/stats.rs` | 配对差值统计、单指标判定、整条判定（纯函数） |
| `server/crates/balance/src/probe.rs` | `Probe` 清单格式、加载与校验、`run_seed`、`judge` |
| `server/crates/balance/src/report.rs` | 终端行和 Markdown 报告 |
| `server/crates/balance/src/bin/sim_probe.rs` | 入口：装配置、并行跑、写报告、返回退出码 |
| `server/crates/balance/probes.jsonc` | 第一批 12 条体检 |
| `docs/balance/causality-report.md` | 第一次运行生成并提交 |

---

### Task 1: crate 骨架

**Files:**
- Modify: `server/Cargo.toml`
- Create: `server/crates/balance/Cargo.toml`
- Create: `server/crates/balance/src/lib.rs`

- [ ] **Step 1: 加进 workspace**

`server/Cargo.toml` 的 members 改成：

```toml
members = ["crates/sim", "crates/server", "crates/loadtest", "crates/balance"]
```

- [ ] **Step 2: 写 `server/crates/balance/Cargo.toml`**

```toml
[package]
name = "balance"
version.workspace = true
edition.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
sim = { path = "../sim" }
serde = { version = "1.0.229", features = ["derive"] }
serde_json = { version = "1.0.154", features = ["float_roundtrip"] }
```

- [ ] **Step 3: 写 `server/crates/balance/src/lib.rs`**

```rust
//! 平衡机器人 · 因果体检（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md）。
//! 一次只改一个白天经营决策，同一批种子跑 A / B 两组，看结果方向是否符合真实运营。
//! 只在离线用，不进 wasm，不进服务端。

pub mod metrics;
pub mod policy;
pub mod probe;
pub mod report;
pub mod stats;
```

同时建五个空文件，保证能编译：`src/metrics.rs`、`src/policy.rs`、`src/probe.rs`、`src/report.rs`、`src/stats.rs`。每个文件先只写一行模块注释：

```rust
//! （后续任务填写）
```

- [ ] **Step 4: 编译**

Run: `cd server && cargo build -p balance`
Expected: 编译成功。

- [ ] **Step 5: Commit**

```bash
git add server/Cargo.toml server/Cargo.lock server/crates/balance
git commit -m "feat(balance): crate skeleton for causality probes

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: 统计与判定（`stats.rs`）

纯函数，不依赖 sim，先做方便测试。

**Files:**
- Modify: `server/crates/balance/src/stats.rs`

- [ ] **Step 1: 写失败的测试**

`server/crates/balance/src/stats.rs` 全文先写成下面这样（实现部分先用 `todo!()`，下一步替换）：

```rust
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
    todo!()
}

/// `metrics`：每个指标的（角色，判定）。`not_applied_share`：未施加的种子占比。
pub fn probe_verdict(metrics: &[(Role, Verdict)], not_applied_share: f64) -> ProbeVerdict {
    todo!()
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
```

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd server && cargo test -p balance stats`
Expected: FAIL，panic 信息含 `not yet implemented`。

- [ ] **Step 3: 实现两个函数**

替换两个 `todo!()`：

```rust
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
```

全是 0 的情况：`var = 0`，`lo = hi = 0`，`slo > 0` 和 `shi < 0` 都不成立，判不显著，满足测试。

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd server && cargo test -p balance stats`
Expected: 6 passed。

- [ ] **Step 5: clippy**

Run: `cd server && cargo clippy -p balance --all-targets -- -D warnings`
Expected: 无警告。测试函数名用中文，Rust 默认允许。如果编译器真的对它报警告，在 `lib.rs` 顶部按警告名加一条 `#![allow(...)]`，不改测试名；没报就不加。

- [ ] **Step 6: Commit**

```bash
git add server/crates/balance/src/stats.rs server/crates/balance/src/lib.rs
git commit -m "feat(balance): paired-diff stats and verdicts

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: 指标累加（`metrics.rs`）

**Files:**
- Modify: `server/crates/balance/src/metrics.rs`

需要 Task 4 的 `DayLog`，先在这里定义它要用的最小形态，Task 4 直接复用（`DayLog` 放在 `policy.rs`，这里 `use crate::policy::DayLog`）。所以本任务先在 `policy.rs` 里写入 `DayLog`：

- [ ] **Step 1: 在 `policy.rs` 写 `DayLog`**

`server/crates/balance/src/policy.rs` 全文先写成：

```rust
//! 带参数的白天经营机器人（规格 §4.1）。

/// 机器人一天里的记账：招人、培训扣掉的现金，以及被设过的决策执行失败的原因。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DayLog {
    pub hire_spend: i64,
    pub train_spend: i64,
    pub lever_errors: Vec<String>,
}
```

- [ ] **Step 2: 写失败的测试**

`server/crates/balance/src/metrics.rs` 全文：

```rust
//! 观察窗口内的指标累加（规格 §4.2）。指标都来自 sim 已有的 NightSummary 字段。

use crate::policy::DayLog;
use sim::types::NightSummary;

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
        todo!()
    }

    pub fn add_day(&mut self, log: &DayLog) {
        todo!()
    }

    /// 指标值；比值类指标分母为 0、或者一晚都没跑时返回 None。
    pub fn value(&self, key: &str) -> Option<f64> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(done: u32, gross: i64, company: i64, keep: f64) -> NightSummary {
        let mut st: sim::types::State =
            serde_json::from_str(&sim::json::new_state_json()).expect("new_state");
        st.cash = 100_000;
        let ctx = sim::types::NightCtx { owned_slots: Vec::new(), fare_bonus_pct: 0 };
        let mut s = sim::night::run_night(&st, &ctx, 1, &[]).summary;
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
        assert_eq!(w.value("done"), Some(0.0));
    }
}
```

- [ ] **Step 3: 跑测试，确认失败**

Run: `cd server && cargo test -p balance metrics`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 4: 实现**

替换三个 `todo!()`：

```rust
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
```

字段类型要和 `sim::types::NightSummary` 一致：`done/lost/complaints/starved/stranded_off/stranded_refuse` 是 `u32`，`gross/company/ins/ops_cost/accident_paid/users_new/users_gone/net` 是 `i64`，`keep` 是 `f64`，`quits` 是 `Vec<String>`。如果编译器报类型不符，以 `server/crates/sim/src/types.rs` 里 `pub struct NightSummary` 的定义为准，调整 `i64::from` / `as` 的写法，不要改 sim。

- [ ] **Step 5: 跑测试，确认通过**

Run: `cd server && cargo test -p balance metrics`
Expected: 3 passed。

- [ ] **Step 6: clippy + Commit**

Run: `cd server && cargo clippy -p balance --all-targets -- -D warnings`
Expected: 无警告。

```bash
git add server/crates/balance/src/metrics.rs server/crates/balance/src/policy.rs
git commit -m "feat(balance): window metrics from NightSummary

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: 经营机器人（`policy.rs`）

默认打法照搬 `server/crates/sim/src/bin/sim_balance.rs` 里 `simulate_single_bot` 的 `BotKind::Default` 分支（白天部分，第 628–776 行）和 `staff_step`（第 44–69 行）。照搬时只做三处改动：抽成、价格方案、押金、车队人数、培训星级、行车记录仪、运营手段、保险、偏远单改为读 `Policy` 字段；被设过的决策失败时记进 `lever_errors`；招人和培训记账。`sim_balance.rs` 本身不动。

**Files:**
- Modify: `server/crates/balance/src/policy.rs`

- [ ] **Step 1: 写失败的测试**

在 `policy.rs` 末尾追加：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fresh() -> State {
        let mut st: State = serde_json::from_str(&sim::json::new_state_json()).expect("new_state");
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
        let mut p = Policy::default();
        p.insurance = false;
        p.no_remote = true;
        let mut log = DayLog::default();
        p.day(&mut st, &[], &mut log);
        assert!(!st.ins_per_order);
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
```

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd server && cargo test -p balance policy`
Expected: 编译失败，`Policy`、`Toggle` 等找不到。

- [ ] **Step 3: 实现**

把 `policy.rs` 的 `DayLog` 定义之前的部分换成下面的内容（`DayLog` 保留，测试模块保留在文件末尾）：

```rust
//! 带参数的白天经营机器人（规格 §4.1）。
//! 默认打法照搬 sim_balance 长局的 Default 机器人；体检要用到的决策做成字段。

use std::collections::BTreeMap;

use serde_json::Value;
use sim::config::cfg;
use sim::rules::equipment::{up_cost, UPS};
use sim::types::{MorningCard, State};
use sim::{apply_command, Command};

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
            f if f.starts_with("op:") => {
                let key = &f[3..];
                if !sim::rules::ops::OPS.iter().any(|(k, _)| *k == key) {
                    return Err(format!("没有运营手段 {key}"));
                }
                let t = match v.as_str() {
                    Some("on") => Toggle::On,
                    Some("off") => Toggle::Off,
                    _ => return Err(format!("{f} 要 \"on\" / \"off\"，拿到 {v}")),
                };
                self.ops.insert(key.to_string(), t);
            }
            _ => return Err(format!("Policy 没有字段 {field}")),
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
                MorningCard::PoachWave { .. } | MorningCard::PlatformWar { .. } | MorningCard::PlatformBuyout { .. } => 1,
                MorningCard::Pool { i } => {
                    let op = sim::rules::cards::CARDS[*i as usize].op;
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
        let fleet_h = sim::rules::retention::fleet_hourly(st);
        let strained = fleet_h < rt.expect_hourly || sim::rules::retention::at_risk(st) >= 2;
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

        // 保险、偏远单
        if st.ins_per_order != self.insurance {
            self.lever(st, Command::ToggleIns, log);
        }
        let ids: Vec<u32> = st.drivers.iter().filter(|d| d.no_remote != self.no_remote).map(|d| d.id).collect();
        for driver in ids {
            self.lever(st, Command::SetDriverNoRemote { driver, on: self.no_remote }, log);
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
```

编译提示：
- `sim::rules::ops::OPS`、`sim::rules::cards::CARDS`、`sim::rules::retention::{fleet_hourly, at_risk}`、`sim::rules::equipment::{UPS, up_cost}` 都是 `sim_balance` 已经在用的公开项。
- 如果 `Command` 没有实现 `Debug`，`format!("{cmd:?}")` 会报错，改成手写名字（如 `"SetTake"`）。不要给 sim 加 derive。
- 如果 `rules::ops` 模块不是 `pub`，就把 `op:` 校验改用 `sim::rules::cards::CARDS` 里出现过的 `op`，再加上 `"referral"`、`"partner_food"`、`"partner_night"`、`"member"`、`"recall"`。先 grep 确认 `server/crates/sim/src/rules/mod.rs` 里 `pub mod ops`。

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd server && cargo test -p balance policy`
Expected: 5 passed。`运营手段拨到目标状态` 如果失败，先看断言里打印的 `lever_errors`：如果是 `OpLocked`，说明 coupon 在第 0 章不能开，把测试改用 CARDS 里 `min_ch: 0` 且确实能在第 0 章 ToggleOp 的手段，并在测试注释里写明原因。

- [ ] **Step 5: clippy + Commit**

Run: `cd server && cargo clippy -p balance --all-targets -- -D warnings`
Expected: 无警告。

```bash
git add server/crates/balance/src/policy.rs
git commit -m "feat(balance): parameterised day policy (default = sim_balance long bot)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: 体检清单与配对运行（`probe.rs`）

**Files:**
- Modify: `server/crates/balance/src/probe.rs`
- Create: `server/crates/balance/probes.jsonc`（本任务先放 1 条，Task 7 补全）

- [ ] **Step 1: 先写最小清单**

`server/crates/balance/probes.jsonc`：

```jsonc
// 因果体检清单（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md §5–§6）。
// lever.a / lever.b：字段 → 值，字段见 crates/balance/src/policy.rs 的 Policy::set；
// 运营手段写 "op:<key>": "on" | "off"。这里不写任何玩法数值，数值都在 config/gameplay.jsonc。
[
  {
    "id": "take-up",
    "title": "抽成调高",
    "source": "K46 司机流失三原因；K57 管理靠引导不靠罚",
    "lever": { "a": { "take": 1 }, "b": { "take": 3 } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "company_per_order", "dir": "up", "role": "benefit" },
      { "metric": "quits", "dir": "up", "role": "cost" }
    ]
  }
]
```

- [ ] **Step 2: 写失败的测试**

`server/crates/balance/src/probe.rs` 全文：

```rust
//! 体检清单、配对运行和整条判定（规格 §5、§7）。

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde_json::Value;
use sim::night::run_night;
use sim::types::{NightCtx, NightSummary, State};
use sim::{apply_command, Command};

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
    todo!()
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
    todo!()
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
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> State {
        serde_json::from_str(&sim::json::new_state_json()).expect("new_state")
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
        assert!(bad(&format!(r#"[{{"id":"x","title":"","source":"","lever":{{"a":{{}},"b":{{}}}},"from_night":1,"window":3,"expect":[{{"metric":"done","dir":"up","role":"cost"}}]}}]"#)).contains("from_night"));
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
```

- [ ] **Step 3: 跑测试，确认失败**

Run: `cd server && cargo test -p balance probe`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 4: 实现 `load`**

```rust
pub fn load(jsonc: &str) -> Result<Vec<Probe>, String> {
    let probes: Vec<Probe> = serde_json::from_str(&sim::config::strip_comments(jsonc))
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
```

注意测试 `校验拒绝坏清单` 第一条用的是 `{"nope":1}`，`Policy::set` 的错误信息是 `Policy 没有字段 nope`，含 `nope`；第三条只有 benefit，错误信息含 `cost`。

- [ ] **Step 5: 实现 `run_seed`**

```rust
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
```

前缀里破产就停：窗口内两组都从破产状态出发，`arm` 一晚都不跑，两边都是空，`not_applied` 为真，这个种子不参与统计。这是预期行为。

- [ ] **Step 6: 实现 `judge`**

```rust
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
            let base_mean = if pairs.is_empty() { 0.0 } else { pairs.iter().map(|(a, _)| a).sum::<f64>() / pairs.len() as f64 };
            MetricResult { metric: e.metric.clone(), dir: e.dir, role: e.role, stat: diff_stat(&diffs, e.dir), base_mean }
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
```

- [ ] **Step 7: 跑测试，确认通过**

Run: `cd server && cargo test -p balance probe`
Expected: 5 passed。

`窗口晚数正确` 用的是 `insurance: false`，第 3 晚前一般不会破产，A、B 都应跑满 3 晚。如果失败，打印 `r` 看是不是前缀破产，不要改窗口逻辑。

- [ ] **Step 8: clippy + Commit**

Run: `cd server && cargo clippy -p balance --all-targets -- -D warnings`
Expected: 无警告。

```bash
git add server/crates/balance/src/probe.rs server/crates/balance/probes.jsonc
git commit -m "feat(balance): probe list, paired seed runs and judging

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: 报告（`report.rs`）和入口（`sim_probe`）

**Files:**
- Modify: `server/crates/balance/src/report.rs`
- Create: `server/crates/balance/src/bin/sim_probe.rs`

- [ ] **Step 1: 写失败的测试**

`server/crates/balance/src/report.rs` 全文：

```rust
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
    todo!()
}

/// 整份 Markdown 报告。`results` 顺序任意，函数内部按判定排序。
pub fn markdown(h: &Header, results: &[ProbeResult]) -> String {
    todo!()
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
```

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd server && cargo test -p balance report`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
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

pub fn markdown(h: &Header, results: &[ProbeResult]) -> String {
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
```

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd server && cargo test -p balance report`
Expected: 2 passed。

- [ ] **Step 5: 写入口 `server/crates/balance/src/bin/sim_probe.rs`**

```rust
//! 因果体检（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md）。
//! 用法（在 server/ 下）：cargo run --release -p balance --bin sim_probe
//!   GAMEPLAY_CONFIG=<文件>  用另一份配置跑
//!   PROBE=<id>              只跑一条（不写报告文件）
//!   SEEDS=<n>               缩小样本（不写报告文件）
//! 有任何「反向」时退出码为 1。

use balance::probe::{judge, load, run_seed, SeedRun, PROBES_JSONC};
use balance::report::{line, markdown, Header};
use balance::stats::ProbeVerdict;
use sim::types::State;

fn main() {
    let hash = match std::env::var_os("GAMEPLAY_CONFIG") {
        Some(path) => {
            let text = std::fs::read_to_string(&path).expect("读不到 GAMEPLAY_CONFIG 指向的文件");
            sim::config::install(&path.to_string_lossy(), &text).expect("配置不合法")
        }
        None => sim::config::install_default().expect("默认配置"),
    };
    let only = std::env::var("PROBE").ok();
    let seeds_override = std::env::var("SEEDS").ok().and_then(|v| v.parse::<u32>().ok());

    let mut probes = load(PROBES_JSONC).unwrap_or_else(|e| panic!("{e}"));
    if let Some(id) = &only {
        probes.retain(|p| &p.id == id);
        assert!(!probes.is_empty(), "清单里没有体检 {id}");
    }
    if let Some(n) = seeds_override {
        for p in &mut probes {
            p.seeds = n;
        }
    }

    let base: State = serde_json::from_str(&sim::json::new_state_json()).expect("new_state");
    let workers = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);

    let mut results = Vec::new();
    for p in &probes {
        let chunk = p.seeds.div_ceil(workers);
        let runs: Vec<SeedRun> = std::thread::scope(|scope| {
            let hs: Vec<_> = (0..workers)
                .filter_map(|w| {
                    let s0 = w * chunk + 1;
                    let s1 = ((w + 1) * chunk).min(p.seeds);
                    (s0 <= s1).then(|| {
                        let base = &base;
                        scope.spawn(move || (s0..=s1).map(|s| run_seed(p, s, base)).collect::<Vec<_>>())
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().expect("体检线程")).collect()
        });
        let r = judge(p, &runs);
        println!("{}", line(&r));
        results.push(r);
    }

    if only.is_none() && seeds_override.is_none() {
        let md = markdown(&Header { config_hash: &hash, sim_version: sim::SIM_VERSION }, &results);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/balance/causality-report.md");
        std::fs::create_dir_all(std::path::Path::new(path).parent().expect("报告目录")).expect("建报告目录");
        std::fs::write(path, md).expect("写报告");
        println!("报告已写入 docs/balance/causality-report.md");
    }

    if results.iter().any(|r| r.verdict == ProbeVerdict::Reverse) {
        eprintln!("因果体检有反向项！");
        std::process::exit(1);
    }
}
```

`sim::SIM_VERSION` 在 `server/crates/sim/src/lib.rs` 里是 `pub const`。如果 `install_default` 返回值不是 `Result<String, String>`，以 `server/crates/sim/src/config/mod.rs` 的签名为准调整。

- [ ] **Step 6: 用小样本跑一次**

Run: `cd server && SEEDS=8 cargo run --release -p balance --bin sim_probe`
Expected: 打印一行 `[...] take-up 抽成调高（未施加 x/8）：...`，不写报告文件。退出码 0 或 1 都可以（取决于结果），但不能 panic。

- [ ] **Step 7: clippy + Commit**

Run: `cd server && cargo clippy -p balance --all-targets -- -D warnings`
Expected: 无警告。

```bash
git add server/crates/balance/src/report.rs server/crates/balance/src/bin/sim_probe.rs
git commit -m "feat(balance): sim_probe entry and markdown report

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 7: 第一批 12 条体检，跑出报告

**Files:**
- Modify: `server/crates/balance/probes.jsonc`
- Create: `docs/balance/causality-report.md`（程序生成）

- [ ] **Step 1: 写全清单**

`server/crates/balance/probes.jsonc` 全文替换为：

```jsonc
// 因果体检清单（规格 docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md §5–§6）。
// lever.a / lever.b：字段 → 值，字段见 crates/balance/src/policy.rs 的 Policy::set；
// 运营手段写 "op:<key>": "on" | "off"。这里不写任何玩法数值，数值都在 config/gameplay.jsonc。
// 出处的 K 编号见 docs/knowledge/游戏内容映射.md。
[
  {
    "id": "take-up",
    "title": "抽成调高",
    "source": "K46 司机流失三原因；K57 管理靠引导不靠罚",
    "lever": { "a": { "take": 1 }, "b": { "take": 3 } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "company_per_order", "dir": "up", "role": "benefit" },
      { "metric": "quits", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "plan-premium",
    "title": "价格方案：实惠换尊享",
    "source": "K49 价格切换点；K29 特惠计费",
    "lever": { "a": { "fare_plan": 0 }, "b": { "fare_plan": 2 } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "gross_per_order", "dir": "up", "role": "benefit" },
      { "metric": "done", "dir": "down", "role": "cost" }
    ]
  },
  {
    "id": "surge-on",
    "title": "开涨价",
    "source": "K21 景气与淡季",
    "lever": { "a": { "op:surge": "off" }, "b": { "op:surge": "on" } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "gross_per_order", "dir": "up", "role": "benefit" },
      { "metric": "done", "dir": "down", "role": "cost" }
    ]
  },
  {
    "id": "peak-on",
    "title": "开高峰补贴",
    "source": "K24 报单 KPI 与奖励；K57 管理靠引导不靠罚",
    "lever": { "a": { "op:peak": "off" }, "b": { "op:peak": "on" } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "quits", "dir": "down", "role": "benefit" },
      { "metric": "company_per_order", "dir": "down", "role": "cost" }
    ]
  },
  {
    "id": "deposit-on",
    "title": "招人收押金",
    "source": "K46 司机流失三原因",
    "lever": { "a": { "deposit": false }, "b": { "deposit": true } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "quits", "dir": "down", "role": "benefit" },
      { "metric": "hire_spend", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "train-high",
    "title": "把司机培训到高星级",
    "source": "K46 司机流失三原因（培训）",
    "lever": { "a": { "train_to": 4.0 }, "b": { "train_to": 4.8 } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "complaints", "dir": "down", "role": "benefit" },
      { "metric": "train_spend", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "dashcam",
    "title": "买行车记录仪",
    "source": "K35 车辆细节、放车拍照",
    "lever": { "a": { "dashcam": false }, "b": { "dashcam": true } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "accident_paid", "dir": "down", "role": "benefit" },
      { "metric": "net", "dir": "down", "role": "cost" }
    ]
  },
  {
    "id": "insurance-on",
    "title": "买代驾责任险",
    "source": "K42 出险的全成本；K43 保险常识",
    "lever": { "a": { "insurance": false }, "b": { "insurance": true } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "accident_paid", "dir": "down", "role": "benefit" },
      { "metric": "ins", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "overhire",
    "title": "车队招得过多",
    "source": "K15 供大于求；K46 司机流失三原因（空驶）",
    "lever": { "a": { "fleet_extra": 0 }, "b": { "fleet_extra": 6 } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "starved", "dir": "up", "role": "cost" },
      { "metric": "quits", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "member-recall",
    "title": "开会员和老客召回",
    "source": "K52 淡季自救；K53 推广",
    "lever": {
      "a": { "op:member": "off", "op:recall": "off" },
      "b": { "op:member": "on", "op:recall": "on" }
    },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "keep", "dir": "up", "role": "benefit" },
      { "metric": "ops_cost", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "coupon-on",
    "title": "开新人券",
    "source": "K52 淡季自救",
    "lever": { "a": { "op:coupon": "off" }, "b": { "op:coupon": "on" } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "users_new", "dir": "up", "role": "benefit" },
      { "metric": "ops_cost", "dir": "up", "role": "cost" }
    ]
  },
  {
    "id": "no-remote",
    "title": "司机不接偏远单",
    "source": "K27 返程费、跨城费",
    "lever": { "a": { "no_remote": false }, "b": { "no_remote": true } },
    "from_night": 20,
    "window": 20,
    "expect": [
      { "metric": "stranded", "dir": "down", "role": "benefit" },
      { "metric": "lost", "dir": "up", "role": "cost" }
    ]
  }
]
```

- [ ] **Step 2: 校验清单**

Run: `cd server && cargo test -p balance probe::tests::仓库清单能通过校验`
Expected: PASS。

- [ ] **Step 3: 小样本试跑，查无法施加**

Run: `cd server && SEEDS=16 cargo run --release -p balance --bin sim_probe`
Expected: 打印 12 行。

逐条看判定为「无法施加」的，终端行末尾会带「失败最多」的原因；要单独看某一条，用 `PROBE=<id> SEEDS=16` 跑。处理办法：

- 失败原因是 `OpLocked`、`TakeLocked` 这类「还没解锁」：把这条的 `from_night` 调大（先试 40，再试 60），直到未施加的种子低于 20%。
- 没有失败原因，但两组结果完全一样：说明这个决策在默认打法下本来就是同一个值（比如默认已经开着），检查 `a` 表是不是和默认一样，把 `a` 改成真正的对照值。
- 调 `from_night` 时，`window` 保持 20。

每改一处，在这条体检上方加一行注释说明为什么（例如 `// surge 第 2 章才解锁，从第 40 晚起测`）。

- [ ] **Step 4: 正式跑，生成报告**

Run: `cd server && time cargo run --release -p balance --bin sim_probe`
Expected: 打印 12 行，写出 `docs/balance/causality-report.md`。记下耗时（`check.sh` 以后要接入，耗时要心里有数）。退出码可能是 1（有反向项），这是本期预期的发现，不是失败。

- [ ] **Step 5: 全量检查**

Run: `cd server && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: 全部通过。

- [ ] **Step 6: Commit**

```bash
git add server/crates/balance/probes.jsonc docs/balance/causality-report.md
git commit -m "feat(balance): first 12 causality probes and report

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 8: 合并前检查

- [ ] **Step 1: 跑仓库统一检查**

Run: `scripts/check.sh`（在仓库根目录）
Expected: 最后一行是全部通过。`check.sh` 本期不改，`balance` 的单元测试通过 `cargo test --workspace` 被覆盖，`sim_probe` 的完整运行不在 `check.sh` 里（规格 §8）。

- [ ] **Step 2: 推送并开 PR**

```bash
git push -u origin docs/balance-probe-spec
gh pr create --repo dayuer/sim-daijia --base main --title "feat(balance): 平衡机器人第一期·因果体检" --body "$(cat <<'EOF'
## 做了什么
- 新 crate `server/crates/balance`：带参数的白天经营机器人、配对对照、判定、报告。
- 第一批 12 条体检（`server/crates/balance/probes.jsonc`），报告 `docs/balance/causality-report.md`。
- 不改 sim，不升 SIM_VERSION；`sim_probe` 暂不接入 check.sh（等反向项清零后单独提）。

规格：docs/superpowers/specs/2026-11-29-balance-causality-probe-design.md

🤖 Generated with [Claude Code](https://claude.com/claude-code)
EOF
)"
```

PR 描述里把报告的汇总表（反向 / 无代价 / 无法施加的条目）贴上去，方便负责人一眼看到发现了什么。

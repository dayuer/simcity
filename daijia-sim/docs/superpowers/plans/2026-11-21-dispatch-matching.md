# 调度与撮合模块 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把夜里的自动派单从「每 tick 逐单贪心」改成「每 1 游戏分钟批量、召回加硬过滤、KM 全局最优匹配、三种派单策略」，再加商圈动态溢价（劝退乘客 + 引导司机），sim 升到 v45。

**Architecture:** 新增 `crates/sim/src/night/km.rs`（纯整数匈牙利算法，无依赖）、`night/dispatch.rs`（批处理：召回、硬过滤、费用、调 KM、逐对 `driver::assign`）、`night/surge.rs`（商圈供需扫描、档位、劝退、广播）。`night.rs` 的 `step()` 里原来的贪心块换成按窗调用 `dispatch::run_batch`，再按 5 分钟调用 `surge::scan`。所有数值放进 `config/gameplay.jsonc` 的新组 `dispatch`。白天新增三条命令；客户端加「调度」页签、司机页的「不接偏远单」拨杆、夜里商圈的溢价角标。

**Tech Stack:** Rust（sim crate，serde、ts-rs 导出 TS 类型）、wasm、TypeScript + vitest（client）。

规格：`docs/superpowers/specs/2026-11-21-dispatch-matching.md`（PR dayuer/sim-daijia#22，待批准）。**规格批准前不要开始 Task 1。**

**约定：**
- 所有命令在仓库根目录执行。sim 单测：`cargo test -p sim <过滤词>`；前端：`cd client && npx vitest run tests/<file>`。
- `cargo test` 会把 ts-rs 类型导出到 `client/src/api/gen/`（`.cargo/config.toml` 的 `TS_RS_EXPORT_DIR`），改了带 `#[ts(export)]` 的类型要把生成文件一起提交。
- 前端测试用 `client/src/wasm/node/` 下的 wasm 包。改了 sim 以后先 `cd client && npm run build`（或 `scripts/check.sh` 第一步）重新出 wasm，再跑 vitest。
- CLAUDE.md：不在功能分支跑 `deploy/release.sh`；合并前 `scripts/check.sh` 全过；不在 Rust/TS 里写死玩法数值。
- 实现在新分支 `feat/dispatch-matching` 上做，从批准后的 main 开。

**与规格的差异（本计划按此执行，Task 10 同步改规格）：**
1. **平局规则**：规格写「按订单 id、再按司机下标」。KM 求的是整体最优，逐对的字典序不好保证。计划改成费用转整数（0.0001 分钟为单位）后乘 `TB` 再加 `订单序号 × 司机数 + 司机下标`。费用相同时总序号小的分法赢，结果同样确定，而且全是整数运算，wasm 和原生不会因浮点差出分歧。
2. **劝退的口碑**：规格写「每 10 单劝退口碑 −1」。现有口碑是逐单的滑动平均（`driver::rate(n, 分, 权重)`），计划改成每劝退一单调一次 `rate(n, surge_quit_score, 0.03)`，`surge_quit_score` = 4.0。配置里用 `surge_quit_score` 代替 `surge_quit_rating`。
3. **「不接偏远单」入口**：规格写「司机卡片上加开关」，但司机页现在只数人头、不列名单（`client/src/day/procure.ts:172`）。计划沿用「今晚休息」的 +/− 拨杆：「+」给星级最低、还没开的出工司机开上，「−」给星级最高、开着的司机关掉。
4. **干坐惩罚和现有规则重叠**：`end_night` 里已有 `low_order_streak`（单数不到全队平均一半，连续 3 晚就不满，`night.rs:1776`）。计划照规格加新惩罚，两条并存，Task 10 在规格第 11 节补一条风险说明，请老板定要不要合并。
5. **小周的升档台词**（规格 §9「溢价升档时说一句」）：这一期不做。夜里对话框的台词走 `client/src/audio` 的语音流程（`scripts/check-voice-placeholder.mjs`），要另配语音，留到下一期；地图角标已经能让玩家看到升档。

---

## 文件结构

新建：

| 文件 | 职责 |
|---|---|
| `crates/sim/src/night/km.rs` | `solve_min(cost) -> Vec<usize>`：矩形最小费用指派（行数 ≤ 列数），纯整数 |
| `crates/sim/src/night/dispatch.rs` | 批处理派单：`run_batch`、`maybe_run`、召回分桶、硬过滤、费用、偏远单判定、预计疲劳 |
| `crates/sim/src/night/surge.rs` | 商圈溢价：`SurgeState`、`maybe_scan`、`level_of_lot`、`fare_mult`、`quit_p`、广播 |
| `client/src/hud/dispatchPanel.ts` | 经营面板「调度」页签：策略三选一、溢价上限四档 |
| `client/tests/dispatch-panel.test.ts` | 调度页签与「不接偏远单」拨杆的测试 |

修改：

| 文件 | 改什么 |
|---|---|
| `config/gameplay.jsonc`、`config/README.md` | 新组 `dispatch` |
| `crates/sim/src/config/groups.rs`、`config/mod.rs` | `Dispatch` 结构、注册组、校验 |
| `crates/sim/src/types.rs` | `State.dispatch_strategy`、`State.surge_cap`、`Driver.no_remote`、`NightSummary.surge_quit`/`starved` |
| `crates/sim/src/command.rs` | 三条新命令、两个新错误码 |
| `crates/sim/src/night.rs` | 挂模块、`Night` 新字段、`step()` 换派单块、`end_night` 干坐惩罚、测试改用窗边界 |
| `crates/sim/src/night/driver.rs` | `DriverRun.idle_since`、`finish` 更新它、`send_to_hot` 加溢价分 |
| `crates/sim/src/night/spawn.rs` | 车费乘商圈溢价、劝退抽签、记最近生成 |
| `crates/sim/src/stepper.rs` | 快照加 `surge` |
| `crates/sim/src/json.rs` | `tables_json` 加 `dispatch` |
| `crates/sim/src/lib.rs` | `SIM_VERSION` 45 |
| `client/src/day/tables.ts` | `Tables.dispatch` 类型 |
| `client/src/day/procure.ts`、`client/src/main.ts` | 拨杆、页签、角标接线 |
| `client/src/hud/mapMarkers.ts`、`client/src/night/controller.ts` | 夜里商圈溢价角标 |

---

### Task 1: 配置组 `dispatch`

**Files:**
- Modify: `config/gameplay.jsonc`（在 `"night": {...}` 组后面加新组）
- Modify: `crates/sim/src/config/groups.rs`（加 `Dispatch` 结构和校验）
- Modify: `crates/sim/src/config/mod.rs`（`pub use`、`Config` 字段、`GROUPS`、`check_group`）
- Modify: `config/README.md`

- [ ] **Step 1: 写失败的测试**

在 `crates/sim/src/config/mod.rs` 的 `mod tests` 里加：

```rust
    #[test]
    fn dispatch_group_defaults_and_validation() {
        let d = &cfg().dispatch;
        assert_eq!(d.batch_win, 1.0);
        assert_eq!(d.surge_levels, vec![1.0, 1.1, 1.2, 1.3, 1.5]);
        assert!(d.surge_cap_options.contains(&d.surge_cap_default));
        // 档位必须从 1.0 起严格递增
        let bad = r#"{ "dispatch": { "surge_levels": [1.0, 1.3, 1.2] } }"#;
        assert!(parse("坏档位", bad).unwrap_err().contains("dispatch.surge_levels"));
        // 默认上限必须在可选项里
        let bad2 = r#"{ "dispatch": { "surge_cap_default": 1.4 } }"#;
        assert!(parse("坏上限", bad2).unwrap_err().contains("dispatch.surge_cap_default"));
        // 窗长必须为正、且是 0.25（tick）的整数倍
        let bad3 = r#"{ "dispatch": { "batch_win": 0.3 } }"#;
        assert!(parse("坏窗长", bad3).unwrap_err().contains("dispatch.batch_win"));
    }
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo test -p sim dispatch_group_defaults_and_validation`
Expected: 编译失败，`no field dispatch on type Config`

- [ ] **Step 3: 在 `config/gameplay.jsonc` 的 `"night"` 组后加新组**

```jsonc
  // 调度与撮合（规格 2026-11-21-dispatch-matching.md）。
  "dispatch": {
    // 批处理窗长（游戏分钟，必须是 0.25 的整数倍）：每过一个窗把等着的单一起派。
    "batch_win": 1.0,
    // 召回分桶的边长（地块）。召回半径由 ETA 上限 × 最快骑车速度推出，不单独配。
    "grid_cell": 8,
    // 体力门槛：疲劳 + 预计本单疲劳不超过这个数才派。
    "fat_cap": 1.0,
    // 偏远单的公里线（长途单一律算偏远）。
    "remote_km": 14.0,
    // 高分保口碑：★5.0 比 ★4.5 多减免几分钟（线性，★4.5 以下为 0）。
    "quality_k": 3.0,
    // 久未接单优先：每空闲 1 分钟减免几分钟，空闲分钟封顶。
    "idle_k": 0.15,
    "idle_cap": 20.0,
    // 干坐惩罚：在岗满几小时、完单少于几单、扣多少士气。
    "starve_min_hours": 4.0,
    "starve_trips": 3,
    "starve_morale": 6,
    // 商圈溢价：扫描间隔（游戏分钟）、升档 / 降档的供需比。
    "surge_win": 5.0,
    "surge_up": 2.0,
    "surge_down": 1.0,
    // 供给：离本商圈场所入口几格以内的空闲司机算本商圈的运力。
    "supply_tiles": 15,
    // 需求：最近几分钟本商圈新生成的单按几成算进需求。
    "recent_win": 10.0,
    "recent_w": 0.5,
    // 溢价档位（从 1.0 起严格递增），玩家可选的上限，默认上限，天气 × 商圈的总封顶。
    "surge_levels": [1.0, 1.1, 1.2, 1.3, 1.5],
    "surge_cap_options": [1.0, 1.2, 1.3, 1.5],
    "surge_cap_default": 1.2,
    "surge_total_cap": 1.8,
    // 价格敏感度：劝退概率 = sens × surge_quit_k × (溢价 − 1)。
    "sens_normal": 1.0,
    "sens_vip": 0.3,
    "sens_long": 0.6,
    "surge_quit_k": 1.5,
    // 每劝退一单按这个分数记一次口碑（满分 5）。
    "surge_quit_score": 4.0,
    // 运力引导：蹲守打分 + surge_pull × (溢价 − 1) × 10；升档时广播半径（地块）。
    "surge_pull": 2.0,
    "surge_broadcast_tiles": 25
  },
```

- [ ] **Step 4: 在 `crates/sim/src/config/groups.rs` 的 `pub struct Night` 后加结构**

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    /// 批处理窗长（游戏分钟，0.25 的整数倍）。
    pub batch_win: f64,
    /// 召回分桶边长（地块）。
    pub grid_cell: u32,
    /// 体力门槛。
    pub fat_cap: f64,
    /// 偏远单公里线。
    pub remote_km: f64,
    /// 高分保口碑的最大减免（分钟）。
    pub quality_k: f64,
    /// 久未接单：每分钟减免与封顶分钟。
    pub idle_k: f64,
    pub idle_cap: f64,
    /// 干坐惩罚。
    pub starve_min_hours: f64,
    pub starve_trips: u32,
    pub starve_morale: i64,
    /// 商圈溢价扫描。
    pub surge_win: f64,
    pub surge_up: f64,
    pub surge_down: f64,
    pub supply_tiles: i32,
    pub recent_win: f64,
    pub recent_w: f64,
    /// 档位、可选上限、默认上限、总封顶。
    pub surge_levels: Vec<f64>,
    pub surge_cap_options: Vec<f64>,
    pub surge_cap_default: f64,
    pub surge_total_cap: f64,
    /// 价格敏感度与劝退。
    pub sens_normal: f64,
    pub sens_vip: f64,
    pub sens_long: f64,
    pub surge_quit_k: f64,
    pub surge_quit_score: f64,
    /// 运力引导。
    pub surge_pull: f64,
    pub surge_broadcast_tiles: i32,
}
```

在同文件 `pub fn validate(c: &Config)` 末尾的 `Ok(())` 之前加：

```rust
    let d = &c.dispatch;
    let ticks = d.batch_win / 0.25;
    if d.batch_win <= 0.0 || (ticks - ticks.round()).abs() > 1e-9 {
        return Err(format!("dispatch.batch_win = {}：必须为正、且是 0.25 的整数倍", d.batch_win));
    }
    if d.grid_cell == 0 { return Err("dispatch.grid_cell：必须 ≥1".into()); }
    for (k, v) in [("fat_cap", d.fat_cap), ("remote_km", d.remote_km), ("quality_k", d.quality_k), ("idle_k", d.idle_k), ("idle_cap", d.idle_cap), ("starve_min_hours", d.starve_min_hours), ("surge_win", d.surge_win), ("surge_up", d.surge_up), ("surge_down", d.surge_down), ("recent_win", d.recent_win), ("recent_w", d.recent_w), ("surge_quit_k", d.surge_quit_k), ("surge_pull", d.surge_pull)] {
        nonneg(&format!("dispatch.{k}"), v)?;
    }
    if d.surge_win <= 0.0 { return Err("dispatch.surge_win：必须为正".into()); }
    if d.surge_down >= d.surge_up { return Err("dispatch.surge_down 必须小于 surge_up".into()); }
    if d.surge_levels.first() != Some(&1.0) || d.surge_levels.windows(2).any(|w| w[1] <= w[0]) {
        return Err("dispatch.surge_levels：必须从 1.0 起严格递增".into());
    }
    if d.surge_cap_options.iter().any(|c| !d.surge_levels.contains(c)) {
        return Err("dispatch.surge_cap_options：每一项都必须是 surge_levels 里的档位".into());
    }
    if !d.surge_cap_options.contains(&d.surge_cap_default) {
        return Err(format!("dispatch.surge_cap_default = {}：必须是 surge_cap_options 之一", d.surge_cap_default));
    }
    if d.surge_total_cap < 1.0 { return Err("dispatch.surge_total_cap：不能小于 1.0".into()); }
    for (k, v) in [("sens_normal", d.sens_normal), ("sens_vip", d.sens_vip), ("sens_long", d.sens_long)] {
        nonneg(&format!("dispatch.{k}"), v)?;
    }
    if !(0.0..=5.0).contains(&d.surge_quit_score) { return Err("dispatch.surge_quit_score：必须在 0 到 5 之间".into()); }
```

- [ ] **Step 5: 在 `crates/sim/src/config/mod.rs` 注册**

1. `pub use groups::{...}` 里加 `Dispatch`。
2. `pub struct Config` 里 `pub night: Night,` 后加 `pub dispatch: Dispatch,`。
3. `GROUPS` 里 `"night",` 后加 `"dispatch",`。
4. `check_group` 的 `match g {` 里照 `"night"` 那一行的写法加 `"dispatch" => chk!(Dispatch),`。

- [ ] **Step 6: 跑测试确认通过**

Run: `cargo test -p sim config::`
Expected: 全部 PASS（包括 `default_config_parses_and_roundtrips` 和新测试）

- [ ] **Step 7: `config/README.md` 加一节**

在描述各组的列表里加一条（照现有条目的格式）：

```markdown
- `dispatch`：调度与撮合。批处理窗长、召回分桶、体力门槛、偏远单公里线、三种派单策略的减免、干坐惩罚，以及商圈动态溢价的扫描间隔、升降档阈值、档位、上限、价格敏感度和运力引导。规格见 `docs/superpowers/specs/2026-11-21-dispatch-matching.md`。
```

- [ ] **Step 8: 提交**

```bash
git add config/gameplay.jsonc config/README.md crates/sim/src/config/groups.rs crates/sim/src/config/mod.rs
git commit -m "Config: 新增 dispatch 配置组（调度撮合与商圈溢价的数值）"
```

---

### Task 2: 整数匈牙利算法 `km.rs`

**Files:**
- Create: `crates/sim/src/night/km.rs`
- Modify: `crates/sim/src/night.rs:17-19`（加 `pub mod km;`）

- [ ] **Step 1: 写模块骨架和失败的测试**

`crates/sim/src/night/km.rs`：

```rust
//! 矩形最小费用指派（匈牙利算法，O(r²·c)），纯整数，结果和平台无关。
//! 调用方保证行数 ≤ 列数；每一行都会分到一个不同的列。
//! 「不想配」的边由调用方用一个比所有真实边都大的费用表示（见 dispatch.rs）。

/// `cost[i][j]`：第 i 行指派到第 j 列的费用。返回每一行分到的列。
pub fn solve_min(cost: &[Vec<i64>]) -> Vec<usize> {
    unimplemented!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(cost: &[Vec<i64>], a: &[usize]) -> i64 {
        a.iter().enumerate().map(|(i, &j)| cost[i][j]).sum()
    }

    #[test]
    fn beats_greedy_on_crossing_case() {
        // 贪心让第 0 行拿走第 0 列（1），第 1 行只能拿第 1 列（10），总 11；
        // 最优是 0→1（2）、1→0（3），总 5。
        let c = vec![vec![1, 2], vec![3, 10]];
        let a = solve_min(&c);
        assert_eq!(a, vec![1, 0]);
        assert_eq!(total(&c, &a), 5);
    }

    #[test]
    fn rectangular_rows_fewer_than_cols() {
        let c = vec![vec![7, 3, 9], vec![2, 8, 4]];
        let a = solve_min(&c);
        assert_eq!(total(&c, &a), 5);
        assert_ne!(a[0], a[1]);
    }

    #[test]
    fn matches_brute_force_on_small_random_matrices() {
        let mut seed = 12345u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % 50) as i64
        };
        for _ in 0..200 {
            let r = 3;
            let c = 4;
            let m: Vec<Vec<i64>> = (0..r).map(|_| (0..c).map(|_| next()).collect()).collect();
            let a = solve_min(&m);
            let mut best = i64::MAX;
            for x in 0..c {
                for y in 0..c {
                    for z in 0..c {
                        if x != y && y != z && x != z {
                            best = best.min(m[0][x] + m[1][y] + m[2][z]);
                        }
                    }
                }
            }
            assert_eq!(total(&m, &a), best);
        }
    }

    #[test]
    fn empty_is_empty() {
        assert!(solve_min(&[]).is_empty());
    }
}
```

在 `crates/sim/src/night.rs` 的 `pub mod driver;` 旁边加 `pub mod km;`。

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo test -p sim night::km`
Expected: FAIL，`not implemented`

- [ ] **Step 3: 实现**

把 `solve_min` 换成：

```rust
pub fn solve_min(cost: &[Vec<i64>]) -> Vec<usize> {
    let n = cost.len();
    if n == 0 {
        return Vec::new();
    }
    let m = cost[0].len();
    assert!(n <= m, "km::solve_min 要求行数 ≤ 列数");
    const INF: i64 = i64::MAX / 4;
    // 1 基下标；p[j] = 第 j 列当前配给的行（0 = 没配）。
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![INF; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = INF;
            let mut j1 = 0usize;
            for j in 1..=m {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut ans = vec![0usize; n];
    for j in 1..=m {
        if p[j] != 0 {
            ans[p[j] - 1] = j - 1;
        }
    }
    ans
}
```

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo test -p sim night::km`
Expected: 4 个测试 PASS

- [ ] **Step 5: 提交**

```bash
git add crates/sim/src/night/km.rs crates/sim/src/night.rs
git commit -m "Sim: 整数匈牙利算法（矩形最小费用指派），给批量派单用"
```

---

### Task 3: 存档字段与三条白天命令

**Files:**
- Modify: `crates/sim/src/types.rs`（`Driver`、`State`、`new_state`）
- Modify: `crates/sim/src/command.rs`（`Command`、`CmdError`、`apply_command`、测试）
- 生成：`client/src/api/gen/*.ts`

- [ ] **Step 1: 写失败的测试**

在 `crates/sim/src/command.rs` 的 `mod tests` 里，`set_focus_replaces_whole_table_and_validates` 后面加：

```rust
    #[test]
    fn dispatch_settings_commands_validate_and_persist() {
        let mut s = new_state();
        assert_eq!(s.dispatch_strategy, "nearest");
        assert_eq!(s.surge_cap, cfg().dispatch.surge_cap_default);

        apply_command(&mut s, &Command::SetDispatchStrategy { key: "idle".into() }).unwrap();
        assert_eq!(s.dispatch_strategy, "idle");
        assert_eq!(
            apply_command(&mut s, &Command::SetDispatchStrategy { key: "fastest".into() }),
            Err(CmdError::BadStrategy)
        );
        assert_eq!(s.dispatch_strategy, "idle", "被拒时不变");

        apply_command(&mut s, &Command::SetSurgeCap { pct: 150 }).unwrap();
        assert_eq!(s.surge_cap, 1.5);
        assert_eq!(apply_command(&mut s, &Command::SetSurgeCap { pct: 140 }), Err(CmdError::BadSurgeCap));

        let id = s.drivers[0].id;
        apply_command(&mut s, &Command::SetDriverNoRemote { driver: id, on: true }).unwrap();
        assert!(s.drivers[0].no_remote);
        assert_eq!(
            apply_command(&mut s, &Command::SetDriverNoRemote { driver: 9999, on: true }),
            Err(CmdError::BadDriver)
        );
    }

    #[test]
    fn old_saves_default_dispatch_fields() {
        // 去掉新字段的旧存档也能读，读出默认值
        let mut v = serde_json::to_value(new_state()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("dispatchStrategy");
        o.remove("surgeCap");
        for d in o.get_mut("drivers").unwrap().as_array_mut().unwrap() {
            d.as_object_mut().unwrap().remove("noRemote");
        }
        let s: State = serde_json::from_value(v).unwrap();
        assert_eq!(s.dispatch_strategy, "nearest");
        assert_eq!(s.surge_cap, cfg().dispatch.surge_cap_default);
        assert!(s.drivers.iter().all(|d| !d.no_remote));
    }
```

（`State` 和 `Driver` 都是 `#[serde(rename_all = "camelCase")]`，所以键名是 `dispatchStrategy` / `surgeCap` / `noRemote`。）

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo test -p sim dispatch_settings_commands old_saves_default_dispatch`
Expected: 编译失败（没有这些字段和命令）

- [ ] **Step 3: 加存档字段**

`crates/sim/src/types.rs`，`Driver` 里 `pub ebike: bool,` 之后加：

```rust
    /// 不接偏远单（规格 2026-11-21 §3.2）：长途单和 remote_km 以上的单不派给他。旧档默认 false。
    #[serde(default)]
    pub no_remote: bool,
```

`State` 里 `pub focus: Vec<u32>,` 之后加：

```rust
    /// 派单策略（规格 2026-11-21 §4.2）：nearest / quality / idle。旧档默认 nearest。
    #[serde(default = "default_dispatch_strategy")]
    pub dispatch_strategy: String,
    /// 商圈溢价上限（规格 §5.3），取值见 dispatch.surge_cap_options。旧档用配置默认值。
    #[serde(default = "default_surge_cap")]
    pub surge_cap: f64,
```

同文件加两个默认函数（放在 `fn default_morale()` 旁边）：

```rust
fn default_dispatch_strategy() -> String {
    "nearest".into()
}

fn default_surge_cap() -> f64 {
    crate::config::cfg().dispatch.surge_cap_default
}
```

`new_state()` 里 `focus: Vec::new(),` 之后加：

```rust
        dispatch_strategy: default_dispatch_strategy(),
        surge_cap: default_surge_cap(),
```

`Driver` 如果在别处用结构体字面量构造（`grep -rn "ebike: false" crates/sim/src`），每一处都补 `no_remote: false,`；用了 `..Default::default()` 的不用改。

- [ ] **Step 4: 加命令和错误码**

`crates/sim/src/command.rs`，`Command` 里 `SetFocus { slots: Vec<u32> },` 之后加：

```rust
    /// 派单策略（规格 2026-11-21 §4.2）：nearest 就近效率 / quality 高分保口碑 / idle 久未接单优先。免费，当晚生效。
    SetDispatchStrategy { key: String },
    /// 商圈溢价上限（规格 §5.3）：见下方说明。
    SetSurgeCap { pct: u32 },
    /// 给某个司机开/关「不接偏远单」（规格 §3.2）。
    SetDriverNoRemote { driver: u32, on: bool },
```

注意 `Command` 是 `#[derive(..., PartialEq, Eq, ...)]`，`f64` 不能 `Eq`，所以溢价上限用整数百分比 `pct`（150 = ×1.5），上面那行 `SetSurgeCap` 实际写成：

```rust
    /// 商圈溢价上限（规格 §5.3）：pct = 上限 × 100（100 = 关、120、130、150），必须对应 dispatch.surge_cap_options 之一。
    SetSurgeCap { pct: u32 },
```

`CmdError` 里 `BadFocus,` 之后加：

```rust
    /// SetDispatchStrategy 的 key 不是 nearest / quality / idle。
    BadStrategy,
    /// SetSurgeCap 的 pct 不在可选上限里。
    BadSurgeCap,
```

`apply_command` 的 `Command::SetFocus` 分支后面加：

```rust
        Command::SetDispatchStrategy { key } => {
            if !crate::night::dispatch::STRATEGIES.contains(&key.as_str()) {
                return Err(CmdError::BadStrategy);
            }
            state.dispatch_strategy = key.clone();
            Ok(())
        }
        Command::SetSurgeCap { pct } => {
            let cap = f64::from(*pct) / 100.0;
            if !cfg().dispatch.surge_cap_options.iter().any(|&c| (c - cap).abs() < 1e-9) {
                return Err(CmdError::BadSurgeCap);
            }
            state.surge_cap = cap;
            Ok(())
        }
        Command::SetDriverNoRemote { driver, on } => {
            let d = state.drivers.iter_mut().find(|d| d.id == *driver).ok_or(CmdError::BadDriver)?;
            d.no_remote = *on;
            Ok(())
        }
```

`STRATEGIES` 在 Task 4 定义。这一步先在 `crates/sim/src/night/dispatch.rs` 建文件，只放：

```rust
//! 批处理派单（规格 2026-11-21-dispatch-matching.md §2–§4）。

/// 玩家可选的派单策略 key。
pub const STRATEGIES: &[&str] = &["nearest", "quality", "idle"];
```

并在 `crates/sim/src/night.rs` 加 `pub mod dispatch;`。

- [ ] **Step 5: 跑测试确认通过，并导出 TS 类型**

Run: `cargo test -p sim`
Expected: 全部 PASS；`git status` 看到 `client/src/api/gen/Command.ts`、`Driver.ts`、`State.ts`、`CmdError.ts` 有改动

- [ ] **Step 6: 提交**

```bash
git add crates/sim/src/types.rs crates/sim/src/command.rs crates/sim/src/night.rs crates/sim/src/night/dispatch.rs client/src/api/gen
git commit -m "Sim: 派单策略、溢价上限、不接偏远单三条白天命令与存档字段"
```

---

### Task 4: 批处理派单（召回、硬过滤、策略费用、KM）

**Files:**
- Modify: `crates/sim/src/night/dispatch.rs`
- Modify: `crates/sim/src/night/driver.rs`（`DriverRun.idle_since`、`finish`）
- Modify: `crates/sim/src/night.rs`（`Night.next_batch`、`step()` 的派单块、`DriverRun` 字面量、现有测试）

- [ ] **Step 1: `DriverRun` 加 `idle_since`**

`crates/sim/src/night/driver.rs` 的 `pub struct DriverRun` 里 `pub leave_after: bool,` 后加：

```rust
    /// 上次送完单（或开工）的时刻，「久未接单优先」策略用（规格 §4.2）。
    pub idle_since: f64,
```

所有 `driver::DriverRun { ... }` 字面量（`grep -n "DriverRun {" crates/sim/src -r`：`night.rs` 的 `Night::new` 和测试里的几处）补上：
- `Night::new` 里：`idle_since: cfg().night.night_start as f64 + seq as f64 * 1.2,`（和 `wait` 一致，开工时刻）
- 测试里：`idle_since: n.t,`（或那段代码里当时的时刻变量）

`driver::finish` 里，司机送完单、状态切回空闲/回城的地方（函数末尾设置 `d.state` 的那段），加：

```rust
    n.drivers[di].idle_since = n.t;
```

- [ ] **Step 2: 写失败的测试**

在 `crates/sim/src/night.rs` 的 `mod dec_tests`（`same_distance_auto_dispatch_prefers_higher_tier` 所在的模块，有 `fresh_night` 和 `mk_order`）里，加一个辅助函数和新测试：

```rust
    /// 推进到下一个批处理窗边界（含）为止，返回推进了几个 tick。
    fn step_to_batch(n: &mut Night) -> u32 {
        let target = n.next_batch;
        let mut k = 0;
        while n.t + 1e-9 < target {
            step(n);
            k += 1;
        }
        k
    }

    fn idle_at(n: &mut Night, tiles: &[u32]) {
        n.drivers.truncate(tiles.len());
        for (d, &t) in n.drivers.iter_mut().zip(tiles) {
            d.state = driver::DrState::Idle;
            d.wait = 0.0;
            d.fat = 0.0;
            d.agent = driver::Agent::at(t);
            d.idle_since = n.t;
        }
    }

    #[test]
    fn orders_wait_for_the_batch_boundary() {
        let mut n = fresh_night(41);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.orders = vec![mk_order(1, OrderState::Wait, n.t, None, None)];
        let w = cfg().dispatch.batch_win;
        assert_eq!(n.next_batch, cfg().night.night_start as f64 + w);
        step(&mut n); // 18:00.25，不在窗边界
        assert_eq!(n.orders[0].state, OrderState::Wait, "窗中间不派");
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Pick, "到窗边界一起派");
        assert_eq!(n.next_batch, cfg().night.night_start as f64 + 2.0 * w);
    }

    #[test]
    fn batch_minimises_total_pickup_not_first_come() {
        // 两张单、两个司机：贪心按订单顺序会让 1 号单抢走 2 号单唯一够得着的司机。
        let mut n = fresh_night(42);
        let c = city();
        let (a, b) = (c.venues[0], c.venues[1]);
        let a_ent = c.lots[a].ent;
        let b_ent = c.lots[b].ent;
        // 司机 0 站在 a 场所门口，司机 1 站在 b 场所门口
        idle_at(&mut n, &[a_ent, b_ent]);
        let mut o1 = mk_order(1, OrderState::Wait, n.t, None, None);
        o1.v = b; // 1 号单在 b
        let mut o2 = mk_order(2, OrderState::Wait, n.t, None, None);
        o2.v = a; // 2 号单在 a
        n.orders = vec![o1, o2];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].d, Some(1), "b 的单给站在 b 的司机");
        assert_eq!(n.orders[1].d, Some(0), "a 的单给站在 a 的司机");
    }

    #[test]
    fn tired_driver_is_not_sent_on_a_long_trip() {
        let mut n = fresh_night(43);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.st.drivers[n.drivers[0].idx].orders = 40; // 黄金，资格够
        n.st.drivers[n.drivers[0].idx].stars = 4.85;
        n.drivers[0].fat = 0.95;
        let mut long = mk_order(1, OrderState::Wait, n.t, None, None);
        long.kind = OrderKind::Long;
        long.km = 60.0;
        n.orders = vec![long];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Wait, "疲劳 0.95 跑不完 60 km");
    }

    #[test]
    fn no_remote_driver_skips_remote_orders_only() {
        let mut n = fresh_night(44);
        let ent = city().lots[0].ent;
        idle_at(&mut n, &[ent]);
        n.st.drivers[n.drivers[0].idx].no_remote = true;
        let mut far = mk_order(1, OrderState::Wait, n.t, None, None);
        far.km = cfg().dispatch.remote_km + 1.0;
        n.orders = vec![far];
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Wait, "偏远单不派给他");
        n.orders[0].km = cfg().dispatch.remote_km - 1.0;
        step_to_batch(&mut n);
        assert_eq!(n.orders[0].state, OrderState::Pick, "近单照派");
    }

    /// 两个司机：0 号离单子近一些，1 号远一些。返回派给了谁。
    fn near_vs_far(strategy: &str, setup: impl Fn(&mut Night)) -> Option<usize> {
        let mut n = fresh_night(45);
        let c = city();
        let v = c.venues[0];
        let ent = c.lots[v].ent;
        // 找一个离场所入口 3–6 格的可走格当「远一点」的位置
        let f = n.paths.field(ent).clone();
        let far = (0..f.len()).find(|&i| (3..=6).contains(&f[i])).expect("有 3–6 格外的格子") as u32;
        idle_at(&mut n, &[ent, far]);
        n.st.dispatch_strategy = strategy.into();
        for d in &n.drivers {
            let m = &mut n.st.drivers[d.idx];
            m.stars = 4.6;
            m.orders = 0; // 都是青铜，等级减免相同
        }
        setup(&mut n);
        let mut o = mk_order(1, OrderState::Wait, n.t, None, None);
        o.v = v;
        n.orders = vec![o];
        step_to_batch(&mut n);
        n.orders[0].d
    }

    #[test]
    fn strategies_change_who_gets_the_order() {
        assert_eq!(near_vs_far("nearest", |_| {}), Some(0));
        // 高分保口碑：远一点的那个是 ★5.0（但仍是青铜：单数 0）
        assert_eq!(
            near_vs_far("quality", |n| {
                let i = n.drivers[1].idx;
                n.st.drivers[i].stars = 5.0;
            }),
            Some(1)
        );
        // 久未接单优先：远一点的那个已经空了 20 分钟，近的刚送完
        assert_eq!(
            near_vs_far("idle", |n| {
                n.drivers[1].idle_since = n.t - 20.0;
            }),
            Some(1)
        );
    }

    #[test]
    fn batch_is_deterministic() {
        let run = || {
            let mut n = fresh_night(46);
            for _ in 0..400 {
                step(&mut n);
            }
            (n.stats.done, n.stats.lost, n.orders.iter().map(|o| (o.id, o.d)).collect::<Vec<_>>())
        };
        assert_eq!(run(), run());
    }
```

先看一眼 `same_distance_auto_dispatch_prefers_higher_tier` 所在模块里 `fresh_night`、`mk_order`、`city`、`cfg`、`OrderKind` 是否都已 `use`，缺的补上。

- [ ] **Step 3: 跑测试确认失败**

Run: `cargo test -p sim night::dec_tests`
Expected: 编译失败，`no field next_batch on type Night`

- [ ] **Step 4: `Night` 加 `next_batch`**

`crates/sim/src/night.rs` 的 `pub struct Night` 里 `pub call_cd: Vec<f64>,` 后加：

```rust
    /// 下一个批处理派单的时刻（游戏分钟；规格 §2）。
    pub next_batch: f64,
```

`Night::new` 的字面量里 `call_cd: vec![0.0; SLOTS as usize],` 后加：

```rust
            next_batch: cfg().night.night_start as f64 + cfg().dispatch.batch_win,
```

- [ ] **Step 5: 实现 `dispatch.rs`**

把 `crates/sim/src/night/dispatch.rs` 整个换成：

```rust
//! 批处理派单（规格 2026-11-21-dispatch-matching.md §2–§4）。
//!
//! 每 `dispatch.batch_win` 分钟跑一次：
//! 1. 召回：空闲司机按 grid_cell 分桶，每张等着的单只看曼哈顿半径 R 内的桶；
//! 2. 硬过滤：空闲、ETA 上限、等级门槛、体力、不接偏远单；
//! 3. 费用：ETA − 等级减免 − 策略减免，转成整数（加平局序号）；
//! 4. KM 求「派出单数最多、总费用最小」；逐对 driver::assign。
//! 全程不消耗随机数。

use super::{driver, km, Night, OrderKind, OrderState};
use crate::config::cfg;
use crate::rules::city::city;
use crate::rules::constants::MAP_W;
use crate::rules::tiers::{tier_def, DriverTier};

/// 玩家可选的派单策略 key。
pub const STRATEGIES: &[&str] = &["nearest", "quality", "idle"];

/// 费用的整数精度：1 = 0.0001 分钟。
const SCALE: f64 = 10_000.0;

/// 到窗边界就跑一次批处理。在 `step()` 里每 tick 调用。
pub fn maybe_run(n: &mut Night) {
    if n.t + 1e-9 >= n.next_batch {
        run_batch(n);
        n.next_batch += cfg().dispatch.batch_win;
    }
}

/// 偏远单：长途，或公里数 ≥ remote_km。
pub fn is_remote(kind: OrderKind, km: f64) -> bool {
    kind == OrderKind::Long || km >= cfg().dispatch.remote_km
}

/// 预计本单疲劳（规格 §3.2）：接驾骑车 0.00175/分钟 + 开车 0.0020/分钟。
pub fn est_fatigue(pickup_min: f64, km: f64, wxd_car: f64) -> f64 {
    let drive_min = km / (driver::spd_car(wxd_car) * cfg().night.km_per_tile);
    0.00175 * pickup_min + 0.0020 * drive_min
}

/// 策略减免（分钟）。
fn strategy_bonus(strategy: &str, stars: f64, idle_min: f64) -> f64 {
    let d = &cfg().dispatch;
    match strategy {
        "quality" => d.quality_k * ((stars - 4.5) / 0.5).clamp(0.0, 1.0),
        "idle" => d.idle_k * idle_min.clamp(0.0, d.idle_cap),
        _ => 0.0,
    }
}

/// 跑一次批处理派单。
pub fn run_batch(n: &mut Night) {
    let c = city();
    let cap = cfg().night.auto_range * (1.0 + 0.3 * n.buff_n("eyes"));
    let fat_cap = cfg().dispatch.fat_cap;
    let strategy = n.st.dispatch_strategy.clone();

    // 空闲司机
    let free: Vec<usize> = (0..n.drivers.len()).filter(|&di| driver::avail(&n.drivers[di])).collect();
    if free.is_empty() {
        return;
    }
    // 召回半径：ETA 上限 × 全队最快骑车速度（疲劳 0、有电动车按电动车）
    let vmax = free
        .iter()
        .map(|&di| {
            let m = &n.st.drivers[n.drivers[di].idx];
            driver::spd_bike(m.ebike, n.wxd.bike, m.skill, 0.0)
        })
        .fold(0.0f64, f64::max);
    let radius = (cap * vmax).ceil() as i32;
    // 分桶：key = (bx, by)，值 = 司机下标（按下标升序）
    let cell = cfg().dispatch.grid_cell as i32;
    let mut buckets: std::collections::BTreeMap<(i32, i32), Vec<usize>> = std::collections::BTreeMap::new();
    for &di in &free {
        let t = n.drivers[di].agent.cur_tile() as i32;
        buckets.entry(((t % MAP_W as i32) / cell, (t / MAP_W as i32) / cell)).or_default().push(di);
    }

    // 池里的单（按订单在列表里的顺序，序号即平局用的行号）
    let pool: Vec<usize> = (0..n.orders.len()).filter(|&oi| n.orders[oi].state == OrderState::Wait).collect();
    if pool.is_empty() {
        return;
    }

    // 可行边：(池内序号, free 内序号, 费用分钟)
    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    for (pi, &oi) in pool.iter().enumerate() {
        let o = &n.orders[oi];
        let lot = &c.lots[o.v];
        let (ox, oy) = (lot.ex as i32, lot.ey as i32);
        let f = n.paths.field(lot.ent).clone();
        let (bx0, bx1) = ((ox - radius).max(0) / cell, (ox + radius) / cell);
        let (by0, by1) = ((oy - radius).max(0) / cell, (oy + radius) / cell);
        for (&(bx, by), list) in buckets.range((bx0, by0)..=(bx1, by1)) {
            if by < by0 || by > by1 {
                continue; // BTreeMap 按 (bx, by) 排序，range 会带出同 bx 下越界的 by
            }
            let _ = bx;
            for &di in list {
                let d = &n.drivers[di];
                let m = &n.st.drivers[d.idx];
                let tier = m.tier();
                // 等级门槛（现有规则）
                if (o.kind == OrderKind::Vip && !(tier >= DriverTier::Gold && d.fat <= 0.6))
                    || (o.kind == OrderKind::Long && tier < DriverTier::Gold)
                {
                    continue;
                }
                // 不接偏远单
                if m.no_remote && is_remote(o.kind, o.km) {
                    continue;
                }
                let tiles = f[d.agent.cur_tile() as usize];
                if tiles < 0 {
                    continue;
                }
                let eta = f64::from(tiles) / driver::spd_bike(m.ebike, n.wxd.bike, m.skill, d.fat);
                if eta > cap {
                    continue;
                }
                // 体力
                if d.fat + est_fatigue(eta, o.km, n.wxd.car) > fat_cap {
                    continue;
                }
                let bonus = tier_def(tier).dispatch_bonus + strategy_bonus(&strategy, m.stars, n.t - d.idle_since);
                let fi = free.iter().position(|&x| x == di).expect("di 在 free 里");
                edges.push((pi, fi, eta - bonus));
            }
        }
    }
    if edges.is_empty() {
        return;
    }

    // 整数费用矩阵：行 = 较少的一边。
    let (np, nf) = (pool.len(), free.len());
    let rows_are_orders = np <= nf;
    let (r, cnum) = if rows_are_orders { (np, nf) } else { (nf, np) };
    let tb = (np * nf) as i64; // 平局序号的进位
    // BIG：比任何一组真实费用的差都大，保证多派一单永远更优。
    let max_abs = edges.iter().map(|e| e.2.abs()).fold(0.0f64, f64::max);
    let big = ((max_abs * SCALE).ceil() as i64 + 1) * tb * (r as i64 + 1) * 2;
    let mut mat = vec![vec![0i64; cnum]; r];
    let mut feasible = vec![vec![false; cnum]; r];
    for &(pi, fi, cost) in &edges {
        let tie = (pi * nf + fi) as i64;
        let v = (cost * SCALE).round() as i64 * tb + tie - big;
        let (i, j) = if rows_are_orders { (pi, fi) } else { (fi, pi) };
        mat[i][j] = v;
        feasible[i][j] = true;
    }
    let assign = km::solve_min(&mat);

    // 逐对派单（按订单 id 升序，保证调用顺序确定）
    let mut pairs: Vec<(u32, usize)> = Vec::new();
    for (i, &j) in assign.iter().enumerate() {
        if !feasible[i][j] {
            continue;
        }
        let (pi, fi) = if rows_are_orders { (i, j) } else { (j, i) };
        pairs.push((n.orders[pool[pi]].id, free[fi]));
    }
    pairs.sort_unstable();
    for (oid, di) in pairs {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("SIM_EV_LOG").is_some() {
            eprintln!("ev t={} batch order={} di={}", n.t, oid, di);
        }
        driver::assign(n, oid, di);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_and_fatigue_helpers() {
        assert!(is_remote(OrderKind::Long, 3.0));
        assert!(is_remote(OrderKind::Normal, cfg().dispatch.remote_km));
        assert!(!is_remote(OrderKind::Vip, cfg().dispatch.remote_km - 0.1));
        // 60 km 长途在晴天：开车 60 / (3 × 0.25) = 80 分钟 → 0.16，加接驾 10 分钟 0.0175
        let f = est_fatigue(10.0, 60.0, 1.0);
        assert!((f - 0.1775).abs() < 1e-9, "{f}");
    }

    #[test]
    fn strategy_bonus_is_capped() {
        assert_eq!(strategy_bonus("nearest", 5.0, 99.0), 0.0);
        assert!((strategy_bonus("quality", 5.0, 0.0) - cfg().dispatch.quality_k).abs() < 1e-9);
        assert_eq!(strategy_bonus("quality", 4.4, 0.0), 0.0);
        let cap = cfg().dispatch.idle_k * cfg().dispatch.idle_cap;
        assert!((strategy_bonus("idle", 4.6, 999.0) - cap).abs() < 1e-9);
    }
}
```

注意：
- `buckets.range((bx0, by0)..=(bx1, by1))` 按字典序取，会把 `bx` 在范围内、`by` 越界的桶也带出来，所以循环里要再判 `by`。`bx` 不用再判。
- `MAP_W` 是 `u32`（`rules/constants.rs:9`），和 `cur_tile()` 同类型，上面的 `as i32` 转换就是为此。
- `tier_def` 的路径按 `night.rs` 顶部现有 `use` 改。

- [ ] **Step 6: `step()` 换掉贪心块**

`crates/sim/src/night.rs` 的 `step()` 里，从注释 `// 自动派单（小周）：从第 1 晚起常开` 开始、到外层 `{ ... }` 结束（约 635–697 行）整块删掉，换成：

```rust
    // 自动派单（小周）：每个批处理窗把等着的单一起派（规格 2026-11-21 §2–§4）。
    dispatch::maybe_run(n);
```

文件顶部如果有只给旧贪心块用的 `use`（比如 `tier_def`），按 clippy 提示删掉。

- [ ] **Step 7: 修现有测试**

现有依赖「`step()` 一次就派出去」的测试要改成推进到窗边界。先跑：

Run: `cargo test -p sim 2>&1 | grep -E "FAILED|panicked" | head -30`

逐个处理：
- `same_distance_auto_dispatch_prefers_higher_tier`：把 `step(&mut n);` 换成 `step_to_batch(&mut n);`（它和新测试在同一个模块，可以直接用）。
- `first_night_without_any_input_completes_orders_via_auto_dispatch` 等跑整晚的：一般不用改；断言里如果写死了具体完单数，改成新的实际值，并在提交说明里写「批处理后完单数从 X 变 Y」。
- 别的模块里的 `fresh_night` 测试如果也只 `step()` 一次就看派单：在那个模块里同样定义一个 `step_to_batch`（复制 Step 2 的函数体）后替换。

- [ ] **Step 8: 跑测试确认通过**

Run: `cargo test -p sim`
Expected: 全部 PASS（golden 测试会因 `SIM_VERSION` 没变但结果变了而失败——这一步允许 `--test golden` 失败，Task 9 统一升版本、更新黄金用例）

Run: `cargo test -p sim --lib`
Expected: 全部 PASS

- [ ] **Step 9: 提交**

```bash
git add crates/sim/src/night.rs crates/sim/src/night/dispatch.rs crates/sim/src/night/driver.rs
git commit -m "Sim: 自动派单改为批处理——召回、硬过滤（体力/偏远单）、三种策略、KM 全局匹配"
```

---

### Task 5: 干坐惩罚

**Files:**
- Modify: `crates/sim/src/types.rs`（`NightSummary.starved`）
- Modify: `crates/sim/src/night.rs`（`end_night` 的司机循环、测试）

- [ ] **Step 1: 写失败的测试**

在 `night.rs` 里已有 `end_night` 相关测试的模块（比如 `tier_take_overrides_commission_morale_and_accumulates_orders` 所在模块）加：

```rust
    #[test]
    fn starved_driver_loses_morale_at_end_of_night() {
        let mut n = fresh_night(51);
        n.drivers.truncate(2);
        // 两人都在岗一整晚；0 号只跑了 2 单，1 号跑了 6 单
        n.stats.work_t = 0.0;
        n.drivers[0].trips = 2;
        n.drivers[1].trips = 6;
        for d in &mut n.drivers {
            d.earn = 150.0; // 收入在 80–260 之间，不吃收入的士气加减
            d.fat = 0.5;
        }
        n.t = cfg().night.night_end as f64; // 在岗满 12 小时
        let m0 = n.st.drivers[n.drivers[0].idx].morale;
        let m1 = n.st.drivers[n.drivers[1].idx].morale;
        end_night(&mut n);
        let d0 = n.st.drivers[n.drivers[0].idx].morale - m0;
        let d1 = n.st.drivers[n.drivers[1].idx].morale - m1;
        assert_eq!(d0 - d1, -cfg().dispatch.starve_morale, "干坐的多扣 starve_morale");
        assert_eq!(n.summary.starved, 1);
    }
```

如果 `end_night` 对司机离职、裁员有副作用导致 `n.drivers[0].idx` 失效，改成先记下 `idx` 再比较。

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo test -p sim starved_driver_loses_morale`
Expected: 编译失败，`no field starved`

- [ ] **Step 3: 实现**

`crates/sim/src/types.rs` 的 `NightSummary` 末尾加：

```rust
    /// 今晚在岗满 starve_min_hours 却完单不到 starve_trips 的司机数（规格 §4.4）。
    #[serde(default)]
    pub starved: u32,
    /// 今晚被商圈溢价劝退的单数（规格 §5.5）。
    #[serde(default)]
    pub surge_quit: u32,
```

（`surge_quit` 先加上，Task 6 填值。）`NightSummary` 如果有 `Default` 以外的字面量构造，补这两个字段为 0。

`crates/sim/src/night.rs` 的 `end_night` 司机循环里，`let plat_dm = ...;` 之后、`m.morale = (...)` 之前加：

```rust
        // 干坐惩罚（规格 §4.4）：在岗满 starve_min_hours、完单不到 starve_trips。
        // 在岗时长 = 收工时刻 − 开工时刻（开工时刻 = 开夜 + 错峰等待），请假/早退的按当时刻算。
        let dcfg = &cfg().dispatch;
        let on_hours = (n.t - (cfg().night.night_start as f64 + start_wait[i])) / 60.0;
        let starve = if on_hours >= dcfg.starve_min_hours && trips < dcfg.starve_trips {
            starved += 1;
            -dcfg.starve_morale
        } else {
            0
        };
```

并把 `m.morale = (m.morale + dm + i64::from(bump) + plat_dm).clamp(0, 100);` 改成：

```rust
        m.morale = (m.morale + dm + i64::from(bump) + plat_dm + starve).clamp(0, 100);
```

循环之前准备 `start_wait` 和计数（`n.drivers[i].wait` 在夜里会被减到 0，所以从 `idle_since` 的初值取不到；开工错峰是 `seq * 1.2`，`seq` 就是 `n.drivers` 里的下标顺序）：

```rust
    let start_wait: Vec<f64> = (0..n.drivers.len()).map(|i| i as f64 * 1.2).collect();
    let mut starved = 0u32;
```

循环之后：

```rust
    n.summary.starved = starved;
    if starved > 0 {
        n.summary.notes.push(format!(
            "{}：昨晚有 {} 个兄弟干坐了一宿，单子没几张，心里不痛快。",
            crate::rules::characters::DISPATCHER_NAME,
            starved
        ));
    }
```

`borrow` 冲突：循环里 `let m = &mut n.st.drivers[idx];` 借了 `n`，`n.t` 要在循环前取出：`let t_end = n.t;`，循环里用 `t_end`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo test -p sim --lib`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/sim/src/types.rs crates/sim/src/night.rs client/src/api/gen
git commit -m "Sim: 干坐惩罚——在岗满 4 小时完单不到 3 单的司机收工士气 −6"
```

---

### Task 6: 商圈动态溢价（扫描、档位、计价、劝退）

**Files:**
- Create: `crates/sim/src/night/surge.rs`
- Modify: `crates/sim/src/night.rs`（`pub mod surge;`、`Night.surge`、`NightStats.surge_quit`、`step()` 调用、`end_night` 填 summary）
- Modify: `crates/sim/src/night/spawn.rs`（车费、劝退、最近生成）

- [ ] **Step 1: 写 `surge.rs` 的骨架和失败的测试**

```rust
//! 商圈动态溢价（规格 2026-11-21-dispatch-matching.md §5）。
//! 每 surge_win 分钟按 12 个商圈槽扫一次供需比，档位升降带迟滞；
//! 订单生成时乘当前档位，并按价格敏感度抽一次劝退。

use super::{driver, Night, OrderKind, OrderState, SLOTS};
use crate::config::cfg;
use crate::rules::city::city;
use crate::rules::constants::MAP_W;

/// 每个商圈槽的溢价状态。
#[derive(Debug, Clone)]
pub struct SurgeState {
    /// 当前档位下标（指向 dispatch.surge_levels）。
    pub level: Vec<usize>,
    /// 最近 recent_win 分钟内本槽新生成订单的时刻。
    pub recent: Vec<Vec<f64>>,
    /// 下一次扫描的时刻。
    pub next_scan: f64,
}

impl SurgeState {
    pub fn new() -> SurgeState {
        SurgeState {
            level: vec![0; SLOTS as usize],
            recent: vec![Vec::new(); SLOTS as usize],
            next_scan: cfg().night.night_start as f64 + cfg().dispatch.surge_win,
        }
    }
}

/// 某槽当前的溢价倍数。
pub fn mult_of_slot(n: &Night, slot: usize) -> f64 {
    cfg().dispatch.surge_levels[n.surge.level[slot]]
}

/// 上限对应的最高档位下标。
fn cap_level(cap: f64) -> usize {
    let lv = &cfg().dispatch.surge_levels;
    lv.iter().rposition(|&x| x <= cap + 1e-9).unwrap_or(0)
}

/// 一次扫描的升降档规则：返回新档位。
pub fn next_level(cur: usize, ratio: f64, cap: f64) -> usize {
    let d = &cfg().dispatch;
    let top = cap_level(cap);
    let lv = if ratio >= d.surge_up {
        cur + 1
    } else if ratio <= d.surge_down {
        cur.saturating_sub(1)
    } else {
        cur
    };
    lv.min(top)
}

/// 劝退概率（规格 §5.5）。
pub fn quit_p(kind: OrderKind, m: f64) -> f64 {
    let d = &cfg().dispatch;
    let sens = match kind {
        OrderKind::Normal => d.sens_normal,
        OrderKind::Vip => d.sens_vip,
        OrderKind::Long => d.sens_long,
    };
    (sens * d.surge_quit_k * (m - 1.0)).clamp(0.0, 1.0)
}

/// 天气加价 × 商圈溢价，再按总封顶截断。
pub fn total_mult(weather: f64, zone: f64) -> f64 {
    (weather * zone).min(cfg().dispatch.surge_total_cap.max(weather))
}

/// 到点就扫一次。在 `step()` 里每 tick 调用。
pub fn maybe_scan(n: &mut Night) {
    if n.t + 1e-9 >= n.surge.next_scan {
        scan(n);
        n.surge.next_scan += cfg().dispatch.surge_win;
    }
}

fn scan(n: &mut Night) {
    let _ = (driver::avail, OrderState::Wait, MAP_W, city);
    unimplemented!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_step_one_at_a_time_with_hysteresis_and_cap() {
        let d = &cfg().dispatch;
        assert_eq!(next_level(0, d.surge_up, 1.5), 1, "升一档");
        assert_eq!(next_level(1, 99.0, 1.5), 2, "每次最多升一档");
        assert_eq!(next_level(2, (d.surge_up + d.surge_down) / 2.0, 1.5), 2, "中间不动");
        assert_eq!(next_level(2, d.surge_down, 1.5), 1, "降一档");
        assert_eq!(next_level(0, d.surge_down, 1.5), 0, "不会低于 1.0");
        assert_eq!(next_level(2, 99.0, 1.2), 2, "×1.2 封顶 = 下标 2");
        assert_eq!(next_level(3, 99.0, 1.2), 2, "上限调低后立刻压回");
        assert_eq!(next_level(0, 99.0, 1.0), 0, "上限 1.0 = 关");
    }

    #[test]
    fn quit_probability_by_kind() {
        assert!((quit_p(OrderKind::Normal, 1.3) - 0.45).abs() < 1e-9);
        assert!((quit_p(OrderKind::Vip, 1.3) - 0.135).abs() < 1e-9);
        assert_eq!(quit_p(OrderKind::Normal, 1.0), 0.0);
    }

    #[test]
    fn weather_and_zone_multiply_under_total_cap() {
        assert!((total_mult(1.0, 1.2) - 1.2).abs() < 1e-9);
        assert!((total_mult(1.3, 1.2) - 1.56).abs() < 1e-9);
        assert!((total_mult(1.3, 1.5) - cfg().dispatch.surge_total_cap).abs() < 1e-9);
    }
}
```

`crates/sim/src/night.rs`：
- 加 `pub mod surge;`
- `pub struct Night` 里 `pub next_batch: f64,` 后加 `pub surge: surge::SurgeState,`，`Night::new` 字面量里加 `surge: surge::SurgeState::new(),`
- `NightStats` 末尾加 `/// 被商圈溢价劝退的单数（规格 §5.5）。\n    pub surge_quit: u32,`

- [ ] **Step 2: 跑测试确认纯函数通过**

Run: `cargo test -p sim night::surge`
Expected: 3 个测试 PASS（`scan` 还没被调用）

- [ ] **Step 3: 写扫描的失败测试**

在 `surge.rs` 的 `mod tests` 里加：

```rust
    use crate::night::tests_support::{fresh_night_for_tests, mk_wait_order};

    #[test]
    fn scan_raises_level_where_orders_pile_up() {
        let mut n = fresh_night_for_tests(61);
        n.st.surge_cap = 1.5;
        // 所有司机下线：每个槽供给 0（按 0.5 算）
        for d in &mut n.drivers {
            d.state = driver::DrState::Off;
        }
        let v = city().venues[0];
        let slot = crate::night::turf_slot_of_lot(v);
        // 本槽堆 1 张等着的单：D = 1，r = 1 / 0.5 = 2 → 升档
        n.orders = vec![mk_wait_order(1, v, n.t)];
        scan(&mut n);
        assert_eq!(n.surge.level[slot], 1);
        let other = (slot + 1) % SLOTS as usize;
        assert_eq!(n.surge.level[other], 0, "别的槽不动");
        // 单子没了：r = 0 → 降档
        n.orders.clear();
        scan(&mut n);
        assert_eq!(n.surge.level[slot], 0);
    }
```

为了让 `surge.rs` 的测试能造夜晚，在 `crates/sim/src/night.rs` 加一个只在测试编译的模块（放在文件末尾）：

```rust
#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;

    /// 新公司第 1 晚的夜晚，保证至少 4 个司机在线。
    /// 和 night.rs 测试模块里现有的 `fn fresh_night`（约 2834 行）同一份代码：搬过来以后，
    /// 原来的 `fresh_night` 改成一行 `super::tests_support::fresh_night_for_tests(seed)`，不留两份。
    pub fn fresh_night_for_tests(seed: u32) -> Night {
        let mut s = crate::types::new_state();
        for d in &mut s.drivers {
            d.nights = 1;
            d.last_earn = 400;
        }
        let mut n = Night::new(s, NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }, seed);
        if n.drivers.len() < 4 {
            let c = city();
            for idx in 0..4 {
                if !n.drivers.iter().any(|d| d.idx == idx) {
                    n.drivers.push(driver::DriverRun {
                        idx,
                        state: driver::DrState::Idle,
                        agent: driver::Agent::at(c.exits[(idx * 7) % c.exits.len()]),
                        fat: 0.0,
                        earn: 0.0,
                        trips: 0,
                        order: None,
                        wait: 0.0,
                        rest_until: 0.0,
                        away_until: 0.0,
                        away_to: String::new(),
                        ret_tile: None,
                        home: None,
                        leave_after: false,
                        idle_since: n.t,
                    });
                }
            }
            n.drivers.sort_by_key(|d| d.idx);
        }
        n
    }

    /// 一张在场所 v 等着的普通单。
    pub fn mk_wait_order(id: u32, v: usize, t0: f64) -> Order {
        Order {
            id,
            kind: OrderKind::Normal,
            v,
            dest_name: "测试目的地".into(),
            dest_ent: 0,
            path: vec![0, 1, 2],
            km: 5.0,
            fare: 50,
            pat: 16.0,
            t0,
            state: OrderState::Wait,
            d: None,
            car: 0,
            t_p: None,
            care: false,
            surge: 1.0,
        }
    }
}
```

（`Order.surge` 在 Step 5 加；现有 `fresh_night` 如果不是这个口径，照它的写法改 `fresh_night_for_tests`。）

- [ ] **Step 4: 跑测试确认失败**

Run: `cargo test -p sim scan_raises_level`
Expected: 编译失败（`Order` 没有 `surge` 字段）或 `not implemented`

- [ ] **Step 5: `Order.surge` 字段**

`crates/sim/src/night.rs` 的 `pub struct Order` 末尾加：

```rust
    /// 生成时的商圈溢价倍数（1.0 = 没溢价；规格 §5.4）。
    pub surge: f64,
```

所有 `Order { ... }` 字面量补 `surge: 1.0,`（`grep -rn "care: false" crates/sim/src`：`spawn.rs` 和测试里的 `mk_order`）。

- [ ] **Step 6: 实现 `scan`**

把 `scan` 换成：

```rust
fn scan(n: &mut Night) {
    let d = &cfg().dispatch;
    let c = city();
    let t = n.t;
    // 最近 recent_win 分钟的生成记录
    for r in &mut n.surge.recent {
        r.retain(|&t0| t - t0 <= d.recent_win);
    }
    // 每槽的场所入口坐标
    let mut slot_venues: Vec<Vec<(i32, i32)>> = vec![Vec::new(); SLOTS as usize];
    for &v in &c.venues {
        slot_venues[super::turf_slot_of_lot(v)].push((c.lots[v].ex as i32, c.lots[v].ey as i32));
    }
    let near = |tile: u32, pts: &[(i32, i32)], r: i32| {
        let (x, y) = ((tile % MAP_W) as i32, (tile / MAP_W) as i32);
        pts.iter().any(|&(px, py)| (px - x).abs() + (py - y).abs() <= r)
    };
    let cap = n.st.surge_cap;
    let mut raised: Vec<usize> = Vec::new();
    for slot in 0..SLOTS as usize {
        let waiting = n
            .orders
            .iter()
            .filter(|o| o.state == OrderState::Wait && super::turf_slot_of_lot(o.v) == slot)
            .count() as f64;
        let demand = waiting + d.recent_w * n.surge.recent[slot].len() as f64;
        let supply = n
            .drivers
            .iter()
            .filter(|dr| {
                driver::avail(dr)
                    && (dr.home.is_some_and(|h| super::turf_slot_of_lot(h) == slot)
                        || near(dr.agent.cur_tile(), &slot_venues[slot], d.supply_tiles))
            })
            .count() as f64;
        let ratio = demand / supply.max(0.5);
        let cur = n.surge.level[slot];
        let nxt = next_level(cur, ratio, cap);
        if nxt > cur {
            raised.push(slot);
        }
        n.surge.level[slot] = nxt;
    }
    // 升档广播（规格 §5.5）：附近 Idle（不含 Returning）的空闲司机重选蹲守点
    for slot in raised {
        let movers: Vec<usize> = (0..n.drivers.len())
            .filter(|&di| {
                let dr = &n.drivers[di];
                matches!(dr.state, driver::DrState::Idle)
                    && driver::avail(dr)
                    && near(dr.agent.cur_tile(), &slot_venues[slot], d.surge_broadcast_tiles)
            })
            .collect();
        for di in movers {
            driver::send_to_hot(n, di);
        }
    }
}
```

删掉 Step 1 骨架里那行 `let _ = (...)`。

`step()` 里，`dispatch::maybe_run(n);` 的**前面**加：

```rust
    // 商圈溢价扫描（规格 §5）：先定档位，再派单。
    surge::maybe_scan(n);
```

- [ ] **Step 7: 接进订单生成**

`crates/sim/src/night/spawn.rs` 的 `spawn_order`：

1. 把 `let slot = super::turf_slot_of_lot(v) as u32;`（在 `fare_f` 之后）挪到 `let plan = n.st.effective_fare_plan();` 之前，并在它后面加：

```rust
    let zone_m = super::surge::mult_of_slot(n, slot as usize);
    let weather_m = if n.ops_on("surge") && n.bad_wx { 1.3 } else { 1.0 };
    let surge_m = super::surge::total_mult(weather_m, zone_m);
```

2. `fare_f` 那一串乘法里，把 `* (if n.ops_on("surge") && n.bad_wx { 1.3 } else { 1.0 });` 换成 `* surge_m;`。

3. `n.trace.push(SpawnRec { ... });` 之后、`n.orders.push(Order { ... })` 之前加：

```rust
    // 商圈溢价的劝退（规格 §5.5）：只有溢价的槽才抽随机数，平常夜晚的随机流不变。
    n.surge.recent[slot as usize].push(n.last_min);
    if zone_m > 1.0 {
        let p = super::surge::quit_p(kind, zone_m);
        if n.rng.frac() < p {
            n.stats.surge_quit += 1;
            super::driver::rate(n, cfg().dispatch.surge_quit_score, 0.03);
            n.nid += 1;
            return;
        }
    }
```

（`n.nid += 1` 保证被劝退的单也占一个 id，trace 和 id 一一对应。`cfg` 若未在 spawn.rs 引入，加 `use crate::config::cfg;`。）

4. `Order { ... }` 字面量里加 `surge: zone_m,`。

`end_night` 里填 summary（在设置 `n.summary.starved` 的旁边）：

```rust
    n.summary.surge_quit = n.stats.surge_quit;
```

- [ ] **Step 8: 加一条整晚的测试**

在 `surge.rs` 的 `mod tests` 里加：

```rust
    #[test]
    fn surge_off_keeps_fares_and_rng_stream() {
        // 上限 1.0（关）：档位永远是 0，不抽劝退，没有劝退单
        let mut n = fresh_night_for_tests(62);
        n.st.surge_cap = 1.0;
        for _ in 0..2000 {
            crate::night::step(&mut n);
        }
        assert!(n.surge.level.iter().all(|&l| l == 0));
        assert_eq!(n.stats.surge_quit, 0);
        assert!(n.orders.iter().all(|o| o.surge == 1.0));
    }

    #[test]
    fn surge_on_busy_night_quits_some_orders() {
        // 两个司机、上限 1.5：一晚下来必有商圈升档、有人被劝退
        let mut n = fresh_night_for_tests(63);
        n.st.surge_cap = 1.5;
        n.drivers.truncate(2);
        for _ in 0..2000 {
            crate::night::step(&mut n);
        }
        assert!(n.stats.surge_quit > 0);
    }
```

（`night::step` 是 `pub(crate)`，sim crate 内的测试可以直接调用。）

- [ ] **Step 9: 跑测试确认通过**

Run: `cargo test -p sim --lib`
Expected: PASS

- [ ] **Step 10: 提交**

```bash
git add crates/sim/src/night.rs crates/sim/src/night/surge.rs crates/sim/src/night/spawn.rs crates/sim/src/types.rs client/src/api/gen
git commit -m "Sim: 商圈动态溢价——供需扫描、迟滞升降档、车费加价、按价格敏感度劝退、升档广播"
```

---

### Task 7: 溢价热力进蹲守打分 + 快照与规则表

**Files:**
- Modify: `crates/sim/src/night/driver.rs`（`send_to_hot`）
- Modify: `crates/sim/src/stepper.rs`（`Snapshot.surge`）
- Modify: `crates/sim/src/json.rs`（`tables_json` 的 `dispatch`）
- Modify: `client/src/day/tables.ts`（`Tables.dispatch`）

- [ ] **Step 1: 写失败的测试**

`crates/sim/src/night/surge.rs` 的 `mod tests` 加：

```rust
    #[test]
    fn surging_zone_pulls_idle_drivers() {
        // 同一个司机、同一个随机种子：给某个槽 ×1.5 后，蹲守点更常落在这个槽
        let pick = |surge_slot: Option<usize>| {
            let mut hits = 0;
            for seed in 0..60u32 {
                let mut n = fresh_night_for_tests(700 + seed);
                n.drivers.truncate(1);
                if let Some(s) = surge_slot {
                    n.surge.level[s] = cfg().dispatch.surge_levels.len() - 1;
                }
                driver::send_to_hot(&mut n, 0);
                let home = n.drivers[0].home.unwrap();
                if Some(crate::night::turf_slot_of_lot(home)) == surge_slot.or(Some(0)) {
                    hits += 1;
                }
            }
            hits
        };
        assert!(pick(Some(0)) > pick(None), "溢价的槽吸引更多司机");
    }
```

`crates/sim/src/json.rs` 测试（或 `stepper.rs` 的 `snapshot_round_trips_and_exports` 旁边）加：

```rust
    #[test]
    fn tables_json_exposes_dispatch_options() {
        let v: serde_json::Value = serde_json::from_str(&crate::json::tables_json()).unwrap();
        assert_eq!(v["dispatch"]["strategies"].as_array().unwrap().len(), 3);
        assert_eq!(v["dispatch"]["surgeCapOptions"][0], 1.0);
        assert_eq!(v["dispatch"]["remoteKm"], cfg().dispatch.remote_km);
    }
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo test -p sim surging_zone_pulls tables_json_exposes_dispatch`
Expected: 第一个 FAIL（两边一样），第二个 FAIL（`dispatch` 为 null）

- [ ] **Step 3: `send_to_hot` 加溢价分**

`crates/sim/src/night/driver.rs` 的 `send_to_hot` 循环里，`let focus_k = ...;` 之后加：

```rust
        let surge_m = super::surge::mult_of_slot(n, super::turf_slot_of_lot(v));
        let surge_k = cfg().dispatch.surge_pull * (surge_m - 1.0) * 10.0;
```

两个打分公式里 `+ focus_k` 后面都加 `+ surge_k`。注意 `let r = n.rng.frac();` 的位置和次数不变（随机流不变）。

- [ ] **Step 4: 快照加 `surge`**

`crates/sim/src/stepper.rs` 的 `pub struct Snapshot` 末尾加：

```rust
    /// 每个商圈槽当前的溢价倍数（12 项；规格 §5）。
    pub surge: Vec<f64>,
```

`snapshot()` 字面量里加：

```rust
            surge: (0..crate::night::SLOTS as usize).map(|s| crate::night::surge::mult_of_slot(n, s)).collect(),
```

- [ ] **Step 5: `tables_json` 加 `dispatch`**

`crates/sim/src/json.rs` 的 `tables_json` 里，`"alliance": {...},` 之后加：

```rust
        // 调度页签的选项（规格 2026-11-21 §4.2、§5.3）：客户端不留副本。
        "dispatch": {
            "strategies": [
                {"key": "nearest", "n": "就近效率", "d": "接驾总时间最短，丢单最少。"},
                {"key": "quality", "n": "高分保口碑", "d": format!("星级高的司机优先，★5.0 比 ★4.5 多优先 {} 分钟；客人平均多等一会儿。", cfg().dispatch.quality_k)},
                {"key": "idle", "n": "久未接单优先", "d": format!("空着的司机优先，最多优先 {} 分钟；单子摊得匀，防司机流失。", cfg().dispatch.idle_k * cfg().dispatch.idle_cap)},
            ],
            "surgeCapOptions": cfg().dispatch.surge_cap_options,
            "surgeCapDefault": cfg().dispatch.surge_cap_default,
            "remoteKm": cfg().dispatch.remote_km,
            "starveMinHours": cfg().dispatch.starve_min_hours,
            "starveTrips": cfg().dispatch.starve_trips,
        },
```

（策略的 key 列表和 `dispatch::STRATEGIES` 要一致；在上面的测试里补一条 `assert_eq!(v["dispatch"]["strategies"].as_array().unwrap().iter().map(|s| s["key"].as_str().unwrap()).collect::<Vec<_>>(), crate::night::dispatch::STRATEGIES);`。）

`client/src/day/tables.ts` 的 `export interface Tables` 里 `alliance: {...};` 之后加：

```ts
  /** 调度页签（规格 2026-11-21）：策略、溢价上限选项、偏远单公里线、干坐惩罚口径。 */
  dispatch: {
    strategies: { key: "nearest" | "quality" | "idle"; n: string; d: string }[];
    surgeCapOptions: number[];
    surgeCapDefault: number;
    remoteKm: number;
    starveMinHours: number;
    starveTrips: number;
  };
```

- [ ] **Step 6: 跑测试确认通过**

Run: `cargo test -p sim --lib`
Expected: PASS

- [ ] **Step 7: 提交**

```bash
git add crates/sim/src/night/driver.rs crates/sim/src/stepper.rs crates/sim/src/json.rs client/src/day/tables.ts client/src/api/gen
git commit -m "Sim: 溢价热力进蹲守打分；快照带各商圈溢价；规则表带调度选项"
```

---

### Task 8: 客户端——调度页签、不接偏远单拨杆、夜里溢价角标

**Files:**
- Create: `client/src/hud/dispatchPanel.ts`
- Create: `client/tests/dispatch-panel.test.ts`
- Modify: `client/src/day/procure.ts`（`ProcureView`、`procureView`、`renderDriverGroups`）
- Modify: `client/src/main.ts`（`BizTab`、`openBizSheet`、`renderDriverGroups` 的 handler、`renderNightZones`）
- Modify: `client/src/hud/mapMarkers.ts`（`ZoneMarker.surge` 角标）
- Modify: `client/src/night/controller.ts`（`zoneSurge`）

- [ ] **Step 1: 重新出 wasm（前端测试要用新 sim）**

Run: `cd client && npm run build`
Expected: 构建成功

- [ ] **Step 2: 写失败的测试**

`client/tests/dispatch-panel.test.ts`：

```ts
import { describe, expect, it, vi } from "vitest";
import * as sim from "../src/wasm/node/sim.js";
import type { State } from "../src/api/gen";
import { GAMEPLAY } from "./gameplay";

const newState = (): State => JSON.parse(sim.new_state_json()) as State;

describe("经营面板「调度」页签（规格 2026-11-21）", () => {
  it("策略三选一、溢价上限四档都来自 sim 规则表，点了发对应命令", async () => {
    const { dispatchPanelView, renderDispatchPanel } = await import("../src/hud/dispatchPanel");
    const st = newState();
    const v = dispatchPanelView(st, GAMEPLAY);
    expect(v.strategies.map((s) => s.key)).toEqual(["nearest", "quality", "idle"]);
    expect(v.strategies.find((s) => s.active)!.key).toBe("nearest");
    expect(v.caps.map((c) => c.label)).toEqual(["关", "×1.2", "×1.3", "×1.5"]);
    expect(v.caps.find((c) => c.active)!.pct).toBe(Math.round(GAMEPLAY.dispatch.surgeCapDefault * 100));

    const body = document.createElement("div");
    const onStrategy = vi.fn();
    const onCap = vi.fn();
    renderDispatchPanel(body, v, { onSetStrategy: onStrategy, onSetSurgeCap: onCap });
    (body.querySelector("[data-strategy='idle']") as HTMLButtonElement).click();
    expect(onStrategy).toHaveBeenCalledWith("idle");
    (body.querySelector("[data-cap='150']") as HTMLButtonElement).click();
    expect(onCap).toHaveBeenCalledWith(150);
  });

  it("sim 接受面板发出的命令", () => {
    const st = newState();
    const a = JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "setDispatchStrategy", key: "quality" })));
    expect(a.state.dispatchStrategy).toBe("quality");
    const b = JSON.parse(sim.apply_command_json(JSON.stringify(a.state), JSON.stringify({ type: "setSurgeCap", pct: 130 })));
    expect(b.state.surgeCap).toBe(1.3);
  });
});

describe("司机页「不接偏远单」拨杆", () => {
  it("+ 给星最低、还没开的司机开；− 给星最高、开着的司机关", async () => {
    const { procureView } = await import("../src/day/procure");
    const st = newState();
    st.drivers[0]!.stars = 4.6;
    st.drivers[1]!.stars = 4.9;
    const v0 = procureView(st, GAMEPLAY);
    expect(v0.noRemoteCount).toBe(0);
    expect(v0.noRemoteNextId).toBe(st.drivers[0]!.id);
    expect(v0.remoteBackId).toBeNull();

    st.drivers[0]!.noRemote = true;
    st.drivers[1]!.noRemote = true;
    const v1 = procureView(st, GAMEPLAY);
    expect(v1.noRemoteCount).toBe(2);
    expect(v1.remoteBackId).toBe(st.drivers[1]!.id);
  });
});
```

（`sim.new_state_json()` 和 `procureView(st, tables)` 都是现有接口：`crates/sim/src/wasm.rs:36`、`client/src/day/procure.ts:72`。）

- [ ] **Step 3: 跑测试确认失败**

Run: `cd client && npx vitest run tests/dispatch-panel.test.ts`
Expected: FAIL，找不到 `../src/hud/dispatchPanel`

- [ ] **Step 4: 写 `dispatchPanel.ts`**

```ts
// 经营面板「调度」页签（规格 2026-11-21-dispatch-matching.md §4.2、§5.3）：
// 派单策略三选一、商圈溢价上限四档。选项和说明都来自 sim 的 tables_json。

import type { State } from "../api/gen";
import type { Tables } from "../day/tables";

export interface DispatchPanelView {
  strategies: { key: string; n: string; d: string; active: boolean }[];
  caps: { pct: number; label: string; active: boolean }[];
  note: string;
}

export function dispatchPanelView(st: State, tables: Pick<Tables, "dispatch">): DispatchPanelView {
  const t = tables.dispatch;
  const cur = Math.round((st.surgeCap ?? t.surgeCapDefault) * 100);
  return {
    strategies: t.strategies.map((s) => ({ ...s, active: s.key === (st.dispatchStrategy ?? "nearest") })),
    caps: t.surgeCapOptions.map((c) => {
      const pct = Math.round(c * 100);
      return { pct, label: pct === 100 ? "关" : `×${c.toFixed(1)}`, active: pct === cur };
    }),
    note: `商圈单子堆起来、附近没空车时，小周会按档位加价：贵了会劝走一部分客人，也会把附近的空车吸过去。在岗满 ${t.starveMinHours} 小时却不到 ${t.starveTrips} 单的司机，收工会不痛快。`,
  };
}

export function renderDispatchPanel(
  body: HTMLElement,
  v: DispatchPanelView,
  h: { onSetStrategy: (key: string) => void; onSetSurgeCap: (pct: number) => void },
): void {
  const doc = body.ownerDocument;
  const sec = (title: string) => {
    const s = doc.createElement("section");
    s.className = "board-sec";
    const h3 = doc.createElement("h3");
    h3.textContent = title;
    s.append(h3);
    body.append(s);
    return s;
  };

  const s1 = sec("派单策略");
  const list = doc.createElement("div");
  list.className = "ops-list";
  for (const s of v.strategies) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "px-panel ops-card" + (s.active ? " on" : "");
    b.dataset.strategy = s.key;
    const nm = doc.createElement("div");
    nm.className = "ops-name";
    nm.textContent = s.active ? `${s.n}（当前）` : s.n;
    const d = doc.createElement("div");
    d.className = "ops-desc";
    d.textContent = s.d;
    b.append(nm, d);
    b.addEventListener("click", () => h.onSetStrategy(s.key));
    list.append(b);
  }
  s1.append(list);

  const s2 = sec("商圈溢价上限");
  const seg = doc.createElement("div");
  seg.className = "seg";
  for (const c of v.caps) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "mini" + (c.active ? " on" : "");
    b.dataset.cap = String(c.pct);
    b.textContent = c.label;
    b.addEventListener("click", () => h.onSetSurgeCap(c.pct));
    seg.append(b);
  }
  s2.append(seg);
  const p = doc.createElement("p");
  p.className = "sub";
  p.textContent = v.note;
  s2.append(p);
}
```

- [ ] **Step 5: 司机页拨杆**

`client/src/day/procure.ts`：

`ProcureView` 里 `backNextId: number | null;` 后加：

```ts
  /** 不接偏远单（规格 2026-11-21 §3.2）：开了几个；+ 给谁开（星最低、还没开）；− 给谁关（星最高、开着）。 */
  noRemoteCount: number;
  noRemoteNextId: number | null;
  remoteBackId: number | null;
```

`procureView` 里算 `onShift` / `resting` 的旁边加：

```ts
  const remoteOff = st.drivers.filter((d) => !d.noRemote).sort((a, b) => a.stars - b.stars || a.id - b.id);
  const remoteOn = st.drivers.filter((d) => d.noRemote).sort((a, b) => b.stars - a.stars || a.id - b.id);
```

返回对象里加：

```ts
    noRemoteCount: remoteOn.length,
    noRemoteNextId: remoteOff[0]?.id ?? null,
    remoteBackId: remoteOn[0]?.id ?? null,
```

`renderDriverGroups` 的 `h` 参数类型加 `onSetNoRemote: (driverId: number, on: boolean) => void`，在「今晚休息」那一行之后加：

```ts
  const rLess = btn("px-btn-sec drv-step", "−", "remote-less", v.remoteBackId === null, () => {
    if (v.remoteBackId !== null) h.onSetNoRemote(v.remoteBackId, false);
  }, "少一个不接偏远单的人");
  const rNum = doc.createElement("span");
  rNum.className = "drv-count";
  const rnb = doc.createElement("b");
  rnb.className = "num";
  rnb.textContent = String(v.noRemoteCount);
  rNum.append(rnb, doc.createTextNode(" 人"));
  const rMore = btn("px-btn-sec drv-step", "+", "remote-more", v.noRemoteNextId === null, () => {
    if (v.noRemoteNextId !== null) h.onSetNoRemote(v.noRemoteNextId, true);
  }, "多一个不接偏远单的人（星最低的先）");
  wrap.append(row("不接偏远单", null, [rLess, rNum, rMore]));
```

`note.textContent` 末尾补一句：`偏远单 = 长途或 ${v.remoteKm} 公里以上；不接的人回城快，但长途高价单可能没人跑。`——为此 `ProcureView` 再加 `remoteKm: number;`，`procureView` 里填 `remoteKm: tables.dispatch.remoteKm,`。

`ProcureHandlers` 也加 `onSetNoRemote`。

- [ ] **Step 6: 接线 `main.ts`**

1. `type BizTab = "dash" | "ops" | "price" | "ally";` 改成加上 `| "dispatch"`。
2. `openBizSheet` 的页签列表里 `{ key: "ops", label: "活动" },` 之后加 `{ key: "dispatch", label: "调度" },`。
3. `if (tab === "ally") {` 之前加：

```ts
  if (tab === "dispatch") {
    sh.className = "sheet px-panel hud-overlay-panel";
    sh.replaceChildren(createRibbonHeader(document, "经 营", () => closeSheet()), tabBar);
    const body = el("div", "hud-panel-body");
    renderDispatchPanel(body, dispatchPanelView(save.state, tables!), {
      onSetStrategy: (key) => {
        runCmd({ type: "setDispatchStrategy", key });
        keepScroll(sh, () => openBizSheet("dispatch"));
      },
      onSetSurgeCap: (pct) => {
        runCmd({ type: "setSurgeCap", pct });
        keepScroll(sh, () => openBizSheet("dispatch"));
      },
    });
    sh.append(body);
    return;
  }
```

4. 顶部 import 加 `import { dispatchPanelView, renderDispatchPanel } from "./hud/dispatchPanel";`。
5. `onSetShift: (id, off) => {...},` 之后（`renderDriverGroups` 的 handler 对象，约 526 行）加：

```ts
    onSetNoRemote: (id, on) => {
      runCmd({ type: "setDriverNoRemote", driver: id, on });
      keepScroll(sh, openShopSheet);
    },
```

（`grep -n "onSetShift" client/src/main.ts` 找到所有调用 `renderDriverGroups` / `ProcureDom` 的地方，都要补。）

- [ ] **Step 7: 夜里溢价角标**

`client/src/night/controller.ts` 的 `zoneCdLeft` 后面加：

```ts
  /** 商圈槽当前的溢价倍数（快照 surge；1 = 没溢价）。 */
  zoneSurge(lotSlot: number): number {
    return this.driver.snapshot().surge?.[lotSlot] ?? 1;
  }
```

`client/src/hud/mapMarkers.ts` 的 `ZoneMarker` 加：

```ts
  /** 夜里：商圈溢价倍数（>1 时画「×1.2」角标）。 */
  surge?: number;
```

`if (z.focused) {...}` 之后加：

```ts
        if ((z.surge ?? 1) > 1) {
          const tag = doc.createElement("span");
          tag.className = "zone-tag surge";
          tag.textContent = `×${z.surge!.toFixed(1)}`;
          btn.append(tag);
        }
```

`client/src/main.ts` 的 `renderNightZones` 里 `cdLeftMin: ...,` 之后加 `surge: cur!.controller.zoneSurge(z.slot),`。

角标样式：在 `zone-tag` 的 CSS 旁边（`grep -rn "zone-tag" client/src --include=*.css` 或 `client/index.html`）加 `.zone-tag.surge { background: var(--warn, #f5a623); }`，颜色用文件里已有的警示色变量。

再在 `client/tests/dispatch-panel.test.ts` 加一条：

```ts
describe("夜里商圈溢价角标", () => {
  it("surge > 1 的商圈画 ×1.x 角标，其余不画", async () => {
    const { MapMarkersLayer, zoneSlots } = await import("../src/hud");
    const city = JSON.parse(sim.city_json()) as import("../src/render/city").CityData;
    const zones = zoneSlots(city).slice(0, 2).map((z, i) => ({ ...z, surge: i === 0 ? 1.2 : 1 }));
    const root = document.createElement("div");
    new MapMarkersLayer().render(root, {
      city, unlocked: false, districtData: null, myPlayerId: null, stolenReports: [],
      hasIncident: false, zones, onSelectTurf: vi.fn(), onSelectIncident: vi.fn(), onSelectZone: vi.fn(),
    }, 0, 0, 1);
    const tags = root.querySelectorAll(".zone-tag.surge");
    expect(tags).toHaveLength(1);
    expect(tags[0]!.textContent).toBe("×1.2");
  });
});
```

（写法照 `client/tests/hud-auto-dispatch.test.ts:89-97` 现有的商圈标记用例。）

- [ ] **Step 8: 晨报两行**

找到收工结算面板渲染 `summary.snatched` 的地方（`grep -rn "snatched" client/src --include=*.ts | grep -v gen`），在旁边照现有行的写法加：

```ts
    ...(s.surgeQuit > 0 ? [`嫌贵走了 ${s.surgeQuit} 单（商圈溢价）`] : []),
    ...(s.starved > 0 ? [`${s.starved} 个司机干坐了一宿`] : []),
```

并在对应测试文件（`grep -rln "snatched" client/tests`）补一条断言：`surgeQuit: 3` 时文本包含「嫌贵走了 3 单」。

- [ ] **Step 9: 跑前端检查**

Run: `cd client && npx tsc --noEmit && npx vitest run`
Expected: 全部 PASS

- [ ] **Step 10: 提交**

```bash
git add client/src client/tests
git commit -m "Client: 经营面板调度页签、司机页不接偏远单拨杆、夜里商圈溢价角标、晨报劝退与干坐两行"
```

---

### Task 9: 升版本、黄金用例、平衡验收

**Files:**
- Modify: `crates/sim/src/lib.rs`（`SIM_VERSION`）
- Modify: golden 数据（`UPDATE_GOLDEN=1` 生成）

- [ ] **Step 1: 升版本**

`crates/sim/src/lib.rs`，在版本注释最前面（`/// v44：...` 之前）加一行，并把常量改成 45：

```rust
/// v45：调度撮合——自动派单改为每 1 分钟批处理 + KM 全局匹配，三种派单策略、不接偏远单、体力门槛、干坐惩罚；商圈动态溢价（劝退乘客 + 引导司机）。
pub const SIM_VERSION: u32 = 45;
```

- [ ] **Step 2: 更新黄金用例**

Run: `UPDATE_GOLDEN=1 cargo test -p sim --test golden`
Expected: PASS，`git status` 看到黄金数据文件有改动

- [ ] **Step 3: 跑平衡对比**

先用 main 的单独工作树跑一次基线（不动当前分支）：

```bash
git worktree add ../daijia-sim-v44 origin/main
```

```bash
(cd ../daijia-sim-v44 && cargo run --release -p sim --bin sim_balance) > ../balance-v44.txt
```

再跑新版：

Run: `cargo run --release -p sim --bin sim_balance > ../balance-v45.txt; diff ../balance-v44.txt ../balance-v45.txt`
Expected: `sim_balance` 退出码 0（平衡目标全过）

对照规格 §10 平衡验收逐条核对：
- 丢单率上升 ≤ 2 个百分点；
- 平均接驾 ETA 不升（`night_stats` 的 `pickup`：`cargo run --release -p sim --bin night_stats`）；
- 第一章「单晚 30 单、丢单率 <20%」仍可达；
- 溢价上限 1.5 vs 1.0：高峰夜净收入更高、口碑掉得更多。最后这条 `sim_balance` 没有现成开关时，临时用 `GAMEPLAY_CONFIG` 指向一份把 `surge_cap_default` 改成 1.5 / 1.0 的配置各跑一次对比（`sim_balance` 读的是新存档默认值）。

任何一条不满足：只调 `config/gameplay.jsonc` 的 `dispatch` 数值（先调 `batch_win` 到 0.5，再调 `surge_up`），不改代码；调过的数值记进 Task 10 的规格同步。

- [ ] **Step 4: 全量检查**

Run: `scripts/check.sh`
Expected: 最后一行 `check.sh: all steps passed`

- [ ] **Step 5: 提交**

```bash
git add crates/sim/src/lib.rs crates/sim/tests config/gameplay.jsonc
git commit -m "Sim v45：调度撮合与商圈溢价；更新黄金用例"
```

（黄金数据文件的实际路径以 `git status` 为准，一起 add。）

---

### Task 10: 同步规格

**Files:**
- Modify: `docs/superpowers/specs/2026-11-21-dispatch-matching.md`

- [ ] **Step 1: 把本计划开头「与规格的差异」四条写回规格**

- §4.3「确定性」：平局改为「费用转整数（0.0001 分钟）后乘 TB 再加 订单序号 × 司机数 + 司机下标，总和最小的分法赢」。
- §5.5：劝退的口碑改为「每劝退一单按 `surge_quit_score` = 4.0 记一次口碑（和完单评分同一个滑动平均）」；§7 配置块里 `surge_quit_rating` 换成 `surge_quit_score`，并补上 `supply_tiles`、`recent_win`、`recent_w`，`sens` 拆成 `sens_normal` / `sens_vip` / `sens_long`，删掉 `recall_tiles` 残留（如果还有）。
- §3.2：「不接偏远单」入口改为司机页的 +/− 拨杆（星最低的先开）。
- §8：`SetSurgeCap { pct }` 用整数百分比。
- §11 加一条：「现有 `low_order_streak`（单数不到全队平均一半连续 3 晚 → 不满）和干坐惩罚并存，是否合并待定。」
- Task 9 调过的数值同步到 §2、§5、§7。

- [ ] **Step 2: 提交**

```bash
git add docs/superpowers/specs/2026-11-21-dispatch-matching.md
git commit -m "Spec: 调度撮合规格按实现同步（平局规则、劝退口碑、偏远单入口、溢价上限命令）"
```

---

## 完成标准

- `scripts/check.sh` 全过（含 determinism、golden、sim_balance）。
- 规格 §10 的 7 条单元测试都有对应用例：窗边界（Task 4 `orders_wait_for_the_batch_boundary`）、KM 胜过贪心（`batch_minimises_total_pickup_not_first_come`、`km::beats_greedy_on_crossing_case`）、硬过滤（`tired_driver_is_not_sent_on_a_long_trip`、`no_remote_driver_skips_remote_orders_only`、现有 `vip_and_long_orders_require_gold_tier`）、三种策略（`strategies_change_who_gets_the_order`、现有 `same_distance_auto_dispatch_prefers_higher_tier`）、确定性（`batch_is_deterministic` + `scripts/determinism.mjs`）、溢价（Task 6 的 5 条 + Task 7 的热力）、干坐（Task 5）。
- 开 PR 合进 main，由负责人从 main 发布。功能分支不跑 `deploy/release.sh`。

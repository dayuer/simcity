# 平衡机器人 · 第一期：因果体检 设计

日期：2026-11-29

## 1. 目的

游戏要教的是怎么经营代驾公司，所以每个经营决策的后果，**方向**必须和真实运营一致。比如抽成调高，司机就该走得更多；价格调贵，单量就该下降。

现有的 `server/crates/sim/src/bin/sim_balance.rs` 用一个手写的固定脚本机器人跑达标线（第 1–10 晚的盈利率、通关周数等），不检查单个决策的因果。因果体检补上这一块：**一次只改一个决策，其余完全一样，看结果往哪边走，再和预期方向对照。**

平衡机器人的第二期是「找压倒性打法」，在同一套策略参数上做搜索，不在本期范围。

## 2. 范围

本期要做：

- 新 crate `server/crates/balance`，包含带参数的白天经营机器人、体检清单和 `sim_probe` 程序。
- 第一批 12 条体检（§6）。
- 生成报告 `docs/balance/causality-report.md`。

本期不做：

- **夜间拍板事件**。息事宁人还是据理力争要靠 `stepper` 逐步推进，放到下一期。本期夜里一律传空输入，判断全走默认，和 `sim_balance` 一样。
- **策略搜索、大模型**。机器人是纯规则的，不调用任何外部服务。
- **改 `sim_balance`**。它是现有达标回归的约定，本期不动。
- **接入 `scripts/check.sh` 作为卡点**，见 §8。

## 3. 为什么用配对对照

sim 是确定性的：同一个初始存档、同一串命令、同一个夜间种子，结果完全一样。

对照组（A）和实验组（B）用**同一批种子**，在施加点之前执行一模一样的命令。施加点之后，只有被测的那个决策不同。所以每个种子上的差值 `B − A` 只能来自这一个决策。

这样做比两组各跑各的、再比平均数，噪声小得多，200 个种子就能分辨出小的影响。

## 4. 结构

```
server/crates/balance/
  Cargo.toml          依赖 sim、serde、serde_json（版本沿用 workspace 已有的）
  probes.jsonc        体检清单（§5）
  src/lib.rs
  src/policy.rs       带参数的白天经营机器人
  src/metrics.rs      从每晚的 NightSummary 累计指标
  src/probe.rs        读清单、跑配对、统计、判定
  src/report.rs       生成 Markdown 报告
  src/bin/sim_probe.rs
```

把 `crates/balance` 加进 `server/Cargo.toml` 的 workspace members。

**不放进 `sim` 的理由**：`sim` 要编成 wasm 发给玩家（`check.sh` 卡着 2.2MB 上限），机器人和统计代码不能进去。`balance` 只依赖 `sim` 的公开接口：`apply_command`、`run_night`、`new_state_json`、`cfg()`、`types`。

### 4.1 `policy.rs`：带参数的经营机器人

`Policy` 是一个结构体。默认打法照搬 `sim_balance` 长局的 `Default` 机器人：晨间卡、重点商圈、电动车、官司、商户、会员召回、招人、装备、培训、司管和客服。

只有体检要用到的决策才做成字段，其余默认打法直接写在 `Policy::day` 里。第二期要搜索更多决策时，再把它们提成字段。

| 字段 | 含义 | 默认 |
|---|---|---|
| `take: Option<u32>` | 抽成档序号（`SetTake`） | `None`：第 2 章起，司机吃紧用 2，否则用 3 |
| `fare_plan: Option<u32>` | 价格方案序号（`SetFarePlan`） | `None`：第 2 章起用 2 |
| `fleet_extra: usize` | 在各章目标人数 `[8, 10, 12, 14]` 上多招几人；多出来的人不看「饿单」信号 | 0 |
| `deposit: Option<bool>` | 招人收押金 | `None`：第 2 章起收 |
| `train_to: f64` | 第 2 章起把司机培训到多少星 | 4.8 |
| `dashcam: bool` | 是否买行车记录仪（其余装备照买） | `true` |
| `ops: BTreeMap<String, Toggle>` | 运营手段的目标状态：开 / 关；不在表里的按默认打法 | 空 |
| `insurance: bool` | 代驾责任险（`ToggleIns` 把它拨到目标状态） | `true` |
| `no_remote: bool` | 全体司机不接偏远单（`SetDriverNoRemote`） | `false` |

`ops` 里设成「关」的手段，晨间卡上遇到对应的卡就拒绝；设成「开」的就同意。处理完晨间卡后，再把状态拨到目标。

机器人每天调用 `Policy::day(&mut State, last_fares: &[i64], log: &mut DayLog)`，按字段发出命令：

- 命令失败（钱不够、还没解锁等）就跳过。
- 字段被设过的决策，命令失败时记进 `log.lever_errors`（§5.3）。
- 成功的招人、培训命令，扣掉的现金分别记进 `log.hire_spend`、`log.train_spend`。

`Policy` 只描述「做什么」。体检的「从第几晚起改哪个字段」由 `probe.rs` 在施加点改写字段，`Policy` 不用知道自己在被体检。

### 4.2 `metrics.rs`：指标

指标都从 sim 已有的 `NightSummary` 字段算，不给 sim 新增字段。在观察窗口内逐晚累加：

| 指标 key | 算法 |
|---|---|
| `done` | Σ `done` |
| `lost` | Σ `lost` |
| `gross_per_order` | Σ `gross` / Σ `done` |
| `company_per_order` | Σ `company` / Σ `done` |
| `quits` | Σ `quits.len()` |
| `users_new` | Σ `users_new` |
| `users_gone` | Σ `users_gone` |
| `keep` | 平均 `keep` |
| `complaints` | Σ `complaints` |
| `accident_paid` | Σ `accident_paid` |
| `ins` | Σ `ins` |
| `ops_cost` | Σ `ops_cost` |
| `starved` | Σ `starved` |
| `stranded` | Σ (`stranded_off` + `stranded_refuse`) |
| `hire_spend` | 窗口内招人命令花掉的现金（由机器人记账，不在 summary 里） |
| `train_spend` | 窗口内培训命令花掉的现金（同上） |
| `net` | Σ `net` |

比值类指标按「窗口内分子之和 / 分母之和」计算。整个窗口分母都是 0 时，这个种子不参与该指标的统计。

## 5. 体检清单 `probes.jsonc`

### 5.1 格式

一条体检的写法：

```jsonc
{
  "id": "take-up",
  "title": "抽成调高",
  "source": "K46 司机流失三原因；K57 管理靠引导不靠罚",
  "lever": { "a": { "take": 1 }, "b": { "take": 3 } },
  "from_night": 20,
  "window": 20,
  "expect": [
    { "metric": "company_per_order", "dir": "up",   "role": "benefit" },
    { "metric": "quits",             "dir": "up",   "role": "cost" }
  ]
}
```

- `lever.a`、`lever.b` 各是一张「字段 → 值」表，字段是 §4.1 的字段名。运营手段写成 `"op:<key>": "on" | "off"`。一张表里可以有多个字段，比如会员和召回一起开。
- 从第 `from_night` 晚的白天起，A 组用 `Policy::default()` 加上 `a` 表，B 组用 `Policy::default()` 加上 `b` 表。在这之前，两组都用 `Policy::default()`，所以前面这段只跑一次，跑完复制给两组。`from_night` 至少是 2。
- 观察窗口是第 `from_night` 到第 `from_night + window − 1` 晚。
- `role` 取 `benefit`（收益）或 `cost`（代价）。每条体检至少要有一个 `cost`，「车队招得过多」这种纯代价的体检可以没有 `benefit`。
- `seeds` 可选，默认 200。

文件按 jsonc 解析：先用 `sim::config::strip_comments`（已经是公开函数）去掉注释，再交给 serde_json，不另引解析库。本期不改 `sim` 的任何代码。

清单里不写任何玩法数值。`a`/`b` 是档位序号或开关，具体数字由 `gameplay.jsonc` 决定。

### 5.2 种子

第 `s` 个种子（`s = 1..=seeds`）第 `d` 晚的夜间种子用 `s * 1000 + d`，和 `sim_balance` 长局一致。A 组和 B 组共用。

### 5.3 决策施加不上

一个种子上，A、B 两组窗口内每晚的 `NightSummary` 完全相等，招人、培训花费也相等，就说明决策没生效。比如命令一直返回 `OpLocked` 或 `NotEnoughCash`。这个种子记为「未施加」，不参与统计。

未施加的种子单独计数。占比超过 20% 时，这条体检判为 **无法施加**，并在报告里列出最常见的失败原因。这通常说明 `from_night` 选得太早，或者那个决策要靠前置条件解锁。

## 6. 第一批体检

| id | 决策（A → B） | 预期收益 | 预期代价 | 出处 |
|---|---|---|---|---|
| `take-up` | 抽成档 1 → 3 | `company_per_order` ↑ | `quits` ↑ | K46、K57 |
| `plan-premium` | 价格方案 0 → 2 | `gross_per_order` ↑ | `done` ↓ | K49、K29 |
| `surge-on` | 涨价 `surge` 关 → 开 | `gross_per_order` ↑ | `done` ↓ | K21 |
| `peak-on` | 高峰补贴 `peak` 关 → 开 | `quits` ↓ | `company_per_order` ↓ | K24、K57 |
| `deposit-on` | 招人押金 关 → 开 | `quits` ↓ | `hire_spend` ↑（招人变难的代价，待体检确认是否存在） | K46 |
| `train-high` | `train_to` 4.0 → 4.8 | `complaints` ↓ | `train_spend` ↑ | K46 |
| `dashcam` | 装备不含 → 含 `dashcam` | `accident_paid` ↓ | `net`（装备费）↓ | K35 |
| `insurance-on` | 代驾责任险 关 → 开 | `accident_paid` ↓ | `ins` ↑ | K42、K43 |
| `overhire` | `fleet_target` 默认 → 每章 +6 | — | `starved` ↑、`quits` ↑ | K15、K46 |
| `member-recall` | 会员 + 召回 关 → 开 | `keep` ↑ | `ops_cost` ↑ | K52、K53 |
| `coupon-on` | 新人券 关 → 开 | `users_new` ↑ | `ops_cost` ↑ | K52 |
| `no-remote` | 司机不接偏远单 关 → 开 | `stranded` ↓ | `lost` ↑ | K27 |

`from_night` 和 `window` 先统一取 20 / 20。要等到第 2、3 章才解锁的决策，实现时按 §5.3 的报告结果调大 `from_night`。

`deposit-on` 的代价指标是有意写的：如果游戏里押金只有好处、没有代价，体检会把它标成「无代价」（§7.2）。这本身就是要找的问题。

## 7. 统计与判定

### 7.1 单个指标

对每个种子算 `d = B − A`，n 个种子：

- `mean`：d 的平均值；`sd`：d 的样本标准差。
- 95% 区间：`mean ± 1.96 · sd / √n`。
- `agree`：d 的符号和预期方向一致的种子占比（d = 0 不计入分母）。

判定：

- **符合**：区间整体落在预期方向一侧。
- **反向**：区间整体落在相反一侧。
- **不显著**：区间跨过 0。

报告里同时给出相对变化 `mean / A 组平均`，方便判断影响大不大。判定本身只看方向，不设「影响要多大」的门槛。

### 7.2 整条体检

按下面的顺序，取第一个满足的：

1. **无法施加**：见 §5.3。这时其余判定不可信。
2. **反向**：任何一个指标判为反向。
3. **无代价**：至少一个收益指标判为符合，而所有代价指标都不显著。这是「一招通吃」的线索。
4. **符合**：所有指标都判为符合。
5. **部分不显著**：其余情况。

## 8. 输出和使用

`cargo run --release -p balance --bin sim_probe`，在 `server/` 下运行：

- 终端打印每条体检一行：判定、各指标的 mean、区间、agree、相对变化。
- 写 `docs/balance/causality-report.md`：
  - 文件头写配置哈希（`sim::config` 的哈希）、`SIM_VERSION`、种子数。
  - 每条体检一节，写出处、判定和指标表。
  - 文件头之后、正文之前，按「反向 → 无代价 → 无法施加 → 部分不显著 → 符合」的顺序给出汇总清单。
- 支持 `GAMEPLAY_CONFIG`（和 `sim_balance` 一样）用另一份配置跑，支持 `PROBE=<id>` 只跑一条，支持 `SEEDS=<n>` 缩小样本。
- 多线程：按种子分片，用 `std::thread::scope`，和 `sim_balance` 一样，不引入新依赖。
- 退出码：有任何「反向」时返回 1，否则返回 0。

**本期不接入 `check.sh`**：第一份报告预计会有反向项，要先把它们修掉（调 `gameplay.jsonc`，或者确认是规则代码的问题）。全部清零后，再单独提一个改动，把 `sim_probe` 加进 `check.sh`。从那以后，改数值不能悄悄把因果方向改反。

## 9. 测试

`balance` crate 的单元测试：

- **确定性**：同一个种子、同一个 `Policy`，跑两次得到相同的指标。
- **配对**：`a` 和 `b` 相同时，所有种子都记为未施加，整条判定为无法施加。
- **判定逻辑**：拿构造好的 d 序列，分别验证符合、反向、不显著、无代价、无法施加。
- **清单校验**：`probes.jsonc` 里每个 `lever.field` 都是 `Policy` 认识的字段，每个 `metric` 都是 §4.2 里的 key，每条至少有一个 `cost`；校验不过就报错退出。

这些测试跟 `cargo test --workspace` 一起跑，已经在 `check.sh` 里。完整的 200 种子体检太慢，不放进单元测试。

## 10. 风险

- **默认机器人的打法会影响结论**。一个决策在中规中矩的打法下是符合的，换一种打法可能就是反向的。本期只回答「中规中矩的老板」这一种情况。第二期的策略搜索会换着打法再测。
- **40 晚只覆盖前期**。价格战、平台补贴这些后期机制不在本期的 12 条里，下一批体检再补，要配合更大的 `from_night`。
- **预期方向本身可能写错**。每条都带出处，报告里的反向项要先回到出处核对，再决定是改数值、改规则，还是改预期。

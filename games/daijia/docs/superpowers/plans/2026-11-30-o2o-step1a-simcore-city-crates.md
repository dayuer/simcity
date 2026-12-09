# O2O 第 1a 步：拆出 simcore 和 city 两个 crate，sim 改名 daijia

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 `server/crates/sim` 拆成 `simcore`（随机数、哈希）、`city`（地图、地块、寻路、KM 匹配）和 `daijia`（其余全部，即原来的 sim），模拟结果一个字节都不变。

**Architecture:** 只搬文件、改引用路径，不改任何逻辑。`daijia` 依赖 `city` 和 `simcore`，`city` 依赖 `simcore`，反过来不行。哈希只取决于序列化出来的字节，类型挪了 crate、字段名和顺序不变，哈希就不变；黄金用例、`sim_balance` 输出、wasm 与原生的确定性比对三道关来证明这一点。

**Tech Stack:** Rust 工作区（`server/`）、wasm-bindgen、Node 脚本（`scripts/`）、TypeScript 前端（`apps/web`）、微信小游戏构建（`apps/minigame`）。

**规格：** `docs/superpowers/specs/2026-11-30-o2o-multi-game-architecture-design.md` §3、§8 第 1 步。

---

## 第 1 步怎么拆

规格 §8 第 1 步有六项，横跨 Rust、服务端和数据库、前端和小游戏，一份计划装不下。拆成三份，每份做完都能单独合进 main，哈希都不变：

| 子计划 | 内容 | 对应规格 §8 第 1 步 |
|---|---|---|
| **1a（本计划）** | `simcore`、`city` 两个 crate；`sim` 改名 `daijia`；边界检查脚本的 Rust 部分 | 第 1、2（部分）、3、6（部分）项 |
| 1b | `simcore::Game` 接口和 `daijia` 的实现；服务端拆 `base/` 和 `games/daijia/`、剧本注册表；换表和接口（§5.3）；配置拆成 `city.jsonc` + `games/daijia.jsonc`（§5.4）；`RoadState` 随城市配置搬进 `city`；边界检查扩到服务端 | 第 1、2（其余）、3、4、6 项 |
| 1c | 前端搬目录（§6）、首页、小游戏主包加分包；边界检查扩到前端 | 第 5、6 项 |

**本计划刻意不做的三件事，以及原因：**

1. **`Game` 接口放到 1b。** 1a 里没有任何调用方，先写出来就是没人用的抽象。1b 改服务端时，接口和它的第一个调用方一起落地。
2. **季节、节日、天气（`rules/season.rs`、`rules/holidays.rs`、`night/spawn.rs::roll_forecast`）不搬。** 规格第 2 步要用真实日历把它们整个换掉，现在搬就是搬一个马上要推倒的版本。第 2 步直接在 `city` 里写真实日历，然后删掉这几个文件。
3. **`night/roads.rs` 不搬。** 它的 `refresh` 和 `pressure` 直接读代驾的 `Night` 结构，`RoadState` 读 `cfg().roads`。全局配置要到 1b 才拆，所以 `RoadState` 在 1b 随 `city.jsonc` 一起搬。

规格 §8 第 1 步的说明在任务 8 里同步改。

## 文件结构

| 文件 | 动作 | 职责 |
|---|---|---|
| `server/crates/simcore/Cargo.toml` | 新建 | 包 `simcore`，只依赖 `serde`、`serde_json` |
| `server/crates/simcore/clippy.toml` | 复制自 sim | 禁用不确定的浮点函数和 HashMap |
| `server/crates/simcore/src/lib.rs` | 新建 | 声明 `rng`、`hash`，导出 `Rng`、`fnv1a64`、`state_hash` |
| `server/crates/simcore/src/rng.rs` | 从 `sim/src/rng.rs` 搬来 | mulberry32 |
| `server/crates/simcore/src/hash.rs` | 从 `sim/src/hash.rs` 搬来 | FNV-1a 64、`state_hash` |
| `server/crates/city/Cargo.toml` | 新建 | 包 `city`，依赖 `simcore`、`serde` |
| `server/crates/city/clippy.toml` | 复制自 sim | 同上 |
| `server/crates/city/src/lib.rs` | 由 `sim/src/rules/city.rs` 改成 | 江城地图、地块、区块、桥、出城口；`MAP_W`、`MAP_H`；声明 `path`、`km` |
| `server/crates/city/src/path.rs` | 从 `sim/src/night/path.rs` 搬来 | `PathGrid` 寻路 |
| `server/crates/city/src/km.rs` | 从 `sim/src/night/km.rs` 搬来 | 匈牙利算法（最小代价匹配） |
| `server/crates/sim/` → `server/crates/daijia/` | 改名 | 代驾剧本，其余全部 |
| `server/Cargo.toml` | 改 | 工作区成员 |
| `server/crates/{server,loadtest,balance}/Cargo.toml` | 改 | 依赖改成 `daijia`（server 另加 `simcore`、`city`） |
| `scripts/check-boundaries.mjs` | 新建 | 边界检查（本步只查 `simcore` 和 `city`） |
| `scripts/check.sh`、`scripts/determinism.mjs` 等 8 个脚本 | 改 | `-p sim` → `-p daijia`，`sim.wasm/sim.js/sim_bg.wasm` → `daijia.*` |
| `apps/web/src/wasm/{web,node}/` | 重新生成 | `sim.*` 换成 `daijia.*` |
| `apps/web/src/**`、`apps/web/tests/{gameplay,wasm.test}.ts`、`apps/minigame/**` | 改 | wasm 引用路径 |
| `CLAUDE.md`、`config/README.md` | 改 | crate 名和路径 |

## 本计划里用到的约定

- 所有 cargo 命令在 `server/` 下跑（`server/.cargo/config.toml`、`rust-toolchain.toml` 在那里）。
- 每个任务结束时 `cargo build --workspace` 和 `cargo test --release -p <主 crate> --test golden` 必须通过，再提交。黄金用例就是这次重构的回归测试：它比对 `tests/golden/cases.json` 里录死的状态哈希和夜晚哈希。
- 工作分支：从最新的 `main` 开 `o2o/step1a-crates`，在独立 worktree 里做。

---

### Task 0：开分支，录下改动前的基线

**Files:** 只生成基线文件，放在 scratch 目录，不进仓库。

- [ ] **Step 1：开 worktree 和分支**

```bash
cd /Users/liyuqing/sproot/daijia-sim
git fetch origin
git worktree add ../daijia-sim-step1a -b o2o/step1a-crates origin/main
cd ../daijia-sim-step1a
```

worktree 里没有 `node_modules`，按根目录的安装方式装一次：

```bash
(cd apps/web && npm ci --no-audit --no-fund)
(cd apps/minigame && npm ci --no-audit --no-fund)
```

- [ ] **Step 2：录 sim_balance 基线**

```bash
mkdir -p /tmp/step1a-baseline
cd server
cargo run --release -p sim --bin sim_balance > /tmp/step1a-baseline/sim_balance.txt 2>&1; echo "exit=$?"
```

Expected：`exit=0`，文件末尾是通过的结论行。

- [ ] **Step 3：录配置哈希和黄金用例**

```bash
cargo run --release -p sim --bin sim_hash -- --config-hash > /tmp/step1a-baseline/config_hash.txt
cargo test --release -p sim --test golden 2>&1 | tail -3
cp crates/sim/tests/golden/cases.json /tmp/step1a-baseline/cases.json
```

Expected：golden `test result: ok`；`config_hash.txt` 是一行 16 位十六进制。

- [ ] **Step 4：录 wasm 和原生的确定性比对**

```bash
cd ..
node scripts/determinism.mjs 2>&1 | tail -5 | tee /tmp/step1a-baseline/determinism.txt
```

Expected：全部用例一致，退出码 0。

- [ ] **Step 5：录城市 JSON**（任务 3 会改总部地块的命名方式，要证明客户端拿到的城市数据不变）

在 `server/crates/sim/src/bin/` 下没有现成的导出工具，用一个临时测试导出。把下面的文件写到 `server/crates/sim/tests/dump_city.rs`：

```rust
#[test]
fn dump_city_json() {
    let out = std::env::var("CITY_DUMP").expect("设置 CITY_DUMP 为输出路径");
    std::fs::write(&out, sim::json::city_json()).unwrap();
    std::fs::write(format!("{out}.seed7"), sim::json::city_json_for_seed(7)).unwrap();
}
```

```bash
cd server
CITY_DUMP=/tmp/step1a-baseline/city.json cargo test --release -p sim --test dump_city
rm crates/sim/tests/dump_city.rs
git status --short   # 应该是干净的
```

Expected：`/tmp/step1a-baseline/city.json` 和 `city.json.seed7` 两个文件。这个测试文件不提交。

---

### Task 1：建 simcore，搬 rng 和 hash

**Files:**
- Create: `server/crates/simcore/Cargo.toml`, `server/crates/simcore/src/lib.rs`, `server/crates/simcore/clippy.toml`
- Move: `server/crates/sim/src/rng.rs` → `server/crates/simcore/src/rng.rs`
- Move: `server/crates/sim/src/hash.rs` → `server/crates/simcore/src/hash.rs`
- Modify: `server/Cargo.toml`, `server/crates/sim/Cargo.toml`, `server/crates/sim/src/lib.rs`，以及所有引用 `crate::rng`、`crate::hash`、`sim::Rng`、`sim::state_hash`、`sim::fnv1a64`、`sim::hash::` 的文件

- [ ] **Step 1：搬文件**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a/server
mkdir -p crates/simcore/src
git mv crates/sim/src/rng.rs crates/simcore/src/rng.rs
git mv crates/sim/src/hash.rs crates/simcore/src/hash.rs
cp crates/sim/clippy.toml crates/simcore/clippy.toml
```

- [ ] **Step 2：写 `crates/simcore/Cargo.toml`**

```toml
[package]
name = "simcore"
version.workspace = true
edition.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
serde = { version = "1.0.229", features = ["derive"] }
serde_json = { version = "1.0.154", features = ["float_roundtrip"] }
```

`float_roundtrip` 必须保留：`state_hash` 用 `serde_json::to_string`，这个特性决定浮点数的序列化字节。

- [ ] **Step 3：写 `crates/simcore/src/lib.rs`**

```rust
//! 各剧本共用的确定性底座：随机数和状态哈希。不认识任何业务。

pub mod hash;
pub mod rng;

pub use hash::{fnv1a64, state_hash};
pub use rng::Rng;
```

- [ ] **Step 4：加进工作区**

`server/Cargo.toml` 的 `members` 改成：

```toml
members = ["crates/simcore", "crates/sim", "crates/server", "crates/loadtest", "crates/balance"]
```

`crates/sim/Cargo.toml` 的 `[dependencies]` 加一行：

```toml
simcore = { path = "../simcore" }
```

`crates/server/Cargo.toml` 的 `[dependencies]` 加一行（服务端直接用 `state_hash`）：

```toml
simcore = { path = "../simcore" }
```

- [ ] **Step 5：跑 simcore 自己的测试**

```bash
cargo test -p simcore
```

Expected：`rng.rs` 的随机数向量测试和 `hash.rs` 的 FNV 向量测试通过（这两组是写死的数值，证明算法没变）。

- [ ] **Step 6：sim 里去掉这两个模块**

`crates/sim/src/lib.rs`：删掉 `pub mod hash;`、`pub mod rng;`、`pub use hash::{fnv1a64, state_hash};`、`pub use rng::Rng;` 四行。

- [ ] **Step 7：改引用路径**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a/server
grep -rlE 'crate::(rng|hash)\b' crates/sim | xargs sed -i '' -E 's/crate::rng::Rng\b/simcore::Rng/g; s/crate::rng::/simcore::rng::/g; s/crate::hash::/simcore::hash::/g'
grep -rlE '\bsim::(Rng|state_hash|fnv1a64|hash::)' crates | xargs sed -i '' -E 's/\bsim::Rng\b/simcore::Rng/g; s/\bsim::state_hash\b/simcore::state_hash/g; s/\bsim::fnv1a64\b/simcore::fnv1a64/g; s/\bsim::hash::/simcore::hash::/g'
```

`use sim::{a, state_hash, b}` 这种花括号里的写法 sed 改不到，用编译器找：

```bash
cargo build --workspace --all-targets 2>&1 | grep -E '^error|-->' | head -40
```

每条 `unresolved import` 或 `cannot find` 报错，把 `state_hash`、`fnv1a64`、`Rng` 从 `sim::{...}` 里拿出来，另写一行 `use simcore::{state_hash};`（按报错的名字写）。`crates/server/src/engine.rs:5` 已知有一处：

```rust
use sim::{apply_command, run_night_with_checkpoints, Command, Input, NightCtx, NightEnd, State};
use simcore::state_hash;
```

`crates/balance` 和 `crates/loadtest` 如果也用到了，它们的 `Cargo.toml` 同样加 `simcore = { path = "../simcore" }`。

- [ ] **Step 8：确认没有遗漏**

```bash
grep -rnE 'crate::(rng|hash)\b|\bsim::(Rng|state_hash|fnv1a64|hash)\b' crates
```

Expected：没有输出。

- [ ] **Step 9：编译、测试、黄金用例**

```bash
cargo build --workspace --all-targets
cargo test --workspace
cargo test --release -p sim --test golden
cargo clippy --workspace --all-targets -- -D warnings
```

Expected：全部通过。golden `test result: ok`。

- [ ] **Step 10：提交**

```bash
cd ..
git add -A server
git commit -m "simcore：从 sim 拆出 rng 和 hash，不改逻辑"
```

---

### Task 2：建 city，搬地图、寻路、KM 匹配

**Files:**
- Create: `server/crates/city/Cargo.toml`, `server/crates/city/clippy.toml`
- Move: `server/crates/sim/src/rules/city.rs` → `server/crates/city/src/lib.rs`
- Move: `server/crates/sim/src/night/path.rs` → `server/crates/city/src/path.rs`
- Move: `server/crates/sim/src/night/km.rs` → `server/crates/city/src/km.rs`
- Modify: `server/crates/sim/src/rules/constants.rs:8-11`, `server/crates/sim/src/rules/mod.rs`, `server/crates/sim/src/night.rs:19-20`，以及所有引用 `rules::city`、`night::path`、`night::km`、`MAP_W`、`MAP_H` 的文件

- [ ] **Step 1：搬文件**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a/server
mkdir -p crates/city/src
git mv crates/sim/src/rules/city.rs crates/city/src/lib.rs
git mv crates/sim/src/night/path.rs crates/city/src/path.rs
git mv crates/sim/src/night/km.rs crates/city/src/km.rs
cp crates/sim/clippy.toml crates/city/clippy.toml
```

- [ ] **Step 2：写 `crates/city/Cargo.toml`**

```toml
[package]
name = "city"
version.workspace = true
edition.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
simcore = { path = "../simcore" }
serde = { version = "1.0.229", features = ["derive"] }
```

工作区 `members` 加 `"crates/city"`（放在 `crates/simcore` 后面）。`crates/sim/Cargo.toml` 加 `city = { path = "../city" }`，`crates/server/Cargo.toml` 加 `city = { path = "../city" }`（`engine.rs:18` 用 `MAP_SEED`）。

- [ ] **Step 3：改 `crates/city/src/lib.rs` 的文件头**

原文件开头（`rules/city.rs:1-10`）的 `use super::constants::{MAP_H, MAP_W};` 和 `use crate::rng::Rng;` 换掉，并在文件最前面加模块声明和地图尺寸。改完的前几行是：

```rust
//! 江城：地图、地块、区块、桥和出城口，以及寻路和匹配算法。
//! 只描述城市本身的事实，不认识任何剧本。

pub mod km;
pub mod path;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use simcore::Rng;

/// 城市地图宽（地块数）。
pub const MAP_W: u32 = 57;
/// 城市地图高（地块数）。
pub const MAP_H: u32 = 47;
```

原文件的 `//!` 文件头注释保留在这几行之后（如果有），其余内容一行不动。

- [ ] **Step 4：去掉 city 里的业务词**

边界规则（规格 §3 第 2 条）不允许 `city` 出现业务词。`rules/city.rs` 里有五处，逐处改：

| 原位置 | 原文 | 改成 |
|---|---|---|
| 约 33 行注释 | `出城口轮转的步长：司机开工口、住区出口都按 …` | `出城口轮转的步长：开工口、住区出口都按 …` |
| 约 123 行注释 | `会产生订单的区块（…）` | `有出行需求的区块（…）` |
| 约 171 行注释 | `城外住区：客人的家，从某条边路出城。` | `城外住区：居民的家，从某条边路出城。` |
| 约 601 行代码 | `lots[hq].name = "夜鹰代驾总部".into();` | `lots[hq].name = HQ_NAME.into();` |
| 约 711 行测试 | `assert_eq!(c.lots[c.hq].name, "夜鹰代驾总部");` | `assert_eq!(c.lots[c.hq].name, HQ_NAME);` |

在 `MAP_H` 下面加：

```rust
/// 总部地块的通用名。各剧本在给客户端的城市数据里换成自己公司的名字。
pub const HQ_NAME: &str = "总部";
```

总部地块是哪一块（`hq` 下标、`Zone::Hq`）不变，选址用的随机数抽取顺序不变，所以后面地块的起名结果也不变。

- [ ] **Step 5：代驾在给客户端的城市数据里换回自己的名字**

`crates/sim/src/json.rs:33-40` 的 `city_json` 和 `city_json_for_seed` 改成：

```rust
/// 代驾公司总部地块在客户端显示的名字。
const HQ_LOT_NAME: &str = "夜鹰代驾总部";

/// 江城的城市数据，总部地块用代驾公司的名字。
fn daijia_city(c: &city::City) -> city::City {
    let mut c = c.clone();
    let hq = c.hq;
    c.lots[hq].name = HQ_LOT_NAME.into();
    c
}

pub fn city_json() -> String {
    render(&daijia_city(&city::city())).expect("城市序列化")
}

pub fn city_json_for_seed(seed: u32) -> String {
    render(&daijia_city(&city::city_for_seed(seed))).expect("城市序列化")
}
```

`city_json_for_seed` 原来的函数体如果还有别的处理（比如错误分支），保留那部分，只把 `render(...)` 的参数换成 `daijia_city(...)`。`city()` 和 `city_for_seed()` 返回 `Arc<City>`，`&Arc<City>` 会自动解引用成 `&City`。

`"夜鹰代驾总部"` 是玩家可见文案，已经在代驾 crate 里，`copy-scan` 照常能扫到。

- [ ] **Step 6：去掉 sim 里的旧声明和旧常量**

- `crates/sim/src/rules/mod.rs`：删掉 `pub mod city;`。
- `crates/sim/src/night.rs:19-20`：删掉 `pub mod km;`、`pub mod path;`。
- `crates/sim/src/rules/constants.rs:8-11`：删掉 `MAP_W`、`MAP_H` 两个常量和它们的注释（`TILE` 是渲染用的像素尺寸，留在代驾）。

- [ ] **Step 7：改引用路径**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a/server
grep -rlE 'rules::city::|super::city::|night::path::|night::km::|super::path::|super::km::' crates | xargs sed -i '' -E \
  's/crate::rules::city::/city::/g; s/\bsim::rules::city::/city::/g; s/super::city::/city::/g; s/crate::night::path::/city::path::/g; s/\bsim::night::path::/city::path::/g; s/super::path::/city::path::/g; s/crate::night::km::/city::km::/g; s/super::km::/city::km::/g'
grep -rlE 'constants::MAP_[WH]\b' crates | xargs sed -i '' -E 's/(crate|super)::rules::constants::MAP_([WH])\b/city::MAP_\2/g; s/super::constants::MAP_([WH])\b/city::MAP_\1/g'
```

剩下的写法用编译器找：

```bash
cargo build --workspace --all-targets 2>&1 | grep -E '^error|-->' | head -60
```

已知要手改的几类：

1. `use crate::rules::constants::{MAP_H, MAP_W};`（4 处）和 `use crate::rules::constants::{MAP_W, TILE};` 这类花括号写法：把 `MAP_W`、`MAP_H` 拿出来，另写 `use city::{MAP_H, MAP_W};`。
2. `night/dispatch.rs:195、267-268` 用的是裸路径 `km::solve_min`，文件顶部原来有 `use super::km;`，改成 `use city::km;`。
3. `crates/sim/tests/proto_rules.rs:11`：`use sim::rules::{buffs, cards, chapters, city, constants, …};` 里去掉 `city`，加一行 `use ::city;`。（测试 crate 里写 `use ::city;` 是为了和花括号里其它模块名一致地按 `city::xxx` 调用。）
4. 原来 `use crate::rules::city;` 再用 `city::xxx` 的写法：删掉这行 `use` 即可，`city::xxx` 直接指向新 crate。
5. 局部变量叫 `city` 的地方（比如 `let city = city();`）不用改：路径的第一段 `city::` 总是解析成 crate，变量不在路径命名空间里。

`city` crate 自己的 `src/path.rs` 和测试里原来的 `crate::rules::city::{city_for_seed, City, MAP_SEED}` 已经被第一条 sed 改成了 `city::…`，在 `city` crate 内部要改成 `crate::…`：

```bash
sed -i '' -E 's/\bcity::(city_for_seed|city|City|MAP_SEED|MAP_W|MAP_H)\b/crate::\1/g' crates/city/src/path.rs
sed -i '' -E 's/use crate::rules::constants::\{MAP_H, MAP_W\};/use crate::{MAP_H, MAP_W};/; s/use crate::rng::Rng;/use simcore::Rng;/' crates/city/src/path.rs
```

`path.rs:198-200` 测试模块里的 `use crate::rng::Rng;` 也一并改成 `use simcore::Rng;`；`use crate::rules::city::city;` 改成 `use crate::city;`。

- [ ] **Step 8：确认没有遗漏**

```bash
grep -rnE 'rules::city|night::(path|km)|constants::.*MAP_[WH]' crates
```

Expected：没有输出。

- [ ] **Step 9：编译、测试、黄金用例**

```bash
cargo build --workspace --all-targets
cargo test -p city
cargo test --workspace
cargo test --release -p sim --test golden
cargo clippy --workspace --all-targets -- -D warnings
```

Expected：全部通过。`cargo test -p city` 跑的是原来 `rules/city.rs`、`night/path.rs`、`night/km.rs` 里的单元测试。

- [ ] **Step 10：证明城市数据和改动前一样**

```bash
cat > crates/sim/tests/dump_city.rs <<'EOF'
#[test]
fn dump_city_json() {
    let out = std::env::var("CITY_DUMP").expect("设置 CITY_DUMP 为输出路径");
    std::fs::write(&out, sim::json::city_json()).unwrap();
    std::fs::write(format!("{out}.seed7"), sim::json::city_json_for_seed(7)).unwrap();
}
EOF
CITY_DUMP=/tmp/step1a-after-city.json cargo test --release -p sim --test dump_city
cmp /tmp/step1a-baseline/city.json /tmp/step1a-after-city.json && cmp /tmp/step1a-baseline/city.json.seed7 /tmp/step1a-after-city.json.seed7 && echo SAME
rm crates/sim/tests/dump_city.rs
```

Expected：`SAME`。

- [ ] **Step 11：提交**

```bash
cd ..
git add -A server
git commit -m "city：从 sim 拆出江城地图、寻路和 KM 匹配，总部地块名交还剧本"
```

---

### Task 3：sim 改名 daijia（Rust 部分）

**Files:**
- Move: `server/crates/sim/` → `server/crates/daijia/`
- Modify: `server/Cargo.toml`, `server/crates/daijia/Cargo.toml`, `server/crates/{server,loadtest,balance}/Cargo.toml`，以及所有 `sim::` 引用（约 128 处，见下）

- [ ] **Step 1：改目录和包名**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a/server
git mv crates/sim crates/daijia
sed -i '' 's/^name = "sim"$/name = "daijia"/' crates/daijia/Cargo.toml
sed -i '' 's#"crates/sim"#"crates/daijia"#' Cargo.toml
```

`crates/daijia/src/config/mod.rs:25` 的 `include_str!("../../../../../config/gameplay.jsonc")` 层数不变（`crates/sim/src/config` 和 `crates/daijia/src/config` 深度一样），不用改。

- [ ] **Step 2：改三个下游 crate 的依赖**

```bash
sed -i '' -E 's#^sim = \{ path = "\.\./sim"#daijia = { path = "../daijia"#' crates/server/Cargo.toml crates/loadtest/Cargo.toml crates/balance/Cargo.toml
grep -n 'daijia' crates/server/Cargo.toml crates/loadtest/Cargo.toml crates/balance/Cargo.toml
```

Expected：三行，server 那行保留 `features = ["schema"]`。

- [ ] **Step 3：改所有 `sim::` 引用**

```bash
grep -rlE '\bsim::|\buse sim\b|\bsim::\{' crates | xargs sed -i '' -E 's/\bsim::/daijia::/g; s/\buse sim;/use daijia;/g'
grep -rnE '\bsim::' crates
```

Expected：第二条没有输出。`\b` 保证不会误改 `xsim::` 这类名字；仓库里没有 `extern crate sim` 或 `sim as` 别名（已查过）。

- [ ] **Step 4：改 cargo 命令里的包名提示**

`crates/daijia/src` 和 `crates/balance` 里的注释、报错文案如果写了 `-p sim`，一并改：

```bash
grep -rln -- '-p sim\b' crates | xargs sed -i '' -E 's/-p sim\b/-p daijia/g'
```

- [ ] **Step 5：编译、测试、黄金用例、clippy**

```bash
cargo build --workspace --all-targets
cargo test --workspace
cargo test --release -p daijia --test golden
cargo clippy --workspace --all-targets -- -D warnings
```

Expected：全部通过。

- [ ] **Step 6：sim_balance 输出逐字节一致**

```bash
cargo run --release -p daijia --bin sim_balance > /tmp/step1a-after-balance.txt 2>&1; echo "exit=$?"
diff /tmp/step1a-baseline/sim_balance.txt /tmp/step1a-after-balance.txt && echo SAME
cargo run --release -p daijia --bin sim_hash -- --config-hash | diff - /tmp/step1a-baseline/config_hash.txt && echo SAME
```

Expected：`exit=0`，两个 `SAME`。

如果 sim_balance 的输出里有耗时之类会变的行，diff 会报出来；那几行之外必须一致。

- [ ] **Step 7：提交**

```bash
cd ..
git add -A server
git commit -m "sim 改名 daijia：crate、目录和全部引用"
```

---

### Task 4：wasm 产物改名，脚本跟着改

wasm 文件名来自 lib 名。改名后构建出来的是 `daijia.wasm`，wasm-bindgen 生成 `daijia.js`、`daijia_bg.wasm`、`daijia.d.ts`、`daijia_bg.wasm.d.ts`。

**Files:**
- Delete: `apps/web/src/wasm/web/sim*`、`apps/web/src/wasm/node/sim*`
- Create（生成）：`apps/web/src/wasm/web/daijia*`、`apps/web/src/wasm/node/daijia*`
- Modify：`scripts/check.sh`、`scripts/determinism.mjs`、`scripts/curl-walkthrough.sh`、`scripts/curl-walkthrough-expect.mjs`、`scripts/capture-lw-screenshots.mjs`、`scripts/chapters.mjs`、`scripts/copy-scan.mjs`、`deploy/release.sh`、`apps/minigame/scripts/build-minigame.mjs`、`apps/minigame/scripts/minigame/glue.mjs`、`apps/minigame/scripts/check-minigame.mjs`、`apps/minigame/src/wxEnv.ts`、`apps/web/src/main.ts`、`apps/web/src/lab/{day,gfx,shot,night}.ts`、`apps/web/tests/gameplay.ts`、`apps/web/tests/wasm.test.ts`、`tools/prototype/export-proto-rules.mjs`

- [ ] **Step 1：重新生成网页端 wasm**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a
(cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib)
git rm -q apps/web/src/wasm/web/sim.js apps/web/src/wasm/web/sim.d.ts apps/web/src/wasm/web/sim_bg.wasm apps/web/src/wasm/web/sim_bg.wasm.d.ts
git rm -q apps/web/src/wasm/node/sim.js apps/web/src/wasm/node/sim.d.ts apps/web/src/wasm/node/sim_bg.wasm apps/web/src/wasm/node/sim_bg.wasm.d.ts
wasm-bindgen --target web --out-dir apps/web/src/wasm/web server/target/wasm32-unknown-unknown/release/daijia.wasm
wasm-bindgen --target nodejs --out-dir apps/web/src/wasm/node server/target/wasm32-unknown-unknown/release/daijia.wasm
ls apps/web/src/wasm/web apps/web/src/wasm/node
```

Expected：两个目录里各有 `daijia.js`、`daijia.d.ts`、`daijia_bg.wasm`、`daijia_bg.wasm.d.ts`，没有 `sim*`。`git rm` 时如果报某个文件不存在（比如目录里没有 `.d.ts`），按 `ls` 的实际文件名删。

- [ ] **Step 2：批量改引用**

```bash
FILES=$(grep -rlE 'sim_bg\.wasm|wasm/(web|node)/sim\.js|/sim\.js\b|sim\.wasm\b|-p sim\b|crates/sim\b' \
  scripts deploy apps/web/src apps/web/tests apps/minigame/scripts apps/minigame/src tools/prototype \
  --exclude-dir=node_modules --exclude-dir=wasm)
echo "$FILES"
echo "$FILES" | xargs sed -i '' -E \
  's/sim_bg\.wasm/daijia_bg.wasm/g; s#wasm/(web|node)/sim\.js#wasm/\1/daijia.js#g; s#/sim\.js\b#/daijia.js#g; s/release\/sim\.wasm/release\/daijia.wasm/g; s/-p sim\b/-p daijia/g; s#crates/sim\b#crates/daijia#g'
```

Expected：`echo` 列出的文件和上面 Files 清单基本一致（多出来的逐个看一眼是不是真的指这个 wasm）。

- [ ] **Step 3：手改 sed 不好处理的几处**

逐个打开确认：

1. `scripts/check.sh` 第 61 行的步骤名 `step "wasm 构建（sim）"` 改成 `step "wasm 构建（daijia）"`。第 13–16 行的 `WEB_WASM`、`NODE_WASM`、`WEB_JS`、`NODE_JS` 应该已经是 `daijia_bg.wasm`、`daijia.js`。
2. `deploy/release.sh:61-69`：复制 `apps/web/src/wasm/node/daijia.js`、`daijia_bg.wasm`，`require('./daijia.js')`。
3. `apps/minigame/scripts/build-minigame.mjs:45-69`：构建命令 `-p daijia --lib`，产物 `daijia.wasm`；输出路径里原来的 `sim/sim_bg.wasm.br` 改成 `daijia/daijia_bg.wasm.br`（目录名也跟着改），同时改 `check-minigame.mjs:27、178-179` 和 `wxEnv.ts:102、109` 里对这个路径的引用，保证三处一致。
4. `apps/minigame/scripts/minigame/glue.mjs:10` 的正则：确认匹配的是 `daijia_bg\.wasm`。
5. `scripts/copy-scan.mjs:16`：扫描路径改成 `server/crates/daijia/src/rules`，并加一项 `server/crates/city/src`（地块名、出城口名是玩家可见的）。照文件里现有的数组写法加。
6. `tools/prototype/export-proto-rules.mjs:11`：输出路径改成 `server/crates/daijia/tests/fixtures/proto-rules.json`。

- [ ] **Step 4：确认没有遗漏**

```bash
grep -rnE 'sim_bg\.wasm|/sim\.js\b|release/sim\.wasm|-p sim\b|crates/sim\b' \
  scripts deploy apps tools CLAUDE.md config/README.md --exclude-dir=node_modules --exclude-dir=dist
```

Expected：只剩 `CLAUDE.md` 和 `config/README.md`（任务 6 改）。

- [ ] **Step 5：前端类型检查和测试**

```bash
(cd apps/web && npx tsc --noEmit && npx vitest run)
```

Expected：通过。

- [ ] **Step 6：确定性比对**

```bash
node scripts/determinism.mjs 2>&1 | tail -5
diff <(node scripts/determinism.mjs 2>&1 | tail -5) /tmp/step1a-baseline/determinism.txt && echo SAME
```

Expected：全部一致；和基线输出相同（如果输出里带了路径或耗时，只比对哈希行）。

- [ ] **Step 7：小游戏构建和校验**

```bash
(cd apps/minigame && npm run build && npm run check)
```

Expected：通过，包体在上限内。

- [ ] **Step 8：提交**

```bash
git add -A
git commit -m "wasm 产物改名 daijia，脚本、前端、小游戏引用跟着改"
```

---

### Task 5：边界检查脚本（Rust 部分）

规格 §3 的三条规则，本步只能检查到 `simcore` 和 `city`（服务端和前端在 1b、1c 才分层）。脚本写成按「层 → 目录 → 规则」的表驱动，1b、1c 往表里加行即可。

**Files:**
- Create: `scripts/check-boundaries.mjs`
- Create: `scripts/check-boundaries.test.mjs`
- Modify: `scripts/check.sh`

- [ ] **Step 1：先写测试**

`scripts/check-boundaries.test.mjs`：

```js
// 用法：node --test scripts/check-boundaries.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkLayer } from './check-boundaries.mjs';

function fixture(files) {
  const root = mkdtempSync(join(tmpdir(), 'bound-'));
  for (const [path, text] of Object.entries(files)) {
    const full = join(root, path);
    mkdirSync(join(full, '..'), { recursive: true });
    writeFileSync(full, text);
  }
  return root;
}

const layer = { name: 'city', dir: 'crates/city', forbidCrates: ['daijia'] };

test('干净的层没有问题', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '[dependencies]\nsimcore = { path = "../simcore" }\n',
    'crates/city/src/lib.rs': '//! 江城地图\npub const MAP_W: u32 = 57;\n',
  });
  assert.deepEqual(checkLayer(root, layer), []);
});

test('依赖了剧本 crate 要报', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '[dependencies]\ndaijia = { path = "../daijia" }\n',
    'crates/city/src/lib.rs': '',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /Cargo\.toml.*daijia/);
});

test('代码里引用剧本 crate 要报', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '',
    'crates/city/src/lib.rs': 'use daijia::State;\n',
  });
  assert.match(checkLayer(root, layer)[0], /lib\.rs:1.*daijia::/);
});

test('业务词要报，注释里也算', () => {
  const root = fixture({
    'crates/city/Cargo.toml': '',
    'crates/city/src/lib.rs': 'pub const A: u8 = 1;\n// 司机从这里出发\n',
  });
  const errs = checkLayer(root, layer);
  assert.equal(errs.length, 1);
  assert.match(errs[0], /lib\.rs:2.*司机/);
});
```

- [ ] **Step 2：跑测试，确认失败**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a
node --test scripts/check-boundaries.test.mjs
```

Expected：FAIL，报 `Cannot find module` 或 `checkLayer is not a function`。

- [ ] **Step 3：写脚本**

`scripts/check-boundaries.mjs`：

```js
#!/usr/bin/env node
// 分层边界检查（规格 2026-11-30-o2o-multi-game-architecture-design.md §3）。
// 底座层和城市层不能引用任何剧本，也不能出现业务词。剧本之间互不引用。
// 1b、1c 把服务端和前端的目录加进 LAYERS。
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

/** 剧本 crate 名。新剧本在这里登记。 */
export const GAMES = ['daijia'];

/** 底座层和城市层里不许出现的业务词。 */
export const BUSINESS_WORDS = [
  '司机', '骑手', '订单', '派单', '接单', '抢单', '商户', '商家', '乘客', '客人',
  '代驾', '外卖', '快递', '网约车', '团购', '团长', '夜班', '运力',
];

/** 要检查的层：dir 相对仓库根目录下的 server/，forbidCrates 是这一层不许依赖的 crate。 */
export const LAYERS = [
  { name: 'simcore', dir: 'crates/simcore', forbidCrates: [...GAMES, 'city'] },
  { name: 'city', dir: 'crates/city', forbidCrates: [...GAMES] },
];

function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return name === 'target' ? [] : walk(full);
    return name.endsWith('.rs') ? [full] : [];
  });
}

/** 检查一层，返回问题列表（每条一行，带文件和行号）。 */
export function checkLayer(root, layer) {
  const errs = [];
  const base = join(root, layer.dir);
  const toml = join(base, 'Cargo.toml');
  if (existsSync(toml)) {
    readFileSync(toml, 'utf8').split('\n').forEach((line, i) => {
      for (const c of layer.forbidCrates) {
        if (new RegExp(`^\\s*${c}\\s*=`).test(line)) {
          errs.push(`${relative(root, toml)}:${i + 1} ${layer.name} 不能依赖 ${c}`);
        }
      }
    });
  }
  for (const file of walk(join(base, 'src'))) {
    readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
      const at = `${relative(root, file)}:${i + 1}`;
      for (const c of layer.forbidCrates) {
        if (new RegExp(`\\b${c}::`).test(line)) errs.push(`${at} ${layer.name} 不能引用 ${c}::`);
      }
      for (const w of BUSINESS_WORDS) {
        if (line.includes(w)) errs.push(`${at} ${layer.name} 出现业务词「${w}」`);
      }
    });
  }
  return errs;
}

/** 剧本之间互不引用。 */
export function checkGames(root) {
  const errs = [];
  for (const g of GAMES) {
    const others = GAMES.filter((x) => x !== g);
    errs.push(...checkLayer(root, { name: g, dir: `crates/${g}`, forbidCrates: others })
      .filter((e) => !e.includes('业务词')));
  }
  return errs;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = join(fileURLToPath(new URL('..', import.meta.url)), 'server');
  const errs = [...LAYERS.flatMap((l) => checkLayer(root, l)), ...checkGames(root)];
  if (errs.length) {
    console.error(errs.join('\n'));
    console.error(`\n边界检查：${errs.length} 处问题`);
    process.exit(1);
  }
  console.log('边界检查：通过');
}
```

测试里 fixture 的路径是 `crates/city/...`，直接以 fixture 根目录当 `root`；实际运行时 `root` 是仓库的 `server/`，两者一致。

- [ ] **Step 4：跑测试，确认通过**

```bash
node --test scripts/check-boundaries.test.mjs
```

Expected：4 个测试全部 PASS。

- [ ] **Step 5：对真实代码跑一遍**

```bash
node scripts/check-boundaries.mjs
```

Expected：`边界检查：通过`。如果报业务词，说明任务 2 第 4 步漏了某处注释，按报出的行号改成中性说法（比如「客人」→「居民」「出行的人」），再跑一遍 `cargo test --release -p daijia --test golden` 确认只改了注释。

- [ ] **Step 6：接进 check.sh**

`scripts/check.sh` 里，在 `step "cargo test（workspace）"` 之前加：

```bash
step "分层边界检查"
node --test scripts/check-boundaries.test.mjs
node scripts/check-boundaries.mjs
```

- [ ] **Step 7：提交**

```bash
git add scripts/check-boundaries.mjs scripts/check-boundaries.test.mjs scripts/check.sh
git commit -m "边界检查：simcore、city 不许引用剧本、不许出现业务词"
```

---

### Task 6：文档跟着改

**Files:**
- Modify: `CLAUDE.md`（目录一节）、`config/README.md:42-43`、`docs/superpowers/specs/2026-11-30-o2o-multi-game-architecture-design.md`（§8 第 1 步）

- [ ] **Step 1：`CLAUDE.md` 目录一节**

把这一行：

```
- `server/`：Rust 工作区（`crates/sim` 玩法内核 / wasm、`crates/server` 服务端、`crates/loadtest` 压测）。
```

改成：

```
- `server/`：Rust 工作区。`crates/simcore` 确定性底座（随机数、哈希）、`crates/city` 江城（地图、寻路）、`crates/daijia` 代驾剧本（玩法内核 / wasm）、`crates/server` 服务端、`crates/loadtest` 压测、`crates/balance` 平衡探针。依赖只能往下：剧本 → city → simcore，`scripts/check-boundaries.mjs` 检查。
```

这一行后面那句「**cargo 命令要在 `server/` 下跑**…」保持不变。

- [ ] **Step 2：`config/README.md`**

第 42–43 行提到 `crates/sim` 的地方改成 `crates/daijia`，命令里的 `-p sim` 改成 `-p daijia`。

- [ ] **Step 3：架构规格 §8 第 1 步**

在「内容：」列表前加一段：

```markdown
第 1 步拆成三份子计划（1a、1b、1c），每份单独合进 main，哈希都不变。拆法和理由见 `docs/superpowers/plans/2026-11-30-o2o-step1a-simcore-city-crates.md` 开头。季节、节日、天气不在第 1 步搬，第 2 步直接用真实日历在 `city` 里重写；`RoadState` 在 1b 随城市配置一起搬。
```

- [ ] **Step 4：提交**

```bash
git add CLAUDE.md config/README.md docs/superpowers/specs/2026-11-30-o2o-multi-game-architecture-design.md
git commit -m "文档：crate 改名和 1a/1b/1c 拆法"
```

---

### Task 7：总验收

- [ ] **Step 1：完整检查**

```bash
cd /Users/liyuqing/sproot/daijia-sim-step1a
scripts/check.sh
```

Expected：最后一行 `check.sh: all steps passed`。其中包括边界检查、workspace 测试、clippy、wasm 构建和包体检查、前端测试、小游戏构建和确定性比对、黄金用例、sim_balance。

- [ ] **Step 2：再对一次三份基线**

```bash
cd server
cargo test --release -p daijia --test golden
cmp crates/daijia/tests/golden/cases.json /tmp/step1a-baseline/cases.json && echo GOLDEN_FILE_SAME
cargo run --release -p daijia --bin sim_balance 2>&1 | diff - /tmp/step1a-baseline/sim_balance.txt && echo BALANCE_SAME
cargo run --release -p daijia --bin sim_hash -- --config-hash | diff - /tmp/step1a-baseline/config_hash.txt && echo CONFIG_SAME
grep -n 'SIM_VERSION: u32' crates/daijia/src/lib.rs
```

Expected：三个 `SAME`；`SIM_VERSION` 仍是 58（这一步不 +1）。

- [ ] **Step 3：在浏览器里玩一晚**

按项目的 `.claude/launch.json`（没有就用 `apps/web` 的 dev 命令）起前端和服务端，进代驾，从白天面板开工，跑完一整晚，看结算页正常出数。地图上总部地块显示「夜鹰代驾总部」。

- [ ] **Step 4：推送、开 PR**

```bash
git push -u origin o2o/step1a-crates
gh pr create --base main --title "O2O 第 1a 步：拆出 simcore、city，sim 改名 daijia" --body "$(cat <<'EOF'
按 docs/superpowers/plans/2026-11-30-o2o-step1a-simcore-city-crates.md 实施。

- simcore：rng、hash
- city：江城地图、寻路、KM 匹配；总部地块的公司名交还剧本
- sim 改名 daijia，wasm 产物改名 daijia.*
- 边界检查脚本（simcore、city 两层）

模拟结果不变：黄金用例、sim_balance 输出、配置哈希、wasm/原生确定性比对都和改动前一致；SIM_VERSION 不变。
玩家可见文案没有改动（「夜鹰代驾总部」只是从 city 挪到 daijia 的 json.rs）。

🤖 Generated with [Claude Code](https://claude.com/claude-code)
EOF
)"
```

---

## 自查记录

- **规格覆盖**：§8 第 1 步第 1 项（simcore 的 rng、hash）→ 任务 1；`Game` 接口 → 推到 1b，理由见开头。第 2 项（city）→ 任务 2，季节、节日、天气、`RoadState` 的去向见开头。第 3 项（改名）→ 任务 3、4。第 6 项（边界检查）→ 任务 5，服务端和前端部分在 1b、1c。验收四条：哈希不变 → 任务 1/2/3 的 golden、任务 7；sim_balance 一致 → 任务 3 第 6 步、任务 7；check.sh → 任务 7；能玩一晚 → 任务 7 第 3 步（首页在 1c）。
- **规格里写的 `json`（规范 JSON）**：现在没有独立模块，哈希用的是 `serde_json::to_string` 加 `float_roundtrip`，已经在 `simcore::hash` 里，不另建模块。
- **类型一致**：`simcore::Rng`、`simcore::state_hash`、`simcore::fnv1a64`、`city::{city, city_for_seed, City, Zone, MAP_SEED, MAP_W, MAP_H, HQ_NAME}`、`city::path::PathGrid`、`city::km::solve_min`、`daijia::json::{city_json, city_json_for_seed}` 在各任务里写法一致。

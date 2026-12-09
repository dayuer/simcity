# O2O 第 1b 步：Game 接口、服务端拆 base 和 games、换表换接口、拆配置

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 服务端只通过 `simcore::Game` 接口认识剧本，代驾专有的服务端机制收进 `games/daijia/`；数据库和接口按剧本分开（§5.3）；配置拆成 `config/city.jsonc` 和 `config/games/daijia.jsonc`（§5.4），`RoadState` 随城市配置搬进 `city`。代驾的模拟结果一个字节都不变。

**Architecture:** 底座（`simcore` 的接口、`server/src/base/`）只认 JSON 进出的 `Game`/`GameServer` 两个接口，不认识任何业务字段；代驾在 `crates/daijia` 里实现 `Game`，在 `server/src/games/daijia/` 里实现 `GameServer`（开局上下文、夜晚储备、地盘费、排行榜这些钩子）。剧本注册表是编译期写死的列表，现在只有代驾一项。状态哈希只看序列化出来的 `State` 字节，这一步不动 `State`、不动规则，所以黄金用例和 `sim_balance` 逐字节不变（`sim_balance` 不打印配置哈希）。配置哈希会变（字段从 `Config` 里搬走了），这是预期内的，客户端和服务端一起发版，旧页面拿到 426 刷新即可。

**Tech Stack:** Rust（axum 0.8、sqlx 0.8 + Postgres、futures-util、ts-rs、wasm-bindgen）、TypeScript（apps/web、apps/minigame）、Node 脚本。

**规格：** `docs/superpowers/specs/2026-11-30-o2o-multi-game-architecture-design.md` §3、§4.1、§5.1–5.4、§8 第 1 步。1a 计划（`docs/superpowers/plans/2026-11-30-o2o-step1a-simcore-city-crates.md`）开头的拆分表定了 1b 的范围。

---

## 1b 做什么、不做什么

| 做 | 对应 |
|---|---|
| `simcore::Game` 接口，`daijia` 实现它 | 规格 §5.1，§8 第 1 步第 1、3 项 |
| 服务端拆 `base/`、`games/daijia/`，剧本注册表 | §5.2，第 4 项 |
| 换表（`game` 列、`nights` → `runs`）和接口（`/api/<game>/…`） | §5.3，第 4 项 |
| 配置拆成 `city.jsonc` + `games/daijia.jsonc`，`GAME_CONFIG_DIR` | §5.4，第 2 项 |
| `RoadState` 搬进 `city` | 1a 推迟到这里 |
| 边界检查扩到 `server/src/base/` | 第 6 项 |

**刻意不做的事，以及原因：**

1. **`calendar` 一节不拆。** 季节、节日、天气在第 2 步整个换成真实日历，届时直接在 `city.jsonc` 里新写，再删掉 `games/daijia.jsonc` 里的 `calendar`。现在按字段拆一遍，就是拆一个马上要推倒的版本。
2. **代驾专有的路由不改路径。** 规格 §5.3 只换 `cmd`、开局、收工、配置四个接口。`/api/night/batch`、`/api/district`、`/api/turf/challenge`、`/api/ad/*`、`/api/reports/read`、`/api/me` 路径不动，只把代码挪进 `games/daijia/`。这些接口只有代驾有，第二个剧本来了再决定它们的形状。
3. **`saves` 表里代驾专有的列不搬。** `charges`、`tokens`、`cumulative_earned` 留在 `saves` 表，规格 §5.3 没要求拆表。底座的 `save.rs` 只读写 `data` 和 `version`，这三列由 `games/daijia/` 自己用 SQL 读写（同一个事务）。
4. **前端目录不搬。** 首页、`apps/web/src/games/daijia/`、小游戏分包都是 1c。1b 只改前端调用的接口路径和配置加载。

## 关键决定

### D1：`Game` 接口

照规格 §5.1，补两处：

- **加 `is_over`。** 底座的过期任务（`jobs.rs`）、`/api/reset`、开局都要知道「这局存档是不是已经结束」（代驾里是破产或被收购结局）。现在是 `engine::is_bankrupt` 直接读字段，底座不能读业务字段，所以进接口。
- **`CmdError` 放 `simcore`，分两种。** `Invalid(String)`：存档或开局快照读不出来，服务端返回 500。`Rejected(String)`：规则不允许，返回 400，字符串原样给客户端（代驾里就是 `CmdError` 的 snake_case 名，和现在一样）。
- **种子是 `u64`。** 服务端现在生成的是 `next_u32() as i64`，代驾内部 `seed as u32`，结果和现在完全一样。数据库 `seed BIGINT` 不变。
- **`RunOutcome` 去掉 `earned`、`turf_fee`，换成 `ledger`。** `turf_fee` 现在恒为 0（DS-53 没做），所以代驾的 `ledger` 现在是空列表。`earned` 喂的是 `saves.cumulative_earned`（排行榜），它不是流水，改由代驾的 `GameServer::after_settle` 钩子读 `result["net"]` 自己加。

### D2：服务端两层接口

- `base::engine::GameEngine`：`simcore::Game` 的对象安全包装（同步），`GameImpl<G: Game>` 一行实现。替换现在的 `CommandEngine`、`NightEngine`、`SimEngine`。
- `base::game_server::GameServer`：剧本在服务端的钩子（异步，返回 `BoxFuture`，不加 `async-trait` 依赖，`futures-util` 已在依赖里）。底座的开局、收工、新玩家、批量结算流程在固定的点调用它。
- 注册表 `games::Registry`：`HashMap<&'static str, Arc<dyn GameServer>>`，`games::registry()` 里写死，现在只有 `daijia`。`AppState` 持有 `Arc<Registry>`，路由里的 `{game}` 查不到返回 404 `unknown_game`。

### D3：ts-rs 类型

底座的响应结构里 `state`、`ctx`、`result` 是 `Value`，不能再写 `#[ts(as = "daijia::State")]`（边界检查会拦）。做法：底座响应结构的这些字段写 `#[ts(type = "unknown")]`；代驾在 `games/daijia/wire.rs` 里声明同名的、带强类型的 TS 导出结构（只用于导出 TS 和测试里反序列化），导出文件名不变（`NightStartResp.ts`、`NightFinishResp.ts`、`CmdResp.ts`、`MeResp.ts`），所以 `apps/web` 的类型引用一处都不用改。底座的结构改名为 `RunStartResp` 等，不导出 TS。

### D4：配置拆分和哈希

- `config/city.jsonc` 这一步只放三组城市事实：`roads` 里的道路物理（`enabled`、`level_cost`、`epoch_min`、`level_at`、`detour_add`、`bridge_spill`），`map.km_per_tile`（原 `night.km_per_tile`），`travel.bike_speed`、`travel.car_speed`（原 `drivers.bike_speed`、`drivers.car_speed`）。`roads.zone_radius`、`zone_weight`、`burst_add`、`burst_dur` 是代驾对散场爆单的反应，留在 `games/daijia.jsonc` 的 `roads` 里。
- `config/gameplay.jsonc` 改名为 `config/games/daijia.jsonc`，删掉上面搬走的字段。
- `city` 有自己的配置模块（`city::config`：`include_str!` 默认值、`OnceLock`、`install`、`cfg`、`config_hash`），和 `daijia::config` 同一套写法（深合并覆盖、按组校验）。
- **对外只有一个哈希。** `daijia::config::config_hash()` 改成 `fnv1a64(city_hash + ":" + game_hash)` 的 16 位十六进制。所有现在用单个配置哈希的地方（开局 `configHash` 校验、`runs.config_hash`、小游戏 `sim.config_hash()`、`determinism.mjs`、`release.sh`）语义不变，只是值变了。`/api/<game>/config` 返回 `{ simVersion, hash, city: {hash, config}, game: {hash, config} }`。
- wasm：`install_config(city_jsonc, game_jsonc)` 两个参数；`install_default_config()` 把两份默认值都装上（小游戏靠它，两份都编进 wasm）。
- 环境变量 `GAMEPLAY_CONFIG` 换成 `GAME_CONFIG_DIR`：目录下有 `city.jsonc` 和 `games/daijia.jsonc`（缺哪个就用编进二进制的默认值）。生产机现在不设这个变量，部署文件不用改。

### D5：数据库迁移 0020

一条迁移，直接改表，不留兼容：

```sql
-- 0020_games.sql：按剧本分存档、局、命令日志、流水（规格 §5.3）。
ALTER TABLE saves ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE saves DROP CONSTRAINT saves_pkey;
ALTER TABLE saves ADD PRIMARY KEY (player_id, game);
ALTER TABLE saves ALTER COLUMN game DROP DEFAULT;

ALTER TABLE nights RENAME TO runs;
ALTER TABLE runs ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE runs ALTER COLUMN game DROP DEFAULT;
DROP INDEX nights_one_running_per_player;
CREATE UNIQUE INDEX runs_one_running_per_player_game ON runs (player_id, game) WHERE status = 'running';

ALTER TABLE cmd_log ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE cmd_log DROP CONSTRAINT cmd_log_pkey;
ALTER TABLE cmd_log ADD PRIMARY KEY (player_id, game, cmd_id);
ALTER TABLE cmd_log ALTER COLUMN game DROP DEFAULT;

ALTER TABLE ledger ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE ledger ALTER COLUMN game DROP DEFAULT;
ALTER TABLE ledger RENAME COLUMN night_id TO run_id;
```

- 先加默认值填旧行，再去掉默认值：新代码哪里漏写 `game`，插入时就报错，测试能抓到。
- 约束名以 0001/0018 里的实际名字为准，写迁移前用 `\d saves`、`\d runs` 在测试库里核对（`nights_status_check`、`nights_settled_at_matches_status` 改表名后名字不变，不用动）。
- `db.rs` 的 `migrator()` 是手写的 `include_str!` 列表，要加第 20 项。
- 其他表（`players`、`sessions`、`used_tickets`、`districts`、`turfs`、`challenges`、`seasons`、`game_events`）不动。

### D6：`RoadState` 怎么拆

`night/roads.rs` 里只读城市和道路配置的部分搬到 `city::roads`；读代驾 `Night` 和需求曲线的两个函数留在代驾：

| 搬进 `city::roads` | 留在 `daijia::night::roads` |
|---|---|
| `RoadState` 结构、`for_city(&City, zone_radius)`、`on_burst`、`set_bridge`、`congestion`、按压力算拥堵等级的纯函数 | `refresh(n: &mut Night)`、`pressure(n: &Night, t)`（读 `n.st.day`、季节、节日、`demand`、`spawn::biz_k`、`zone_weight`、`burst_add`） |

- `zone_radius` 是代驾配置，`for_city` 改成把它当参数传进去。
- `refresh` 现在直接改 `RoadState` 的私有字段，搬家后改成调用 `city::roads` 上的公开方法；每一个浮点运算的顺序和类型保持原样（同样的 `libm` 调用），这是哈希不变的前提。`city/Cargo.toml` 加 `libm`，并复制 sim 的 `clippy.toml` 禁用规则（1a 已复制）。
- `roads.rs` 现有的单测（:175-250）里只测城市部分的搬去 `city`，需要 `Night` 的留在代驾。

## 文件结构

| 文件 | 动作 | 职责 |
|---|---|---|
| `server/crates/simcore/src/game.rs` | 新建 | `Game`、`CmdError`、`RunOutcome`、`LedgerEntry` |
| `server/crates/daijia/src/game.rs` | 新建 | `pub struct Daijia; impl simcore::Game for Daijia` |
| `server/crates/daijia/tests/game.rs` | 新建 | `Daijia` 走接口和直接调规则的结果逐字节相同 |
| `server/crates/city/src/config.rs`、`server/crates/city/src/roads.rs` | 新建 | 城市配置；`RoadState` |
| `config/city.jsonc` | 新建 | 道路物理、地图比例、交通方式基础速度 |
| `config/gameplay.jsonc` → `config/games/daijia.jsonc` | 改名并删字段 | 代驾数值 |
| `server/crates/server/src/base/` | 新建目录 | `engine.rs`（`GameEngine`）、`game_server.rs`（`GameServer`）、`session.rs`、`guard.rs`、`error.rs`、`db.rs`、`save.rs`（只管 `data`/`version`）、`runs.rs`（开局、收工、重放、结算，原 `routes/night.rs` + `settle.rs` 的通用部分）、`cmd.rs`（原 `routes/cmd.rs`）、`jobs.rs`（通用部分）、`ledger.rs`、`ops_config.rs`、`metrics.rs`、`recovery.rs`、`names.rs`、`name_log.rs`、`events.rs`、`static_files.rs`、`wx.rs`、`cities.rs`、`config.rs` |
| `server/crates/server/src/games/mod.rs` | 新建 | `Registry`、`registry()` |
| `server/crates/server/src/games/daijia/` | 新建目录 | `mod.rs`（`impl GameServer`）、`wire.rs`（ts 导出）、`save_ext.rs`（`charges`/`tokens`/`cumulative_earned`）、`refill.rs`、`season.rs`、`district/`、`turf_lookup.rs`、`settle_ext.rs`（地盘主分成、排行榜通知）、`routes/{batch,district,turf,ad,reports,me}.rs`、`gameplay.rs`、`gm/{manifest,gameplay}.rs` |
| `server/crates/server/src/routes/mod.rs` | 改 | 只剩路由表 |
| `server/crates/server/src/{engine,commands,night_engine,settle}.rs` | 删 | 被 `base/` 替代 |
| `server/crates/server/migrations/0020_games.sql` | 新建 | 见 D5 |
| `apps/web/src/core/api/client.ts`、`core/day/api.ts`、`core/simConfig.ts` | 改 | 新接口路径、两份配置 |
| `apps/web/src/main.ts`、`lab/shot.ts`、`tests/setup-gameplay.ts` | 改 | demo 模式和测试读两份配置 |
| `apps/minigame/src/wxEnv.ts`、`apps/minigame/scripts/check-minigame.mjs` | 改 | 配置哈希核对 |
| `scripts/{check-boundaries.mjs,check-boundaries.test.mjs,determinism.mjs,curl-walkthrough.sh,curl-walkthrough-craft.mjs,curl-walkthrough-expect.mjs,capture-lw-screenshots.mjs}` | 改 | 见各任务 |
| `deploy/release.sh` | 改 | 复制两份配置进 ops-artifact（只改要复制的文件列表，不碰 main 检查） |
| `CLAUDE.md`、`config/README.md`、规格 §5.4/§8 | 改 | 路径和规则 |

## 本计划里用到的约定

- cargo 命令都在 `server/` 下跑。
- 服务端测试需要 Postgres：`TEST_DATABASE_URL`，默认 `postgres://postgres:dev@127.0.0.1:5440/postgres`。本机没有 Docker 时，测试库在 `ssh m4` 上，用隧道连（`ssh -N -L 5440:127.0.0.1:5440 m4`）。
- 每个任务结束时必须通过：`cargo build --workspace`、`cargo test --workspace`、`cargo test --release -p daijia --test golden`，再提交。动了前端的任务另加 `cd apps/web && npx tsc --noEmit && npx vitest run`。
- 工作分支：从最新的 `main` 开 `o2o/step1b`，在独立 worktree（`../daijia-sim-step1b`）里做。

### 1c 先合并时的路径对照

1c（前端搬目录、首页、小游戏分包）预计比 1b 先进 main。开工前先看 `main` 上的实际路径；若 1c 已合并，本计划里提到的前端文件按下表找（内容没变，只是搬了家）：

| 本计划里写的 | 1c 之后 |
|---|---|
| `apps/web/src/core/api/client.ts` | `apps/web/src/games/daijia/core/api/client.ts` |
| `apps/web/src/core/day/api.ts` | `apps/web/src/games/daijia/core/day/api.ts` |
| `apps/web/src/core/simConfig.ts` | `apps/web/src/games/daijia/core/simConfig.ts` |
| `apps/web/src/main.ts`（demo 模式 `?raw` 配置导入） | `apps/web/src/games/daijia/main.ts`（新的 `src/main.ts` 只是首页和加载器，不导入配置） |
| `apps/web/src/lab/shot.ts` | `apps/web/src/games/daijia/lab/shot.ts` |
| `apps/web/src/core/api/gen/*` | `apps/web/src/games/daijia/core/api/gen/*`（`server/.cargo/config.toml` 的 `TS_RS_EXPORT_DIR` 已指向这里） |
| `apps/minigame/src/wxEnv.ts` 里的 `install_default_config` | `apps/minigame/src/games/daijia/sim.ts` |

`apps/web/tests/setup-gameplay.ts`、`apps/minigame/scripts/check-minigame.mjs` 没搬。

---

### Task 0：开分支，录下改动前的基线

- [ ] **Step 1：开 worktree**

```bash
cd /Users/liyuqing/sproot/daijia-sim
git fetch origin && git worktree add ../daijia-sim-step1b -b o2o/step1b origin/main
cd ../daijia-sim-step1b && (cd apps/web && npm ci --no-audit --no-fund)
```

- [ ] **Step 2：录基线**

```bash
mkdir -p /tmp/step1b-baseline && cd server
cargo run --release -p daijia --bin sim_balance > /tmp/step1b-baseline/sim_balance.txt 2>&1
cp crates/daijia/tests/golden/cases.json /tmp/step1b-baseline/cases.json
cargo test --workspace 2>&1 | grep -E '^test result' | awk '{s+=$4} END {print s}' > /tmp/step1b-baseline/test_count.txt
cd .. && node scripts/determinism.mjs 2>&1 | tail -5 > /tmp/step1b-baseline/determinism.txt
```

`sim_balance` 不打印配置哈希，所以任务 6 拆配置后它也必须逐字节相同。

---

### Task 1：`simcore::Game` 接口，`daijia` 实现它

**Files:** 新建 `simcore/src/game.rs`、`daijia/src/game.rs`、`daijia/tests/game.rs`；改 `simcore/src/lib.rs`、`daijia/src/lib.rs`。

- [ ] **Step 1：写接口**

```rust
// server/crates/simcore/src/game.rs
//! 剧本接口（规格 §5.1）。服务端和 wasm 包装只认它；进出都是 JSON，剧本内部用强类型。

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdError {
    /// 存档、快照或上下文读不出来：服务端 500。
    Invalid(String),
    /// 规则不允许：服务端 400，字符串原样给客户端。
    Rejected(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    pub kind: String,
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub state: Value,
    /// 原样回给客户端的结算。
    pub result: Value,
    pub hash: String,
    /// 回合制剧本可以为空。
    pub checkpoints: Vec<String>,
    pub checkpoint_ticks: u32,
    /// 这一局要写进流水的钱。
    pub ledger: Vec<LedgerEntry>,
}

pub trait Game {
    const ID: &'static str;
    const SIM_VERSION: u32;

    fn new_state(seed: u64, opts: &Value) -> Value;
    fn apply_command(state: &Value, cmd: &Value) -> Result<Value, CmdError>;
    /// 开一局：校验能不能开，给出这一局的上下文。`env` 是服务端查好的外部事实（代驾：自己和别人占的地盘）。
    fn start_run(state: &Value, seed: u64, env: &Value) -> Result<Value, CmdError>;
    /// 用开局快照 + 上下文 + 种子 + 玩家操作日志重放出结果。纯函数。
    fn run(start: &Value, ctx: &Value, seed: u64, input: &Value) -> Result<RunOutcome, String>;
    /// 存档是否已经结束（不能再开局）。
    fn is_over(state: &Value) -> bool;
}
```

`lib.rs` 加 `pub mod game; pub use game::{CmdError, Game, LedgerEntry, RunOutcome};`。

- [ ] **Step 2：先写失败的测试**

`daijia/tests/game.rs`：对 `tests/golden/cases.json` 里每个用例，分别走 `Daijia::run(...)` 和直接调 `run_night_with_checkpoints(...)`，断言 `hash`、`checkpoints`、`serde_json::to_string(&result)`、`state` 完全相同；`Daijia::apply_command` 对一条合法命令和一条非法命令（返回 `Rejected` 且字符串等于现在 `CmdError` 的 snake_case 名）；`Daijia::is_over` 对破产存档为真、新存档为假；`Daijia::new_state(s, &Value::Null)` 等于现在的 `initial_state` 对同一地图种子的结果。

运行 `cargo test -p daijia --test game`，预期编译失败（`Daijia` 不存在）。

- [ ] **Step 3：实现 `daijia/src/game.rs`**

把 `server/crates/server/src/engine.rs` 里的逻辑原样搬过来：

- `new_state(seed, _)`：`new_state_with_seed(seed as u32)` 序列化。地图种子避开 0 和 `city::MAP_SEED` 的随机逻辑留在服务端（它是「给新玩家发种子」，不是规则）。
- `apply_command`：反序列化 `State` 失败 → `Invalid`；`migrate_legacy()`；命令 JSON 解析失败 → `Rejected("bad_command")`；`daijia::apply_command` 的 `CmdError` → `Rejected(snake_case)`。
- `start_run(state, _seed, env)`：`is_over` 为真 → `Rejected("bankrupt")`；返回 `{"ownedSlots": env["ownedSlots"], "fareBonusPct": 0}`（和 `routes/night.rs` 现在拼的 ctx 字节相同）。
- `run`：照 `SimEngine::run`，`seed as u32`，`checkpoint_ticks = cfg().night.checkpoint_ticks`，`ledger: vec![]`。`result["bankrupt"]` 的写法不变。
- `is_over`：照 `engine::is_bankrupt`。

`lib.rs` 加 `pub mod game; pub use game::Daijia;`。

- [ ] **Step 4：跑测试、黄金用例，提交**

```bash
cargo test -p daijia --test game && cargo test --release -p daijia --test golden
git commit -am "1b: simcore::Game 接口，daijia 实现"
```

---

### Task 2：服务端换成 `GameEngine`

**Files:** 新建 `server/src/base/engine.rs`；删 `engine.rs`、`commands.rs`、`night_engine.rs`；改 `app.rs`、`settle.rs`、`jobs.rs`、`routes/{cmd,night,batch,me,auth}.rs` 和 tests 里实现假引擎、手写 `NightRun` 的文件（batch、events、district_rank、metrics、finish、migrate）。

- [ ] **Step 1：写包装**

```rust
// server/crates/server/src/base/engine.rs
use std::marker::PhantomData;
use serde_json::Value;
use simcore::{CmdError, Game, RunOutcome};

pub trait GameEngine: Send + Sync {
    fn id(&self) -> &'static str;
    fn sim_version(&self) -> u32;
    fn new_state(&self, seed: u64, opts: &Value) -> Value;
    fn apply_command(&self, state: &Value, cmd: &Value) -> Result<Value, CmdError>;
    fn start_run(&self, state: &Value, seed: u64, env: &Value) -> Result<Value, CmdError>;
    fn run(&self, start: &Value, ctx: &Value, seed: u64, input: &Value) -> Result<RunOutcome, String>;
    fn is_over(&self, state: &Value) -> bool;
}

pub struct GameImpl<G: Game>(PhantomData<fn() -> G>);
impl<G: Game> GameImpl<G> { pub fn new() -> Self { Self(PhantomData) } }

impl<G: Game> GameEngine for GameImpl<G> {
    fn id(&self) -> &'static str { G::ID }
    fn sim_version(&self) -> u32 { G::SIM_VERSION }
    fn new_state(&self, seed: u64, opts: &Value) -> Value { G::new_state(seed, opts) }
    fn apply_command(&self, s: &Value, c: &Value) -> Result<Value, CmdError> { G::apply_command(s, c) }
    fn start_run(&self, s: &Value, seed: u64, env: &Value) -> Result<Value, CmdError> { G::start_run(s, seed, env) }
    fn run(&self, st: &Value, ctx: &Value, seed: u64, i: &Value) -> Result<RunOutcome, String> { G::run(st, ctx, seed, i) }
    fn is_over(&self, s: &Value) -> bool { G::is_over(s) }
}
```

`parse_inputs` 的校验（null / `{}` / 数组）挪进 `daijia::Daijia::run`（输入日志的形状是剧本的事），`routes/night.rs` 里的 `check_input_log` 先留着，任务 3 挪进代驾。

- [ ] **Step 2：替换调用点**

`AppState` 的 `engine`、`night_engine` 两个字段合成 `engine: Arc<dyn GameEngine>`（任务 3 再换成注册表）。逐个改：`routes/cmd.rs:94`（`Invalid` → 500，`Rejected` → 400）、`settle.rs:29` 的 `replay`、`settle.rs:85` 的 `run.earned` 改读 `run.result["net"]`（任务 3 挪进代驾钩子）、`settle.rs:88-95` 的 `turf_fee` 改成遍历 `run.ledger` 插 `ledger`、`jobs.rs`、`routes/night.rs`、`routes/batch.rs`、`routes/me.rs`、`routes/auth.rs`。`with_night_engine` 构造函数改名为 `with_engine`，测试里的假引擎改成实现 `GameEngine`。

- [ ] **Step 3：跑全部服务端测试，提交**

```bash
cargo test --workspace && cargo test --release -p daijia --test golden
git commit -am "1b: 服务端改用 GameEngine，删掉 SimEngine/CommandEngine/NightEngine"
```

测试总数应和 `/tmp/step1b-baseline/test_count.txt` 相同（Task 1 新增的 `game.rs` 测试除外）。

---

### Task 3：服务端拆 `base/` 和 `games/daijia/`，加注册表和 `GameServer`

**Files:** 见「文件结构」。这一步只搬代码、按钩子切开，接口路径和表结构不动。

- [ ] **Step 1：写 `GameServer` 和注册表**

```rust
// server/crates/server/src/base/game_server.rs
use std::sync::Arc;
use futures_util::future::BoxFuture;
use serde_json::Value;
use sqlx::PgConnection;
use crate::base::engine::GameEngine;
use crate::base::error::ApiError;
use crate::base::runs::RunRow;
use simcore::RunOutcome;

/// 剧本在服务端的钩子。底座的流程在固定的点调用；剧本专有的表和列由剧本自己读写。
pub trait GameServer: Send + Sync {
    fn engine(&self) -> &dyn GameEngine;
    /// 新玩家第一次进这个剧本：给存档发初始状态（种子由底座发）。返回初始 state。
    fn on_new_player<'a>(&'a self, tx: &'a mut PgConnection, player_id: i64, seed: u64)
        -> BoxFuture<'a, Result<Value, ApiError>>;
    /// 开局前：扣资源（代驾：夜晚储备）、查外部事实。返回 (`env`, 要并进开局快照的额外字段)。
    fn before_start<'a>(&'a self, tx: &'a mut PgConnection, player_id: i64, state: &'a Value, now_ms: i64)
        -> BoxFuture<'a, Result<(Value, serde_json::Map<String, Value>), ApiError>>;
    /// 结算入库后、提交前（代驾：排行榜累计收入、地盘主分成）。
    fn after_settle<'a>(&'a self, tx: &'a mut PgConnection, run: &'a RunRow, outcome: &'a RunOutcome)
        -> BoxFuture<'a, Result<(), ApiError>>;
    /// 读存档前，把还没入账的流水并进 state（代驾：地盘奖励）。
    fn apply_pending<'a>(&'a self, tx: &'a mut PgConnection, player_id: i64, state: &'a mut Value)
        -> BoxFuture<'a, Result<(), ApiError>>;
    /// 提交后（事务外）：通知类副作用（代驾：排名推送）。
    fn after_commit<'a>(&'a self, app: &'a crate::app::AppState, player_id: i64) -> BoxFuture<'a, ()>;
    /// 这个剧本专有的路由。
    fn routes(&self) -> axum::Router<crate::app::AppState>;
    /// 校验输入日志的形状（代驾：按 tick 的数组、tick < TICKS）。
    fn check_input(&self, input: &Value) -> Result<(), ApiError>;
}

// server/crates/server/src/games/mod.rs
pub mod daijia;
pub struct Registry(std::collections::BTreeMap<&'static str, Arc<dyn GameServer>>);
impl Registry {
    pub fn get(&self, id: &str) -> Result<&Arc<dyn GameServer>, ApiError> {
        self.0.get(id).ok_or_else(|| ApiError::not_found(Code::UnknownGame))
    }
    pub fn all(&self) -> impl Iterator<Item = &Arc<dyn GameServer>> { self.0.values() }
}
pub fn registry() -> Registry {
    let mut m: std::collections::BTreeMap<&'static str, Arc<dyn GameServer>> = Default::default();
    m.insert(::daijia::Daijia::ID, Arc::new(daijia::DaijiaServer::new()));
    Registry(m)
}
```

钩子的确切参数以搬代码时的实际需要为准，但每个钩子只能出现在上面列的那个调用点。底座不得出现 `charges`、`turf`、`district`、`rank` 这些名字，边界检查（任务 8）会查业务词，这几个英文名在 code review 时人工确认。

- [ ] **Step 2：按下表搬代码**

| 现在 | 去处 |
|---|---|
| `session.rs`、`guard.rs`、`db.rs`、`config.rs`、`metrics.rs`、`ops_config.rs`、`recovery.rs`、`wx.rs`、`static_files.rs`、`names.rs`、`name_log.rs`、`cities.rs`、`events.rs`、`gm/{mod,ban,events,grants,moderation,ops_config}.rs`、`ws/` | `base/`（`git mv`，中文注释里的业务词改成中性说法） |
| `error.rs` | `base/error.rs`；代驾专有的错误码（`NoCharges`、`NoTokens`、`Shielded`、`Cooldown`、`MaxTurfs`、`Offseason`）保留在同一个 `Code` 枚举里（客户端按字符串认），注释写明是哪个剧本的 |
| `save.rs` | `base/save.rs` 只留 `lock_save`/`save_back` 的 `data`、`version`；`charges`/`tokens`/`cumulative_earned` 的读写、`refill_save`、`apply_pending_ledger` → `games/daijia/save_ext.rs` |
| `settle.rs` | `base/runs.rs`（`replay`、`settle_one` 的通用部分：写 `nights` 结算列、遍历 `outcome.ledger` 写流水、`NightSettled` 事件）；`cumulative_earned`、`settle_turf_owner_fees` → `games/daijia/settle_ext.rs`，经 `after_settle` 调用 |
| `routes/night.rs` | 通用的版本检查、一局只能一个、冻结快照、收工重放 → `base/runs.rs`；扣储备、`turfOwners`、`ownedSlots` → `before_start`；`check_input_log` → `check_input`；排名通知 → `after_commit` |
| `routes/cmd.rs` | `base/cmd.rs` |
| `jobs.rs` | 剪枝、过期 → `base/jobs.rs`（`is_over` 走引擎）；`notify_player_rank_changed`、`season::advance_season` → `games/daijia/jobs.rs`，由 `main.rs` 启动 |
| `routes/auth.rs` | `base/auth.rs`；初始存档走 `on_new_player`，片区分配（`assign_player_to_district`）挪进代驾的 `on_new_player` |
| `engine.rs` 里的 `initial_state_with_random_seed` 的种子逻辑 | `base/runs.rs::new_player_seed()` |
| `refill.rs`、`season.rs`、`turf_lookup.rs`、`district/`、`gameplay.rs`、`routes/{batch,district,turf,ad,reports,me,name}.rs`、`gm/{manifest,gameplay,players,restore}.rs` | `games/daijia/`（`gm/players.rs`、`gm/restore.rs` 里通用的部分若能干净分开就分，分不开整体留代驾，在文件头写明） |

`AppState` 里 `ranks: Arc<RankCache>` 挪进 `DaijiaServer`；`AppState` 加 `games: Arc<Registry>`。`app.rs` 的路由表：底座路由不变，再 `merge` 每个剧本的 `routes()`。

- [ ] **Step 3：ts 导出（D3）**

底座响应结构的 `Value` 字段写 `#[ts(type = "unknown")]` 并去掉 `export`；`games/daijia/wire.rs` 声明同名强类型结构并 `#[ts(export)]`。生成后：

```bash
cargo test --workspace export_bindings
git diff --stat apps/web/src/core/api/gen
```

预期 `gen/` 没有变化（文件名和内容都和改动前相同）。

- [ ] **Step 4：跑测试，提交**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo test --release -p daijia --test golden
git commit -am "1b: 服务端拆 base/ 和 games/daijia/，剧本注册表和 GameServer 钩子"
```

---

### Task 4：换表（迁移 0020）

**Files:** 新建 `migrations/0020_games.sql`；改 `base/db.rs`（`migrator()` 加第 20 项）、所有读写 `saves`/`nights`/`cmd_log`/`ledger` 的 SQL（清单见下）、tests 里的直接 SQL（turf_challenge、batch、night、events、reset、cmd、me、gm_restore、metrics、turf_income、migrate、finish、gm_read、schema、ad、season、gm_grants、attack）、`loadtest/src/main.rs:187,421`。

- [ ] **Step 1：在测试库核对约束名**

```bash
psql "$TEST_DATABASE_URL" -c '\d saves' -c '\d nights' -c '\d cmd_log' -c '\d ledger'
```

把 D5 里的 `saves_pkey`、`cmd_log_pkey`、`nights_one_running_per_player` 换成实际名字。

- [ ] **Step 2：先改 `tests/schema.rs`，让它失败**

断言表清单里有 `runs` 没有 `nights`；`saves`、`runs`、`cmd_log`、`ledger` 都有 `game` 列且无默认值；`ledger` 有 `run_id`；同一玩家同一剧本两局 running 违反唯一索引，不同剧本不违反（插一行 `game='test'` 的 running 局）。运行确认失败。

- [ ] **Step 3：写迁移，改所有 SQL**

SQL 清单（文件名是任务 3 搬家后的位置，搬家前的行号见括号）：`save` 的 lock/back（save.rs:26、:56）、`auth` 的初始存档 `ON CONFLICT (player_id, game)`（auth.rs:26）、`runs`（night.rs:75/122/220/244、batch.rs:59/105、cmd.rs:70、me.rs:89/187、settle.rs:105、jobs.rs:116/149/166/187、district/assign.rs:199、gm/players.rs:253/309-314/382/396、gm/restore.rs:63/76/106/117/215/226）、`cmd_log`（cmd.rs:57/120、jobs.rs:34-38、gm/players.rs:280）、`ledger`（settle.rs:89/187、save.rs:91/110、season.rs:210、gm/grants.rs:70/108、gm/players.rs:173/183、gm/restore.rs:115/224）、`saves` 其他（season.rs:217、district/challenge.rs:216、district/rank.rs:334/364/404、gm/players.rs:133、gm/restore.rs:147）。

规则：底座的 SQL 用调用方传进来的 `game`；代驾的 SQL 写死 `'daijia'`（用 `::daijia::Daijia::ID` 绑定参数，不在 SQL 字符串里拼）。`NightRow` 改名 `RunRow`，加 `game` 字段。`migrate.rs`/`schema.rs` 里按版本号跑部分迁移的测试，版本号 ≤19 的部分不动，最后跑全量时查 `runs`。

- [ ] **Step 4：跑测试，提交**

```bash
cargo test --workspace && cargo test --release -p daijia --test golden
git commit -am "1b: 迁移 0020，存档、局、命令日志、流水按剧本分开，nights 改名 runs"
```

---

### Task 5：换接口路径

**Files:** `app.rs`、`base/runs.rs`、`base/cmd.rs`；`apps/web/src/core/api/client.ts`（:167、:220、:239、:290）、`apps/web/src/core/day/api.ts:29`；`scripts/curl-walkthrough.sh:61-169`、`curl-walkthrough-craft.mjs`、`curl-walkthrough-expect.mjs`；server tests 里所有 `/api/cmd`、`/api/night/start`、`/api/night/finish` 的请求。

| 现在 | 改成 |
|---|---|
| `POST /api/cmd` | `POST /api/{game}/cmd` |
| `POST /api/night/start` | `POST /api/{game}/run/start` |
| `POST /api/night/finish` | `POST /api/{game}/run/finish` |
| `POST /api/night/batch` | 不变（代驾路由） |

- [ ] **Step 1：先改一个服务端测试**：`tests/night.rs` 里开局请求改新路径，另加一条 `POST /api/nope/run/start` 返回 404 `unknown_game`。运行确认失败。
- [ ] **Step 2：改路由**：`Router::route("/api/{game}/cmd", post(cmd::apply))`，handler 用 `Path(game): Path<String>` 取剧本，`state.games.get(&game)?`。旧路径直接删。
- [ ] **Step 3：改客户端和脚本**：`GameApi` 构造时带 `game: "daijia"`，路径用模板拼。小游戏复用 `GameApi`，不用单独改。
- [ ] **Step 4：跑测试，提交**

```bash
(cd server && cargo test --workspace)
(cd apps/web && npx tsc --noEmit && npx vitest run)
git commit -am "1b: 接口改成 /api/{game}/cmd 和 /api/{game}/run/{start,finish}"
```

---

### Task 6：配置拆成 `city.jsonc` + `games/daijia.jsonc`

**Files:** 新建 `config/city.jsonc`、`server/crates/city/src/config.rs`；`git mv config/gameplay.jsonc config/games/daijia.jsonc`；改 `daijia/src/config/{mod,groups}.rs`（删 `roads` 的物理字段、`night.km_per_tile`、`drivers.bike_speed`/`car_speed`，读这些值的地方改读 `city::config::cfg()`）、`daijia/src/wasm.rs`、`daijia/src/bin/sim_balance.rs:362-365`、`balance/src/bin/sim_probe.rs:14-16`、`server` 的 `base/config.rs:20,172`、`games/daijia/gameplay.rs`、`games/daijia/gm/manifest.rs:54,115-116`（以及断言这个路径的 `tests/gm_gameplay.rs:38`、`tests/gm_smoke.rs:47`）、`apps/web/src/core/simConfig.ts`、`apps/web/src/main.ts:6,129`、`apps/web/src/lab/shot.ts:14,153`、`apps/web/tests/setup-gameplay.ts:8`、`apps/minigame/scripts/check-minigame.mjs:95,155`、`scripts/determinism.mjs:43-50`、`scripts/capture-lw-screenshots.mjs:24,39`、`deploy/release.sh:61-70`。

- [ ] **Step 1：先写失败的测试**

`city/src/config.rs` 的单测：默认配置能解析；覆盖文件里出现未知的顶层键报错；`config_hash()` 稳定。`daijia/src/config/mod.rs` 的单测（:543 附近）：`config_hash()` 等于 `fnv1a64(format!("{}:{}", city::config::config_hash(), game_hash))`。`server/tests/gameplay.rs`：`GET /api/daijia/config` 返回 `city.hash`、`game.hash`、`hash` 三个字段，`hash` 与开局校验用的一致；`GET /api/gameplay-config` 返回 404。

- [ ] **Step 2：实现**

- `city::config` 照 `daijia::config` 的结构写：`DEFAULT_JSONC = include_str!("../../../../config/city.jsonc")`、`OnceLock`、`install(label, jsonc)`、`install_default()`、`cfg()`、`config_hash()`、`config_canonical_json()`、`validate_jsonc()`。字段顺序就是哈希顺序：`map`、`travel`、`roads`。
- 搬走的字段，值原样抄过去，单位和注释一起搬。读它们的地方改成 `city::config::cfg().travel.bike_speed` 等。浮点值的字面量一个字符都不改。
- `daijia::config::install` 不再负责城市配置；新加 `daijia::config::install_all(city_jsonc: Option<&str>, game_jsonc: Option<&str>)` 给服务端和 wasm 用。
- wasm：`install_config(city_jsonc: &str, game_jsonc: &str)`；`install_default_config()` 装两份默认值；`config_hash()` 返回合成哈希。
- 服务端：`GAME_CONFIG_DIR`（`base/config.rs`），`games/daijia/gameplay.rs::init(dir)` 读 `dir/city.jsonc`、`dir/games/daijia.jsonc`，缺哪个用默认。删掉 `GAMEPLAY_CONFIG`。
- `/api/daijia/config` 按 D4 的形状返回；路由由代驾的 `routes()` 提供（路径是 `/api/{game}/config` 的形状，第二个剧本来了再提到底座）。
- 前端 `installGameplayConfig`：拉 `/api/daijia/config`，`install_config(JSON.stringify(body.city.config), JSON.stringify(body.game.config))`，比对 `body.hash`。demo 模式和测试用 `?raw` 读两份文件。
- `release.sh`：把复制 `config/gameplay.jsonc` 的那一行改成复制 `config/city.jsonc` 和 `config/games/daijia.jsonc`，算 `configHash` 的调用不变（`install_default_config()` 已经装两份）。只改这几行。

- [ ] **Step 3：跑全部检查，提交**

```bash
(cd server && cargo test --workspace && cargo test --release -p daijia --test golden)
(cd server && cargo run --release -p daijia --bin sim_balance 2>&1) | diff - /tmp/step1b-baseline/sim_balance.txt
node scripts/determinism.mjs
git commit -am "1b: 配置拆成 config/city.jsonc 和 config/games/daijia.jsonc，GAME_CONFIG_DIR"
```

`sim_balance` 的 diff 必须为空（它不打印配置哈希，1a 合并后核对过）。`determinism.mjs` 原生和 wasm 一致。

---

### Task 7：`RoadState` 搬进 `city`

**Files:** 新建 `city/src/roads.rs`；改 `city/src/lib.rs`（`pub mod roads; pub mod config;`）、`city/Cargo.toml`（加 `libm`，版本照 `daijia/Cargo.toml`）、`daijia/src/night/roads.rs`、`daijia/src/night.rs`（:296、:392、:532、:656、:666、:679、:682、:809）、`daijia/src/stepper.rs:210`、`daijia/src/config/groups.rs:1288-1292`（道路物理字段的校验挪到 `city::config`）。

- [ ] **Step 1：搬城市部分**：按 D6 的表把结构和方法搬到 `city::roads`，读 `cfg().roads` 的地方改读 `city::config::cfg().roads`。`for_city(&City, zone_radius: i64)`（类型照原字段）。
- [ ] **Step 2：改代驾部分**：`daijia::night::roads` 只剩 `refresh`、`pressure`，改成调用 `city::roads::RoadState` 的公开方法。新公开的方法只暴露 `refresh` 实际要用的读写，不整体把字段改成 `pub`。
- [ ] **Step 3：搬测试**：`roads.rs:175-250` 里只用到 `City` 的测试搬去 `city/src/roads.rs`，用到 `Night` 的留下。
- [ ] **Step 4：验证哈希，提交**

```bash
cargo test --workspace && cargo test --release -p daijia --test golden
cargo run --release -p daijia --bin sim_balance 2>&1 | diff - /tmp/step1b-baseline/sim_balance.txt
git commit -am "1b: RoadState 搬进 city，代驾只留压力计算和刷新"
```

---

### Task 8：边界检查扩到服务端底座

**Files:** `scripts/check-boundaries.mjs`、`scripts/check-boundaries.test.mjs`。

- [ ] **Step 1：先写测试**：在 `check-boundaries.test.mjs` 里加用例——临时目录里造一个 `server/crates/server/src/base/x.rs`，内容分别是 `use daijia::State;`、`use crate::games::daijia;`、`// 司机`、`#[ts(as = "daijia::State")]`，各自应报错；`use simcore::Game;` 不报错。运行确认失败。
- [ ] **Step 2：实现**：`LAYERS` 加 `{ name: 'server-base', srcDir: 'crates/server/src/base', forbidCrates: [...GAMES], forbidPaths: ['crate::games'], checkCargo: false }`。`walk` 支持直接给源码目录（现在写死了 `<dir>/src`）；`checkCargo: false` 时跳过 Cargo.toml 检查（`server` crate 整体依赖 `daijia`，只能查源码）。
- [ ] **Step 3：跑检查，提交**

```bash
node --test scripts/check-boundaries.test.mjs && node scripts/check-boundaries.mjs
git commit -am "1b: 边界检查扩到 server/src/base"
```

---

### Task 9：文档

**Files:** `CLAUDE.md`（「玩法数值」一节：路径改成 `config/city.jsonc` 和 `config/games/*.jsonc`，`GAMEPLAY_CONFIG` 改 `GAME_CONFIG_DIR`，浏览器端从 `/api/<game>/config` 拉）、`config/README.md`（按文件分节，写明 D4 的城市事实和代驾反应怎么分，`calendar` 在第 2 步换）、规格 §5.4、§8 第 1 步（1b 已完成的项标注，`calendar` 不在 1b 拆的理由）、`config/games/daijia.jsonc` 文件头注释。

- [ ] **Step 1：改文档，提交**

```bash
git commit -am "1b: 文档跟着改：配置路径、GAME_CONFIG_DIR、接口路径"
```

---

### Task 10：总验收

- [ ] **Step 1：完整检查**

```bash
scripts/check.sh
```

预期最后一行 `check.sh: all steps passed`。

- [ ] **Step 2：对基线**

```bash
cd server
cmp crates/daijia/tests/golden/cases.json /tmp/step1b-baseline/cases.json && echo GOLDEN_FILE_SAME
cargo test --release -p daijia --test golden
cargo run --release -p daijia --bin sim_balance 2>&1 | diff - /tmp/step1b-baseline/sim_balance.txt
grep -n 'SIM_VERSION: u32' crates/daijia/src/lib.rs
```

预期：黄金用例文件和测试都相同；`sim_balance` 逐字节相同；`SIM_VERSION` 仍是 58。

- [ ] **Step 3：真库迁移演练**：从 m4 的测试库拿一份带数据的库（或用 `tests/migrate.rs` 的做法先迁到 19、造几行存档/局/流水），跑 0020，确认旧行的 `game` 都是 `daijia`、`runs` 行数等于原 `nights`。
- [ ] **Step 4：网页端和小游戏各玩一晚**：起服务端和前端，网页端登录、白天下一条命令、开工、跑完一整晚、看结算；小游戏用开发者工具跑一晚，确认开局时 `configHash` 校验通过（没有 426）。
- [ ] **Step 5：推送、开 PR 到 main**：PR 描述写明三件事：模拟结果不变（附 golden、sim_balance 对比）；配置哈希变了、接口路径变了，客户端和服务端必须一起发版；迁移 0020 会把 `nights` 改名 `runs`。没有改玩家可见文案。不运行 `deploy/release.sh`。

---

## 自查记录

- **规格覆盖**：§8 第 1 步第 1 项的 `Game` → 任务 1；第 2 项其余（按 §4.1 拆配置）→ 任务 6，`calendar` 推到第 2 步，理由见开头；`RoadState` → 任务 7；第 3 项「实现 `Game`」→ 任务 1；第 4 项（`base/`、`games/`、注册表、§5.3）→ 任务 2–5；第 6 项（边界检查服务端部分）→ 任务 8。验收：哈希不变 → 每个任务的 golden 和任务 10；sim_balance → 任务 6、7、10；check.sh → 任务 10；玩一晚 → 任务 10（首页在 1c）。
- **和规格的出入**：`Game` 加了 `is_over`，`RunOutcome` 加了 `checkpoint_ticks`（D1）；`/api/me` 等代驾路由不改路径（开头第 2 条）；`saves` 的代驾列不拆表（开头第 3 条）。任务 9 把这三处写回规格。
- **类型一致**：`simcore::{Game, CmdError, RunOutcome, LedgerEntry}`、`daijia::Daijia`、`base::engine::{GameEngine, GameImpl}`、`base::game_server::GameServer`、`games::{Registry, registry}`、`games::daijia::DaijiaServer`、`base::runs::RunRow`、`city::config`、`city::roads::RoadState`、`daijia::config::install_all` 在各任务里写法一致。

# 单仓目录重组 第一步（搬迁与路径修复）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** 按 `docs/superpowers/specs/2026-12-10-monorepo-layout-design.md` 把 `daijia-sim`、`sim-ops` 和根目录原有内容搬到 `platform/ games/ apps/ ops/ deploy/ prototypes/`，行为不变。

**Architecture:** 用一个一次性 codemod 脚本（不进仓库）按"旧路径→新路径"映射表，先在内存里算出每个文件里所有相对路径字符串（TS import、`?raw`、Rust `include_str!`/`#[folder]`、Cargo `path =`、tsconfig include）的新写法，再 `git mv`，最后写回。其余（shell 脚本、HTML、cargo 环境变量、workspace、文档）手工改。第二步（统一 ops 进根 workspace、`ops-protocol` 改 path 依赖）另做。

**Tech Stack:** git mv、Node 脚本、cargo、tsc、vite。

**范围说明：** 服务端 `crates/server/src/games/daijia`（挂在服务端里的剧本接线）本步不拆，原样随 `apps/server` 走；拆分另议。

---

### Task 1: 搬迁映射与 codemod

**Files:**
- Create（不提交）: `/private/tmp/claude-501/s/692032852057/scratchpad/restructure.mjs`

映射表（旧→新，`null` 表示删除，最长前缀优先）：

| 旧 | 新 |
|---|---|
| `web` | `prototypes/city3d/web` |
| `legacy` | `prototypes/city3d/legacy` |
| `docs/MIGRATION.md` | `prototypes/city3d/docs/MIGRATION.md` |
| `scripts/build-wasm.sh` | `prototypes/city3d/scripts/build-wasm.sh` |
| `engine/crates/feedmill` | `games/feedmill/crate` |
| `config/games/feedmill.jsonc` | `games/feedmill/config/feedmill.jsonc` |
| `engine/{Cargo.toml,Cargo.lock,crates/city,crates/daijia,crates/simcore}`、`config/city.jsonc`、`daijia-sim/apps/minigame` | 删除（重复 / 不再发布） |
| `daijia-sim/server/crates/{simcore,city}` | `platform/crates/{simcore,city}` |
| `daijia-sim/config/city.jsonc` | `platform/config/city.jsonc` |
| `daijia-sim/apps/web/src/{platform,base,ui,gfx,audio,city}` | `platform/web/src/…` |
| `daijia-sim/server/crates/daijia` | `games/daijia/crate` |
| `daijia-sim/server/crates/balance` | `games/daijia/balance` |
| `daijia-sim/apps/web/src/games/daijia` | `games/daijia/web` |
| `daijia-sim/config/{games/daijia.jsonc,copy-words.txt,README.md}` | `games/daijia/config/…` |
| `daijia-sim/{docs,tools,assets,progress.md,task_plan.md,CLAUDE.md}` | `games/daijia/…` |
| `daijia-sim/scripts/check-boundaries.{mjs,test.mjs}` | `scripts/…` |
| `daijia-sim/scripts`（其余） | `games/daijia/scripts` |
| `daijia-sim/server/crates/server` | `apps/server` |
| `daijia-sim/server/crates/loadtest` | `apps/loadtest` |
| `daijia-sim/server/{Cargo.toml,Cargo.lock,rust-toolchain.toml,.cargo}` | 根 `Cargo.toml Cargo.lock rust-toolchain.toml .cargo` |
| `daijia-sim/apps/web/src/{main.ts,home}` 及 `daijia-sim/apps/web` 其余 | `apps/web/…` |
| `daijia-sim/deploy` | `deploy/sim` |
| `daijia-sim/.claude/launch.json` | `.claude/launch.json` |
| `sim-ops/crates/ops-hub`、`ops-protocol` | `ops/hub`、`ops/protocol` |
| `sim-ops/apps/ops-web` | `ops/web` |
| `sim-ops/replay-worker` | `ops/replay-worker` |
| `sim-ops/deploy` | `deploy/ops` |
| `sim-ops/{Cargo.toml,Cargo.lock,rust-toolchain.toml,.cargo,CLAUDE.md,README.md,scripts,.gitignore}` | `ops/…` |

- [ ] **Step 1: 写脚本**——读 `git ls-files` 得到全部文件；对每个文件的每个形如 `"../x"`、`'./x'` 的字符串字面量，按旧位置解析出目标，去掉 `?raw` 等查询串，按映射表换算新目标，再从新位置算相对路径写回；目标不存在或被删除的列入报告。
- [ ] **Step 2: 干跑**——只打印改动和报告，人工检查报告里的"被删除目标"都在预期内（minigame 引用）。
- [ ] **Step 3: 执行**——`git mv` 按映射移动，写回改动，`rm -rf engine`（只剩被忽略的 `target` 缓存，348M 可再生），删空目录。
- [ ] **Step 4: 提交**——`git commit -m "Restructure into platform/games/apps/ops layout (mechanical move)"`。

### Task 2: 根 Cargo workspace

**Files:** Modify `Cargo.toml`、`.cargo/config.toml`；Test: `cargo check --workspace`

- [ ] **Step 1: 根 `Cargo.toml`**

```toml
[workspace]
resolver = "2"
members = [
    "platform/crates/*",
    "games/*/crate",
    "games/daijia/balance",
    "apps/server",
    "apps/loadtest",
]
# 第二步再并入根 workspace
exclude = ["ops", "prototypes"]

[workspace.package]
edition = "2021"
version = "0.1.0"
license = "UNLICENSED"
publish = false
```

- [ ] **Step 2: `.cargo/config.toml`**——`TS_RS_EXPORT_DIR` 指向 `games/daijia/web/core/api/gen`（相对仓库根，`relative = true`）。
- [ ] **Step 3: 验证**——`cargo check --workspace --all-targets`，预期通过（首次需完整编译，数分钟）；`cargo test -p simcore -p city`。
- [ ] **Step 4: 提交**。

### Task 3: ops 子 workspace

**Files:** Modify `ops/Cargo.toml`、`deploy/ops/*.sh`、`ops/scripts/check.sh`、`ops/CLAUDE.md`

- [ ] **Step 1:** `ops/Cargo.toml` 的 `members` 改成 `["hub", "protocol"]`。
- [ ] **Step 2:** 验证 `cd ops && cargo check --workspace`。
- [ ] **Step 3:** `deploy/ops/release.sh` 中项目根改为 `ops/`（`cd "$(dirname "$0")/../../ops"`），`git archive "$SHA:deploy/ops"`/构建路径、`apps/ops-web`→`web`、`crates` 引用同步；`ops/scripts/check.sh` 中 `apps/ops-web`→`web`，`deploy/...`→`../deploy/ops/...`。
- [ ] **Step 4:** `ops/replay-worker/src/replay.test.ts` 的 daijia-sim 路径改为 `games/daijia/…` 与 `platform/config/city.jsonc`。
- [ ] **Step 5:** 提交。

### Task 4: web（apps/web + platform/web + games/daijia/web）

**Files:** Modify `apps/web/*.html`、`apps/web/vite.config.ts`、`apps/web/tsconfig.json`、`apps/web/package.json`

- [ ] **Step 1:** 各 `*-lab.html` 的 `src="/src/games/daijia/…"` 改为相对 `../../games/daijia/web/…`。
- [ ] **Step 2:** `vite.config.ts` 增加 `server.fs.allow: ["../.."]`；`tsconfig.json` 的 `include` 去掉 `../minigame`，加入 `../../platform/web/src`、`../../games/daijia/web`。
- [ ] **Step 3:** 验证 `cd apps/web && npm ci && npx tsc --noEmit && npx vitest run && npx vite build`。
- [ ] **Step 4:** 提交。

### Task 5: 脚本、边界检查、总入口

**Files:** Modify `scripts/check-boundaries.mjs`、`scripts/check.sh`（新建）、`games/daijia/scripts/check.sh`、`deploy/sim/release.sh`、`apps/server/src/base/static_files.rs`

- [ ] **Step 1:** `check-boundaries.mjs` 的 `LAYERS` 目录改为 `platform/crates/simcore`、`platform/crates/city`、`apps/server/src/base`；前端层改为 `platform/web/src` 不得引用 `games/`、业务词，`games/*` 之间互不引用；删除 minigame 相关；`GAMES` 增加 `feedmill`。
- [ ] **Step 2:** `games/daijia/scripts/check.sh` 去掉 minigame 步骤，路径改为根相对；根 `scripts/check.sh` 依次调用 daijia 与 ops 的 check（`--fast` 跳过平衡探针）。
- [ ] **Step 3:** `deploy/sim/release.sh` 项目根改为仓库根（`../..`），`apps/web` 构建不变，`server/crates`→根 workspace 的 `apps/server`，二进制路径 `target/…`；`git archive "$SHA:deploy/sim" .`；归档到 ops 的 wasm 路径改为 `games/daijia/web/wasm/node/daijia.js`、`platform/config/city.jsonc`、`games/daijia/config/daijia.jsonc`。
- [ ] **Step 4:** `apps/server/src/base/static_files.rs` 的 `#[folder]` 由 codemod 处理，验证指向 `apps/web/dist/`。
- [ ] **Step 5:** `node scripts/check-boundaries.mjs` 通过；`node --test scripts/check-boundaries.test.mjs`。
- [ ] **Step 6:** 提交。

### Task 6: 文档与收尾

**Files:** Create `CLAUDE.md`（根）、`docs/ADDING_A_GAME.md`；Modify `README.md`、`.gitignore`、`games/daijia/CLAUDE.md`、`ops/CLAUDE.md`

- [ ] **Step 1:** 根 `README.md` 改写成新结构说明；`.gitignore` 合并 daijia-sim 与 sim-ops 的忽略项（`target/`、`node_modules/`、`dist/`、`.env*`、`.claude/settings.local.json`、wasm 产物）。
- [ ] **Step 2:** `docs/ADDING_A_GAME.md`：新增副本清单（见 spec）。
- [ ] **Step 3:** 两个 `CLAUDE.md` 的目录与发布段落改成新路径；根 `CLAUDE.md` 写依赖规则与"cargo 在仓库根跑"。
- [ ] **Step 4:** 全量验证：`cargo test --workspace --exclude`（跳过 balance 全量）、`tsc`、`vitest`、`vite build`、`check-boundaries`；记录没跑的项。
- [ ] **Step 5:** 提交。

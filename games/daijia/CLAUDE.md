# daijia-sim 协作规则

## 产品定位

这是一个披着游戏皮的**代驾业务运营培训系统**。游戏是包装，真正要教的是怎么经营一家代驾公司。

- 机制和数值对标真实代驾业务（计价、抽成、司机留存、保险理赔、平台补贴战……），有出处的写进规格。
- 每个玩家决策都要能对应真实运营里的一个判断；为了好玩加的机制，不能扭曲真实的因果关系。
- 结果要让玩家看得懂为什么：赚了、亏了、司机走了，看板和结算里都要能找到原因。
- 城市、公司、平台用架空名字（江城、万象），但背后的规律取自真实案例。

## 目录

- `server/`：Rust 工作区。`crates/simcore` 确定性底座（随机数、哈希）、`crates/city` 江城（地图、寻路）、`crates/daijia` 代驾剧本（玩法内核 / wasm）、`crates/server` 服务端、`crates/loadtest` 压测、`crates/balance` 平衡探针。依赖只能往下：剧本 → city → simcore，`scripts/check-boundaries.mjs` 检查。**cargo 命令要在 `server/` 下跑**（`.cargo/config.toml`、`rust-toolchain.toml` 在这里）。
- `apps/web/`：网页客户端（TS + Vite），也是 `src/` 里共享代码的所在。`src/` 按层分：共享层 `platform/ base/ ui/ gfx/ audio/ city/`，首页 `home/`，剧本 `games/<id>/`（代驾的界面、逻辑、wasm 都在 `games/daijia/`）。共享层不引用剧本、不出现业务词，`scripts/check-boundaries.mjs` 检查。构建产物 `apps/web/dist` 会被编进服务端二进制。
- `apps/minigame/`：微信小游戏，共享 `apps/web/src`。主包放壳（`entry.ts`、`src/`）、江城和首页；每个剧本一个分包（`src/games/<id>/` + 它的 wasm），进剧本时 `wx.loadSubpackage`。构建产物 `apps/minigame/dist`。
- `config/` 玩法数值；`deploy/` 发布脚本；`scripts/` 检查与验证脚本；`tools/` 一次性工具（语音生成、阶段 0 原型 `tools/prototype`）；`docs/` 文档。

## 工程原则

**动手之前先查**
- 先看成熟产品怎么解决同一个问题，照着验证过的模式做，不从零发明。
- 再看项目里已有的依赖能做什么（`Cargo.toml`、`package.json`），确认没有才考虑加包或自己写。不要想当然认为现有的库做不到。
- 要加新东西时，优先选成熟、有人维护的第三方库。除非有很硬的理由，不要自己重写。

**做得简单，但不做临时方案**
- 选能满足当前需求的最简单实现。不做预防性抽象，不加「万一以后用得上」的配置层或开关。
- 简单不等于凑合：架构决策按长期来定，不接受「先这样，以后再改」的临时方案。拿不准时，宁可少做，也不要做一个以后必须推倒的版本。
- 分层生长：先跑通最小的端到端版本，能跑了再往上加。不要为了将来可能出现的复杂度，去拆一个现在能正常工作的东西。
- 组件模块化，关注点分开：一个模块只管一件事，通过清楚的接口和别的模块打交道。

**不保留向后兼容**
- 过时的代码、字段、接口直接删。不加兼容层，不写迁移脚本，不留备用回退。
- 规格或计划里写了「旧存档迁移」「兼容旧字段」的，按这条处理：直接换成新结构，不迁移。

## 发布（生产机 sim.yaodriver.com）

- **只从 main 发布。** `deploy/release.sh` 会检查当前提交是否已在 `origin/main` 上，不在就拒绝（本项目在 simcity 单仓的 `daijia-sim/` 子目录，`origin` 即 simcity 仓库，只检查本目录工作区是否干净）。
- **Beluga 的任务分支（`beluga/*`）和其他功能分支不要运行 `deploy/release.sh`。** 做完就提交、推送并开 PR 到 main，由负责人合并后再从 main 发布。
- 不要绕过这个检查（不要改脚本、不要手工 ssh 到主机替换版本）。生产机同一时间只该跑 main 上的版本，多个分支轮流发布会互相覆盖。

## 检查

- 合并、发布前跑 `scripts/check.sh`，全部通过才算完成（含 `sim_balance` 平衡全量，约 25–30 分钟）。
- 改了叙事文案（章首旁白、跳年白描、合同摘要等 narrator 字段）先跑 `node scripts/narrative-lint.mjs`。
- 改了玩家可见文案的 PR，在描述里贴 `node scripts/copy-scan.mjs --diff origin/main` 的输出。
- 改了影响模拟结果的玩法数值后跑 `cd server && cargo run --release -p daijia --bin sim_balance`，`balance: all targets passed` 才算平衡没破（验收区间在 `chapters.targets`，改区间找负责人）。

## 玩法数值

- 玩法数值（价格、抽成、概率、门槛、天数……）都在配置里，**不要在 Rust/TS 代码里新写死数值**：城市事实在 `config/city.jsonc`，各剧本的数值在 `config/games/*.jsonc`（代驾是 `config/games/daijia.jsonc`）。说明见 `config/README.md`。
- 白天面板的价目表一律读 sim 的 `tables_json`（来自这份配置），客户端不留副本。
- 服务器用环境变量 `GAME_CONFIG_DIR` 指向另一个配置目录即可覆盖（目录下是 `city.jsonc` 和 `games/daijia.jsonc`，缺哪个文件用哪个的默认值，重启生效）；浏览器端从 `/api/<game>/config` 拉同一份并核对哈希。

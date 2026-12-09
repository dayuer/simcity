# M4-D：开夜接线 + 夜晚 HUD + 拍板（小游戏）

**Goal:** 白天点「开工」→ 服务器开夜取种子和快照 → 本地用 sim 跑一晚（沿用 `NightController`）→ 夜里有 HUD（时间、今晚净收入、在路 / 空闲 / 等单人数、变速、一键跑完）、拍板对话框、点名调人和商圈溢价角标 → 收工提交操作日志 → 回到白天。结算页留给 M4-E，这里收工只提示今晚净收入。

**Architecture:** 夜晚 HUD 是一棵 `UiNode` 树（`screens/night.ts`），由 `UiStage` 叠在地图上（第二个 `UiStage`，`begin` 不清屏）。HUD 用到的数据来自纯函数 `core/night/hudView.ts`（从网页版 `hud/nightHud.ts` 搬出，网页版继续引用）。夜晚编排放进 `core/night/run.ts`（开夜、本地跑、记日志、收工提交），用假的 api + 真 wasm 在 Node 里测；`entry.ts` 只接线。

**不做:** 结算页（M4-E）、强制更新和字体（M4-E）、地图上点商圈调人（用 HUD 里的商圈列表代替）、事故横幅 / 酒吧爆单横幅等装饰性提示。

## Tasks
1. `core/night/hudView.ts`：搬出 `nightHudView` / `hhmm`；新增 `decisionView`（拍板文案、选项、剩余分钟）和 `zoneRows`（商圈名、溢价倍数、冷却）。测试 `tests/night-hud-view.test.ts`。
2. `DaySession.adopt(state, version)`：收工后用服务器返回的新存档和版本替换，并通知队列版本。
3. `screens/night.ts`：顶栏、计数、变速、一键跑完、商圈抽屉、拍板对话框。测试 `tests/screens-night.test.ts`。
4. `core/night/run.ts`：`NightRun` 编排；测试 `tests/night-run.test.ts`（真 wasm，假 api）。
5. `apps/minigame/entry.ts`：「开工」进夜晚；夜里触摸先给 HUD、没命中再给地图拖动；收工后回白天。
6. `night-lab` 加 `?hud=1` 预览夜晚 HUD；浏览器里看截图。
7. 验证：tsc、全量测试、小游戏构建 + 校验；开发者工具里点一晚（上报 `night` 事件）。

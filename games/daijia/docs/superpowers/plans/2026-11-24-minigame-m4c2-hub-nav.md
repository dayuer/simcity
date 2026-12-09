# M4-C2 白天导航改版：首页卡片入口

**Goal:** 去掉「底部页签 + 顶部子页签」两层导航。底部只留 经营 / 采购 / 战报；经营、采购各有一个首页（三张摘要卡片），点卡片进详情页，详情页顶部是返回栏。

**Architecture:** `DayUi.manageSub / shopSub` 的含义改为「详情页下标，-1 = 首页」。新增 `screens/hub.ts`（纯函数：卡片摘要 + 首页节点 + 返回栏）。`manageBody / procureBody` 不动。点已高亮的底部页签回到首页。

## Tasks
1. `screens/hub.ts`：`hubCards(tab, st, tables)` 摘要文字（由 st / tables 算，不存副本）+ `hubBody` + `backBar`；测试 `tests/screens-hub.test.ts`。
2. `dayShell.ts`：sub 为 -1 渲染首页，≥0 渲染返回栏 + 详情；去掉 `segmented` 子页签条；点当前页签回首页。更新 `screens-dayshell` / `day-flow-wasm` / `day-manage-procure-wasm` 测试（先点卡片再点控件）。
3. `entry.ts`、`lab/day.ts`：初值 -1；`?sub=` 缺省为首页。
4. 验证：tsc、全量测试、minigame build、day-lab 截图（首页 / 详情）。

## 不做
不改玩法数值、不动网页版、战报页仍是占位。

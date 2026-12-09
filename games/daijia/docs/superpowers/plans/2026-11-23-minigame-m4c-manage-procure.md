# M4-C 经营页 + 采购页 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 小游戏白天的「经营」「采购」两个页签可用：能开关运营手段、选价格方案和派单策略、买系统 / 装备、招司机、培训、安排休息、推荐电动车；命令同步到服务器，数值和网页版一致。

**Architecture:** 网页版里这些面板的**视图模型早就是纯函数**（`procureView`、`dispatchPanelView`，运营和价格方案直接读 `tables` 和存档），只是和 DOM 画法混在 `day/`、`hud/` 的同一个文件里。先把纯的部分搬进 `core/`（网页版重新导出，行为不变），再用 M4-A 的组件写画布版本：`screens/manage.ts`（活动 / 调度 / 价格）和 `screens/procure.ts`（系统 / 装备 / 司机），挂进 M4-B 的白天外壳。买东西钱刚够时的二次确认（网页版 `buyWithConfirm`）搬成纯函数 `lowCashWarning`，用 M4-A 的对话框实现。

**Tech Stack:** TypeScript，vitest（`apps/web` 下 `npx vitest run --maxWorkers=4 <文件>`），真 wasm 的 node 版做集成测试，`ui/`（`widgets`、`scroll`、`overlay`、`z`）、M4-B 的 `DaySession` / `dayRoot`。

总览：`docs/superpowers/plans/2026-11-23-minigame-m4-overview.md`。前置：M4-B 已合并（PR #41）。

**关于本计划的写法：** 执行者是写计划的同一个人，所以测试给完整代码，实现部分给出接口、节点 id、数据来源和命令映射，具体排版代码在执行时按测试写出（M4-A、M4-B 的实现细节也是这样在审阅中修正的）。

## 现状里要知道的事（已核实）

- 网页版的经营入口是 HUD 面板，不是 `day/manage.ts` 的整页：**「经营」面板**有页签 看板 / 账本 / 活动 / 调度 / 价格方案 / 盟友；**「车行」面板**有页签 系统 / 装备 / 司机（`main.ts` 的 `openBizSheet`、`openShopSheet`）。M4-C 只做 **活动 / 调度 / 价格方案**（对应「经营」页签）和 **系统 / 装备 / 司机**（对应「采购」页签）。看板、账本、盟友留到后面。
- 命令（`core/api/gen/Command.ts` 里都有，`main.ts` 已在用）：`toggleOp{key}`、`setPartnerRebate{i, partner}`、`setFarePlan{i}`、`setDispatchStrategy{key}`、`setSurgeCap{pct}`、`buyUpgrade{key}`、`hire{senior, deposit, training}`、`recruitAd`、`train{driver}`、`setShift{driver, off}`、`setDriverNoRemote{driver, on}`、`setTierTake{tier, i}`、`recommendEbike{force}`。
- 纯函数和数据已经在 core：`core/day/tables.ts`（`effectiveFarePlan`、`fareTierText`、`farePlanExamples`、`nightFixedCost`、`hireCostOf`、`summarizeTiers`、`expectedOnlineDrivers`）、`core/day/retention.ts`（`retentionView`）。要搬的只有：`day/manage.ts` 里的解锁表（`unlockCh`、`unlockDay`、`dayOfChapter`、`UNLOCK_DAY`、`lockStageTxt`）、`day/procure.ts` 里的 `procureView` 及其类型和 `VETERAN_STARS`、`hud/dispatchPanel.ts` 里的 `dispatchPanelView` 及其类型。`manageView` 暂不搬（经营页签用不到它，它是旧整页的视图）。
- 买东西前的确认（`main.ts` 的 `buyWithConfirm`）：`cost>0 且 现金≥cost 且 现金-cost < 今晚固定开销(nightFixedCost)+extraNeed` 时弹「老板，买「name」（¥cost）后账上只剩 ¥x，而今晚收工至少要付 ¥y（开着的运营手段）。万一今晚生意不好会亏空，确定要买吗？」，选项「还是要买 / 先不买」。
- M4-A 的限制：`layout` 只有行、列，没有自动换行的行布局；一行放不下的选项用多行（每行至多 4 个）。
- M4-B 的外壳：`dayRoot(session, ui, act)`；经营壳里 `page-scroll` 是滚动容器（id 固定，切页签时 `resetScroll`）。

## 文件

- Create `apps/web/src/core/day/unlock.ts`、`core/day/procureView.ts`、`core/day/dispatchView.ts`、`core/day/purchase.ts`。
- Modify `apps/web/src/day/manage.ts`、`day/procure.ts`、`hud/dispatchPanel.ts`（只留 DOM 部分，重新导出搬走的）。
- Modify `apps/web/src/ui/widgets.ts`：`toggleRow`、`choiceCard`、`segmented`、`shopCard`。
- Create `apps/web/src/screens/manage.ts`、`screens/procure.ts`。
- Modify `apps/web/src/screens/dayShell.ts`（页签内容、子页签、确认对话框）。
- Modify `apps/minigame/entry.ts`（状态与动作接线）。
- Tests：`core-day-moved.test.ts`、`purchase.test.ts`、`ui-widgets2.test.ts`、`screens-manage.test.ts`、`screens-procure.test.ts`、`day-manage-procure-wasm.test.ts`；`screens-dayshell.test.ts` 追加。

命令都在 `/Users/liyuqing/sproot/daijia-sim/apps/web` 下运行（`npx:unset:1: no such hash table element` 是 shell 噪音，忽略）。

---

### Task 1: 纯视图模型搬进 core

**Files:** Create `core/day/unlock.ts`、`core/day/procureView.ts`、`core/day/dispatchView.ts`；Modify `day/manage.ts`、`day/procure.ts`、`hud/dispatchPanel.ts`；Test `tests/core-day-moved.test.ts`。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/core-day-moved.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { dayOfChapter, lockStageTxt, unlockCh, unlockDay } from "../src/core/day/unlock";
import { procureView, VETERAN_STARS } from "../src/core/day/procureView";
import { dispatchPanelView } from "../src/core/day/dispatchView";
import type { State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;

describe("搬进 core 的视图模型", () => {
  it("解锁表：第一天全部开放；锁定文案按阶段名", () => {
    expect(dayOfChapter(1)).toBe(1);
    expect(unlockDay(tables, "ops", tables.ops[0]!.key)).toBe(1);
    expect(unlockCh(tables, "ups", "no-such-key")).toBe(tables.chapters.length + 1);
    expect(lockStageTxt(1)).toContain("个体户");
  });
  it("procureView：新档有系统 / 装备条目、招人价、熟手价", () => {
    const v = procureView(fresh(), tables);
    expect(v.systems.length).toBeGreaterThan(0);
    expect(v.equipment.length).toBeGreaterThan(0);
    expect(v.hireCost).toBeGreaterThanOrEqual(0);
    expect(v.seniorCost).toBe(tables.seniorHireCost);
    expect(VETERAN_STARS).toBe(4.85);
  });
  it("dispatchPanelView：恰有一个当前策略", () => {
    const v = dispatchPanelView(fresh(), tables);
    expect(v.strategies.filter((s) => s.active)).toHaveLength(1);
    expect(v.caps.length).toBe(tables.dispatch.surgeCapOptions.length);
  });
  it("网页版原路径仍能取到同一批函数", async () => {
    const manage = await import("../src/day/manage");
    const procure = await import("../src/day/procure");
    const dispatch = await import("../src/hud/dispatchPanel");
    expect(manage.unlockCh).toBe(unlockCh);
    expect(manage.lockStageTxt).toBe(lockStageTxt);
    expect(procure.procureView).toBe(procureView);
    expect(dispatch.dispatchPanelView).toBe(dispatchPanelView);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/core-day-moved.test.ts`
Expected: FAIL（三个 core 模块不存在）

- [ ] **Step 3: 搬代码**

1. `core/day/unlock.ts`：把 `day/manage.ts` 里的 `unlockCh`、`UNLOCK_DAY`、`dayOfChapter`、`unlockDay`、`STAGE_NAMES`、`lockStageTxt` 原样搬过去（import 改成 `../api/gen` 类型和 `./tables`）。`day/manage.ts` 开头改成 `import { unlockCh, unlockDay, dayOfChapter, lockStageTxt, UNLOCK_DAY } from "../core/day/unlock"; export { unlockCh, unlockDay, dayOfChapter, lockStageTxt, UNLOCK_DAY };`，删掉搬走的定义。
2. `core/day/procureView.ts`：把 `day/procure.ts` 里的 `ProcureItem`、`ProcureView`、`DriverGroup`、`VETERAN_STARS`、`SYSTEM_KEYS`、`EQUIP_KEYS`、`procureView`、`fmt` 搬过去（`unlockDay` 从 `./unlock` 取，`retentionView` 从 `./retention`）。`day/procure.ts` 保留 `renderDriverGroups`、`ProcureHandlers`、`ProcureDom`，开头 `import { procureView, VETERAN_STARS, type ProcureItem, type ProcureView, type DriverGroup } from "../core/day/procureView"; export { procureView, VETERAN_STARS }; export type { ProcureItem, ProcureView, DriverGroup };`。
3. `core/day/dispatchView.ts`：把 `hud/dispatchPanel.ts` 里的 `DispatchPanelView` 和 `dispatchPanelView` 搬过去；`hud/dispatchPanel.ts` 保留 `renderDispatchPanel`，重新导出视图函数和类型。

- [ ] **Step 4: 跑测试**

Run: `npx vitest run --maxWorkers=4 tests/core-day-moved.test.ts tests/core-purity.test.ts tests/day.test.ts tests/dispatch-panel.test.ts tests/panels-hud.test.ts && npx tsc --noEmit`
Expected: 全 PASS（网页版面板的测试没被破坏，纯度测试通过）。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src apps/web/tests/core-day-moved.test.ts
git commit -m "core: move unlock table, procure view and dispatch view out of DOM files"
```

---

### Task 2: 买前确认的纯函数

**Files:** Create `core/day/purchase.ts`；Test `tests/purchase.test.ts`。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/purchase.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { lowCashWarning } from "../src/core/day/purchase";
import { nightFixedCost, type Tables } from "../src/core/day/tables";
import type { State } from "../src/core/api/gen";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;

describe("lowCashWarning", () => {
  it("买完还够付今晚固定开销：不提醒", () => {
    const st = { ...fresh(), cash: 100000 };
    expect(lowCashWarning(st, tables, "热区预测", 500)).toBeNull();
  });
  it("钱刚够买但买完不够付今晚固定开销：提醒，文字带名字、买价、剩余和需要的钱", () => {
    const base = fresh();
    const need = nightFixedCost(base, tables);
    const st = { ...base, cash: 1000 };
    const cost = 1000 - Math.max(0, need - 1); // 买完剩下 need-1，差一块
    const w = lowCashWarning(st, tables, "热区预测", cost);
    if (need > 0) {
      expect(w).toContain("热区预测");
      expect(w).toContain("确定要买吗");
    } else {
      expect(w).toBeNull(); // 没有固定开销就永远不提醒
    }
  });
  it("钱不够买（现金 < 价格）或免费：不走提醒（由命令本身报错 / 不需要确认）", () => {
    const st = { ...fresh(), cash: 50 };
    expect(lowCashWarning(st, tables, "x", 500)).toBeNull();
    expect(lowCashWarning(st, tables, "x", 0)).toBeNull();
  });
  it("extraNeed 会抬高需要的钱", () => {
    const st = { ...fresh(), cash: 1000 };
    expect(lowCashWarning(st, tables, "x", 900, 0)).toBe(lowCashWarning(st, tables, "x", 900, 0));
    expect(lowCashWarning(st, tables, "x", 900, 10 ** 6)).not.toBeNull();
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/purchase.test.ts`
Expected: FAIL（模块不存在）

- [ ] **Step 3: 实现**

```ts
// apps/web/src/core/day/purchase.ts
// 买东西前的提醒（网页版 main.ts 的 buyWithConfirm 逻辑，搬成纯函数）：
// 钱刚够买、但买完不够付今晚收工的固定开销时，返回要弹的话；否则 null。

import type { State } from "../api/gen";
import { nightFixedCost, type Tables } from "./tables";

const fmtY = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export function lowCashWarning(st: State, tables: Tables, name: string, cost: number, extraNeed = 0): string | null {
  const need = nightFixedCost(st, tables) + extraNeed;
  if (cost > 0 && st.cash >= cost && st.cash - cost < need) {
    return `老板，买「${name}」（${fmtY(cost)}）后账上只剩 ${fmtY(st.cash - cost)}，而今晚收工至少要付 ${fmtY(need)}（开着的运营手段）。万一今晚生意不好会亏空，确定要买吗？`;
  }
  return null;
}
```

- [ ] **Step 4: 跑测试 + 纯度**

Run: `npx vitest run --maxWorkers=4 tests/purchase.test.ts tests/core-purity.test.ts && npx tsc --noEmit`
Expected: PASS。第二个用例依赖 `nightFixedCost` 在新档上的实际值；若新档固定开销为 0，用例走 `else` 分支，这时改用手动开一个有固定开销的运营手段（`apply_command_json` 的 `toggleOp`）再测，并说明。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/core/day/purchase.ts apps/web/tests/purchase.test.ts
git commit -m "core: lowCashWarning (buy-confirm logic as a pure function)"
```

---

### Task 3: 补控件：开关行、选项卡、分段按钮、商品卡

**Files:** Modify `ui/widgets.ts`；Test `tests/ui-widgets2.test.ts`。

接口（节点 id 约定在括号里）：

- `toggleRow({ id, title, desc, on, lockedText?, onTap })`：一行面板，左边标题 + 说明（说明可多行），右边「开 / 关」开关按钮（`${id}-sw`，主色 = 开）；`lockedText` 有值时右边不放开关、说明替换成该文字，整行灰显。
- `choiceCard({ id, title, desc, active, onTap })`：整张卡可点（`id`），当前项标题后加「（当前）」且用主色边；用于派单策略和价格方案。
- `segmented({ id, options: [{ label, active, disabled? }], onPick })`：一行等分按钮（`${id}-${i}`），当前项主色，`disabled` 的灰且不响应；用于溢价上限、返佣档位、抽成档位、页签下的子页签。
- `shopCard({ id, title, desc, state: "buy" | "owned" | "locked" | "poor", priceText, lockText?, recommended?, onBuy })`：商品卡；`buy` 显示价格按钮（`${id}-buy`），`poor` 价格按钮禁用，`owned` 显示「已拥有」，`locked` 显示 `lockText`。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/ui-widgets2.test.ts
import { describe, expect, it } from "vitest";
import { choiceCard, segmented, shopCard, toggleRow } from "../src/ui/widgets";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 2, n.y! + 2)?.onTap?.();
};
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const page = (...kids: UiNode[]): UiNode => ({ dir: "col", w: "fill", h: "fill", gap: 6, children: kids });

describe("toggleRow", () => {
  it("开关点击回调；开着是主色并显示「开」", () => {
    let n = 0;
    const root = page(toggleRow({ id: "op-a", title: "活动", desc: "说明", on: true, onTap: () => (n += 1) }));
    layout(root, 0, 0, 375, 600, m);
    expect(find(root, "op-a-sw")!.style?.look).toBe("primary");
    expect(texts(root)).toContain("开");
    tap(root, "op-a-sw");
    expect(n).toBe(1);
  });
  it("锁定：没有开关，说明换成锁定文字", () => {
    const root = page(toggleRow({ id: "op-b", title: "活动", desc: "说明", on: false, lockedText: "升到「小车队」解锁", onTap: () => {} }));
    layout(root, 0, 0, 375, 600, m);
    expect(find(root, "op-b-sw")).toBeUndefined();
    expect(texts(root)).toContain("升到「小车队」解锁");
    expect(texts(root)).not.toContain("说明");
  });
});

describe("choiceCard", () => {
  it("整张卡可点；当前项标题带（当前）", () => {
    let n = 0;
    const root = page(choiceCard({ id: "s1", title: "就近", desc: "派最近的", active: true, onTap: () => (n += 1) }));
    layout(root, 0, 0, 375, 600, m);
    expect(texts(root)).toContain("就近（当前）");
    tap(root, "s1");
    expect(n).toBe(1);
  });
});

describe("segmented", () => {
  it("等分宽度；当前项主色；禁用项不响应；点击回调下标", () => {
    const picked: number[] = [];
    const bar = segmented({ id: "cap", options: [{ label: "关", active: false }, { label: "×1.2", active: true }, { label: "×1.5", active: false, disabled: true }], onPick: (i) => picked.push(i) });
    const root = page(bar);
    layout(root, 0, 0, 300, 600, m);
    const w = bar.children!.map((c) => c.rw!);
    expect(Math.max(...w) - Math.min(...w)).toBeLessThan(1);
    expect(find(root, "cap-1")!.style?.look).toBe("primary");
    tap(root, "cap-0");
    tap(root, "cap-2");
    expect(picked).toEqual([0]);
  });
});

describe("shopCard", () => {
  const mk = (state: "buy" | "owned" | "locked" | "poor", onBuy = () => {}) =>
    page(shopCard({ id: "heat", title: "热区预测", desc: "提前知道哪里单多", state, priceText: "¥500", lockText: "第 3 天开放", recommended: true, onBuy }));
  it("可买：价格按钮可点；钱不够：按钮禁用", () => {
    let n = 0;
    const root = mk("buy", () => (n += 1));
    layout(root, 0, 0, 375, 600, m);
    tap(root, "heat-buy");
    expect(n).toBe(1);
    const poor = mk("poor");
    layout(poor, 0, 0, 375, 600, m);
    expect(find(poor, "heat-buy")!.disabled).toBe(true);
  });
  it("已拥有 / 锁定：没有价格按钮，分别显示文字", () => {
    const owned = mk("owned");
    layout(owned, 0, 0, 375, 600, m);
    expect(find(owned, "heat-buy")).toBeUndefined();
    expect(texts(owned)).toContain("已拥有");
    const locked = mk("locked");
    layout(locked, 0, 0, 375, 600, m);
    expect(texts(locked)).toContain("第 3 天开放");
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/ui-widgets2.test.ts`
Expected: FAIL（导出不存在）

- [ ] **Step 3: 在 `ui/widgets.ts` 实现四个函数**（沿用 `button`、`COLOR`、`FONT`；开关按钮宽 60 高 36，`look` 开着用 `primary`、关着用 `secondary`，文字「开 / 关」；`segmented` 的子节点 `grow:1`、`h:44`、字号 14、`disabled` 透传；`shopCard` 是 `look:"panel"` 的列容器，`recommended` 时标题前加「推荐 」；价格按钮用 `button({ id: `${id}-buy`, primary: true, disabled: state === "poor" })`）。

- [ ] **Step 4: 跑测试**

Run: `npx vitest run --maxWorkers=4 tests/ui-widgets2.test.ts tests/ui-widgets.test.ts && npx tsc --noEmit`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/ui/widgets.ts apps/web/tests/ui-widgets2.test.ts
git commit -m "ui: toggleRow, choiceCard, segmented, shopCard"
```

---

### Task 4: 经营页（活动 / 调度 / 价格方案）

**Files:** Create `screens/manage.ts`；Test `tests/screens-manage.test.ts`。

接口：

```ts
export const MANAGE_SUBS = ["活动", "调度", "价格方案"] as const;
export interface ManageActions {
  /** 发一条白天命令；不需要买前确认。 */
  onCmd: (cmd: Command) => void;
}
export function manageBody(st: State, tables: Tables, sub: number, act: ManageActions): UiNode[];
```

三个子页签的内容与命令映射（数据来源在括号里，**全部照网页版面板**）：

- **活动**（`renderOpsPanel`）：顶部一张「当前价格方案：X」信息卡（`effectiveFarePlan` + `fareTierText` + 含程 / 超程说明）；运营手段按 `unlockCh` 升序，每个手段一行 `toggleRow`（id `op-${key}`），`unlocked = st.ch+1 >= reqCh || on`；说明 = `${op.d} · ${费用}`，费用 = 合作商户用 `每单返店家 ¥${partnerRebates[idx]}`，否则 `op.fixed ? ¥fixed/晚 : op.cost ?? 按单计费`；点开关发 `toggleOp{key}`；`partner_food`/`partner_night` 开着时下面多一行返佣档位 `segmented`（id `rebate-${food|night}`，选项 `¥${yen}/单`，发 `setPartnerRebate{i, partner}`，当前档位取 `partnerRebate` / `partnerRebateNight`（后者缺省沿用前者））；底部一行「今晚固定开销 ¥x」（`nightFixedCost`）。
- **调度**（`renderDispatchPanel`）：「派单策略」三张 `choiceCard`（id `strat-${key}`，发 `setDispatchStrategy{key}`）；「商圈溢价上限」一个 `segmented`（id `cap`，选项 `label`，发 `setSurgeCap{pct}`）+ 说明文字（`dispatchPanelView(...).note`）。
- **价格方案**：说明行 `fareTierText(effectiveFarePlan)`；每个方案一张 `choiceCard`（id `plan-${i}`，标题 `p.n`，说明 `起步 ¥${base.join("/")} · ${ex.shortText} / ${ex.longText}`，`active` = `(st.farePlan ?? 1) === i`，发 `setFarePlan{i}`）。

- [ ] **Step 1: 写失败的测试**（真 wasm 数据 + 假动作记录）

```ts
// apps/web/tests/screens-manage.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { manageBody, MANAGE_SUBS } from "../src/screens/manage";
import type { Command, State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => JSON.parse(wasm.new_state_json()) as State;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
function build(st: State, sub: number) {
  const cmds: Command[] = [];
  const root: UiNode = { dir: "col", w: "fill", h: "fill", gap: 6, scroll: { y: 0 }, id: "page", children: manageBody(st, tables, sub, { onCmd: (c) => cmds.push(c) }) };
  layout(root, 0, 0, 375, 667, m);
  return { root, cmds };
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id);
  expect(n, `找不到 ${id}`).toBeDefined();
  hitTest(root, n!.x! + 2, n!.y! + 2)?.onTap?.();
};

describe("经营页", () => {
  it("三个子页签", () => expect([...MANAGE_SUBS]).toEqual(["活动", "调度", "价格方案"]));

  it("活动：每个运营手段一行，点开关发 toggleOp；底部显示今晚固定开销", () => {
    const st = fresh();
    const { root, cmds } = build(st, 0);
    const first = tables.ops.find((o) => find(root, `op-${o.key}-sw`));
    expect(first, "至少有一个解锁的运营手段").toBeDefined();
    tap(root, `op-${first!.key}-sw`);
    expect(cmds).toEqual([{ type: "toggleOp", key: first!.key }]);
    expect(texts(root).join("|")).toContain("今晚固定开销");
    expect(texts(root).join("|")).toContain("当前价格方案");
  });

  it("活动：合作商户开着时多出返佣档位，点档位发 setPartnerRebate", () => {
    const st = { ...fresh(), ops: { ...fresh().ops, partner_food: true } } as State;
    const { root, cmds } = build(st, 0);
    const seg = find(root, "rebate-food-1");
    if (!seg) return; // 该配置没有 partner_food 手段或只有一档
    tap(root, "rebate-food-1");
    expect(cmds).toEqual([{ type: "setPartnerRebate", i: 1, partner: "food" }]);
  });

  it("调度：三种策略、溢价上限；点击发对应命令，当前策略标（当前）", () => {
    const st = fresh();
    const { root, cmds } = build(st, 1);
    const other = tables.dispatch.strategies.find((s) => s.key !== (st.dispatchStrategy ?? "nearest"))!;
    tap(root, `strat-${other.key}`);
    expect(cmds[0]).toEqual({ type: "setDispatchStrategy", key: other.key });
    expect(texts(root).filter((t) => t.endsWith("（当前）"))).toHaveLength(1);
    const capPct = Math.round(tables.dispatch.surgeCapOptions[0]! * 100);
    tap(root, "cap-0");
    expect(cmds[1]).toEqual({ type: "setSurgeCap", pct: capPct });
  });

  it("价格方案：每个方案一张卡，点第 i 张发 setFarePlan{i}", () => {
    const st = fresh();
    const { root, cmds } = build(st, 2);
    for (let i = 0; i < tables.farePlans.length; i++) expect(find(root, `plan-${i}`)).toBeDefined();
    tap(root, "plan-0");
    expect(cmds).toEqual([{ type: "setFarePlan", i: 0 }]);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/screens-manage.test.ts`
Expected: FAIL（`screens/manage` 不存在）

- [ ] **Step 3: 实现 `screens/manage.ts`**，按上面「接口」和三个子页签的映射写；用 Task 3 的控件；锁定的运营手段用 `lockedText: lockStageTxt(reqCh)`；所有金额用 `fmtYuan`（从 `dayShell` 搬到 `screens/format.ts` 共用，`dayShell` 和新文件都从那里取）。

- [ ] **Step 4: 跑测试**

Run: `npx vitest run --maxWorkers=4 tests/screens-manage.test.ts && npx tsc --noEmit`
Expected: PASS。「合作商户」那条测试在没有 `partner_food` 手段时提前返回；执行时先 `grep -n partner_food ../../config/gameplay.jsonc` 确认有，若有就去掉那个提前返回，让它真的断言。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/screens apps/web/tests/screens-manage.test.ts
git commit -m "screens: manage page (activities, dispatch, fare plans) on canvas UI"
```

---

### Task 5: 采购页（系统 / 装备 / 司机）

**Files:** Create `screens/procure.ts`；Test `tests/screens-procure.test.ts`。

接口：

```ts
export const SHOP_SUBS = ["系统", "装备", "司机"] as const;
export interface ProcureUi {
  hire: { deposit: boolean; training: boolean };
}
export interface ProcureActions {
  /** 不需要确认的命令。 */
  onCmd: (cmd: Command) => void;
  /** 花钱的命令：调用方先做 lowCashWarning，再决定直接发还是弹确认。name 用于提醒文字。 */
  onBuy: (cmd: Command, name: string, cost: number) => void;
  onHireOpt: (key: "deposit" | "training") => void;
}
export function procureBody(st: State, tables: Tables, sub: number, ui: ProcureUi, act: ProcureActions): UiNode[];
```

内容与命令映射（照 `renderShopPanel`、`renderDriverGroups`）：

- **系统 / 装备**：`procureView` 的 `systems` / `equipment`，每项一张 `shopCard`（id `up-${key}`，价格文字 `fmtYuan(cost)`；状态：`owned`→owned，`lockedDay!==null`→locked（`第 ${day} 天开放`），`!affordable || cost<=0`→poor，否则 buy；`recommended` 透传）；点买发 `act.onBuy({type:"buyUpgrade", key}, u.n, u.cost)`。
- **司机**：
  1. 概况行 `driverSummary`；
  2. 招人卡：标题 `招司机 · 现有 ${n} 人`，`staffHint`，车队概况 `retention.line`；两个选项开关（`deposit`「收押金 ¥300 / 免押」默认勾、`training`「培训一晚 +0.1 星」默认不勾，`toggleRow` 复用，id `opt-deposit`/`opt-training`，点发 `act.onHireOpt`）；两个按钮 `hire-novice`（「招新手 ¥hireCost」，`canHire` 才可点）、`hire-senior`（「招老手 ★4.85 ¥seniorCost」）；点发 `act.onBuy({type:"hire", senior, deposit: ui.hire.deposit, training: ui.hire.training}, "招一个司机"/"招一个熟手司机", cost)`；
  3. 招募广告行：`retention.recruitHint`，按钮 `recruit-ad`（`投 ${recruitNights} 晚 ¥recruitCost`，`canRecruit` 才可点），发 `act.onBuy({type:"recruitAd"}, "投招募广告（N 晚）", cost)`；
  4. 人头：新手 / 老手各一行（人数 + 平均星）；新手行右边按钮 `train-one`（「培训一个 ¥300」，`canTrain`，发 `act.onBuy({type:"train", driver: trainTargetId}, "培训司机", 300)`）；
  5. 「今晚休息」行：`rest-less`（`−`，`backNextId===null` 禁用，发 `setShift{driver: backNextId, off:false}`）、人数、`rest-more`（`+`，`restNextId===null` 禁用，发 `setShift{driver: restNextId, off:true}`）；
  6. 「不接偏远单」行：`remote-less` / `remote-more`，发 `setDriverNoRemote{driver, on}`；
  7. `tierSummary` 行 + 「按等级抽成」：每个等级一行（徽章 = 等级名）+ `segmented`（id `tiertake-${tier}`，选项 = `takes[i].n`，`disabled` 透传，发 `setTierTake{tier, i}`）；
  8. 电动车条：`电动车（${ebikeCount}/${driverCount} 人已有）`，说明 `车价 ¥${ebikePrice}，司机自购后公司抽佣 ¥${ebikeComm}/台（骑行 +35%）`，按钮 `ebike-btn`（`推荐电动车` / `全员已有车`，`!canRecommendEbike` 禁用，发 `recommendEbike{force:false}`）。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/screens-procure.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { procureBody, SHOP_SUBS } from "../src/screens/procure";
import type { Command, State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = () => ({ ...(JSON.parse(wasm.new_state_json()) as State) });
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
function build(st: State, sub: number, hire = { deposit: true, training: false }) {
  const cmds: Command[] = [];
  const buys: { cmd: Command; name: string; cost: number }[] = [];
  const opts: string[] = [];
  const root: UiNode = {
    dir: "col", w: "fill", h: "fill", gap: 6, scroll: { y: 0 }, id: "page",
    children: procureBody(st, tables, sub, { hire }, { onCmd: (c) => cmds.push(c), onBuy: (cmd, name, cost) => buys.push({ cmd, name, cost }), onHireOpt: (k) => opts.push(k) }),
  };
  layout(root, 0, 0, 375, 900, m);
  return { root, cmds, buys, opts };
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id);
  expect(n, `找不到 ${id}`).toBeDefined();
  hitTest(root, n!.x! + 2, n!.y! + 2)?.onTap?.();
};

describe("采购页", () => {
  it("三个子页签", () => expect([...SHOP_SUBS]).toEqual(["系统", "装备", "司机"]));

  it("系统页：每项一张卡，钱够就能买，点买走 onBuy 且带名字和价格", () => {
    const st = { ...fresh(), cash: 1_000_000 };
    const { root, buys } = build(st, 0);
    const key = tables.ups.find((u) => find(root, `up-${u.key}-buy`))?.key;
    expect(key, "系统页至少有一件可买的").toBeDefined();
    tap(root, `up-${key}-buy`);
    const u = tables.ups.find((x) => x.key === key)!;
    expect(buys).toEqual([{ cmd: { type: "buyUpgrade", key }, name: u.n, cost: u.cost }]);
  });

  it("钱不够：买按钮禁用，点了也不会发", () => {
    const st = { ...fresh(), cash: 0 };
    const { root, buys } = build(st, 0);
    const btn = root.children!.flatMap((c) => c.children ?? []).length && find(root, "up-heat-buy");
    if (btn) {
      expect(btn.disabled).toBe(true);
      tap(root, "up-heat-buy");
    }
    expect(buys).toEqual([]);
  });

  it("司机页：招新手 / 招老手带上押金和培训选项；选项开关回调", () => {
    const st = { ...fresh(), cash: 1_000_000 };
    const { root, buys, opts } = build(st, 2, { deposit: false, training: true });
    tap(root, "hire-novice");
    tap(root, "hire-senior");
    expect(buys[0]!.cmd).toEqual({ type: "hire", senior: false, deposit: false, training: true });
    expect(buys[1]!.cmd).toEqual({ type: "hire", senior: true, deposit: false, training: true });
    expect(buys[1]!.cost).toBe(tables.seniorHireCost);
    tap(root, "opt-deposit-sw");
    tap(root, "opt-training-sw");
    expect(opts).toEqual(["deposit", "training"]);
  });

  it("司机页：休息 + / −、不接偏远单、电动车、等级抽成发对应命令", () => {
    let st = { ...fresh(), cash: 1_000_000 } as State;
    // 先招两个人，才有人可以休息 / 设偏远
    for (let i = 0; i < 2; i++) st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "hire", senior: false, deposit: true, training: false }))).state;
    const { root, cmds } = build(st, 2);
    tap(root, "rest-more");
    tap(root, "remote-more");
    tap(root, "ebike-btn");
    const tier = tables.tiers[0]!;
    tap(root, `tiertake-${tier.tier}-0`);
    expect(cmds.map((c) => c.type)).toEqual(["setShift", "setDriverNoRemote", "recommendEbike", "setTierTake"]);
    expect(cmds[0]).toMatchObject({ off: true });
    expect(cmds[1]).toMatchObject({ on: true });
    expect(cmds[3]).toEqual({ type: "setTierTake", tier: tier.tier, i: 0 });
  });

  it("司机页：培训走 onBuy，带目标司机和 ¥300", () => {
    let st = { ...fresh(), cash: 1_000_000 } as State;
    st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify({ type: "hire", senior: false, deposit: true, training: false }))).state;
    const { root, buys } = build(st, 2);
    tap(root, "train-one");
    expect(buys[0]!.cmd.type).toBe("train");
    expect(buys[0]!.cost).toBe(300);
  });

  it("内容很长也不会撑出屏幕外的点击区（所有按钮的坐标都落在内容高度内）", () => {
    const st = { ...fresh(), cash: 1_000_000 };
    const { root } = build(st, 2);
    expect(texts(root).join("|")).toContain("招司机");
    const btn = find(root, "hire-novice")!;
    expect(btn.y! + btn.rh!).toBeLessThanOrEqual(root.contentH! + 1);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/screens-procure.test.ts`
Expected: FAIL（`screens/procure` 不存在）

- [ ] **Step 3: 实现 `screens/procure.ts`** 按上面的映射写。注意：`train`、`setShift` 等需要的司机 id 全来自 `procureView` 的 `trainTargetId`、`restNextId`、`backNextId`、`noRemoteNextId`、`remoteBackId`；这些为 `null` 时对应按钮 `disabled`，不要绑回调。

- [ ] **Step 4: 跑测试**

Run: `npx vitest run --maxWorkers=4 tests/screens-procure.test.ts && npx tsc --noEmit`
Expected: PASS。第二个「钱不够」用例里那行 `btn = ... && find(...)` 写得绕，执行时直接写 `const btn = find(root, "up-heat-buy"); expect(btn).toBeDefined(); expect(btn!.disabled).toBe(true);`（`heat` 在新档第 1 天是解锁的；若不是，按 `procureView(st).systems[0].key` 取）。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/screens apps/web/tests/screens-procure.test.ts
git commit -m "screens: procure page (systems, equipment, drivers) on canvas UI"
```

---

### Task 6: 外壳接入：子页签、页签内容、买前确认

**Files:** Modify `screens/dayShell.ts`；Test `tests/screens-dayshell.test.ts`（追加）。

变化：

- `DayUi` 加：`manageSub: number`、`shopSub: number`、`hire: { deposit: boolean; training: boolean }`、`confirm: { title: string; body: string } | null`。
- `DayActions` 加：`onManageSub(i)`、`onShopSub(i)`、`onHireOpt(key)`、`onCmd(cmd)`、`onBuy(cmd, name, cost)`、`onConfirm(yes: boolean)`。
- 经营壳：`tab===0` 时顶栏下面多一条 `segmented` 子页签（id `sub`，选项 `MANAGE_SUBS`，`z:1`、不透明底），`page-scroll` 的内容换成 `manageBody(...)`；`tab===1` 同理用 `SHOP_SUBS` 和 `procureBody(...)`；`tab===2` 仍是占位。原来的 `to-night` 调试按钮挪到 `page-scroll` 的最后一项（只在 `tab===0` 且 `manageSub===0` 时显示，保持可用）。
- `confirm` 非空时在 `children` 末尾追加 `dialog`（按钮 `confirm-yes`「还是要买」主色、`confirm-no`「先不买」），回调 `act.onConfirm(true/false)`。

- [ ] **Step 1: 追加失败的测试**（在 `tests/screens-dayshell.test.ts` 末尾，`noop` 补上新动作）

```ts
const noop2 = { ...noop, onManageSub() {}, onShopSub() {}, onHireOpt() {}, onCmd() {}, onBuy() {}, onConfirm() {} };
const ui2 = (over: Partial<DayUi> = {}): DayUi => ({ ...ui(), manageSub: 0, shopSub: 0, hire: { deposit: true, training: false }, confirm: null, ...over });

describe("dayRoot：经营 / 采购页签内容", () => {
  it("经营页签有子页签条和运营手段；点子页签回调下标", () => {
    const picked: number[] = [];
    const root = dayRoot(session(toManage()), ui2({ tab: 0 }), { ...noop2, onManageSub: (i) => picked.push(i) });
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "sub-1")).toBeDefined();
    const t = texts(root).join("|");
    expect(t).toContain("当前价格方案");
    const sub = find(root, "sub-2")!;
    hitTest(root, sub.x! + 3, sub.y! + 3)?.onTap?.();
    expect(picked).toEqual([2]);
  });
  it("采购页签有系统 / 装备 / 司机", () => {
    const root = dayRoot(session(toManage()), ui2({ tab: 1, shopSub: 2 }), noop2);
    layout(root, 0, 0, 375, 667, m);
    for (const l of ["系统", "装备", "司机"]) expect(texts(root)).toContain(l);
    expect(texts(root).join("|")).toContain("招司机");
  });
  it("买前确认对话框：点「还是要买」回调 true，点「先不买」回调 false，且不穿透", () => {
    const answers: boolean[] = [];
    const root = dayRoot(session(toManage()), ui2({ tab: 1, confirm: { title: "确认", body: "买完只剩 ¥10" } }), { ...noop2, onConfirm: (y) => answers.push(y) });
    layout(root, 0, 0, 375, 667, m);
    const yes = find(root, "confirm-yes")!;
    const no = find(root, "confirm-no")!;
    hitTest(root, yes.x! + 3, yes.y! + 3)?.onTap?.();
    hitTest(root, no.x! + 3, no.y! + 3)?.onTap?.();
    expect(answers).toEqual([true, false]);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/screens-dayshell.test.ts`
Expected: FAIL（新字段 / 新节点不存在；`tsc` 也会因 `DayUi` 缺字段报错，先只看 vitest）

- [ ] **Step 3: 实现**，并把 M4-B 里已有的三个 `dayRoot` 测试和 `tests/day-flow-wasm.test.ts` 的 `ui` / `act` 对象补上新字段（用 `ui2` / `noop2` 那样的默认值）。

- [ ] **Step 4: 跑测试**

Run: `npx vitest run --maxWorkers=4 tests/screens-dayshell.test.ts tests/day-flow-wasm.test.ts && npx tsc --noEmit`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/screens apps/web/tests
git commit -m "screens: day shell hosts manage and procure pages with sub tabs and buy-confirm dialog"
```

---

### Task 7: 真 wasm 集成测试：点界面 → 命令 → 存档

**Files:** Test `tests/day-manage-procure-wasm.test.ts`。

证明「界面按钮 → `DaySession.apply` → 真规则引擎 → 假服务器重放」整条链路：从经营壳出发，点几个按钮，存档里相应字段变了，服务器重放后和本地一致。

- [ ] **Step 1: 写测试（应一次通过；失败说明前面某层和真引擎对不上，先修那里）**

```ts
// apps/web/tests/day-manage-procure-wasm.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { DaySession } from "../src/core/day/session";
import { lowCashWarning } from "../src/core/day/purchase";
import { dayRoot, type DayActions, type DayUi } from "../src/screens/dayShell";
import type { Command, State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);

function toManage(): State {
  let st = JSON.parse(wasm.new_state_json()) as State;
  for (let i = 0; i < 20; i++) {
    const s = new DaySession({ state: st, version: 1, tables, sim, send: async () => ({ ok: false, conflict: false, error: "x" }) }).screen.k;
    if (s === "manage") return { ...st, cash: 50_000 };
    const cmd = s === "chapterIntro" ? { type: "ackChapter" } : s === "card" ? { type: "pickCard", choice: 0 } : s === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
    st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify(cmd))).state;
  }
  throw new Error("没推进到经营页");
}

describe("经营 / 采购：界面 → 命令 → 存档", () => {
  it("点价格方案、策略、开关、招人，本地存档变化，服务器重放后一致", async () => {
    const initial = toManage();
    let serverState = initial;
    const session = new DaySession({
      state: initial, version: 1, tables, sim,
      send: async (cmd, v) => {
        const out = JSON.parse(wasm.apply_command_json(JSON.stringify(serverState), JSON.stringify(cmd))) as { state?: State; error?: string };
        if (!out.state) return { ok: false, conflict: false, error: out.error ?? "x" };
        serverState = out.state;
        return { ok: true, version: v + 1, state: serverState };
      },
    });
    const ui: DayUi = { tab: 0, top: 0, cash: 0, toast: null, scrollY: () => 0, manageSub: 0, shopSub: 0, hire: { deposit: true, training: false }, confirm: null };
    const act: DayActions = {
      onPick() {}, onBuff() {}, onTab() {}, onNight() {}, onManageSub() {}, onShopSub() {}, onHireOpt() {}, onConfirm() {},
      onCmd: (c: Command) => void session.apply(c),
      onBuy: (c, name, cost) => {
        expect(lowCashWarning(session.state, tables, name, cost)).toBeNull(); // 钱很多，不该弹确认
        session.apply(c);
      },
    };
    const press = (id: string) => {
      const root = dayRoot(session, ui, act);
      layout(root, 0, 0, 375, 1600, m); // 够高，所有按钮都在可见区
      const n = find(root, id);
      expect(n, `找不到 ${id}`).toBeDefined();
      const hit = hitTest(root, n!.x! + 3, n!.y! + 3);
      expect(hit?.onTap, `${id} 点不到`).toBeDefined();
      hit!.onTap!();
    };

    // 价格方案
    ui.manageSub = 2;
    const other = (initial.farePlan ?? 1) === 0 ? 1 : 0;
    press(`plan-${other}`);
    expect(session.state.farePlan).toBe(other);

    // 派单策略
    ui.manageSub = 1;
    const strat = tables.dispatch.strategies.find((s) => s.key !== (session.state.dispatchStrategy ?? "nearest"))!;
    press(`strat-${strat.key}`);
    expect(session.state.dispatchStrategy).toBe(strat.key);

    // 招新手
    ui.tab = 1;
    ui.shopSub = 2;
    const before = session.state.drivers.length;
    press("hire-novice");
    expect(session.state.drivers.length).toBe(before + 1);

    await session.flush();
    expect(session.state).toEqual(serverState);
    expect(session.version).toBe(1 + 3);
  });
});
```

- [ ] **Step 2: 跑**

Run: `npx vitest run --maxWorkers=4 tests/day-manage-procure-wasm.test.ts`
Expected: PASS。

- [ ] **Step 3: 全量检查并提交**

Run: `npx tsc --noEmit && npx vitest run --maxWorkers=4`
Expected: 全 PASS。

```bash
git add apps/web/tests/day-manage-procure-wasm.test.ts
git commit -m "test: manage and procure flow on real wasm"
```

---

### Task 8: 小游戏入口接线

**Files:** Modify `apps/minigame/entry.ts`。

在 `loginAndDay` 的 `render()` 周围加状态和动作（M4-B 已经有 `tab`、`toastText`、`run`、`session`）：

```ts
let manageSub = 0;
let shopSub = 0;
const hire = { deposit: true, training: false };
let confirm: { title: string; body: string; yes: () => void } | null = null;

const ask = (cmd: Command, name: string, cost: number) => {
  const warn = lowCashWarning(session.state, tables, name, cost);
  if (!warn) return run(cmd);
  confirm = { title: "钱可能不够", body: warn, yes: () => run(cmd) };
  render();
};
```

`render()` 里把 `manageSub`、`shopSub`、`hire`、`confirm: confirm ? { title, body } : null` 放进 `DayUi`；动作里：`onManageSub: (i) => (manageSub = i, ui.stage.resetScroll("page-scroll"), render())`、`onShopSub` 同理、`onHireOpt: (k) => (hire[k] = !hire[k], render())`、`onCmd: run`、`onBuy: ask`、`onConfirm: (yes) => { const c = confirm; confirm = null; if (yes) c?.yes(); render(); }`。`render()` 里复位滚动的 key 追加 `tab`、`manageSub`、`shopSub`（换页签 / 子页签回到顶部）。`import { lowCashWarning } from "../web/src/core/day/purchase";`。

- [ ] **Step 1: 改入口**，按上面写。

- [ ] **Step 2: 类型检查与构建**

Run:
```bash
cd /Users/liyuqing/sproot/daijia-sim/apps/web && npx tsc --noEmit
cd ../minigame && MINIGAME_LOGIN=1 npm run build && npm run check
```
Expected: tsc 无输出；包体仍远小于 4MB；`check:minigame` 通过。

- [ ] **Step 3: 提交**

```bash
git add apps/minigame/entry.ts
git commit -m "minigame: wire manage and procure pages, sub tabs, buy-confirm"
```

---

### Task 9: 开发者工具实测（验收）

沿用 M4-B Task 7 的做法（接收上报的小服务 + `MINIGAME_LOGIN=1 MINIGAME_REPORT_URL=… npm run build` + `cli close` / `open`），这次在模拟器里：登录 → 点完晨报进经营壳 → 经营页签：切三个子页签，开一个运营手段、选价格方案、选派单策略 → 采购页签：系统 / 装备页买一件、司机页招一个新手、休息 + → 钱刚够时买东西弹出确认对话框并能取消。

核对服务器存档：

```bash
ssh root@1.12.75.218 "docker exec sim-db-1 psql -U sim -d sim -tAc \"select s.player_id, s.version, jsonb_array_length(s.data->'drivers') from saves s join players p on p.id=s.player_id where p.wx_openid is not null\""
```

Expected：版本号增量等于你点的命令条数；司机数比之前多你招的人数。把「点了哪些、版本前后值、有无报错」写进 PR 描述；收尾 `pkill -f recv.mjs`，`npm run build` 回到默认构建。**不要**为了验收改 `MINIGAME_LOGIN` 默认值。

---

## 自查

- **覆盖：** 总览里 M4-C 的两块——经营（活动 / 调度 / 价格方案：Task 4）和采购（系统 / 装备 / 司机，含招人选项、培训、休息、偏远、等级抽成、电动车、招募广告：Task 5）；二次确认（Task 2、6、8）；视图模型进 core（Task 1）；真引擎端到端（Task 7）。看板、账本、盟友明确不做。
- **类型一致：** `manageBody(st, tables, sub, act)`、`procureBody(st, tables, sub, ui, act)`、`MANAGE_SUBS`、`SHOP_SUBS` 在 Task 4、5 定义，Task 6 的外壳引用一致；`DayUi` / `DayActions` 的新字段在 Task 6 定义，Task 7、8 的用法一致；节点 id（`op-${key}-sw`、`rebate-${p}-${i}`、`strat-${key}`、`cap-${i}`、`plan-${i}`、`up-${key}-buy`、`hire-novice`、`hire-senior`、`opt-deposit-sw`、`opt-training-sw`、`recruit-ad`、`train-one`、`rest-less/more`、`remote-less/more`、`tiertake-${tier}-${i}`、`ebike-btn`、`sub-${i}`、`confirm-yes/no`）在各任务的接口说明和测试里一致。
- **已知风险：** (1) 控件 `segmented` 一行最多四五个选项，抽成档位如果超过这个数要换成两行；(2) 经营页签内容较长（运营手段多），M4-A 的滚动容器已验证，但真机上的滑动手感没测；(3) 选项文字里的「¥」「★」在开发者工具字体里能显示，真机字体（`wx.loadFont` 在 M4-E）未验证；(4) Task 4、5 的个别测试里有「配置里没有该条目就提前返回」的写法，执行时要核对配置后去掉，避免测试空转。

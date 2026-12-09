# M4-A 画布界面组件补全 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给 `apps/web/src/ui/` 补齐 M4 界面要用的组件：可滚动列表（拖动 + 惯性）、页签、拨杆、对话框、提示条、数字跳动，并在 ui-lab 预览页里能操作。

**Architecture:** 全部是纯逻辑 + `UiNode` 树构建函数，不碰平台。滚动容器是 `UiNode.scroll`：布局时把子节点排进一个比容器高的虚拟盒子并整体上移 `scroll.y`；裁剪用「遮罩法」（见总览），不改 GL。滚动状态（位置、惯性）放在 `UiStage` 里按节点 id 保存，界面每次状态变化重建树时位置不丢。

**Tech Stack:** TypeScript，vitest（`npx vitest run --maxWorkers=4 <文件>`，在 `apps/web` 下跑），现有 `ui/layout.ts`、`ui/stage.ts`、`render/scroll.ts` 的 `HScroll`。

总览：`docs/superpowers/plans/2026-11-23-minigame-m4-overview.md`。

## 文件

- Modify `apps/web/src/ui/layout.ts`：`UiNode.scroll`、`contentH`、滚动容器排版。
- Create `apps/web/src/ui/listScroll.ts`：一个滚动容器的位置 + 惯性（包装 `HScroll`，单位像素）。
- Modify `apps/web/src/ui/stage.ts`：按 id 管理 `ListScroll`、拖动转滚动、`tick` 推进惯性。
- Modify `apps/web/src/ui/touch.ts`：暴露「是否已变成拖动」和拖动增量。
- Create `apps/web/src/ui/widgets.ts`：`button` / `tabBar` / `stepper` / `dialog` / `toast` 的节点构建函数。
- Create `apps/web/src/ui/tween.ts`：数字跳动（纯函数）。
- Modify `apps/web/src/lab/ui.ts`：加 `?screen=widgets` 展示全部组件。
- Tests：`apps/web/tests/ui-scroll.test.ts`、`ui-widgets.test.ts`、`ui-tween.test.ts`。

命令都在 `/Users/liyuqing/sproot/daijia-sim/apps/web` 下运行。

---

### Task 1: 布局支持滚动容器

**Files:**
- Modify: `apps/web/src/ui/layout.ts`
- Test: `apps/web/tests/ui-scroll.test.ts`（新建）

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/ui-scroll.test.ts
import { describe, expect, it } from "vitest";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s;

const list = (y: number, onTap?: () => void): UiNode => ({
  id: "list",
  dir: "col",
  h: 100,
  gap: 10,
  scroll: { y },
  children: [
    { h: 60 },
    { h: 60, onTap },
    { h: 60 },
  ],
});

describe("滚动容器布局", () => {
  it("内容高度 = 子节点高度和 + 间距，容器高度不变", () => {
    const n = list(0);
    layout(n, 0, 0, 200, 100, m);
    expect(n.contentH).toBe(60 * 3 + 10 * 2);
    expect(n.rh).toBe(100);
    expect(n.children!.map((c) => c.y)).toEqual([0, 70, 140]);
  });
  it("scroll.y 把子节点整体上移，并夹在 [0, contentH - 容器高]", () => {
    const n = list(50);
    layout(n, 0, 0, 200, 100, m);
    expect(n.children!.map((c) => c.y)).toEqual([-50, 20, 90]);
    const over = list(999);
    layout(over, 0, 0, 200, 100, m);
    expect(over.children![0]!.y).toBe(-(200 - 100)); // 最多滚到 contentH - 100
    const neg = list(-30);
    layout(neg, 0, 0, 200, 100, m);
    expect(neg.children![0]!.y).toBe(0);
  });
  it("内容比容器矮时不滚动", () => {
    const n: UiNode = { dir: "col", h: 300, scroll: { y: 40 }, children: [{ h: 50 }] };
    layout(n, 0, 0, 100, 300, m);
    expect(n.children![0]!.y).toBe(0);
  });
  it("容器外的子节点点不到（滚出去的项不响应点击）", () => {
    let hits = 0;
    const n = list(70, () => (hits += 1)); // 滚了 70：第二项在容器内 y=0..60，第一项已滚出容器上沿
    layout(n, 0, 0, 200, 100, m);
    expect(hitTest(n, 10, 10)?.onTap).toBeDefined();
    const top: UiNode = { dir: "col", children: [{ h: 50 }, n] };
    layout(top, 0, 0, 200, 200, m);
    // 容器在 y=50..150；点在容器上方（y=10）不能命中被滚到容器之外的项
    expect(hitTest(top, 10, 10)).toBeNull();
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/ui-scroll.test.ts`
Expected: FAIL（`scroll` 不是 `UiNode` 的字段 / `contentH` 为 undefined）

- [ ] **Step 3: 实现**

在 `apps/web/src/ui/layout.ts`：

1. `UiNode` 接口里 `onTap` 下面加字段：

```ts
  /** 垂直滚动容器：y 是当前滚动偏移（像素，≥0）。只支持 dir 为 "col"。 */
  scroll?: { y: number };
  /** 布局结果：滚动容器的内容总高度。 */
  contentH?: number;
```

2. 在 `place()` 里，`const kids = ...; if (!kids.length) return;` 之后、`const row = ...` 之前，加滚动容器的虚拟盒子（把原来用到 `h`、`y` 的内部计算换成 `vh`、`vy`）：

```ts
  let vh = h;
  let vy = y;
  if (n.scroll) {
    const gap0 = n.gap ?? 0;
    const innerW0 = Math.max(0, w - pad * 2);
    let content = 0;
    kids.forEach((c, i) => {
      const ch = typeof c.h === "number" ? c.h : natural(c, innerW0, measure).h;
      content += ch + (i ? gap0 : 0);
    });
    n.contentH = content + pad * 2;
    vh = Math.max(h, n.contentH);
    const maxScroll = Math.max(0, n.contentH - h);
    vy = y - Math.min(maxScroll, Math.max(0, n.scroll.y));
  }
```

然后把同函数里 `const innerH = Math.max(0, h - pad * 2);` 改成 `Math.max(0, vh - pad * 2)`，把 `const cy = y + pad + (row ? off : cursor);` 改成 `const cy = vy + pad + (row ? off : cursor);`。

3. `hitTest` 里 `inside()` 已经要求点在节点自己的矩形内才会往下找子节点，所以容器外的子项自然点不到，不用改。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/ui-scroll.test.ts tests/ui-layout.test.ts`
Expected: PASS（新旧布局测试都过）

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/ui/layout.ts apps/web/tests/ui-scroll.test.ts
git commit -m "ui: scroll containers in layout"
```

---

### Task 2: 滚动状态与舞台接线

**Files:**
- Create: `apps/web/src/ui/listScroll.ts`
- Modify: `apps/web/src/ui/touch.ts`
- Modify: `apps/web/src/ui/stage.ts`
- Test: `apps/web/tests/ui-scroll.test.ts`（追加）

- [ ] **Step 1: 写失败的测试**（追加到 `ui-scroll.test.ts`）

```ts
import { ListScroll } from "../src/ui/listScroll";
import { UiStage } from "../src/ui/stage";
import type { Ctx2, TextRasterizer } from "../src/ui/draw";

describe("ListScroll", () => {
  it("拖动内容跟手：手指往上拖（dy<0）→ 偏移变大，夹在 [0, max]", () => {
    const s = new ListScroll();
    s.setContent(300, 100); // 最多滚 200
    s.down();
    s.drag(-60, 100);
    expect(s.y).toBe(60);
    s.drag(-500, 116);
    expect(s.y).toBe(200);
    s.drag(500, 132);
    expect(s.y).toBe(0);
  });
  it("松手有惯性，越过边界硬停；内容变矮时偏移被夹回", () => {
    const s = new ListScroll();
    s.setContent(1000, 100);
    s.down();
    s.drag(-30, 100);
    s.drag(-30, 116);
    s.up(120);
    const y0 = s.y;
    s.step(16);
    expect(s.y).toBeGreaterThan(y0);
    for (let i = 0; i < 200; i++) s.step(16);
    expect(s.y).toBeLessThanOrEqual(900);
    s.setContent(150, 100);
    expect(s.y).toBeLessThanOrEqual(50);
  });
});

function mkStage() {
  const ctx: Ctx2 = { fillStyle: "", globalAlpha: 1, fillRect() {}, drawImage() {}, save() {}, restore() {} };
  const rasterizer: TextRasterizer = { measure: m, raster: (t, s) => ({ canvas: { width: 1, height: 1 }, w: t.length * s, h: s }) };
  return new UiStage({ ctx, rasterizer, w: 200, h: 200, scale: 1, begin() {}, end() {} });
}
const tree = (stage: UiStage): UiNode => ({
  dir: "col",
  children: [
    { id: "list", dir: "col", h: 100, scroll: { y: stage.scrollY("list") }, children: [{ h: 80 }, { h: 80 }, { h: 80 }] },
  ],
});

describe("UiStage 滚动", () => {
  it("在列表上拖动会滚动列表，且不触发点击；重建树后位置保留", () => {
    const stage = mkStage();
    let taps = 0;
    const build = (): UiNode => {
      const t = tree(stage);
      t.children![0]!.children![0]!.onTap = () => (taps += 1);
      return t;
    };
    stage.setRoot(build());
    stage.down(50, 50, 0);
    stage.move(50, 20, 16);
    stage.up(50, 20, 32);
    expect(taps).toBe(0);
    expect(stage.scrollY("list")).toBe(30);
    stage.setRoot(build()); // 状态变化，重建
    expect(stage.scrollY("list")).toBe(30);
  });
  it("tick 推进惯性并返回是否需要重画", () => {
    const stage = mkStage();
    stage.setRoot(tree(stage));
    stage.render();
    stage.down(50, 80, 0);
    stage.move(50, 50, 16);
    stage.move(50, 20, 32);
    stage.up(50, 20, 36);
    const before = stage.scrollY("list");
    expect(stage.tick(16)).toBe(true);
    expect(stage.scrollY("list")).toBeGreaterThan(before);
  });
});
```

注意：新测试里 `down/move/up` 多了第三个参数 `now`（毫秒），`UiStage` 的签名要跟着改（Step 3）。已有的 `ui-stage.test.ts` 调 `stage.down(10, 10)` 等不带时间的用法要保持可用，所以 `now` 设为可选，缺省取 0。

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/ui-scroll.test.ts`
Expected: FAIL（`ListScroll`、`stage.scrollY`、`stage.tick` 不存在）

- [ ] **Step 3: 实现**

`apps/web/src/ui/listScroll.ts`：

```ts
// 一个滚动容器的位置和惯性：包装地图用的 HScroll，位置单位是像素。
import { HScroll } from "../render/scroll";

export class ListScroll {
  private s = new HScroll(0, 0, 0);

  get y(): number {
    return this.s.x;
  }

  get moving(): boolean {
    return this.s.isDragging || this.s.v !== 0;
  }

  /** 内容总高度和容器高度变了：更新边界，位置夹回范围内。 */
  setContent(contentH: number, viewH: number): void {
    this.s.setBounds(0, Math.max(0, contentH - viewH));
  }

  down(): void {
    this.s.down();
  }

  /** dy：手指的纵向位移（向上拖为负）。内容跟手，所以偏移加 -dy。 */
  drag(dy: number, nowMs: number): void {
    this.s.drag(-dy, nowMs);
  }

  up(nowMs: number): void {
    this.s.up(nowMs);
  }

  step(dtMs: number): void {
    this.s.step(dtMs);
  }
}
```

`apps/web/src/ui/touch.ts`：`TapTracker` 加两个读取项，并让 `move` 返回这次是否算拖动、返回增量。把类里改成：

```ts
  /** 按下的位置和上一次移动的位置，滚动用。 */
  private lx = 0;
  private ly = 0;

  /** 已经超过点击阈值，变成拖动。 */
  get dragging(): boolean {
    return this.moved;
  }
```

`down()` 里加 `this.lx = x; this.ly = y;`。`move()` 改为返回纵向增量（相对上一次移动）：

```ts
  move(x: number, y: number): number {
    const dy = y - this.ly;
    this.lx = x;
    this.ly = y;
    if (Math.hypot(x - this.sx, y - this.sy) > TAP_SLOP) {
      this.moved = true;
      this.pressed = null;
    }
    return dy;
  }
```

`apps/web/src/ui/stage.ts`：加滚动管理。在类里：

```ts
import { ListScroll } from "./listScroll";
...
  private scrolls = new Map<string, ListScroll>();
  private activeScroll: ListScroll | null = null;
  private lastTickDragging = false;

  /** 某个滚动容器当前的偏移；给界面构建函数在重建树时带上。 */
  scrollY(id: string): number {
    return this.scrolls.get(id)?.y ?? 0;
  }

  private scrollOf(id: string): ListScroll {
    let s = this.scrolls.get(id);
    if (!s) this.scrolls.set(id, (s = new ListScroll()));
    return s;
  }

  /** 遍历所有滚动容器节点。 */
  private eachScroll(f: (n: UiNode) => void): void {
    const walk = (n: UiNode) => {
      if (n.scroll && n.id) f(n);
      n.children?.forEach(walk);
    };
    if (this.root) walk(this.root);
  }

  /** 指定点下面最深的滚动容器。 */
  private scrollAt(x: number, y: number): UiNode | null {
    let found: UiNode | null = null;
    this.eachScroll((n) => {
      if (x >= n.x! && x < n.x! + n.rw! && y >= n.y! && y < n.y! + n.rh!) found = n;
    });
    return found;
  }

  /** 按滚动状态重新排版（不重建树）。 */
  private relayout(): void {
    if (!this.root) return;
    this.eachScroll((n) => (n.scroll!.y = this.scrollOf(n.id!).y));
    layout(this.root, 0, 0, this.o.w, this.o.h, this.o.rasterizer.measure);
  }
```

`setRoot` 改为：

```ts
  setRoot(root: UiNode): void {
    this.root = root;
    this.tap.cancel();
    this.activeScroll = null;
    // 先按保留的偏移排一遍拿到内容高度，更新边界，再按夹过的偏移重排
    this.eachScroll((n) => (n.scroll!.y = this.scrollOf(n.id!).y));
    layout(root, 0, 0, this.o.w, this.o.h, this.o.rasterizer.measure);
    this.eachScroll((n) => this.scrollOf(n.id!).setContent(n.contentH ?? 0, n.rh ?? 0));
    this.relayout();
    this.dirty = true;
  }
```

`down/move/up` 加可选时间并接滚动：

```ts
  down(x: number, y: number, now = 0): void {
    this.tap.down(x, y);
    const sc = this.scrollAt(x, y);
    this.activeScroll = sc?.id ? this.scrollOf(sc.id) : null;
    this.activeScroll?.down();
    this.dirty = true;
  }

  move(x: number, y: number, now = 0): void {
    const before = this.tap.pressed;
    const dy = this.tap.move(x, y);
    if (this.tap.dragging && this.activeScroll) {
      this.activeScroll.drag(dy, now);
      this.relayout();
      this.dirty = true;
    }
    if (before !== this.tap.pressed) this.dirty = true;
  }

  up(x: number, y: number, now = 0): void {
    this.tap.up(x, y);
    this.activeScroll?.up(now);
    this.activeScroll = null;
    this.dirty = true;
  }

  /** 每帧调用：推进惯性；位置变了返回 true（render 会重画）。 */
  tick(dtMs: number): boolean {
    let moved = false;
    this.scrolls.forEach((s) => {
      if (!s.moving) return;
      const before = s.y;
      s.step(dtMs);
      if (s.y !== before) moved = true;
    });
    if (moved) {
      this.relayout();
      this.dirty = true;
    }
    return moved;
  }
```

`cancel()` 里加 `this.activeScroll = null;`。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/ui-scroll.test.ts tests/ui-stage.test.ts tests/ui-layout.test.ts && npx tsc --noEmit`
Expected: 全 PASS，tsc 无输出。`ui-layout.test.ts` 里用过 `TapTracker.move` 的地方返回值现在是数字，不影响断言。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/ui apps/web/tests/ui-scroll.test.ts
git commit -m "ui: scroll state in stage, drag to scroll with inertia"
```

---

### Task 3: 页签、拨杆、对话框、提示条

**Files:**
- Create: `apps/web/src/ui/widgets.ts`
- Test: `apps/web/tests/ui-widgets.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/ui-widgets.test.ts
import { describe, expect, it } from "vitest";
import { button, dialog, stepper, tabBar, toast } from "../src/ui/widgets";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const tapAt = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 2, n.y! + 2)?.onTap?.();
};

describe("button", () => {
  it("禁用时不响应点击，外观是灰的", () => {
    let n = 0;
    const b = button({ id: "b", text: "买", onTap: () => (n += 1), disabled: true });
    const root: UiNode = { dir: "col", children: [b] };
    layout(root, 0, 0, 200, 100, m);
    tapAt(root, "b");
    expect(n).toBe(0);
    expect(b.disabled).toBe(true);
  });
});

describe("tabBar", () => {
  it("等分宽度，选中的页签外观不同，点击回调带下标", () => {
    const picked: number[] = [];
    const bar = tabBar({ id: "tabs", labels: ["经营", "采购", "战报"], active: 1, onPick: (i) => picked.push(i) });
    layout(bar, 0, 0, 300, 56, m);
    const tabs = bar.children!;
    expect(tabs.map((t) => t.rw)).toEqual([100, 100, 100]);
    expect(tabs[1]!.style?.look).toBe("primary");
    expect(tabs[0]!.style?.look).toBe("secondary");
    tapAt(bar, "tabs-2");
    expect(picked).toEqual([2]);
  });
});

describe("stepper", () => {
  it("到下限时 − 禁用，到上限时 + 禁用，点击回调给出新值", () => {
    const vals: number[] = [];
    const lo = stepper({ id: "s", value: 0, min: 0, max: 3, onChange: (v) => vals.push(v) });
    layout(lo, 0, 0, 200, 48, m);
    expect(find(lo, "s-dec")!.disabled).toBe(true);
    tapAt(lo, "s-inc");
    expect(vals).toEqual([1]);
    const hi = stepper({ id: "t", value: 3, min: 0, max: 3, onChange: (v) => vals.push(v) });
    expect(find(hi, "t-inc")!.disabled).toBe(true);
    expect(find(hi, "t-dec")!.disabled).toBe(false);
  });
});

describe("dialog", () => {
  it("整屏遮罩 + 居中面板；点遮罩不穿透到下层，按钮可点", () => {
    let ok = 0;
    let under = 0;
    const page: UiNode = { dir: "col", id: "page", onTap: () => (under += 1), children: [{ h: 800 }] };
    const dlg = dialog({ title: "确认", body: "要招这个人吗？", buttons: [{ id: "ok", text: "招", primary: true, onTap: () => (ok += 1) }, { id: "no", text: "算了", onTap: () => {} }] });
    const root: UiNode = { dir: "col", children: [page, dlg] };
    layout(root, 0, 0, 375, 667, m);
    const panel = find(dlg, "dialog-panel")!;
    expect(panel.x! >= 0 && panel.x! + panel.rw! <= 375).toBe(true);
    expect(Math.abs(panel.y! + panel.rh! / 2 - 667 / 2)).toBeLessThan(2);
    hitTest(root, 5, 5)?.onTap?.(); // 点遮罩
    expect(under).toBe(0);
    tapAt(root, "ok");
    expect(ok).toBe(1);
  });
});

describe("toast", () => {
  it("贴在底部居中，不挡点击（没有 onTap）", () => {
    const t = toast("钱不够");
    const root: UiNode = { dir: "col", children: [t] };
    layout(root, 0, 0, 375, 667, m);
    const bubble = find(t, "toast-bubble")!;
    expect(bubble.y! + bubble.rh!).toBeGreaterThan(500);
    expect(hitTest(root, bubble.x! + 2, bubble.y! + 2)).toBeNull();
  });
});
```

对话框的「遮罩吞点击」要靠 `hitTest` 的行为：遮罩节点带一个空的 `onTap`，hitTest 命中后返回遮罩，下层 `page` 就不会被点到。

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/ui-widgets.test.ts`
Expected: FAIL（`../src/ui/widgets` 不存在）

- [ ] **Step 3: 实现**

```ts
// apps/web/src/ui/widgets.ts
// 常用控件的节点构建函数：只产出 UiNode，样式沿用 theme；不碰画布。

import { COLOR, FONT } from "./theme";
import type { UiNode } from "./layout";

export interface ButtonOpts {
  id?: string;
  text: string;
  onTap: () => void;
  primary?: boolean;
  disabled?: boolean;
  w?: UiNode["w"];
  h?: number;
  grow?: number;
}

/** 立体像素按钮（主色 / 次色）。高度含 4 像素投影。 */
export function button(o: ButtonOpts): UiNode {
  return {
    id: o.id,
    text: o.text,
    w: o.w,
    h: o.h ?? 52,
    grow: o.grow,
    pad: 12,
    onTap: o.onTap,
    disabled: o.disabled,
    style: {
      look: o.primary ? "primary" : "secondary",
      color: o.primary ? COLOR.onAmber : COLOR.text,
      size: 18,
      font: FONT.disp,
      textAlign: "center",
    },
  };
}

export interface TabBarOpts {
  id: string;
  labels: string[];
  active: number;
  onPick: (i: number) => void;
}

/** 底部页签：等分宽度，选中的是主色按钮。子节点 id 是 `${id}-${下标}`。 */
export function tabBar(o: TabBarOpts): UiNode {
  return {
    id: o.id,
    dir: "row",
    w: "fill",
    h: 56,
    gap: 4,
    children: o.labels.map((label, i) => ({
      id: `${o.id}-${i}`,
      text: label,
      grow: 1,
      pad: 12,
      onTap: () => o.onPick(i),
      style: {
        look: i === o.active ? ("primary" as const) : ("secondary" as const),
        color: i === o.active ? COLOR.onAmber : COLOR.text,
        size: 18,
        font: FONT.disp,
        textAlign: "center" as const,
      },
    })),
  };
}

export interface StepperOpts {
  id: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  /** 中间显示的文字，缺省显示数值。 */
  label?: string;
}

/** 拨杆：「− 数值 +」，现有的「今晚休息 +/−」用它。子节点 id 是 `${id}-dec` / `${id}-inc`。 */
export function stepper(o: StepperOpts): UiNode {
  const side = (suffix: "dec" | "inc", text: string, next: number, off: boolean): UiNode => ({
    id: `${o.id}-${suffix}`,
    text,
    w: 52,
    h: 48,
    pad: 10,
    disabled: off,
    onTap: () => o.onChange(next),
    style: { look: "secondary", color: COLOR.text, size: 22, font: FONT.disp, textAlign: "center" },
  });
  return {
    id: o.id,
    dir: "row",
    h: 48,
    gap: 8,
    align: "center",
    children: [
      side("dec", "−", o.value - 1, o.value <= o.min),
      { id: `${o.id}-val`, text: o.label ?? String(o.value), grow: 1, h: 48, pad: 12, style: { color: COLOR.text, size: 18, font: FONT.num, textAlign: "center" } },
      side("inc", "+", o.value + 1, o.value >= o.max),
    ],
  };
}

export interface DialogOpts {
  title: string;
  body: string;
  buttons: { id: string; text: string; onTap: () => void; primary?: boolean; disabled?: boolean }[];
}

/** 对话框：整屏半透明遮罩（吞掉点击）+ 居中面板。盖在整棵树最后面（最后一个子节点）。 */
export function dialog(o: DialogOpts): UiNode {
  return {
    id: "dialog",
    dir: "col",
    w: "fill",
    h: "fill",
    align: "center",
    justify: "center",
    pad: 24,
    style: { fill: "rgba(5,6,12,0.72)" },
    onTap: () => {},
    children: [
      {
        id: "dialog-panel",
        dir: "col",
        w: "fill",
        pad: 18,
        gap: 12,
        onTap: () => {},
        style: { look: "panel" },
        children: [
          { text: o.title, style: { color: COLOR.amber, size: 20, font: FONT.disp } },
          { text: o.body, maxLines: 8, style: { color: COLOR.text, size: 15 } },
          {
            dir: "row",
            gap: 10,
            children: o.buttons.map((b) => button({ id: b.id, text: b.text, onTap: b.onTap, primary: b.primary, disabled: b.disabled, grow: 1 })),
          },
        ],
      },
    ],
  };
}

/** 提示条：贴在底部居中，不响应点击。显示多久由调用方控制（到时间就不再把它放进树里）。 */
export function toast(text: string): UiNode {
  return {
    id: "toast",
    dir: "col",
    w: "fill",
    h: "fill",
    align: "center",
    justify: "end",
    pad: 96,
    children: [
      { id: "toast-bubble", text, pad: 12, maxLines: 2, style: { fill: "rgba(5,6,12,0.88)", color: COLOR.text, size: 15, textAlign: "center" } },
    ],
  };
}
```

两个需要注意的点：对话框遮罩和面板的颜色字符串是 `rgba(...)`，`gfx/color.ts` 的 `parseColor` 要能解析它（M1 已支持 `#rrggbb` 和 `rgba()`，Step 4 的绘制测试会验证）；`toast` 容器 `h: "fill"` 但没有 `onTap`，所以不挡下层点击。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/ui-widgets.test.ts && npx tsc --noEmit`
Expected: PASS。若 `rgba` 解析在 GL 路径上抛错，用 `grep -n "rgba" src/gfx/color.ts` 确认支持；不支持就把遮罩颜色改成 `#05060c` 配 `globalAlpha`（先改 `draw.ts` 支持 `style.alpha`）。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/ui/widgets.ts apps/web/tests/ui-widgets.test.ts
git commit -m "ui: button, tab bar, stepper, dialog, toast"
```

---

### Task 4: 数字跳动

**Files:**
- Create: `apps/web/src/ui/tween.ts`
- Test: `apps/web/tests/ui-tween.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/ui-tween.test.ts
import { describe, expect, it } from "vitest";
import { NumberTween } from "../src/ui/tween";

describe("NumberTween", () => {
  it("从旧值滚到新值，到时间落在整数目标上", () => {
    const t = new NumberTween(100);
    expect(t.value).toBe(100);
    t.to(500, 0);
    t.step(150, 300); // 一半时间
    expect(t.value).toBeGreaterThan(100);
    expect(t.value).toBeLessThan(500);
    t.step(300, 300);
    expect(t.value).toBe(500);
    expect(t.active).toBe(false);
  });
  it("中途改目标从当前值接着滚；目标没变不重置", () => {
    const t = new NumberTween(0);
    t.to(100, 0);
    t.step(100, 200);
    const mid = t.value;
    t.to(100, 100); // 同一个目标
    expect(t.value).toBe(mid);
    t.to(0, 100);
    expect(t.value).toBe(mid);
    t.step(300, 400);
    expect(t.value).toBe(0);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/ui-tween.test.ts`
Expected: FAIL（模块不存在）

- [ ] **Step 3: 实现**

```ts
// apps/web/src/ui/tween.ts
// 数字跳动：从当前显示值缓出到目标值（现金、营收这类数字变化时用）。纯逻辑，时间由调用方传（毫秒）。

export const TWEEN_MS = 400;

export class NumberTween {
  private from: number;
  private target: number;
  private startAt = 0;
  private cur: number;

  constructor(v: number) {
    this.from = this.target = this.cur = v;
  }

  get value(): number {
    return Math.round(this.cur);
  }

  get active(): boolean {
    return this.cur !== this.target;
  }

  /** 设新目标；和当前目标一样就不动，否则从当前显示值重新出发。 */
  to(v: number, nowMs: number): void {
    if (v === this.target) return;
    this.from = this.cur;
    this.target = v;
    this.startAt = nowMs;
  }

  /** 推进到 nowMs。缓出：先快后慢。 */
  step(nowMs: number, durationMs = TWEEN_MS): void {
    if (!this.active) return;
    const k = Math.min(1, Math.max(0, (nowMs - this.startAt) / durationMs));
    const e = 1 - (1 - k) * (1 - k);
    this.cur = k >= 1 ? this.target : this.from + (this.target - this.from) * e;
  }
}
```

测试里 `t.step(150, 300)` 的第二个参数是 `durationMs`，第一个是「当前时刻」；第一个用例里 `to(500, 0)` 的起点是 0，所以 150 就是 300 的一半。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/ui-tween.test.ts`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/ui/tween.ts apps/web/tests/ui-tween.test.ts
git commit -m "ui: number tween"
```

---

### Task 5: ui-lab 展示全部组件，并看一眼

**Files:**
- Modify: `apps/web/src/lab/ui.ts`

- [ ] **Step 1: 加 `?screen=widgets`**

在 `apps/web/src/lab/ui.ts` 里，`which` 的分支前加一个构建函数，并让舞台每帧 `tick`：

```ts
import { button, dialog, stepper, tabBar, toast } from "../ui/widgets";
import { NumberTween } from "../ui/tween";
import type { UiNode } from "../ui/layout";
import { COLOR, FONT } from "../ui/theme";

let tab = 0;
let rest = 1;
let showDialog = false;
let toastText: string | null = null;
const cash = new NumberTween(12800);

function widgetsScreen(): UiNode {
  const rows: UiNode[] = Array.from({ length: 20 }, (_, i) => ({
    id: `row${i}`,
    text: `第 ${i + 1} 位司机 · 点我弹提示`,
    h: 48,
    pad: 12,
    onTap: () => { toastText = `点了第 ${i + 1} 位`; setTimeout(() => { toastText = null; rebuild(); }, 1500); rebuild(); },
    style: { look: "secondary", color: COLOR.text, size: 15 },
  }));
  const kids: UiNode[] = [
    { dir: "col", gap: 8, pad: 12, children: [
      { text: `现金 ${cash.value}`, style: { color: COLOR.green, size: 18, font: FONT.num } },
      stepper({ id: "rest", value: rest, min: 0, max: 5, onChange: (v) => { rest = v; cash.to(cash.value + 500, performance.now()); rebuild(); } }),
      button({ id: "ask", text: "弹对话框", primary: true, onTap: () => { showDialog = true; rebuild(); } }),
    ] },
    { id: "list", dir: "col", grow: 1, gap: 6, pad: 12, scroll: { y: stage.scrollY("list") }, children: rows },
    tabBar({ id: "tabs", labels: ["经营", "采购", "战报"], active: tab, onPick: (i) => { tab = i; rebuild(); } }),
  ];
  if (showDialog) kids.push(dialog({ title: "确认", body: "要招这个新手司机吗？押金 ¥200。", buttons: [
    { id: "ok", text: "招", primary: true, onTap: () => { showDialog = false; rebuild(); } },
    { id: "no", text: "算了", onTap: () => { showDialog = false; rebuild(); } },
  ] }));
  if (toastText) kids.push(toast(toastText));
  return { dir: "col", w: "fill", h: "fill", style: { fill: COLOR.ink }, children: kids };
}
```

列表滚出去的部分要被顶部块和页签栏盖住（遮罩法），所以这两块要后画：给它们设 `z: 1`、顶部块加不透明底色 `style: { fill: COLOR.ink }`；`z` 在 Step 2 里加。

- [ ] **Step 2: 给 `drawTree` 加 `z`，并测试**

在 `layout.ts` 的 `UiNode` 加 `z?: number;`（绘制顺序，大的后画，缺省 0；不影响布局和命中，命中从后往前按同样顺序找）。在 `draw.ts` 里 `n.children?.forEach(walk)` 改成：

```ts
    const kids = n.children ? [...n.children].sort((a, b) => (a.z ?? 0) - (b.z ?? 0)) : [];
    kids.forEach(walk);
```

在 `layout.ts` 的 `hitTest` 里 `const kids = n.children ?? [];` 改成同样的排序（`[...(n.children ?? [])].sort(...)`），保持「后画的先命中」。追加测试到 `ui-scroll.test.ts`：

```ts
it("z 大的后画也先命中：顶部块盖住滚出去的列表项", () => {
  const top: UiNode = { id: "top", h: 50, z: 1, onTap: () => {} };
  const lst: UiNode = { id: "l", dir: "col", h: 150, scroll: { y: 0 }, children: [{ id: "a", h: 80, onTap: () => {} }] };
  const root: UiNode = { dir: "col", children: [lst, top] };
  layout(root, 0, 0, 100, 200, m);
  // 两者在布局里不重叠，这里只验证排序后命中仍然取 z 大的
  expect(hitTest(root, 5, 160)?.id).toBe("top");
});
```

Run: `npx vitest run --maxWorkers=4 tests/ui-scroll.test.ts`，Expected: PASS。做完后，在 Step 1 的 `widgetsScreen` 里给顶部块和页签栏加 `z: 1`、给顶部块加不透明底色。

- [ ] **Step 3: 把 `which === "widgets"` 接进 ui-lab 的循环**

在 `apps/web/src/lab/ui.ts` 末尾的 `loop` 前后：

```ts
const rebuild = () => stage.setRoot(which === "widgets" ? widgetsScreen() : root0());
```

把原来的 `stage.setRoot(...)` 三元表达式包进 `root0()`；`loop` 改为：

```ts
let last = performance.now();
const loop = () => {
  const now = performance.now();
  const dt = now - last;
  last = now;
  stage.tick(dt);
  if (which === "widgets" && cash.active) { cash.step(now); rebuild(); }
  stage.render();
  requestAnimationFrame(loop);
};
```

触摸事件把时间传进去：`stage.down(e.offsetX, e.offsetY, performance.now())`，`move`、`up` 同理。

- [ ] **Step 4: 看一眼**

Run（在仓库根）：`npm --prefix apps/web run dev -- --port 5173`，浏览器打开 `http://localhost:5173/ui-lab.html?screen=widgets`。
Expected：列表可以拖动、松手有惯性；点页签选中项变主色；拨杆到 0 时「−」变灰；「+」会让现金数字缓缓跳到新值；点「弹对话框」出现遮罩和居中面板，点遮罩不会点到下面的列表；点列表项底部冒出提示条，1.5 秒消失。

- [ ] **Step 5: 全量检查并提交**

Run: `npx tsc --noEmit && npx vitest run --maxWorkers=4`
Expected: 全 PASS。

```bash
git add apps/web/src apps/web/tests
git commit -m "ui: z order, widgets lab page"
```

---

## 自查

- **覆盖：** 总览里 M4-A 要的六个组件（列表、页签、拨杆、对话框、提示条、数字跳动）都有对应任务；「底部抽屉」设计稿里列了，但 M4 的界面（晨报卡、经营、采购、HUD、结算）都用整屏页或对话框，没有抽屉，按 YAGNI 不做，等哪个界面真的需要再加。
- **类型一致：** `UiNode.scroll`、`contentH`、`z` 都在 Task 1 / Task 5 里定义；`UiStage.scrollY(id)`、`tick(dtMs)`、`down/move/up(x, y, now?)` 在 Task 2 定义，Task 5 的用法一致；`TapTracker.move` 返回纵向增量在 Task 2 定义，`UiStage` 里是唯一使用者。
- **已知风险：** `HScroll` 的惯性阈值 `INERTIA_MIN_V = 0.0006`（单位每毫秒）对像素偏移偏小，列表会多滑一小段；真机上手感不对就在 `ListScroll` 里单独调，不改地图用的常量。

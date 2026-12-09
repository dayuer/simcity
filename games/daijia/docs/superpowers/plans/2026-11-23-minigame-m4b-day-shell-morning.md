# M4-B 白天骨架 + 晨报 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 小游戏登录后进入真正的白天界面：晨间卡、章节开场、复盘卡、BUFF 三选一一张张点完，命令同步到服务器存档；点完进入带底栏（经营 / 采购 / 战报）的空壳。

**Architecture:** 新增 `core/day/session.ts` 的 `DaySession`（存档 + 版本号 + 本地 wasm 乐观应用 + 串行 `/api/cmd` 队列），晨报视图模型 `morningView` 从 `day/morning.ts` 搬进 `core/`（网页版继续用）。`screens/morning.ts`、`screens/dayShell.ts` 用 `ui/` 组件把视图模型变成节点树。小游戏入口只负责接线（先加载 wasm、登录、建会话、渲染循环）。

**Tech Stack:** TypeScript，vitest（`apps/web` 下 `npx vitest run --maxWorkers=4 <文件>`），wasm 的 node 版胶水做集成测试，M4-A 的 `ui/`（`UiStage`、`scroll`、`overlay`、`z`、`widgets`、`NumberTween`）。

总览：`docs/superpowers/plans/2026-11-23-minigame-m4-overview.md`。前置：M4-A 已合并（PR #40）。

## 现状里要知道的事（已核实）

- 白天命令的做法（网页版 `main.ts` 的 `runCmd`）：先用 wasm 的 `apply_command_json(state, cmd)` **本地乐观应用**（返回 `{state}` 或 `{error}`），再 `DayCmdQueue.enqueue(cmd)` 串行发 `/api/cmd`；服务器返回的存档在 `onSync` 里覆盖本地，409 冲突在 `onConflict` 里覆盖。`DaySession` 照这个做法。
- `core/day/api.ts` 的 `postDayCommand` 直接用传入的 `fetchImpl`、**不带 Bearer**。小游戏没有 Cookie，所以要包一层带 token 的 fetch（Task 2）。
- `core/` 有纯度测试（`tests/core-purity.test.ts`）：不能出现 `document`、`window`、`fetch(`、`performance.now` 等；计时用 `getPlatform().now()`。`morningView` 搬进 core 前要确认它没碰这些（它是纯函数，只是和 `MorningDom` 在同一个文件里，后者用了 `ui/sheet` 的 DOM 辅助）。
- 小游戏入口 `apps/minigame/entry.ts` 现在先登录再加载 wasm，并且 M4-A 留了两个遗留点：触摸事件没传时间、没调 `stage.tick`（真机上列表没有惯性）。本计划 Task 6 一并处理。
- 生产存档在 `saves` 表（`version BIGINT`，每条命令成功后递增），验收时用它核对。
- 登录构建开关：`MINIGAME_LOGIN=1 npm run build`（`apps/minigame` 下）。**默认仍是关**（体验版 0.3.1 跳过登录）；M4-B 的验收用登录版，默认值要不要翻成「开」由你在发体验版时决定，不在本计划里改。

## 文件

- Create `apps/web/src/core/day/morningView.ts`（搬自 `day/morning.ts`）。
- Modify `apps/web/src/day/morning.ts`（只留 `MorningDom`，从 core 重新导出视图函数）。
- Create `apps/web/src/core/api/bearerFetch.ts`。
- Create `apps/web/src/core/day/session.ts`。
- Create `apps/web/src/screens/morning.ts`、`apps/web/src/screens/dayShell.ts`。
- Modify `apps/minigame/entry.ts`。
- Tests：`apps/web/tests/morning-core.test.ts`、`day-session.test.ts`、`bearer-fetch.test.ts`、`screens-morning.test.ts`、`screens-dayshell.test.ts`、`day-flow-wasm.test.ts`。

命令都在 `/Users/liyuqing/sproot/daijia-sim/apps/web` 下运行（`npx:unset:1: no such hash table element` 是 shell 噪音，忽略）。

---

### Task 1: 晨报视图模型搬进 core

**Files:**
- Create: `apps/web/src/core/day/morningView.ts`
- Modify: `apps/web/src/day/morning.ts`
- Test: `apps/web/tests/morning-core.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/morning-core.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { chapterMetrics, morningView } from "../src/core/day/morningView";
import { screenFor } from "../src/core/day/flow";
import type { State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = (): State => JSON.parse(wasm.new_state_json()) as State;

describe("core/day/morningView", () => {
  it("新档第一屏是章节开场，选项只有一个", () => {
    const st = fresh();
    expect(screenFor(st).k).toBe("chapterIntro");
    const v = morningView(st, tables, chapterMetrics(st.stat), st.prevM);
    expect(v.kind).toBe("chapterIntro");
    expect(v.options).toHaveLength(1);
    expect(v.title.length).toBeGreaterThan(0);
  });
  it("网页版仍从 day/morning 取到同一套函数", async () => {
    const web = await import("../src/day/morning");
    expect(web.morningView).toBe(morningView);
    expect(web.chapterMetrics).toBe(chapterMetrics);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/morning-core.test.ts`
Expected: FAIL（`../src/core/day/morningView` 不存在）

- [ ] **Step 3: 实现**

把 `apps/web/src/day/morning.ts` 里下面这些**原样搬**到新文件 `apps/web/src/core/day/morningView.ts`：`chapterMetrics`、`interface CardView`、`cardCtx`、`poolCardView`、`morningView`、`fmt`。新文件头部的 import 改成相对 core 的路径：

```ts
// 早晨卡片的视图模型（纯函数，网页版和小游戏共用）。画面由各自的界面层负责。
import type { MorningCard, State } from "../api/gen";
import { CARD_TEXT, OPENING_TEXT, metricFmt, milestoneAt, type CardCtx, type Tables } from "./tables";
```

函数体一个字不改。`apps/web/src/day/morning.ts` 删掉搬走的部分，开头改成：

```ts
import { chapterMetrics, morningView, type CardView } from "../core/day/morningView";
import { el } from "../ui/sheet";
export { chapterMetrics, morningView };
export type { CardView };
```

`MorningDom` 类保持不变（它用到 `CardView`，从上面的 import 来）。

- [ ] **Step 4: 跑测试确认通过，且网页版没被破坏**

Run: `npx vitest run --maxWorkers=4 tests/morning-core.test.ts tests/day.test.ts tests/share.test.ts tests/core-purity.test.ts && npx tsc --noEmit`
Expected: 全 PASS，tsc 无输出。纯度测试通过说明搬进 core 的代码没碰浏览器全局。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/core/day/morningView.ts apps/web/src/day/morning.ts apps/web/tests/morning-core.test.ts
git commit -m "core: move morning card view model out of day/morning"
```

---

### Task 2: 带 token 的 fetch + DaySession

**Files:**
- Create: `apps/web/src/core/api/bearerFetch.ts`
- Create: `apps/web/src/core/day/session.ts`
- Test: `apps/web/tests/bearer-fetch.test.ts`、`apps/web/tests/day-session.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/bearer-fetch.test.ts
import { describe, expect, it } from "vitest";
import { bearerFetch } from "../src/core/api/bearerFetch";

describe("bearerFetch", () => {
  it("有 token 就带 Authorization 并保留原有头；没有就原样透传", async () => {
    const seen: (RequestInit | undefined)[] = [];
    const inner = async (_u: string, init?: RequestInit) => {
      seen.push(init);
      return new Response("{}");
    };
    let token: string | null = null;
    const f = bearerFetch(inner, () => token);
    await f("/api/cmd", { method: "POST", headers: { "Content-Type": "application/json" } });
    expect((seen[0]!.headers as Record<string, string>).authorization).toBeUndefined();
    token = "T1";
    await f("/api/cmd", { method: "POST", headers: { "Content-Type": "application/json" } });
    const h = seen[1]!.headers as Record<string, string>;
    expect(h.authorization).toBe("Bearer T1");
    expect(h["Content-Type"]).toBe("application/json");
    expect(seen[1]!.method).toBe("POST");
  });
});
```

```ts
// apps/web/tests/day-session.test.ts
import { describe, expect, it } from "vitest";
import { DaySession, type DaySim } from "../src/core/day/session";
import type { DayCmdResult } from "../src/core/day/api";
import type { Command, State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";

// 假 sim：每条命令把 state.day 加 1；"bad" 命令返回错误。
const sim: DaySim = {
  apply_command_json: (state, cmd) => {
    const c = JSON.parse(cmd) as { type: string };
    if (c.type === "bad") return JSON.stringify({ error: "不行" });
    const s = JSON.parse(state) as { day: number };
    return JSON.stringify({ state: { ...s, day: s.day + 1 } });
  },
};
const st = (day: number) => ({ day, morningQ: [], chDone: false, won: false, buffOffer: null, chSeen: 1, ch: 0 }) as unknown as State;
const tables = {} as Tables;

function mk(send: (cmd: Command, v: number) => Promise<DayCmdResult>) {
  return new DaySession({ state: st(1), version: 5, tables, sim, send });
}

describe("DaySession", () => {
  it("本地先生效，同步成功后版本号前进，服务器存档覆盖本地", async () => {
    const s = mk(async (_c, v) => ({ ok: true, version: v + 1, state: st(100) }));
    expect(s.apply({ type: "ackChapter" })).toEqual({ ok: true });
    expect(s.state.day).toBe(2); // 乐观结果
    expect(s.busy).toBe(true);
    await s.flush();
    expect(s.busy).toBe(false);
    expect(s.version).toBe(6);
    expect(s.state.day).toBe(100); // 服务器的
  });
  it("sim 拒绝的命令不入队、不改本地", () => {
    let sent = 0;
    const s = mk(async (_c, v) => (sent++, { ok: true, version: v + 1, state: st(1) }));
    expect(s.apply({ type: "bad" } as unknown as Command)).toEqual({ ok: false, error: "不行" });
    expect(s.state.day).toBe(1);
    expect(sent).toBe(0);
  });
  it("连发两条：中间那次同步不覆盖更新的本地状态，只有最后一次才采纳服务器存档", async () => {
    const s = mk(async (_c, v) => ({ ok: true, version: v + 1, state: st(50 + v) }));
    s.apply({ type: "ackChapter" });
    s.apply({ type: "pickCard", choice: 0 });
    expect(s.state.day).toBe(3);
    await s.flush();
    expect(s.version).toBe(7);
    expect(s.state.day).toBe(56); // 第二次同步的 50 + 6
  });
  it("409 冲突：用服务器存档覆盖，并留下提示", async () => {
    const s = mk(async (_c, v) => ({ ok: false, conflict: true, version: v + 3, state: st(77), error: "version_conflict" }));
    s.apply({ type: "ackChapter" });
    await s.flush();
    expect(s.state.day).toBe(77);
    expect(s.version).toBe(8);
    expect(s.lastError).toBe("存档已与服务器同步");
  });
  it("网络错误：本地保持乐观结果，lastError 记下原因；订阅者每次变化都收到通知", async () => {
    const s = mk(async () => ({ ok: false, conflict: false, error: "断网" }));
    let n = 0;
    const off = s.onChange(() => (n += 1));
    s.apply({ type: "ackChapter" });
    await s.flush();
    expect(s.state.day).toBe(2);
    expect(s.lastError).toBe("断网");
    expect(n).toBeGreaterThanOrEqual(2);
    off();
    const before = n;
    s.apply({ type: "ackChapter" });
    expect(n).toBe(before);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/bearer-fetch.test.ts tests/day-session.test.ts`
Expected: FAIL（两个模块都不存在）

- [ ] **Step 3: 实现**

```ts
// apps/web/src/core/api/bearerFetch.ts
// 给 fetch 包一层：有会话 token 就带 Authorization: Bearer。小游戏没有 Cookie，白天命令靠它认人。

export type FetchFn = (url: string, init?: RequestInit) => Promise<Response>;

export function bearerFetch(inner: FetchFn, getToken: () => string | null): FetchFn {
  return (url, init) => {
    const token = getToken();
    if (!token) return inner(url, init);
    const headers = { ...((init?.headers as Record<string, string> | undefined) ?? {}), authorization: `Bearer ${token}` };
    return inner(url, { ...init, headers });
  };
}
```

```ts
// apps/web/src/core/day/session.ts
// 白天会话：存档 + 版本号 + 本地 wasm 乐观应用 + 串行 /api/cmd 队列。
// 做法和网页版 main.ts 的 runCmd 一致：先本地算（立刻有反馈），再排队发服务器，服务器的存档为准。

import type { Command, State } from "../api/gen";
import { DayCmdQueue, postDayCommand, type DayCmdSender } from "./api";
import { screenFor, type DayScreen } from "./flow";
import type { Tables } from "./tables";
import type { FetchFn } from "../api/bearerFetch";

export interface DaySim {
  apply_command_json(state: string, cmd: string): string;
}

export type ApplyResult = { ok: true } | { ok: false; error: string };

export interface DaySessionOpts {
  state: State;
  version: number;
  tables: Tables;
  sim: DaySim;
  /** 发命令的实现；缺省走 postDayCommand（用 fetchImpl）。测试里直接给假的。 */
  send?: DayCmdSender;
  fetchImpl?: FetchFn;
}

export class DaySession {
  state: State;
  version: number;
  readonly tables: Tables;
  /** 最近一次同步问题（断网、冲突）；下一条命令成功入队时清掉。 */
  lastError: string | null = null;
  private pending = 0;
  private readonly sim: DaySim;
  private readonly queue: DayCmdQueue;
  private readonly listeners = new Set<() => void>();

  constructor(o: DaySessionOpts) {
    this.state = o.state;
    this.version = o.version;
    this.tables = o.tables;
    this.sim = o.sim;
    const send: DayCmdSender = o.send ?? ((cmd, baseVersion) => postDayCommand({ cmd, baseVersion, fetchImpl: o.fetchImpl as typeof fetch | undefined }));
    this.queue = new DayCmdQueue({
      version: o.version,
      send,
      // pending 还包含正在回调的这一条：只有它是最后一条时才采纳服务器存档，否则会把更新的本地状态盖回旧的
      onSync: (v, s) => {
        this.version = v;
        if (this.pending <= 1) this.state = s;
        this.emit();
      },
      onConflict: (v, s) => {
        this.version = v;
        this.state = s;
        this.lastError = "存档已与服务器同步";
        this.emit();
      },
      onError: (e) => {
        this.lastError = e;
        this.emit();
      },
    });
  }

  /** 现在该显示哪一屏（复盘 / BUFF / 章节开场 / 晨间卡 / 经营页）。 */
  get screen(): DayScreen {
    return screenFor(this.state);
  }

  /** 还有命令在路上。 */
  get busy(): boolean {
    return this.pending > 0;
  }

  onChange(f: () => void): () => void {
    this.listeners.add(f);
    return () => void this.listeners.delete(f);
  }

  /** 应用一条命令。sim 拒绝（钱不够等）返回错误，不改本地、不入队。 */
  apply(cmd: Command): ApplyResult {
    const out = JSON.parse(this.sim.apply_command_json(JSON.stringify(this.state), JSON.stringify(cmd))) as { state?: State; error?: string };
    if (out.error || !out.state) return { ok: false, error: String(out.error ?? "命令失败") };
    this.state = out.state;
    this.lastError = null;
    this.pending += 1;
    void this.queue.enqueue(cmd).finally(() => {
      this.pending -= 1;
      this.emit();
    });
    this.emit();
    return { ok: true };
  }

  /** 等所有排队的命令发完（测试和切到夜晚前用）。 */
  flush(): Promise<void> {
    return this.queue.flush();
  }

  private emit(): void {
    this.listeners.forEach((f) => f());
  }
}
```

注意两点：`postDayCommand` 的 `fetchImpl` 参数类型是 `typeof fetch`，所以上面做了一次类型收窄；`onSync` 里读 `this.pending` 依赖「`finally` 在队列回调之后才减」，测试「连发两条」覆盖了它。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/bearer-fetch.test.ts tests/day-session.test.ts tests/core-purity.test.ts && npx tsc --noEmit`
Expected: PASS。`day-session` 里「错误后订阅者通知」的断言 `n >= 2` 取决于 `apply` 的一次 emit 加队列回调的一次 emit，如果因为 `finally` 的那次 emit 在 `flush()` 之前还没跑而数量不够，把断言改成 `await Promise.resolve()` 之后再读，并在汇报里说明。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/core apps/web/tests/bearer-fetch.test.ts apps/web/tests/day-session.test.ts
git commit -m "core: bearer fetch and DaySession (optimistic local apply + serial cmd queue)"
```

---

### Task 3: 晨报画布界面

**Files:**
- Create: `apps/web/src/screens/morning.ts`
- Test: `apps/web/tests/screens-morning.test.ts`

页面结构：顶部留出 `top`（刘海 / 胶囊）；中间是可滚动的内容（副标题、标题、正文、指标行、目标 / 复盘 / 运营说明框）；底部固定操作区（选项按钮；BUFF 时是三张卡，放在滚动区里）。底部操作区 `z:1` 且不透明，滚出去的内容被它盖住（M4-A 的遮罩法）。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/screens-morning.test.ts
import { describe, expect, it } from "vitest";
import { morningScreen } from "../src/screens/morning";
import type { CardView } from "../src/core/day/morningView";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const W = 375;
const H = 667;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const base: CardView = { kind: "card", sub: "早上 10:00 · 经营决策", title: "开张了", text: "老板，今天开业。", options: ["好", "算了"], buffs: null, metrics: null, goalBox: null, lesson: null, opBox: null };

function build(v: CardView, picks: { pick: number[]; buff: number[] }) {
  const root = morningScreen(v, { top: 40, scrollY: 0, onPick: (i) => picks.pick.push(i), onBuff: (i) => picks.buff.push(i) });
  layout(root, 0, 0, W, H, m);
  return root;
}
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};

describe("morningScreen", () => {
  it("晨间卡：标题、正文、两个选项，点第二个回调 1；选项在屏幕内", () => {
    const picks = { pick: [] as number[], buff: [] as number[] };
    const root = build(base, picks);
    expect(texts(root)).toEqual(expect.arrayContaining(["开张了", "老板，今天开业。", "好", "算了"]));
    const b = find(root, "opt-1")!;
    expect(b.y! + b.rh! <= H && b.x! >= 0 && b.x! + b.rw! <= W).toBe(true);
    tap(root, "opt-1");
    expect(picks.pick).toEqual([1]);
  });
  it("第一个选项是主色按钮，其余是次色", () => {
    const root = build(base, { pick: [], buff: [] });
    expect(find(root, "opt-0")!.style?.look).toBe("primary");
    expect(find(root, "opt-1")!.style?.look).toBe("secondary");
  });
  it("复盘：指标行显示名称、数值和上一章对比，选项在底部", () => {
    const v: CardView = { ...base, kind: "review", title: "阶段复盘", text: "", options: ["领奖励，晋升下一阶段"], metrics: [{ key: "keep", n: "留存", v: "62%", d: "回头客比例", prev: "55%" }], lesson: "留住人比拉新人便宜。" };
    const root = build(v, { pick: [], buff: [] });
    const all = texts(root).join("|");
    expect(all).toContain("留存");
    expect(all).toContain("62%");
    expect(all).toContain("55%");
    expect(all).toContain("留住人比拉新人便宜。");
  });
  it("BUFF 三选一：三张卡，点第三张回调 2，显示已有层数", () => {
    const picks = { pick: [] as number[], buff: [] as number[] };
    const v: CardView = { ...base, kind: "buff", title: "选一样看家本事", text: "永久生效。", options: null, buffs: [{ k: "a", n: "甲", d: "加单", layers: 0 }, { k: "b", n: "乙", d: "省钱", layers: 2 }, { k: "c", n: "丙", d: "抗投诉", layers: 1 }] };
    const root = build(v, picks);
    expect(find(root, "buff-0")).toBeDefined();
    expect(texts(root)).toEqual(expect.arrayContaining(["已有 2 层", "新"]));
    tap(root, "buff-2");
    expect(picks.buff).toEqual([2]);
  });
  it("内容很长时可滚动，选项按钮始终在屏幕内", () => {
    const v: CardView = { ...base, text: "很长的一段话。".repeat(200) };
    const root = build(v, { pick: [], buff: [] });
    const sc = find(root, "morning-scroll")!;
    expect(sc.scroll).toBeDefined();
    expect(sc.contentH!).toBeGreaterThan(sc.rh!);
    const b = find(root, "opt-0")!;
    expect(b.y! + b.rh!).toBeLessThanOrEqual(H);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/screens-morning.test.ts`
Expected: FAIL（`../src/screens/morning` 不存在）

- [ ] **Step 3: 实现**

```ts
// apps/web/src/screens/morning.ts
// 晨报的画布界面：把 morningView 给出的 CardView 排成一页。顶部让出 top 像素，中间可滚动，底部固定操作区。

import type { CardView } from "../core/day/morningView";
import { COLOR, FONT } from "../ui/theme";
import { button } from "../ui/widgets";
import type { UiNode } from "../ui/layout";

export interface MorningOpts {
  /** 刘海 / 胶囊按钮下沿。 */
  top: number;
  /** 滚动容器当前偏移（舞台保存，重建树时带回）。 */
  scrollY: number;
  onPick: (i: number) => void;
  onBuff: (i: number) => void;
}

const fc = (title: string, body: string, hol: boolean): UiNode => ({
  dir: "col",
  gap: 4,
  pad: 12,
  style: { look: "panel", fill: hol ? "#243056" : COLOR.panelHud },
  children: [
    { text: title, style: { color: COLOR.amber, size: 15, font: FONT.disp } },
    { text: body, style: { color: COLOR.text, size: 14 } },
  ],
});

export function morningScreen(v: CardView, o: MorningOpts): UiNode {
  const body: UiNode[] = [
    { text: v.sub, maxLines: 3, style: { color: COLOR.dim, size: 13 } },
    { text: v.title, maxLines: 3, style: { color: COLOR.amber, size: 24, font: FONT.disp } },
  ];
  if (v.text) body.push({ text: v.text, style: { color: COLOR.text, size: 15 } });
  if (v.metrics) {
    v.metrics.forEach((m, i) =>
      body.push({
        id: `metric-${i}`,
        dir: "col",
        gap: 2,
        pad: 10,
        style: { fill: COLOR.panel2 },
        children: [
          {
            dir: "row",
            children: [
              { text: m.n, grow: 1, style: { color: COLOR.text, size: 15, font: FONT.disp } },
              { text: m.v, style: { color: COLOR.green, size: 14, font: FONT.num, textAlign: "right" } },
            ],
          },
          { text: m.d + (m.prev ? ` 上一章是 ${m.prev}。` : ""), style: { color: COLOR.dim, size: 12 } },
        ],
      }),
    );
  }
  if (v.goalBox) body.push(fc("这一章的目标", v.goalBox, true));
  if (v.lesson) body.push(fc("这一章教的事", v.lesson, true));
  if (v.opBox) body.push(fc(v.opBox.n, v.opBox.d, false));
  if (v.buffs) {
    v.buffs.forEach((b, i) =>
      body.push({
        id: `buff-${i}`,
        dir: "col",
        gap: 4,
        pad: 14,
        onTap: () => o.onBuff(i),
        style: { look: "secondary" },
        children: [
          { text: b.n, style: { color: COLOR.amber, size: 18, font: FONT.disp } },
          { text: b.d, style: { color: COLOR.text, size: 14 } },
          { text: b.layers ? `已有 ${b.layers} 层` : "新", style: { color: COLOR.teal, size: 12 } },
        ],
      }),
    );
  }

  const bottom: UiNode[] = [];
  if (v.options) {
    v.options.forEach((label, i) => bottom.push(button({ id: `opt-${i}`, text: label, primary: i === 0, onTap: () => o.onPick(i) })));
  }
  if (v.opBox && v.options) bottom.push({ text: "以后可以在经营页的“运营手段”里随时开关。", maxLines: 2, style: { color: COLOR.dim, size: 12 } });

  return {
    id: "morning",
    dir: "col",
    w: "fill",
    h: "fill",
    style: { fill: COLOR.ink },
    children: [
      { h: o.top },
      {
        id: "morning-scroll",
        dir: "col",
        grow: 1,
        gap: 10,
        pad: 16,
        scroll: { y: o.scrollY },
        children: body,
      },
      {
        id: "morning-actions",
        dir: "col",
        gap: 8,
        pad: 12,
        z: 1,
        style: { fill: COLOR.ink },
        children: bottom,
      },
    ],
  };
}
```

注意：`opt-*` 按钮要在 `z:1` 的操作区里才不会被滚动内容盖住；滚动容器 id 固定为 `morning-scroll`，所以从一张卡切到下一张卡时偏移会被保留——调用方（Task 5）在换卡时给 `scrollY` 传 0 并让舞台复位（见 Task 5 的 `resetScroll`）。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/screens-morning.test.ts && npx tsc --noEmit`
Expected: PASS。若 `build()` 里「选项在屏幕内」或「很长内容时按钮仍在屏内」不成立，说明 `grow:1` 的滚动容器没有把空间让给底部操作区（M4-A 已修过同类问题，滚动容器自然高度为 0），先检查 `layout.ts` 的 `natural()` 是否还带这个修复，再查本文件的结构。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/screens/morning.ts apps/web/tests/screens-morning.test.ts
git commit -m "screens: morning cards on canvas UI"
```

---

### Task 4: 白天外壳（顶栏、页签、空壳页）

**Files:**
- Create: `apps/web/src/screens/dayShell.ts`
- Modify: `apps/web/src/ui/stage.ts`（加 `resetScroll(id)`）
- Test: `apps/web/tests/screens-dayshell.test.ts`

`dayRoot(session, ui, act)` 是白天唯一的入口：`session.screen.k` 不是 `manage` 时返回晨报页，否则返回「顶栏 + 当前页签内容 + 底部页签栏」；有提示（`ui.toast` 或 `session.lastError`）时在最后追加 `toast` overlay。

- [ ] **Step 1: 写失败的测试**

```ts
// apps/web/tests/screens-dayshell.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { dayRoot, type DayUi } from "../src/screens/dayShell";
import { DaySession } from "../src/core/day/session";
import type { State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
const texts = (n: UiNode, out: string[] = []): string[] => {
  if (n.text) out.push(n.text);
  n.children?.forEach((c) => texts(c, out));
  return out;
};
const session = (state: State) => new DaySession({ state, version: 1, tables, sim, send: async (_c, v) => ({ ok: true, version: v + 1, state }) });
const ui = (over: Partial<DayUi> = {}): DayUi => ({ tab: 0, top: 40, cash: 0, toast: null, scrollY: () => 0, ...over });
const noop = { onPick() {}, onBuff() {}, onTab() {}, onNight() {} };

/** 把新档推进到经营页：开场 → 晨间卡（选第一项）直到 manage。 */
function toManage(): State {
  let st = JSON.parse(wasm.new_state_json()) as State;
  for (let i = 0; i < 20; i++) {
    const s = session(st).screen.k;
    if (s === "manage") return st;
    const cmd = s === "chapterIntro" ? { type: "ackChapter" } : s === "card" ? { type: "pickCard", choice: 0 } : s === "buff" ? { type: "pickBuff", i: 0 } : { type: "reviewAck" };
    st = JSON.parse(wasm.apply_command_json(JSON.stringify(st), JSON.stringify(cmd))).state;
  }
  throw new Error("没推进到经营页");
}

describe("dayRoot", () => {
  it("新档（章节开场）显示晨报页，没有页签栏", () => {
    const root = dayRoot(session(JSON.parse(wasm.new_state_json())), ui(), noop);
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "morning")).toBeDefined();
    expect(find(root, "tabs")).toBeUndefined();
  });
  it("经营页：顶栏有公司名和现金，页签栏三项，点页签回调下标", () => {
    const picked: number[] = [];
    const root = dayRoot(session(toManage()), ui({ cash: 12345, company: "夜猫代驾" }), { ...noop, onTab: (i) => picked.push(i) });
    layout(root, 0, 0, 375, 667, m);
    const t = texts(root).join("|");
    expect(t).toContain("夜猫代驾");
    expect(t).toContain("12,345");
    for (const label of ["经营", "采购", "战报"]) expect(t).toContain(label);
    const tab = find(root, "tabs-1")!;
    hitTest(root, tab.x! + 3, tab.y! + 3)?.onTap?.();
    expect(picked).toEqual([1]);
  });
  it("经营页有调试入口，点它回调 onNight", () => {
    let go = 0;
    const root = dayRoot(session(toManage()), ui(), { ...noop, onNight: () => (go += 1) });
    layout(root, 0, 0, 375, 667, m);
    const b = find(root, "to-night")!;
    hitTest(root, b.x! + 3, b.y! + 3)?.onTap?.();
    expect(go).toBe(1);
  });
  it("提示：ui.toast 或会话的 lastError 都会出现，且不挡点击", () => {
    const s = session(toManage());
    const root = dayRoot(s, ui({ toast: "钱不够" }), noop);
    layout(root, 0, 0, 375, 667, m);
    expect(find(root, "toast")).toBeDefined();
    expect(texts(root)).toContain("钱不够");
    s.lastError = "断网";
    const root2 = dayRoot(s, ui(), noop);
    layout(root2, 0, 0, 375, 667, m);
    expect(texts(root2)).toContain("断网");
  });
});
```

另在 `tests/ui-scroll.test.ts` 末尾追加（`resetScroll`）：

```ts
describe("UiStage.resetScroll", () => {
  it("把某个滚动容器复位到顶部，下次重建树用 0", () => {
    const stage = mkStage();
    stage.setRoot(tree(stage));
    stage.down(50, 80, 0);
    stage.move(50, 40, 16);
    stage.up(50, 40, 20);
    expect(stage.scrollY("list")).toBeGreaterThan(0);
    stage.resetScroll("list");
    expect(stage.scrollY("list")).toBe(0);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run --maxWorkers=4 tests/screens-dayshell.test.ts tests/ui-scroll.test.ts`
Expected: FAIL（`dayShell` 不存在、`resetScroll` 不存在）

- [ ] **Step 3: 实现**

`apps/web/src/ui/stage.ts` 里加：

```ts
  /** 把某个滚动容器复位到顶部（换页时用）。 */
  resetScroll(id: string): void {
    this.scrolls.delete(id);
  }
```

```ts
// apps/web/src/screens/dayShell.ts
// 白天界面的根：晨报页（复盘 / BUFF / 章节开场 / 晨间卡）或「顶栏 + 页签内容 + 页签栏」；有提示时叠一条提示条。

import { chapterMetrics, morningView } from "../core/day/morningView";
import type { DaySession } from "../core/day/session";
import { COLOR, FONT } from "../ui/theme";
import { button, tabBar, toast } from "../ui/widgets";
import type { UiNode } from "../ui/layout";
import { morningScreen } from "./morning";

export interface DayUi {
  tab: number;
  /** 刘海 / 胶囊按钮下沿。 */
  top: number;
  /** 顶栏显示的现金（NumberTween 的当前值，不是存档值，这样数字能跳动）。 */
  cash: number;
  company?: string | null;
  toast: string | null;
  scrollY: (id: string) => number;
}

export interface DayActions {
  onPick: (i: number) => void;
  onBuff: (i: number) => void;
  onTab: (i: number) => void;
  /** 调试入口：进夜晚地图（M4-D 由「开工」取代）。 */
  onNight: () => void;
}

export const TAB_LABELS = ["经营", "采购", "战报"];
const PLACEHOLDER = ["经营页（M4-C）", "采购页（M4-C）", "战报页（后续）"];

export const fmtYuan = (n: number) => "¥" + Math.round(n).toLocaleString("en-US");

export function dayRoot(session: DaySession, ui: DayUi, act: DayActions): UiNode {
  const st = session.state;
  const message = ui.toast ?? session.lastError;
  const overlay = message ? [toast(message)] : [];

  if (session.screen.k !== "manage") {
    const v = morningView(st, session.tables, chapterMetrics(st.stat), st.prevM);
    const page = morningScreen(v, { top: ui.top, scrollY: ui.scrollY("morning-scroll"), onPick: act.onPick, onBuff: act.onBuff });
    return { ...page, children: [...(page.children ?? []), ...overlay] };
  }

  const body: UiNode[] = [{ text: PLACEHOLDER[ui.tab] ?? "", style: { color: COLOR.dim, size: 14 } }];
  if (ui.tab === 0) body.push(button({ id: "to-night", text: "看夜晚地图（调试）", onTap: act.onNight }));

  return {
    id: "day",
    dir: "col",
    w: "fill",
    h: "fill",
    style: { fill: COLOR.ink },
    children: [
      { h: ui.top },
      {
        id: "topbar",
        dir: "row",
        h: 52,
        pad: 12,
        align: "center",
        gap: 8,
        z: 1,
        style: { fill: COLOR.ink },
        children: [
          { text: ui.company || "未命名公司", grow: 1, maxLines: 1, style: { color: COLOR.amber, size: 20, font: FONT.disp } },
          { text: `第 ${st.day} 天`, style: { color: COLOR.dim, size: 13 } },
          { text: fmtYuan(ui.cash), style: { color: COLOR.green, size: 14, font: FONT.num } },
        ],
      },
      { id: "page-scroll", dir: "col", grow: 1, gap: 10, pad: 16, scroll: { y: ui.scrollY("page-scroll") }, children: body },
      { ...tabBar({ id: "tabs", labels: TAB_LABELS, active: ui.tab, onPick: act.onTab }), z: 1, style: { fill: COLOR.ink } },
      ...overlay,
    ],
  };
}
```

两点说明：晨报页的现金不显示（晨报没有顶栏），所以 `ui.cash` 只在经营壳里用；`fmtYuan` 用 `toLocaleString("en-US")`，小游戏的 JS 运行时（iOS JavaScriptCore）支持。

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run --maxWorkers=4 tests/screens-dayshell.test.ts tests/ui-scroll.test.ts && npx tsc --noEmit`
Expected: PASS。`toManage()` 里 `session(st).screen.k` 每次新建会话只为读 `screen`，没有副作用。

- [ ] **Step 5: 提交**

```bash
git add apps/web/src/screens/dayShell.ts apps/web/src/ui/stage.ts apps/web/tests/screens-dayshell.test.ts apps/web/tests/ui-scroll.test.ts
git commit -m "screens: day shell with top bar, tabs, placeholders; stage.resetScroll"
```

---

### Task 5: 用真 wasm 走一遍白天流程（集成测试）

**Files:**
- Test: `apps/web/tests/day-flow-wasm.test.ts`

这一份证明整条链路在一起是对的：真规则引擎、`DaySession`、晨报界面、点按钮，一路推进到经营页，并且本地存档和「服务器」存档一致。

- [ ] **Step 1: 写测试（它应当一开始就通过——前面四个任务都做完了；若失败，说明前面某处和真引擎对不上，先修那里）**

```ts
// apps/web/tests/day-flow-wasm.test.ts
import { describe, expect, it } from "vitest";
import * as wasm from "../src/wasm/node/sim.js";
import { DaySession } from "../src/core/day/session";
import { dayRoot, type DayUi } from "../src/screens/dayShell";
import type { Command, State } from "../src/core/api/gen";
import type { Tables } from "../src/core/day/tables";
import { hitTest, layout, type Measure, type UiNode } from "../src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const tables = JSON.parse(wasm.tables_json()) as Tables;
const sim = { apply_command_json: wasm.apply_command_json };

describe("白天流程：真 wasm + DaySession + 画布界面", () => {
  it("新档一路点按钮到经营页；每一屏都有可点的按钮；本地与服务器存档一致、版本号逐条递增", async () => {
    const initial = JSON.parse(wasm.new_state_json()) as State;
    // 假服务器：用同一个 wasm 重放命令
    let serverState = initial;
    const sent: Command[] = [];
    const session = new DaySession({
      state: initial,
      version: 1,
      tables,
      sim,
      send: async (cmd, v) => {
        sent.push(cmd);
        const out = JSON.parse(wasm.apply_command_json(JSON.stringify(serverState), JSON.stringify(cmd))) as { state?: State; error?: string };
        if (!out.state) return { ok: false, conflict: false, error: out.error ?? "x" };
        serverState = out.state;
        return { ok: true, version: v + 1, state: serverState };
      },
    });
    const ui: DayUi = { tab: 0, top: 40, cash: 0, toast: null, scrollY: () => 0 };
    const kinds: string[] = [];

    for (let step = 0; step < 30 && session.screen.k !== "manage"; step++) {
      kinds.push(session.screen.k);
      const root = dayRoot(session, ui, { onPick: (i) => session.apply(pickCmd(session.screen.k, i)), onBuff: (i) => session.apply({ type: "pickBuff", i }), onTab() {}, onNight() {} });
      layout(root, 0, 0, 375, 667, m);
      // 这一屏必须有可点的主按钮：晨报/复盘/开场是 opt-0，BUFF 是 buff-0
      const target = find(root, "opt-0") ?? find(root, "buff-0");
      expect(target, `第 ${step} 屏（${session.screen.k}）没有可点的按钮`).toBeDefined();
      expect(target!.y! + target!.rh!).toBeLessThanOrEqual(667);
      const hit = hitTest(root, target!.x! + 4, target!.y! + 4);
      expect(hit?.onTap, "按钮点不到").toBeDefined();
      hit!.onTap!();
      await session.flush();
    }

    expect(session.screen.k).toBe("manage");
    expect(kinds[0]).toBe("chapterIntro");
    expect(sent.length).toBe(kinds.length);
    expect(session.version).toBe(1 + sent.length);
    expect(session.state).toEqual(serverState);

    // 经营壳能画出来
    const shell = dayRoot(session, ui, { onPick() {}, onBuff() {}, onTab() {}, onNight() {} });
    layout(shell, 0, 0, 375, 667, m);
    expect(find(shell, "tabs")).toBeDefined();
  });
});

function pickCmd(kind: string, i: number): Command {
  if (kind === "chapterIntro") return { type: "ackChapter" };
  if (kind === "review" || kind === "victory") return { type: "reviewAck" };
  return { type: "pickCard", choice: i };
}
function find(n: UiNode, id: string): UiNode | undefined {
  return n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);
}
```

- [ ] **Step 2: 跑**

Run: `npx vitest run --maxWorkers=4 tests/day-flow-wasm.test.ts`
Expected: PASS。若某一屏没有可点按钮或 `session.state` 与 `serverState` 不等，不要改测试去迁就，去查是哪一层的问题（晨报页 id、`DaySession` 的采纳规则、`morningView` 的某种卡片没有选项）。

- [ ] **Step 3: 全量检查并提交**

Run: `npx tsc --noEmit && npx vitest run --maxWorkers=4`
Expected: 全 PASS。

```bash
git add apps/web/tests/day-flow-wasm.test.ts
git commit -m "test: day flow end-to-end on real wasm"
```

---

### Task 6: 小游戏入口接线

**Files:**
- Modify: `apps/minigame/entry.ts`

入口里没有单元测试可写（依赖 `wx` 全局），验证靠 Task 7 的开发者工具实测；这里要保证类型检查和构建通过。

- [ ] **Step 1: wasm 提前到登录之前加载**

`main()` 里现在是：先 `gfx`、`loginAndDay`，再「加载中」文字、`loadSim()`。改成：先画「加载中」、`loadSim()`（约 60ms），再 `loginAndDay(..., sim)`。把原来 `const tw = Date.now(); const sim = await loadSim(); startup.wasmMs = ...` 那几行上移到 `if (__LOGIN__) await loginAndDay(...)` 之前，`loginAndDay` 增加一个 `sim: WasmSim` 参数。后面夜晚地图用的 `sim` 就是同一个，不再二次加载。

- [ ] **Step 2: `runUi` 补触摸时间和 `tick`（M4-A 遗留）**

`runUi()` 里的触摸回调改成传 `platform.now()`，渲染循环按 dt 调 `stage.tick`：

```ts
  wx.onTouchStart((e) => active && e.touches[0] && stage.down(e.touches[0].clientX, e.touches[0].clientY, platform.now()));
  wx.onTouchMove((e) => active && e.touches[0] && stage.move(e.touches[0].clientX, e.touches[0].clientY, platform.now()));
  wx.onTouchEnd((e) => active && e.changedTouches[0] && stage.up(e.changedTouches[0].clientX, e.changedTouches[0].clientY, platform.now()));
  wx.onTouchCancel(() => active && stage.cancel());
  let last = platform.now();
  const loop = () => {
    if (!active) return;
    const now = platform.now();
    stage.tick(Math.min(100, now - last));
    last = now;
    frameHook?.(now);
    stage.render();
    platform.requestFrame(loop);
  };
```

`runUi` 的返回值加一个 `onFrame(f: (now:number)=>void)` 设置 `frameHook`，给数字跳动用。

- [ ] **Step 2b: 登录后建白天会话并渲染**

把 `loginAndDay` 里登录成功后的部分（原来的 `blankDayScreen`）换成下面的流程：

```ts
import { bearerFetch } from "../web/src/core/api/bearerFetch";
import { DaySession } from "../web/src/core/day/session";
import { dayRoot, type DayUi } from "../web/src/screens/dayShell";
import { NumberTween } from "../web/src/ui/tween";
import type { Tables } from "../web/src/core/day/tables";
import type { Command } from "../web/src/core/api/gen";

// ...在登录成功分支里：
const tables = JSON.parse(sim.tables_json()) as Tables;
const session = new DaySession({
  state: me.state,
  version: me.version,
  tables,
  sim,
  fetchImpl: bearerFetch(platform.fetch.bind(platform), tokens.get),
});
const cash = new NumberTween(me.state.cash);
let tab = 0;
let toastText: string | null = null;
let toastTimer: ReturnType<typeof setTimeout> | null = null;
const showToast = (t: string) => {
  toastText = t;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ((toastText = null), render()), 1800);
  render();
};
let lastScreen = "";
const render = () => {
  const key = session.screen.k + ":" + session.state.day + ":" + session.state.morningQ.length;
  if (key !== lastScreen) {
    lastScreen = key;
    ui.stage.resetScroll("morning-scroll");
    ui.stage.resetScroll("page-scroll");
  }
  cash.to(session.state.cash, platform.now());
  const dui: DayUi = { tab, top, cash: cash.value, company: me.companyName, toast: toastText, scrollY: (id) => ui.stage.scrollY(id) };
  ui.stage.setRoot(dayRoot(session, dui, { onPick, onBuff, onTab: (i) => ((tab = i), ui.stage.resetScroll("page-scroll"), render()), onNight }));
};
const run = (cmd: Command) => {
  const r = session.apply(cmd);
  if (!r.ok) showToast(r.error);
};
const onPick = (i: number) => {
  const k = session.screen.k;
  run(k === "chapterIntro" ? { type: "ackChapter" } : k === "review" || k === "victory" ? { type: "reviewAck" } : { type: "pickCard", choice: i });
};
const onBuff = (i: number) => run({ type: "pickBuff", i });
let resolveNight: () => void = () => {};
const onNight = () => resolveNight();
session.onChange(render);
ui.onFrame((now) => {
  if (cash.active) {
    cash.step(now);
    render();
  }
});
render();
await new Promise<void>((done) => (resolveNight = done));
await session.flush();
ui.stop();
return;
```

`top` 沿用现有的 `Math.max(info.safeArea?.top ?? 0, menuBottom) + 8`。`WasmSim` 类型要补上 `tables_json()`、`apply_command_json()`（`core/night/driver.ts` 的 `WasmSim` 已有这两个）。`loadSim` 返回的对象就是胶水模块，类型断言沿用现有的 `as WasmSim`。

- [ ] **Step 3: 类型检查与构建**

Run:
```bash
cd /Users/liyuqing/sproot/daijia-sim/apps/web && npx tsc --noEmit
cd ../minigame && MINIGAME_LOGIN=1 npm run build && npm run check
```
Expected: tsc 无输出；构建输出「合计（上限 4096KB）」，包体仍远小于 4MB；`check:minigame` 通过。

- [ ] **Step 4: 提交**

```bash
git add apps/minigame/entry.ts
git commit -m "minigame: wire DaySession and day screens after login; touch time and stage.tick"
```

---

### Task 7: 开发者工具实测（验收）

不写代码，做验证并把结果写进 PR 描述。

- [ ] **Step 1: 起接收上报的小服务并构建带上报的登录版**

```bash
cat > /tmp/recv.mjs <<'EOF'
import http from "node:http";
import { appendFileSync } from "node:fs";
http.createServer((q, r) => { let b = ""; q.on("data", (c) => (b += c)); q.on("end", () => { appendFileSync(process.argv[2], b + "\n"); r.setHeader("access-control-allow-origin", "*"); r.end("ok"); }); }).listen(8799, "127.0.0.1");
EOF
: > /tmp/m4b-reports.log; (node /tmp/recv.mjs /tmp/m4b-reports.log &)
cd /Users/liyuqing/sproot/daijia-sim/apps/minigame && MINIGAME_LOGIN=1 MINIGAME_REPORT_URL=http://127.0.0.1:8799/r npm run build
```

- [ ] **Step 2: 在开发者工具里打开并手点**

```bash
CLI=/Applications/wechatwebdevtools.app/Contents/MacOS/cli
$CLI close --project "$PWD/dist"; $CLI open --project "$PWD/dist"
```

在模拟器里按顺序：登录 → 第一屏是章节开场 → 点「开工」→ 晨间卡 → 选项 → … → 进入经营壳（顶栏有公司名、第几天、现金；底栏三个页签能切换）。拖动晨报的长文能滚动。Expected：每一屏都能点完，没有白屏和报错。

- [ ] **Step 3: 核对服务器存档确实前进了**

```bash
ssh root@1.12.75.218 'docker exec sim-db-1 psql -U sim -d sim -tAc "select player_id, version from saves order by version desc limit 3"'
```

Expected：测试玩家（`players.wx_openid` 非空的那个）的 `version` 比点之前大，增量等于你点的命令条数。

- [ ] **Step 4: 清理**

```bash
pkill -f /tmp/recv.mjs; rm -f /tmp/recv.mjs /tmp/m4b-reports.log
cd /Users/liyuqing/sproot/daijia-sim/apps/minigame && npm run build   # 回到不带上报的默认构建
```

把「点了哪几屏、服务器 version 前后值、有无报错」写进 PR 描述。**不要**为了通过验收去改默认的 `MINIGAME_LOGIN`。

---

## 自查

- **覆盖：** 总览里 M4-B 的三件事——白天会话（Task 2）、晨报四种卡（Task 1、3、5）、底栏空壳（Task 4）——都有任务；M4-A 留下的触摸时间 / `tick` 遗留在 Task 6。
- **类型一致：** `DaySession`（`state`、`version`、`tables`、`screen`、`busy`、`lastError`、`apply`、`flush`、`onChange`）在 Task 2 定义，Task 4、5、6 的用法一致；`DayUi`、`DayActions`、`dayRoot` 在 Task 4 定义，Task 5、6 的用法一致；节点 id（`opt-i`、`buff-i`、`morning-scroll`、`morning-actions`、`page-scroll`、`tabs`、`tabs-i`、`to-night`、`toast`）在 Task 3、4 里定义，测试和入口引用的名字一致。
- **已知风险：** (1) `DaySession.onSync` 用 `pending <= 1` 判断「是不是最后一条」，依赖 `finally` 晚于队列回调，Task 2 有专门的测试，若 Promise 时序在别的运行时不同要再看；(2) 晨报页 `scrollY` 靠 id 保留，换卡时要显式复位（Task 6 的 `render()` 里按 `screen:day:morningQ` 变化复位）；(3) `toLocaleString("en-US")` 在 iOS 小游戏里的表现没有真机验证，真机上若显示不带千分位或报错，改成手写分组。

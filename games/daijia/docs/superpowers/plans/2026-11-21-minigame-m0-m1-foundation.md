# 小游戏迁移 M0 + M1：客户端分层与 WebGL 渲染器 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 `client/` 拆成 core / art / platform 三层（行为不变），再让夜晚地图经由 WebGL 精灵合批渲染，Canvas2D 保留为降级和对照。

**Architecture:** M0 先用一个改 import 的脚本做机械搬迁，再用 `core/platform.ts` 这个接口把 `fetch`、存储、WebSocket、动画帧、建 canvas 这几处平台依赖收口，并用一个测试守住「core 里不碰浏览器全局」。M1 写一个只实现 `CanvasRenderingContext2D` 里每帧实际用到的那几项能力的 `GLContext2D`（`fillRect`、`drawImage`、变换、透明度、叠加混合），让 `render/frame.ts` 的 700 多行绘制代码几乎不动；四处渐变改成预烘焙的柔边贴图。

**Tech Stack:** TypeScript、Vite 8、Vitest 5、Playwright（对照脚本）、WebGL 1。

**对应设计：** `docs/superpowers/specs/2026-11-21-wechat-minigame-migration-design.md` 的 M0、M1。

---

## 范围与后续计划

设计覆盖 M0–M6。M2 的取舍（要不要把车和人烘焙进图集）取决于真机帧率，M3/M4 的界面细节取决于 M2 的结论，所以**拆成多份计划，这份只做 M0 + M1**。后续每份在前一份完成并有真机结果后再写：

| 计划 | 内容 | 前置 |
|---|---|---|
| 本计划 | M0 分层 + M1 WebGL 渲染器 | main 已含整合分支（sim v48） |
| 下一份 | M2 小游戏壳、wx 平台层、真机帧率；按测得的 quads/帧决定是否做精灵图集 | 本计划通过 |
| 再下一份 | M3 画布界面组件、微信登录、Bearer token | M2 真机达标 |
| 之后 | M4 白天与夜晚界面、M5 提审 | 逐个 |

## 对设计文档的四处修订

写计划时读了代码，下面四点和设计文档不完全一致，Task 15 会把它们写回设计文档：

1. **平台接口放 `core/platform.ts`**，实现放 `src/platform/`。core 依赖的是自己的接口，不反向依赖 platform（依赖倒置）。
2. **`render/` 保留**，里面是夜晚场景（车流、人群、停车场、`frame.ts`）；`art/` 只放开局烘焙像素画的代码和 `pixel.ts` 原语。
3. **图集（Atlas）推迟到 M2。** 现在没有需要打包的小精灵：底图、亮灯层、发光层三张大图各自一个纹理（最大 1216×1536，低于所有设备的上限），其余全是 `fillRect`。要不要把车和人烘焙成精灵，由 M2 在真机上测出的数据决定。
4. **绘制次数目标改为实测后定。** `frame.ts` 的每一次 `fillRect` 都是一个四边形（文字、车身也是逐像素 `fillRect`），一帧可能有几千个；它们共用一张纹理，只会因为换纹理或换混合模式才切断批次。Task 14 会打印实际的四边形数和绘制次数。

## 文件结构

**新建**

| 文件 | 职责 |
|---|---|
| `client/src/core/platform.ts` | `Platform` 接口、`setPlatform/getPlatform`、`platformFetch` |
| `client/src/core/dialog.ts` | 从 `hud/dialogQueue.ts` 抽出的 `DialogKind`、`DialogItem` 纯类型 |
| `client/src/platform/web.ts` | 浏览器实现 |
| `client/src/platform/register-web.ts` | 副作用模块：注册浏览器实现 |
| `client/src/gfx/color.ts` | 颜色字符串解析、预乘打包 |
| `client/src/gfx/batch.ts` | `SpriteBatch`：顶点缓冲和绘制批次，纯数据，不碰 GL |
| `client/src/gfx/context.ts` | `GLContext2D`：实现 Canvas2D 子集，往 `SpriteBatch` 里写 |
| `client/src/gfx/gl.ts` | `GLRenderer`：着色器、纹理、真正的 GL 调用、上下文丢失恢复 |
| `client/src/gfx/index.ts` | `createDrawContext(cv)`：选 GL 或 2D |
| `client/scripts/move-modules.mjs` | 搬文件并改写全部 import 的脚本 |
| `client/scripts/moves-m0.json` | M0 的搬迁清单 |
| `client/scripts/gfx-parity.mjs` | 同一画面用 2D 和 GL 各画一遍，比像素 |
| `client/gfx-lab.html`、`client/src/lab/gfx.ts` | 对照用的固定场景 |
| `client/tests/platform.test.ts`、`core-purity.test.ts`、`gfx-color.test.ts`、`gfx-batch.test.ts`、`gfx-context.test.ts`、`setup-platform.ts` | 测试 |

**搬迁（M0）**：见 Task 2 的 `moves-m0.json`。

**修改**：`client/vite.config.ts`、`core/api/ws.ts`、`core/night/controller.ts`、`core/save.ts`、`core/simConfig.ts`、`core/day/api.ts`、`core/district/api.ts`、`art/city*.ts`、`art/outskirts.ts`、`art/pixel.ts`、`render/frame.ts`、`main.ts`、`lab/w4.ts`、`hud/dialogQueue.ts`。

## 约定

- 工作目录：先在 `main`（已含整合分支）上开 worktree：`git worktree add ../daijia-sim-minigame -b feat/minigame-m0-m1 main`，下面的 `client/` 都指这个 worktree 里的。
- 除特别说明，命令都在 `client/` 下跑。
- 每个任务结束提交一次。提交信息末尾加：`Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`。
- 基线：`npx tsc --noEmit` 无输出；`npx vitest run` 全部通过（整合后是 351 个）。**开始前先确认基线。**

---

# Part A — M0：分层，行为不变

### Task 1: 平台接口与浏览器实现

**Files:**
- Create: `client/src/core/platform.ts`
- Create: `client/src/platform/web.ts`
- Create: `client/src/platform/register-web.ts`
- Create: `client/tests/setup-platform.ts`
- Modify: `client/vite.config.ts`
- Test: `client/tests/platform.test.ts`

- [ ] **Step 1: 写失败的测试**

`client/tests/platform.test.ts`：

```ts
import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.resetModules();
});

describe("core/platform", () => {
  it("没注册时 getPlatform 报明确的错", async () => {
    vi.resetModules();
    const { getPlatform } = await import("../src/core/platform");
    expect(() => getPlatform()).toThrow(/平台层还没注册/);
  });

  it("注册后 getPlatform 返回注册的实现", async () => {
    vi.resetModules();
    const { getPlatform, setPlatform } = await import("../src/core/platform");
    const fake = { name: "web" } as never;
    setPlatform(fake);
    expect(getPlatform()).toBe(fake);
  });

  it("platformFetch 把字符串、URL、Request 都转成字符串地址交给平台", async () => {
    vi.resetModules();
    const { platformFetch, setPlatform } = await import("../src/core/platform");
    const calls: string[] = [];
    setPlatform({ fetch: async (u: string) => (calls.push(u), new Response("{}")) } as never);
    await platformFetch("/a");
    await platformFetch(new URL("http://x.test/b"));
    await platformFetch(new Request("http://x.test/c"));
    expect(calls).toEqual(["/a", "http://x.test/b", "http://x.test/c"]);
  });
});

describe("platform/web", () => {
  it("storage 读写走 globalThis.localStorage（每次调用时才取，方便测试替换）", async () => {
    const mem = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => mem.get(k) ?? null,
      setItem: (k: string, v: string) => void mem.set(k, v),
      removeItem: (k: string) => void mem.delete(k),
    });
    const { webPlatform } = await import("../src/platform/web");
    webPlatform.storage.setItem("k", "v");
    expect(webPlatform.storage.getItem("k")).toBe("v");
    webPlatform.storage.removeItem("k");
    expect(webPlatform.storage.getItem("k")).toBeNull();
  });

  it("没有 requestAnimationFrame 时退回 16ms 定时器", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestAnimationFrame", undefined);
    const { webPlatform } = await import("../src/platform/web");
    const cb = vi.fn();
    webPlatform.requestFrame(cb);
    expect(cb).not.toHaveBeenCalled();
    vi.advanceTimersByTime(16);
    expect(cb).toHaveBeenCalledTimes(1);
  });

  it("cancelFrame 能取消定时器退路", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestAnimationFrame", undefined);
    vi.stubGlobal("cancelAnimationFrame", undefined);
    const { webPlatform } = await import("../src/platform/web");
    const cb = vi.fn();
    const id = webPlatform.requestFrame(cb);
    webPlatform.cancelFrame(id);
    vi.advanceTimersByTime(100);
    expect(cb).not.toHaveBeenCalled();
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run tests/platform.test.ts`
Expected: FAIL，报 `Cannot find module '../src/core/platform'`。

- [ ] **Step 3: 写实现**

`client/src/core/platform.ts`：

```ts
// 平台接口：core 只依赖这个接口，不直接碰 fetch / localStorage / WebSocket / requestAnimationFrame。
// 浏览器实现在 src/platform/web.ts；小游戏实现（M2）在 src/platform/wx.ts。入口先注册再启动。

import type { SocketLike } from "./api/ws";

export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface Platform {
  readonly name: "web" | "wx";
  fetch(url: string, init?: RequestInit): Promise<Response>;
  /** 同步键值存储（存档、设置）。 */
  storage: KeyValueStore;
  createSocket(url: string): SocketLike;
  /** 新建一张离屏画布（烘焙像素画用）；尺寸由调用方设置。 */
  createCanvas(): HTMLCanvasElement;
  requestFrame(cb: (now: number) => void): number;
  cancelFrame(id: number): void;
}

let current: Platform | null = null;

export function setPlatform(p: Platform): void {
  current = p;
}

export function getPlatform(): Platform {
  if (!current) throw new Error("平台层还没注册：入口要先 import platform/register-web（小游戏是 register-wx）");
  return current;
}

/** 形状和全局 fetch 一致，实际走当前平台；给默认参数用，调用时才取平台。 */
export const platformFetch: typeof fetch = (input, init) => {
  const url = typeof input === "string" ? input : "href" in input ? input.href : input.url;
  return getPlatform().fetch(url, init);
};
```

`client/src/platform/web.ts`：

```ts
import type { SocketLike } from "../core/api/ws";
import type { Platform } from "../core/platform";

// 所有全局都在调用时才取，这样测试里 vi.stubGlobal 能生效，Node 环境下也不会在加载时就报错。
export const webPlatform: Platform = {
  name: "web",
  fetch: (url, init) => globalThis.fetch(url, init),
  storage: {
    getItem: (k) => globalThis.localStorage.getItem(k),
    setItem: (k, v) => globalThis.localStorage.setItem(k, v),
    removeItem: (k) => globalThis.localStorage.removeItem(k),
  },
  createSocket: (url) => new WebSocket(url) as unknown as SocketLike,
  createCanvas: () => document.createElement("canvas"),
  requestFrame: (cb) =>
    typeof globalThis.requestAnimationFrame === "function"
      ? globalThis.requestAnimationFrame(cb)
      : (setTimeout(() => cb(Date.now()), 16) as unknown as number),
  cancelFrame: (id) =>
    typeof globalThis.cancelAnimationFrame === "function"
      ? globalThis.cancelAnimationFrame(id)
      : clearTimeout(id as unknown as ReturnType<typeof setTimeout>),
};
```

`client/src/platform/register-web.ts`：

```ts
// 副作用模块：浏览器入口、实验页、测试都先 import 它。
import { setPlatform } from "../core/platform";
import { webPlatform } from "./web";

setPlatform(webPlatform);
```

`client/tests/setup-platform.ts`：

```ts
// 每个测试文件开始前注册浏览器平台实现（实现里的全局都是调用时才取）。
import "../src/platform/register-web";
```

`client/vite.config.ts` 改为：

```ts
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // wasm 没有内置默认数值，测试前先装仓库里的默认玩法配置；平台层也要先注册
    setupFiles: ["tests/setup-gameplay.ts", "tests/setup-platform.ts"],
  },
});
```

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run tests/platform.test.ts && npx tsc --noEmit`
Expected: 6 个测试 PASS；tsc 无输出。

- [ ] **Step 5: 提交**

```bash
git add client/src/core client/src/platform client/tests/platform.test.ts client/tests/setup-platform.ts client/vite.config.ts
git commit -m "M0: core/platform 接口与浏览器实现

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 2: 抽出对话框类型，写搬迁脚本，执行搬迁

`day/driverEvents.ts`、`day/lawsuit.ts`、`day/platform.ts` 为了一个纯类型 `DialogItem` 依赖了带 DOM 的 `hud/dialogQueue.ts`。先把这两个类型抽进 core，否则它们进不了 core。

**Files:**
- Create: `client/src/core/dialog.ts`
- Modify: `client/src/hud/dialogQueue.ts`、`client/src/day/driverEvents.ts`、`client/src/day/lawsuit.ts`、`client/src/day/platform.ts`
- Create: `client/scripts/move-modules.mjs`
- Create: `client/scripts/moves-m0.json`

- [ ] **Step 1: 抽出类型**

`client/src/core/dialog.ts`（内容照搬 `hud/dialogQueue.ts` 里的两处声明）：

```ts
// 调度员对话框的条目类型。纯类型：产生条目的逻辑在 core/day，渲染它们的 DOM 在 hud/dialogQueue。

export type DialogKind =
  | "stolen"
  | "incident"
  | "morningCard"
  | "understaffed"
  | "cashWarning"
  | "decision"
  | "confirm";

export interface DialogItem {
  id: string;
  kind: DialogKind;
  speaker?: string;
  urgent?: boolean;
  /** 夜里拍板事件的种类（`SnapDec.k`），配声音用。 */
  decKind?: string;
  /** 夜里拍板事件的主角司机 id（`SnapDec.dr`），配声音用。 */
  driverId?: number | null;
  text: string;
  primaryLabel: string;
  secondaryLabel?: string;
  /** 第三个选项（改版拍板最多 3 项；rw-spec 2026-11-20 §5）。 */
  tertiaryLabel?: string;
  defaultHint?: string;
  /** 倒计时进度（0-100，夜里拍板使用）。 */
  countdownPct?: number;
  /** 剩余分钟数文字（如 "3分钟"，夜里拍板使用）。 */
  countdownText?: string;
  onPrimary: () => void;
  onSecondary?: () => void;
  onTertiary?: () => void;
}
```

`client/src/hud/dialogQueue.ts`：删掉原来的 `export type DialogKind = ...;`（第 5–13 行）和 `export interface DialogItem { ... }`（第 35–59 行），在文件顶部 import 区加两行，别的代码不动：

```ts
import type { DialogItem, DialogKind } from "../core/dialog";
export type { DialogItem, DialogKind };
```

这样所有从 `hud/dialogQueue` 取这两个类型的地方（`hud/`、测试）不用改。

三个 day 文件把 `import type { DialogItem } from "../hud/dialogQueue";` 改成 `import type { DialogItem } from "../core/dialog";`。

- [ ] **Step 2: 确认抽取没破坏任何东西**

Run: `npx tsc --noEmit && npx vitest run`
Expected: tsc 无输出；vitest 全部通过（基线数量 + Task 1 的 6 个）。

- [ ] **Step 3: 写搬迁脚本**

`client/scripts/move-modules.mjs`：

```js
#!/usr/bin/env node
// 搬文件并改写所有指向它们的 import。用法（在 client/ 下）：
//   node scripts/move-modules.mjs scripts/moves-m0.json --dry   只统计，不改
//   node scripts/move-modules.mjs scripts/moves-m0.json         真改（用 git mv 搬）
// moves.json：{ "src/旧路径.ts": "src/新路径.ts", "src/旧目录/": "src/新目录/" }（相对 client/）。
// 先按旧位置改写文本，再 git mv，所以解析路径时用的是搬迁前的文件系统。
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const [movesFile, flag] = process.argv.slice(2);
if (!movesFile) throw new Error("用法：node scripts/move-modules.mjs <moves.json> [--dry]");
const dry = flag === "--dry";
const raw = JSON.parse(readFileSync(resolve(ROOT, movesFile), "utf8"));

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    if (name === "node_modules" || name === "dist" || name === ".DS_Store") continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else out.push(p);
  }
  return out;
}

// 旧绝对路径 → 新绝对路径（目录搬迁展开成逐个文件）
const fileMove = new Map();
for (const [from, to] of Object.entries(raw)) {
  const a = resolve(ROOT, from);
  const b = resolve(ROOT, to);
  if (from.endsWith("/")) {
    for (const f of walk(a)) fileMove.set(f, join(b, relative(a, f)));
  } else {
    if (!existsSync(a)) throw new Error(`要搬的文件不存在：${from}`);
    fileMove.set(a, b);
  }
}
const movedOf = (p) => fileMove.get(p) ?? p;

function resolveTarget(fromDir, spec) {
  const base = resolve(fromDir, spec);
  for (const [cand, form] of [
    [base, "exact"],
    [`${base}.ts`, "ts"],
    [join(base, "index.ts"), "index"],
  ]) {
    if (existsSync(cand) && statSync(cand).isFile()) return { target: cand, form };
  }
  return null;
}

const RE = /(\bfrom\s*|\bimport\s*\(\s*|\bimport\s+|vi\.(?:do)?mock\(\s*|require\(\s*)(["'])(\.{1,2}\/[^"']*)\2/g;

function rewriteImports(fileOld, text) {
  const fileNew = movedOf(fileOld);
  return text.replace(RE, (m, head, q, spec) => {
    const r = resolveTarget(dirname(fileOld), spec);
    if (!r) return m; // 找不到的原样保留，之后 tsc 会报
    const tNew = movedOf(r.target);
    if (tNew === r.target && fileNew === fileOld) return m;
    let rel = relative(dirname(fileNew), tNew).split(sep).join("/");
    if (r.form === "ts") rel = rel.replace(/\.ts$/, "");
    if (r.form === "index") rel = rel.replace(/\/index\.ts$/, "") || ".";
    if (!rel.startsWith(".")) rel = `./${rel}`;
    return `${head}${q}${rel}${q}`;
  });
}

// html / mjs 里写成站点根路径的 "/src/..."
function rewriteRootPaths(text) {
  let out = text;
  for (const [oldAbs, newAbs] of fileMove) {
    const o = `/${relative(ROOT, oldAbs).split(sep).join("/")}`;
    const n = `/${relative(ROOT, newAbs).split(sep).join("/")}`;
    if (out.includes(o)) out = out.split(o).join(n);
  }
  return out;
}

const targets = [
  ...walk(join(ROOT, "src")).filter((f) => !f.includes(`${sep}src${sep}wasm${sep}`)),
  ...walk(join(ROOT, "tests")),
  ...walk(join(ROOT, "scripts")),
  ...readdirSync(ROOT).filter((n) => n.endsWith(".html")).map((n) => join(ROOT, n)),
].filter((f) => /\.(ts|mjs|html)$/.test(f) && !f.endsWith("move-modules.mjs"));

let rewritten = 0;
for (const f of targets) {
  const before = readFileSync(f, "utf8");
  let after = f.endsWith(".ts") || f.endsWith(".mjs") ? rewriteImports(f, before) : before;
  if (!f.endsWith(".ts")) after = rewriteRootPaths(after);
  if (after !== before) {
    rewritten++;
    if (!dry) writeFileSync(f, after);
  }
}

if (!dry) {
  for (const [oldAbs, newAbs] of fileMove) {
    mkdirSync(dirname(newAbs), { recursive: true });
    execFileSync("git", ["-C", ROOT, "mv", oldAbs, newAbs]);
  }
}
console.log(`${dry ? "[dry] " : ""}改写 ${rewritten} 个文件的引用，搬迁 ${fileMove.size} 个文件`);
```

`client/scripts/moves-m0.json`：

```json
{
  "src/api/client.ts": "src/core/api/client.ts",
  "src/api/index.ts": "src/core/api/index.ts",
  "src/api/night-store.ts": "src/core/api/night-store.ts",
  "src/api/ws.ts": "src/core/api/ws.ts",
  "src/api/gen/": "src/core/api/gen/",
  "src/night/": "src/core/night/",
  "src/day/api.ts": "src/core/day/api.ts",
  "src/day/driverEvents.ts": "src/core/day/driverEvents.ts",
  "src/day/flow.ts": "src/core/day/flow.ts",
  "src/day/lawsuit.ts": "src/core/day/lawsuit.ts",
  "src/day/platform.ts": "src/core/day/platform.ts",
  "src/day/retention.ts": "src/core/day/retention.ts",
  "src/day/schedule.ts": "src/core/day/schedule.ts",
  "src/day/tables.ts": "src/core/day/tables.ts",
  "src/district/api.ts": "src/core/district/api.ts",
  "src/district/riders.ts": "src/core/district/riders.ts",
  "src/district/store.ts": "src/core/district/store.ts",
  "src/district/types.ts": "src/core/district/types.ts",
  "src/simConfig.ts": "src/core/simConfig.ts",
  "src/save.ts": "src/core/save.ts",
  "src/render/city.ts": "src/art/city.ts",
  "src/render/city2x.ts": "src/art/city2x.ts",
  "src/render/city4x.ts": "src/art/city4x.ts",
  "src/render/cityHD.ts": "src/art/cityHD.ts",
  "src/render/outskirts.ts": "src/art/outskirts.ts",
  "src/render/pixel.ts": "src/art/pixel.ts",
  "src/render/sprites4x.ts": "src/art/sprites4x.ts"
}
```

说明：`src/day/platform.ts` 是「大平台」（万象）的业务逻辑，和 `core/platform.ts`（平台接口）重名不重义。`hud/`、`audio/`、`api/login.ts`、`district/{dom,gate,overlay,index}.ts`、`summary/`、`share/` 带 DOM，留在原处，它们在 M3/M4 随界面重写。

- [ ] **Step 4: 先干跑**

Run: `node scripts/move-modules.mjs scripts/moves-m0.json --dry`
Expected: 输出形如 `[dry] 改写 NN 个文件的引用，搬迁 N 个文件`，搬迁数 = 清单展开后的文件数（约 70 个，其中 `api/gen` 45 个）。改写数是几十个文件。**不报错**；如果报「要搬的文件不存在」，说明清单里有路径写错了。

- [ ] **Step 5: 执行搬迁**

Run: `node scripts/move-modules.mjs scripts/moves-m0.json`
Expected: 输出同样的数字，去掉 `[dry]`。

- [ ] **Step 6: 确认没有遗漏的旧路径引用**

Run:
```bash
npx tsc --noEmit
grep -rnE "/src/(api/(client|index|night-store|ws|gen)|night/|day/(api|driverEvents|flow|lawsuit|platform|retention|schedule|tables)|district/(api|riders|store|types)|simConfig|save|render/(city|cityHD|city2x|city4x|outskirts|pixel|sprites4x))" *.html scripts tests src --include=*.html --include=*.mjs --include=*.ts | grep -v "move-modules\|moves-m0"
```
Expected: `tsc` 无输出；`grep` 无输出。如果 tsc 报找不到模块，说明某处 import 的写法没被脚本识别（比如多行 import 里 `from` 在行首），手工改掉并记下写法。

- [ ] **Step 7: 全部测试**

Run: `npx vitest run`
Expected: 与 Step 2 一样的通过数量。

- [ ] **Step 8: 提交**

```bash
git add -A client
git commit -m "M0: 抽出 core/dialog 类型，搬迁纯逻辑到 core/、烘焙代码到 art/

用 scripts/move-modules.mjs 按清单搬迁并改写全部 import，行为不变。

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 3: core 不碰浏览器全局的守护测试

**Files:**
- Test: `client/tests/core-purity.test.ts`

- [ ] **Step 1: 写测试**

```ts
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const SRC = fileURLToPath(new URL("../src", import.meta.url));
const CORE = join(SRC, "core");

// core 要在小游戏里原样跑：这些浏览器全局一个都不能直接碰，要走 core/platform。
const FORBIDDEN: [string, RegExp][] = [
  ["document", /\bdocument\b/],
  ["window", /\bwindow\b/],
  ["localStorage", /\blocalStorage\b/],
  ["sessionStorage", /\bsessionStorage\b/],
  ["navigator", /\bnavigator\b/],
  ["location", /\blocation\b/],
  ["requestAnimationFrame", /\brequestAnimationFrame\b/],
  ["new WebSocket", /\bnew WebSocket\b/],
  ["fetch(", /\bfetch\s*\(/],
  ["globalThis.fetch", /\bglobalThis\.fetch\b/],
  ["DOM 元素类型", /\bHTML\w*Element\b/],
  ["AudioContext", /\bAudioContext\b/],
];

/** 例外：platform.ts 就是这层抽象本身，createCanvas 的返回类型要写 HTMLCanvasElement。 */
const ALLOW: Record<string, string[]> = { "platform.ts": ["DOM 元素类型"] };

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else if (p.endsWith(".ts")) out.push(p);
  }
  return out;
}

const stripComments = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/.*$/gm, "$1");

describe("core 守护", () => {
  it("core/ 下的文件不直接使用浏览器全局", () => {
    const bad: string[] = [];
    for (const f of walk(CORE)) {
      const rel = relative(CORE, f);
      const src = stripComments(readFileSync(f, "utf8"));
      const hits = FORBIDDEN.filter(([name, re]) => re.test(src) && !(ALLOW[rel] ?? []).includes(name)).map(([n]) => n);
      if (hits.length) bad.push(`${rel}：${hits.join("、")}`);
    }
    expect(bad).toEqual([]);
  });

  it("core/ 不反向依赖 hud / render / art / gfx / platform 等上层目录", () => {
    const bad: string[] = [];
    const RE = /(?:from\s*|import\s*\(\s*)(["'])(\.{1,2}\/[^"']*)\1/g;
    for (const f of walk(CORE)) {
      const src = stripComments(readFileSync(f, "utf8"));
      for (const m of src.matchAll(RE)) {
        const target = join(f, "..", m[2]!);
        const rel = relative(SRC, target).split("\\").join("/");
        if (!rel.startsWith("core/") && !rel.startsWith("wasm/")) bad.push(`${relative(CORE, f)} → ${m[2]}`);
      }
    }
    expect(bad).toEqual([]);
  });
});
```

- [ ] **Step 2: 跑测试，确认按预期失败**

Run: `npx vitest run tests/core-purity.test.ts`
Expected: FAIL。第一个测试列出恰好这 6 个文件（来自提前的扫描）：

```
api/ws.ts：location、new WebSocket
night/controller.ts：requestAnimationFrame
day/api.ts：globalThis.fetch
district/api.ts：globalThis.fetch
simConfig.ts：fetch(、globalThis.fetch
save.ts：localStorage
```

第二个测试应该通过（core 目录里的 import 全指向 core 或 wasm）。**如果第一个测试多报了别的文件，或第二个测试报了依赖，先停下来看原因**：多出来的说明提前扫描漏了东西，要么在 Task 4 里一起改，要么把那个文件移出 core，不要放宽规则。

- [ ] **Step 3: 提交（失败的测试先不提交，放到 Task 4 一起）**

这里不提交，直接进入 Task 4：测试文件和修复在同一个提交里。

---

### Task 4: 把平台依赖收口到 `getPlatform()`

**Files:**
- Modify: `client/src/core/api/ws.ts`、`core/night/controller.ts`、`core/save.ts`、`core/simConfig.ts`、`core/day/api.ts`、`core/district/api.ts`
- Modify: `client/src/main.ts`（一处）

- [ ] **Step 1: ws.ts**

`core/api/ws.ts` 顶部 import 区加：

```ts
import { getPlatform } from "../platform";
```

把 `defaultWsUrl` 的默认参数去掉，调用方明确传：

```ts
export function defaultWsUrl(loc: { protocol: string; host: string }): string {
```

（函数体不变。）把构造器里的默认 socket 工厂（约第 77 行）：

```ts
this.createSocket = opts.createSocket ?? ((u) => new WebSocket(u) as unknown as SocketLike);
```

改成：

```ts
this.createSocket = opts.createSocket ?? ((u) => getPlatform().createSocket(u));
```

`client/src/main.ts` 里 `url: defaultWsUrl(),`（约第 1604 行）改成 `url: defaultWsUrl(globalThis.location),`。

- [ ] **Step 2: controller.ts**

`core/night/controller.ts` 顶部加 `import { getPlatform } from "../platform";`，把两处（约第 48、110 行）：

```ts
requestAnimationFrame(this.frame);
```

都改成：

```ts
getPlatform().requestFrame(this.frame);
```

- [ ] **Step 3: save.ts**

`core/save.ts` 顶部加 `import { getPlatform } from "./platform";`，把三处 `localStorage.` 换成 `getPlatform().storage.`：

```ts
getPlatform().storage.setItem(KEY, JSON.stringify(s));   // saveGame
const raw = getPlatform().storage.getItem(KEY);          // loadGame
getPlatform().storage.removeItem(KEY);                   // clearGame
```

- [ ] **Step 4: simConfig.ts、day/api.ts、district/api.ts**

`core/simConfig.ts` 顶部加 `import { getPlatform } from "./platform";`，第 22 行：

```ts
fetchImpl: FetchFn = (u, i) => globalThis.fetch(u, i),
```

改成：

```ts
fetchImpl: FetchFn = (u, i) => getPlatform().fetch(u, i),
```

`core/day/api.ts` 顶部加 `import { platformFetch } from "../platform";`，把两处：

```ts
const fetchFn = opts.fetchImpl ?? globalThis.fetch.bind(globalThis);   // 约第 24 行
fetchImpl: typeof fetch = globalThis.fetch.bind(globalThis),            // 约第 69 行
```

改成：

```ts
const fetchFn = opts.fetchImpl ?? platformFetch;
fetchImpl: typeof fetch = platformFetch,
```

`core/district/api.ts` 同样加 `import { platformFetch } from "../platform";`，把三处（约第 19、30、66 行）`fetchImpl: typeof fetch = globalThis.fetch.bind(globalThis),` 都改成 `fetchImpl: typeof fetch = platformFetch,`。

- [ ] **Step 5: 跑守护测试和全部测试**

Run: `npx tsc --noEmit && npx vitest run`
Expected: tsc 无输出；全部通过，其中 `core-purity.test.ts` 2 个测试 PASS。

如果某个原有测试因为「默认 fetch / localStorage 变成了走平台」而失败，原因只会是测试环境里没注册平台（已在 `setup-platform.ts` 注册），或测试用 `vi.stubGlobal` 替换了全局但被平台实现缓存了（实现里全局都是调用时才取，不会缓存）。逐个看失败信息，不要改平台实现去迁就。

- [ ] **Step 6: 提交**

```bash
git add -A client
git commit -m "M0: core 的平台依赖收口到 getPlatform()，加 core 守护测试

ws 默认 socket、night 控制器的动画帧、存档存储、玩法配置与 day/district 接口的默认 fetch
全部改走 core/platform。tests/core-purity 守住 core/ 不直接碰浏览器全局、不反向依赖上层目录。

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 5: 烘焙代码改用平台的 createCanvas，入口注册平台

小游戏里没有 `document.createElement("canvas")`。art/ 里四处烘焙用的离屏画布要改走平台；浏览器入口和实验页要注册平台。

**Files:**
- Modify: `client/src/art/city.ts`（约第 70 行）、`art/city2x.ts`（约第 46 行）、`art/city4x.ts`（约第 46 行）、`art/outskirts.ts`（约第 59 行）
- Modify: `client/src/main.ts`、`client/src/lab/*.ts`（每个入口加一行 import）

- [ ] **Step 1: 四处烘焙**

每个文件顶部加 `import { getPlatform } from "../core/platform";`，把

```ts
const c = document.createElement("canvas");
```

（`outskirts.ts` 里变量名是 `cv`）改成

```ts
const c = getPlatform().createCanvas();
```

后面设置 `c.width` / `c.height` 的代码不动。

- [ ] **Step 2: 入口注册**

`client/src/main.ts` 的第一条 import 之前加：

```ts
import "./platform/register-web";
```

`client/src/lab/` 下每个入口文件（`map2x.ts`、`w4.ts`、`w5.ts`、`w6.ts`）第一行 import 之前加：`import "../platform/register-web";`。

- [ ] **Step 3: 验证**

Run: `npx tsc --noEmit && npx vitest run && npm run build`
Expected: 全部通过；`npm run build` 以 `✓ built in ...` 结束，没有报错。

- [ ] **Step 4: 提交**

```bash
git add -A client
git commit -m "M0: 烘焙用的离屏画布改走平台，入口注册浏览器平台

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 6: M0 验收

- [ ] **Step 1: 完整前端检查**

在仓库根目录：

```bash
cd client && npm ci --no-audit --no-fund && npx tsc --noEmit && npx vitest run && npm run build
```
Expected: 全部通过；vitest 数量 = 基线 351 + 6（platform）+ 2（purity）= 359。

- [ ] **Step 2: 确认行为没变——手动冒烟**

Run: `npm run dev -- --port 5198 --strictPort`（后台），用浏览器打开 `http://localhost:5198/`。
Expected: 页面能加载，控制台没有 `平台层还没注册` 或模块找不到的错误；地图背景在动。**本机没有后端服务时，登录页行为和 M0 之前一致**（这一步只验证没引入新错误，不验证游戏流程）。

- [ ] **Step 3: 记录**

M0 不产生新的提交。如果上面三步都通过，M0 完成，直接进入 Part B。

---

# Part B — M1：WebGL 精灵合批渲染器

**设计要点（先读）：**
- 渲染器**实现 `CanvasRenderingContext2D` 的一个子集**：`fillRect`、`fillStyle`、`globalAlpha`、`globalCompositeOperation`（`source-over` / `lighter`）、`drawImage`、`setTransform`/`save`/`restore`/`scale`/`translate`、`clearRect`、`imageSmoothingEnabled`。`frame.ts`、`garage.ts`、`people.ts`、`parking.ts`、`pixel.ts`、`sprites4x.ts` 每帧只用到这些。
- 渐变（车头灯、警灯光晕、雾）不实现，改成两张预烘焙的白色 alpha 贴图加着色：`softDisc`（径向）和 `headBeam`（梯形光束）。这两个能力以扩展方法挂在 `GLContext2D` 上；`pixel.ts` 里的辅助函数先探测，没有就走原来的 Canvas2D 渐变代码，所以 2D 路径的画面和现在一模一样。
- 颜色用**预乘 alpha**：着色器输出 `texel × 顶点色`，顶点色是 `(r·A, g·A, b·A, A)`，混合用 `blendFunc(ONE, ONE_MINUS_SRC_ALPHA)`（`lighter` 用 `ONE, ONE`），和 Canvas2D 内部一致。
- 一个 `SpriteBatch` 攒整帧的顶点（每个四边形 6 个顶点，不用索引，避免 16 位索引的上限），换纹理或混合模式才开新批次。

### Task 7: 颜色解析与预乘打包

**Files:**
- Create: `client/src/gfx/color.ts`
- Test: `client/tests/gfx-color.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
import { afterEach, describe, expect, it, vi } from "vitest";
import { packPremul, parseColor } from "../src/gfx/color";

afterEach(() => vi.restoreAllMocks());

describe("parseColor", () => {
  it("解析 #rgb、#rrggbb、#rrggbbaa", () => {
    expect(parseColor("#f80")).toEqual([255, 136, 0, 1]);
    expect(parseColor("#ffb02e")).toEqual([255, 176, 46, 1]);
    const c = parseColor("#ffb02e80");
    expect(c.slice(0, 3)).toEqual([255, 176, 46]);
    expect(c[3]).toBeCloseTo(128 / 255, 5);
  });

  it("解析 rgb()/rgba()，透明度可以写 .65 或科学计数法", () => {
    expect(parseColor("rgb(10, 20, 30)")).toEqual([10, 20, 30, 1]);
    expect(parseColor("rgba(9,12,40,0.37)")).toEqual([9, 12, 40, 0.37]);
    expect(parseColor("rgba(10,8,20,.65)")).toEqual([10, 8, 20, 0.65]);
    expect(parseColor("rgba(255,255,255,1e-7)")[3]).toBeCloseTo(1e-7, 12);
  });

  it("越界的分量被夹住", () => {
    expect(parseColor("rgba(300,-5,0,2)")).toEqual([255, 0, 0, 1]);
  });

  it("不认识的颜色按品红处理，只警告一次", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(parseColor("blue")).toEqual([255, 0, 255, 1]);
    expect(parseColor("whatever")).toEqual([255, 0, 255, 1]);
    expect(warn).toHaveBeenCalledTimes(1);
  });

  it("缓存有上限：塞很多不同的字符串后仍然能正确解析", () => {
    for (let i = 0; i < 2000; i++) parseColor(`rgba(1,2,3,${i / 2000})`);
    expect(parseColor("#010203")).toEqual([1, 2, 3, 1]);
  });
});

describe("packPremul", () => {
  const unpack = (u: number) => [u & 255, (u >>> 8) & 255, (u >>> 16) & 255, u >>> 24];

  it("按预乘 alpha 打包成 r,g,b,a 四个字节", () => {
    // A = 0.25：r=round(10·.25)=3，g=round(20·.25)=5，b=round(30·.25)=8，a=round(.25·255)=64
    expect(unpack(packPremul(10, 20, 30, 0.25))).toEqual([3, 5, 8, 64]);
  });

  it("不透明白色是 0xFFFFFFFF", () => {
    expect(packPremul(255, 255, 255, 1)).toBe(0xffffffff);
  });

  it("alpha 为 0 时全是 0", () => {
    expect(packPremul(255, 255, 255, 0)).toBe(0);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run tests/gfx-color.test.ts`
Expected: FAIL，找不到 `../src/gfx/color`。

- [ ] **Step 3: 写实现**

`client/src/gfx/color.ts`：

```ts
// 颜色字符串 → [r, g, b（0–255）, a（0–1）]，以及打包成顶点用的预乘 RGBA 字节。
// 渲染代码里的颜色都是 #hex 或 rgb()/rgba()；透明度会随帧变化（夜幕 rgba(9,12,40,dk)），
// 所以缓存要有上限，满了就清空。

export type RGBA = readonly [number, number, number, number];

const FALLBACK: RGBA = [255, 0, 255, 1];
const CACHE_MAX = 512;
const cache = new Map<string, RGBA>();
let warned = false;

const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);

function parse(s: string): RGBA | null {
  const t = s.trim().toLowerCase();
  if (t.startsWith("#")) {
    const h = t.slice(1);
    if (/^[0-9a-f]{3}$/.test(h)) {
      return [parseInt(h[0]! + h[0]!, 16), parseInt(h[1]! + h[1]!, 16), parseInt(h[2]! + h[2]!, 16), 1];
    }
    if (/^[0-9a-f]{6}$/.test(h)) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), 1];
    }
    if (/^[0-9a-f]{8}$/.test(h)) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), parseInt(h.slice(6, 8), 16) / 255];
    }
    return null;
  }
  const m = /^rgba?\(\s*([\d.]+)\s*,\s*([-\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.e+-]+)\s*)?\)$/.exec(t);
  if (!m) return null;
  return [
    clamp(parseFloat(m[1]!), 0, 255),
    clamp(parseFloat(m[2]!), 0, 255),
    clamp(parseFloat(m[3]!), 0, 255),
    m[4] === undefined ? 1 : clamp(parseFloat(m[4]), 0, 1),
  ];
}

export function parseColor(s: string): RGBA {
  const hit = cache.get(s);
  if (hit) return hit;
  let c = parse(s);
  if (!c) {
    if (!warned) {
      warned = true;
      console.warn(`gfx: 不认识的颜色 "${s}"，按品红处理`);
    }
    c = FALLBACK;
  }
  if (cache.size >= CACHE_MAX) cache.clear();
  cache.set(s, c);
  return c;
}

/** 预乘后打包：字节顺序 r,g,b,a（小端 Uint32 的低字节是 r），顶点属性按 normalized UNSIGNED_BYTE 读。 */
export function packPremul(r: number, g: number, b: number, a: number): number {
  const A = clamp(a, 0, 1);
  const r8 = Math.round(clamp(r * A, 0, 255));
  const g8 = Math.round(clamp(g * A, 0, 255));
  const b8 = Math.round(clamp(b * A, 0, 255));
  const a8 = Math.round(A * 255);
  return ((a8 << 24) | (b8 << 16) | (g8 << 8) | r8) >>> 0;
}
```

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run tests/gfx-color.test.ts`
Expected: 8 个测试 PASS。

- [ ] **Step 5: 确认渲染代码里没有用到其它写法的颜色**

Run: `grep -nE "fillStyle = \"[a-z]+\"|fillStyle = '[a-z]+'" src/render/*.ts src/art/pixel.ts`
Expected: 无输出。如果有（比如 `"white"`），在 `parse` 里补上对应的命名颜色，并加一条测试。

- [ ] **Step 6: 提交**

```bash
git add client/src/gfx/color.ts client/tests/gfx-color.test.ts
git commit -m "M1: gfx/color 颜色解析与预乘打包

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 8: SpriteBatch

**Files:**
- Create: `client/src/gfx/batch.ts`
- Test: `client/tests/gfx-batch.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
import { describe, expect, it } from "vitest";
import { BLEND_ADD, BLEND_NORMAL, FLOATS_PER_VERTEX, SpriteBatch } from "../src/gfx/batch";

const vert = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  const o = i * FLOATS_PER_VERTEX;
  return { x: v[o]!, y: v[o + 1]!, u: v[o + 2]!, v: v[o + 3]!, col: b.colorAt(i) };
};

describe("SpriteBatch", () => {
  it("一个四边形写成两个三角形（6 个顶点），角点顺序是 左上、右上、右下、左下", () => {
    const b = new SpriteBatch();
    b.quad(1, BLEND_NORMAL, 0, 0, 10, 0, 10, 5, 0, 5, 0, 0, 1, 1, 0xff112233);
    expect(b.quads).toBe(1);
    // 三角形 (p0,p1,p2) 和 (p0,p2,p3)
    expect([0, 1, 2, 3, 4, 5].map((i) => [vert(b, i).x, vert(b, i).y])).toEqual([
      [0, 0], [10, 0], [10, 5], [0, 0], [10, 5], [0, 5],
    ]);
    expect(vert(b, 1)).toMatchObject({ u: 1, v: 0, col: 0xff112233 });
    expect(vert(b, 2)).toMatchObject({ u: 1, v: 1 });
    expect(vert(b, 5)).toMatchObject({ u: 0, v: 1 });
  });

  it("相邻的同纹理同混合模式合并成一个批次，换纹理或换混合模式才新开", () => {
    const b = new SpriteBatch();
    const q = (tex: number, blend: number) => b.quad(tex, blend, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 1, 0xffffffff);
    q(1, BLEND_NORMAL);
    q(1, BLEND_NORMAL);
    q(1, BLEND_ADD);
    q(2, BLEND_ADD);
    q(2, BLEND_ADD);
    expect(b.calls).toEqual([
      { tex: 1, blend: BLEND_NORMAL, firstQuad: 0, quads: 2 },
      { tex: 1, blend: BLEND_ADD, firstQuad: 2, quads: 1 },
      { tex: 2, blend: BLEND_ADD, firstQuad: 3, quads: 2 },
    ]);
  });

  it("超过初始容量会自动扩容，之前的数据不丢", () => {
    const b = new SpriteBatch(2);
    for (let i = 0; i < 9; i++) b.quad(1, BLEND_NORMAL, i, 0, i + 1, 0, i + 1, 1, i, 1, 0, 0, 1, 1, i + 1);
    expect(b.quads).toBe(9);
    expect(vert(b, 0).x).toBe(0);
    expect(vert(b, 8 * 6).x).toBe(8);
    expect(vert(b, 8 * 6).col).toBe(9);
    expect(b.vertexView().length).toBe(9 * 6 * FLOATS_PER_VERTEX);
  });

  it("reset 清空计数和批次，容量保留", () => {
    const b = new SpriteBatch();
    b.quad(1, BLEND_NORMAL, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 1, 1);
    b.reset();
    expect(b.quads).toBe(0);
    expect(b.calls).toEqual([]);
    expect(b.vertexView().length).toBe(0);
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run tests/gfx-batch.test.ts`
Expected: FAIL，找不到 `../src/gfx/batch`。

- [ ] **Step 3: 写实现**

`client/src/gfx/batch.ts`：

```ts
// 一帧的顶点缓冲和绘制批次。纯数据，不碰 GL，所以能在 Node 里测。
// 每个顶点 20 字节：x、y、u、v 四个 float，加一个打包好的预乘 RGBA（Uint32，按 r,g,b,a 字节读）。
// 一个四边形 = 两个三角形 = 6 个顶点，不用索引缓冲（16 位索引有上限，没必要为它分页）。

export const BLEND_NORMAL = 0;
export const BLEND_ADD = 1;

export const FLOATS_PER_VERTEX = 5;
export const VERTS_PER_QUAD = 6;
const QUAD_FLOATS = FLOATS_PER_VERTEX * VERTS_PER_QUAD;

export interface DrawCall {
  tex: number;
  blend: number;
  /** 这个批次的第一个四边形在整帧里的序号。 */
  firstQuad: number;
  quads: number;
}

export class SpriteBatch {
  private f32: Float32Array;
  private u32: Uint32Array;
  private cap: number;
  quads = 0;
  readonly calls: DrawCall[] = [];

  constructor(capQuads = 2048) {
    this.cap = capQuads;
    const ab = new ArrayBuffer(capQuads * QUAD_FLOATS * 4);
    this.f32 = new Float32Array(ab);
    this.u32 = new Uint32Array(ab);
  }

  reset(): void {
    this.quads = 0;
    this.calls.length = 0;
  }

  private grow(): void {
    const cap = this.cap * 2;
    const ab = new ArrayBuffer(cap * QUAD_FLOATS * 4);
    const f32 = new Float32Array(ab);
    f32.set(this.f32);
    this.f32 = f32;
    this.u32 = new Uint32Array(ab);
    this.cap = cap;
  }

  /**
   * 追加一个四边形。四个角（x0,y0）…（x3,y3）依次是 左上、右上、右下、左下，
   * 纹理坐标 (u0,v0)–(u1,v1) 按同样的角顺序铺上去；rgba 是 packPremul 的结果。
   */
  quad(
    tex: number, blend: number,
    x0: number, y0: number, x1: number, y1: number, x2: number, y2: number, x3: number, y3: number,
    u0: number, v0: number, u1: number, v1: number,
    rgba: number,
  ): void {
    if (this.quads === this.cap) this.grow();
    const last = this.calls[this.calls.length - 1];
    if (last && last.tex === tex && last.blend === blend) last.quads++;
    else this.calls.push({ tex, blend, firstQuad: this.quads, quads: 1 });

    const f = this.f32;
    const u = this.u32;
    let o = this.quads * QUAD_FLOATS;
    const put = (x: number, y: number, uu: number, vv: number) => {
      f[o] = x;
      f[o + 1] = y;
      f[o + 2] = uu;
      f[o + 3] = vv;
      u[o + 4] = rgba;
      o += FLOATS_PER_VERTEX;
    };
    put(x0, y0, u0, v0);
    put(x1, y1, u1, v0);
    put(x2, y2, u1, v1);
    put(x0, y0, u0, v0);
    put(x2, y2, u1, v1);
    put(x3, y3, u0, v1);
    this.quads++;
  }

  /** 本帧已写入的顶点数据（给 gl.bufferData 用）。 */
  vertexView(): Float32Array {
    return this.f32.subarray(0, this.quads * QUAD_FLOATS);
  }

  /** 第 i 个顶点的打包颜色（测试用）。 */
  colorAt(vertex: number): number {
    return this.u32[vertex * FLOATS_PER_VERTEX + 4]!;
  }
}
```

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run tests/gfx-batch.test.ts`
Expected: 4 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add client/src/gfx/batch.ts client/tests/gfx-batch.test.ts
git commit -m "M1: gfx/batch 顶点缓冲与绘制批次

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 9: GLContext2D（Canvas2D 子集）

**Files:**
- Create: `client/src/gfx/context.ts`
- Test: `client/tests/gfx-context.test.ts`

- [ ] **Step 1: 写失败的测试**

```ts
import { describe, expect, it, vi } from "vitest";
import { BLEND_ADD, BLEND_NORMAL, FLOATS_PER_VERTEX, SpriteBatch } from "../src/gfx/batch";
import { GLContext2D, type FlushSink, type TexturePool } from "../src/gfx/context";

const WHITE = 1;
const DISC = 2;
const BEAM = 3;

function make() {
  const pool: TexturePool = {
    white: WHITE,
    disc: DISC,
    beam: BEAM,
    textureOf: (src) => (src as { id: number }).id,
  };
  const flushed: { quads: number; calls: number }[] = [];
  const sink = { cleared: 0, flush: (b: SpriteBatch) => void flushed.push({ quads: b.quads, calls: b.calls.length }), clear() { sink.cleared++; } };
  const batch = new SpriteBatch();
  const cv = { width: 400, height: 300, dataset: {} as Record<string, string> };
  const ctx = new GLContext2D(batch, pool, sink as unknown as FlushSink, cv);
  return { ctx, batch, flushed, sink, cv };
}
const pos = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  return [v[i * FLOATS_PER_VERTEX]!, v[i * FLOATS_PER_VERTEX + 1]!];
};
const uv = (b: SpriteBatch, i: number) => {
  const v = b.vertexView();
  return [v[i * FLOATS_PER_VERTEX + 2]!, v[i * FLOATS_PER_VERTEX + 3]!];
};

describe("GLContext2D.fillRect", () => {
  it("按当前变换把矩形变成画布像素坐标", () => {
    const { ctx, batch } = make();
    ctx.setTransform(4, 0, 0, 4, -8, -8);
    ctx.fillStyle = "#ff0000";
    ctx.fillRect(3, 5, 2, 1); // x: 4·3−8=4 … 4·5−8=12；y: 4·5−8=12 … 4·6−8=16
    expect(pos(batch, 0)).toEqual([4, 12]);
    expect(pos(batch, 2)).toEqual([12, 16]);
    expect(pos(batch, 5)).toEqual([4, 16]);
  });

  it("颜色按预乘打包：fillStyle 的透明度 × globalAlpha", () => {
    const { ctx, batch } = make();
    ctx.fillStyle = "rgba(10,20,30,0.5)";
    ctx.globalAlpha = 0.5; // A = 0.25 → r=3 g=5 b=8 a=64
    ctx.fillRect(0, 0, 1, 1);
    expect(batch.colorAt(0)).toBe(((64 << 24) | (8 << 16) | (5 << 8) | 3) >>> 0);
  });

  it("完全透明的矩形不入缓冲", () => {
    const { ctx, batch } = make();
    ctx.globalAlpha = 0;
    ctx.fillRect(0, 0, 5, 5);
    expect(batch.quads).toBe(0);
  });

  it("矩形用白色纹理；换成 lighter 混合会新开一个批次", () => {
    const { ctx, batch } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.fillRect(1, 0, 1, 1);
    ctx.globalCompositeOperation = "lighter";
    ctx.fillRect(2, 0, 1, 1);
    expect(batch.calls).toEqual([
      { tex: WHITE, blend: BLEND_NORMAL, firstQuad: 0, quads: 2 },
      { tex: WHITE, blend: BLEND_ADD, firstQuad: 2, quads: 1 },
    ]);
  });
});

describe("GLContext2D.drawImage", () => {
  const img = { id: 7, width: 100, height: 50 };

  it("三参数：按图片原尺寸画，纹理坐标铺满", () => {
    const { ctx, batch } = make();
    ctx.drawImage(img as never, 10, 20);
    expect(batch.calls[0]!.tex).toBe(7);
    expect(pos(batch, 0)).toEqual([10, 20]);
    expect(pos(batch, 2)).toEqual([110, 70]);
    expect(uv(batch, 0)).toEqual([0, 0]);
    expect(uv(batch, 2)).toEqual([1, 1]);
    expect(batch.colorAt(0)).toBe(0xffffffff);
  });

  it("五参数：缩放到目标矩形；globalAlpha 作用在整张图上", () => {
    const { ctx, batch } = make();
    ctx.globalAlpha = 0.5;
    ctx.drawImage(img as never, 0, 0, 200, 100);
    expect(pos(batch, 2)).toEqual([200, 100]);
    expect(batch.colorAt(0)).toBe(packHalf());
  });

  it("九参数：只取源矩形的一块", () => {
    const { ctx, batch } = make();
    ctx.drawImage(img as never, 5, 5, 20, 10, 0, 0, 40, 20);
    expect(uv(batch, 0)).toEqual([0.05, 0.1]);
    expect(uv(batch, 2)).toEqual([0.25, 0.3]);
    expect(pos(batch, 2)).toEqual([40, 20]);
  });
});

function packHalf() {
  // 白色 × A=0.5 → 每个字节 round(255·.5)=128
  return ((128 << 24) | (128 << 16) | (128 << 8) | 128) >>> 0;
}

describe("GLContext2D 变换栈", () => {
  it("save/restore 同时恢复变换、透明度、颜色、混合模式", () => {
    const { ctx, batch } = make();
    ctx.setTransform(2, 0, 0, 2, 0, 0);
    ctx.globalAlpha = 0.5;
    ctx.save();
    ctx.scale(0.25, 0.25);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "lighter";
    ctx.restore();
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(1, 1, 1, 1);
    expect(pos(batch, 0)).toEqual([2, 2]); // 还是 2 倍
    expect(batch.calls[0]!.blend).toBe(BLEND_NORMAL);
    expect(batch.colorAt(0)).toBe(packHalf());
  });

  it("scale 和 translate 按 Canvas 的语义叠加（局部坐标系）", () => {
    const { ctx, batch } = make();
    ctx.setTransform(4, 0, 0, 4, 100, 100);
    ctx.translate(2, 3); // e = 100 + 4·2, f = 100 + 4·3
    ctx.scale(0.5, 0.5); // 缩放系数 4 → 2
    ctx.fillRect(1, 1, 1, 1); // x = 2·1 + 108 = 110, y = 2·1 + 112 = 114
    expect(pos(batch, 0)).toEqual([110, 114]);
  });

  it("带旋转/斜切的 setTransform 直接报错（渲染代码没有用到）", () => {
    const { ctx } = make();
    expect(() => ctx.setTransform(1, 0.5, 0, 1, 0, 0)).toThrow(/旋转/);
  });
});

describe("GLContext2D 其它", () => {
  it("渐变和路径接口直接报错，提示改用 softDisc / headBeam", () => {
    const { ctx } = make();
    expect(() => ctx.createRadialGradient()).toThrow(/softDisc/);
    expect(() => ctx.createLinearGradient()).toThrow(/headBeam/);
    expect(() => ctx.beginPath()).toThrow();
  });

  it("clearRect 丢弃还没提交的内容并清屏", () => {
    const { ctx, batch, sink } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.clearRect(0, 0, 400, 300);
    expect(batch.quads).toBe(0);
    expect(sink.cleared).toBe(1);
  });

  it("softDisc 用柔边圆贴图，颜色是 rgb × 透明度 × globalAlpha", () => {
    const { ctx, batch } = make();
    ctx.softDisc(10, 10, 4, [255, 0, 0], 0.5);
    expect(batch.calls[0]!.tex).toBe(DISC);
    expect(pos(batch, 0)).toEqual([6, 6]);
    expect(pos(batch, 2)).toEqual([14, 14]);
    // 255·.5=127.5 → 128；a=round(.5·255)=128
    expect(batch.colorAt(0)).toBe(((128 << 24) | (0 << 16) | (0 << 8) | 128) >>> 0);
  });

  it("headBeam 用光束贴图，四个角点原样传入，纹理坐标沿长度方向 0→1", () => {
    const { ctx, batch } = make();
    ctx.headBeam([0, -1, 16, -3, 16, 3, 0, 1], 0.55);
    expect(batch.calls[0]!.tex).toBe(BEAM);
    expect(pos(batch, 0)).toEqual([0, -1]);
    expect(pos(batch, 1)).toEqual([16, -3]);
    expect(pos(batch, 2)).toEqual([16, 3]);
    expect(uv(batch, 0)[0]).toBe(0);
    expect(uv(batch, 1)[0]).toBe(1);
  });

  it("flush 提交给 sink，写统计到 canvas.dataset，然后清空批次", () => {
    const { ctx, batch, flushed, cv } = make();
    ctx.fillRect(0, 0, 1, 1);
    ctx.globalCompositeOperation = "lighter";
    ctx.fillRect(1, 0, 1, 1);
    ctx.flush();
    expect(flushed).toEqual([{ quads: 2, calls: 2 }]);
    expect(cv.dataset).toMatchObject({ quads: "2", calls: "2" });
    expect(batch.quads).toBe(0);
  });

  it("不认识的混合模式按普通处理，只警告一次", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const { ctx, batch } = make();
    ctx.globalCompositeOperation = "multiply";
    ctx.fillRect(0, 0, 1, 1);
    ctx.fillRect(1, 0, 1, 1);
    expect(batch.calls[0]!.blend).toBe(BLEND_NORMAL);
    expect(warn).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `npx vitest run tests/gfx-context.test.ts`
Expected: FAIL，找不到 `../src/gfx/context`。

- [ ] **Step 3: 写实现**

`client/src/gfx/context.ts`：

```ts
// GLContext2D：实现 CanvasRenderingContext2D 里夜晚场景每帧实际用到的那一小部分，
// 往 SpriteBatch 里写四边形，frame.ts 等绘制代码不用改。
// 不实现的（渐变、路径、旋转）直接抛错，宁可当场失败，也不要悄悄画错。

import { BLEND_ADD, BLEND_NORMAL, SpriteBatch } from "./batch";
import { packPremul, parseColor } from "./color";

/** GL 纹理池：把图片/画布变成纹理编号，并提供三张内置纹理。 */
export interface TexturePool {
  /** 1×1 白点：矩形用它。 */
  readonly white: number;
  /** 柔边圆：中心不透明，到边缘线性衰减到 0（白色，预乘）。 */
  readonly disc: number;
  /** 车头灯光束：沿长度方向 1 → 0.4（在 45% 处）→ 0 的透明度剖面（白色，预乘）。 */
  readonly beam: number;
  textureOf(src: object, w: number, h: number): number;
}

export interface FlushSink {
  flush(batch: SpriteBatch, width: number, height: number): void;
  clear(): void;
}

interface CanvasLike {
  width: number;
  height: number;
  dataset?: Record<string, string>;
}

interface Saved {
  a: number; d: number; e: number; f: number;
  alpha: number; fill: string; op: string;
}

/** 车头灯光束的着色（和原来渐变起点 rgba(255,240,190) 到 rgba(255,236,170) 的平均色接近）。 */
const BEAM_RGB: readonly [number, number, number] = [255, 238, 180];

export class GLContext2D {
  fillStyle = "#000000";
  globalAlpha = 1;
  globalCompositeOperation = "source-over";
  /** 总是最近邻（像素风）；属性只是为了让 `ctx.imageSmoothingEnabled = false` 这类赋值不报错。 */
  imageSmoothingEnabled = false;

  // 只支持缩放 + 平移：x' = a·x + e，y' = d·y + f
  private a = 1;
  private d = 1;
  private e = 0;
  private f = 0;
  private stack: Saved[] = [];
  private warnedOp = false;

  constructor(
    readonly batch: SpriteBatch,
    private pool: TexturePool,
    private sink: FlushSink,
    private cv: CanvasLike,
  ) {}

  private blend(): number {
    const op = this.globalCompositeOperation;
    if (op === "lighter") return BLEND_ADD;
    if (op !== "source-over" && !this.warnedOp) {
      this.warnedOp = true;
      console.warn(`gfx: 不支持的混合模式 "${op}"，按普通处理`);
    }
    return BLEND_NORMAL;
  }

  save(): void {
    this.stack.push({ a: this.a, d: this.d, e: this.e, f: this.f, alpha: this.globalAlpha, fill: this.fillStyle, op: this.globalCompositeOperation });
  }

  restore(): void {
    const s = this.stack.pop();
    if (!s) return;
    this.a = s.a; this.d = s.d; this.e = s.e; this.f = s.f;
    this.globalAlpha = s.alpha; this.fillStyle = s.fill; this.globalCompositeOperation = s.op;
  }

  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void {
    if (b !== 0 || c !== 0) throw new Error("GLContext2D 不支持旋转和斜切");
    this.a = a; this.d = d; this.e = e; this.f = f;
  }

  scale(sx: number, sy: number): void {
    this.a *= sx;
    this.d *= sy;
  }

  translate(tx: number, ty: number): void {
    this.e += this.a * tx;
    this.f += this.d * ty;
  }

  fillRect(x: number, y: number, w: number, h: number): void {
    const [r, g, b, a] = parseColor(this.fillStyle);
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const x0 = this.a * x + this.e;
    const y0 = this.d * y + this.f;
    const x1 = this.a * (x + w) + this.e;
    const y1 = this.d * (y + h) + this.f;
    this.batch.quad(this.pool.white, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1, 0, 0, 1, 1, packPremul(r, g, b, A));
  }

  /** 只支持整幅清屏（frame.ts 每帧开头清一次）。 */
  clearRect(_x: number, _y: number, _w: number, _h: number): void {
    this.batch.reset();
    this.sink.clear();
  }

  drawImage(img: { width: number; height: number }, ...r: number[]): void {
    let sx = 0, sy = 0, sw = img.width, sh = img.height, dx: number, dy: number, dw: number, dh: number;
    if (r.length === 2) {
      [dx, dy] = r as [number, number];
      dw = img.width;
      dh = img.height;
    } else if (r.length === 4) {
      [dx, dy, dw, dh] = r as [number, number, number, number];
    } else if (r.length === 8) {
      [sx, sy, sw, sh, dx, dy, dw, dh] = r as [number, number, number, number, number, number, number, number];
    } else {
      throw new Error(`GLContext2D.drawImage 不支持 ${r.length + 1} 个参数`);
    }
    if (this.globalAlpha <= 0) return;
    const tex = this.pool.textureOf(img, img.width, img.height);
    const x0 = this.a * dx + this.e;
    const y0 = this.d * dy + this.f;
    const x1 = this.a * (dx + dw) + this.e;
    const y1 = this.d * (dy + dh) + this.f;
    this.batch.quad(
      tex, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1,
      sx / img.width, sy / img.height, (sx + sw) / img.width, (sy + sh) / img.height,
      packPremul(255, 255, 255, this.globalAlpha),
    );
  }

  /** 柔边圆光斑：中心不透明度 a，到半径 r 线性衰减到 0。 */
  softDisc(x: number, y: number, r: number, rgb: readonly [number, number, number], a: number): void {
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const x0 = this.a * (x - r) + this.e;
    const y0 = this.d * (y - r) + this.f;
    const x1 = this.a * (x + r) + this.e;
    const y1 = this.d * (y + r) + this.f;
    this.batch.quad(this.pool.disc, this.blend(), x0, y0, x1, y0, x1, y1, x0, y1, 0, 0, 1, 1, packPremul(rgb[0], rgb[1], rgb[2], A));
  }

  /**
   * 车头灯光束：corners 是四个角点（x0,y0,…,x3,y3），前两个角在车头、后两个在光束末端，
   * 纹理坐标沿长度方向 0（车头）→ 1（末端），透明度剖面烘焙在光束纹理里。
   */
  headBeam(corners: readonly number[], a: number): void {
    const A = a * this.globalAlpha;
    if (A <= 0) return;
    const p = (i: number) => [this.a * corners[i * 2]! + this.e, this.d * corners[i * 2 + 1]! + this.f] as const;
    const [x0, y0] = p(0);
    const [x1, y1] = p(1);
    const [x2, y2] = p(2);
    const [x3, y3] = p(3);
    this.batch.quad(this.pool.beam, this.blend(), x0, y0, x1, y1, x2, y2, x3, y3, 0, 0, 1, 1, packPremul(BEAM_RGB[0], BEAM_RGB[1], BEAM_RGB[2], A));
  }

  /** 提交本帧、写统计、清空批次。NightRenderer.render 末尾调用。 */
  flush(): void {
    const quads = this.batch.quads;
    const calls = this.batch.calls.length;
    this.sink.flush(this.batch, this.cv.width, this.cv.height);
    if (this.cv.dataset) {
      this.cv.dataset.quads = String(quads);
      this.cv.dataset.calls = String(calls);
    }
    this.batch.reset();
  }

  // 渐变和路径：渲染代码已全部改成 softDisc / headBeam，剩下的调用一律当场失败。
  createRadialGradient(..._a: number[]): never {
    throw new Error("GLContext2D 不支持径向渐变：请改用 softDisc");
  }
  createLinearGradient(..._a: number[]): never {
    throw new Error("GLContext2D 不支持线性渐变：请改用 headBeam");
  }
  beginPath(): never {
    throw new Error("GLContext2D 不支持路径");
  }
}
```

- [ ] **Step 4: 跑测试确认通过**

Run: `npx vitest run tests/gfx-context.test.ts`
Expected: 全部 PASS（15 个）。

- [ ] **Step 5: 提交**

```bash
git add client/src/gfx/context.ts client/tests/gfx-context.test.ts
git commit -m "M1: GLContext2D，实现夜晚场景用到的 Canvas2D 子集

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 10: GLRenderer（着色器、纹理、真实 GL 调用）

这一层调用真实的 WebGL，没法在 Node 里单测，用 Task 14 在浏览器里的对照脚本验证。所以代码要写得小、直，不做多余的事。

**Files:**
- Create: `client/src/gfx/gl.ts`

- [ ] **Step 1: 写实现**

`client/src/gfx/gl.ts`：

```ts
// GLRenderer：把 SpriteBatch 画到 WebGL 上。三张内置纹理（白点、柔边圆、车头灯光束）+ 按需上传的画布纹理。
// 上下文丢失（手机切后台常见）时：停止绘制，恢复后重建程序和纹理，并把还活着的画布重新上传。

import { BLEND_ADD, FLOATS_PER_VERTEX, VERTS_PER_QUAD, type SpriteBatch } from "./batch";
import type { FlushSink, TexturePool } from "./context";

const VS = `
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_col;
uniform vec2 u_size;
varying vec2 v_uv;
varying vec4 v_col;
void main() {
  vec2 p = a_pos / u_size * 2.0 - 1.0;
  gl_Position = vec4(p.x, -p.y, 0.0, 1.0);
  v_uv = a_uv;
  v_col = a_col;
}`;

// 底图是 1200×1500 级别的大纹理：纹理坐标必须 highp，否则 mediump 的精度会让 1:1 的像素风错位。
const FS = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
varying vec2 v_uv;
varying vec4 v_col;
void main() {
  gl_FragColor = texture2D(u_tex, v_uv) * v_col;
}`;

const STRIDE = FLOATS_PER_VERTEX * 4;

type WeakLike = { deref(): object | undefined };
const weak = (o: object): WeakLike => (typeof WeakRef === "function" ? new WeakRef(o) : { deref: () => o });

interface Source {
  ref: WeakLike;
  w: number;
  h: number;
}

/** 透明度剖面：沿长度 0→0.45 从 1 降到 0.4，0.45→1 从 0.4 降到 0（和原渐变 .55 / .22 / 0 三个色标一致）。 */
const beamProfile = (u: number) => (u <= 0.45 ? 1 - 0.6 * (u / 0.45) : 0.4 * (1 - (u - 0.45) / 0.55));

export class GLRenderer implements TexturePool, FlushSink {
  white = 0;
  disc = 0;
  beam = 0;
  lost = false;

  private prog!: WebGLProgram;
  private vbo!: WebGLBuffer;
  private aPos = 0;
  private aUv = 0;
  private aCol = 0;
  private uSize: WebGLUniformLocation | null = null;
  private uTex: WebGLUniformLocation | null = null;
  private texs = new Map<number, WebGLTexture>();
  private ids = new WeakMap<object, number>();
  private sources = new Map<number, Source>();
  private next = 1;

  constructor(private cv: HTMLCanvasElement, private gl: WebGLRenderingContext) {
    this.init();
    cv.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.lost = true;
    });
    cv.addEventListener("webglcontextrestored", () => {
      this.init();
      this.reuploadSources();
      this.lost = false;
    });
  }

  private init(): void {
    const gl = this.gl;
    this.texs.clear();
    const compile = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(`着色器编译失败：${gl.getShaderInfoLog(s)}`);
      return s;
    };
    const prog = gl.createProgram()!;
    gl.attachShader(prog, compile(gl.VERTEX_SHADER, VS));
    gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(`着色器链接失败：${gl.getProgramInfoLog(prog)}`);
    this.prog = prog;
    this.aPos = gl.getAttribLocation(prog, "a_pos");
    this.aUv = gl.getAttribLocation(prog, "a_uv");
    this.aCol = gl.getAttribLocation(prog, "a_col");
    this.uSize = gl.getUniformLocation(prog, "u_size");
    this.uTex = gl.getUniformLocation(prog, "u_tex");
    this.vbo = gl.createBuffer()!;

    // 内置纹理的编号固定，恢复上下文后保持不变
    this.white = 1;
    this.disc = 2;
    this.beam = 3;
    this.next = Math.max(this.next, 4);
    this.uploadBytes(this.white, 1, 1, new Uint8Array([255, 255, 255, 255]), false);

    const D = 64;
    const disc = new Uint8Array(D * D * 4);
    for (let y = 0; y < D; y++) {
      for (let x = 0; x < D; x++) {
        const dx = (x + 0.5) / D * 2 - 1;
        const dy = (y + 0.5) / D * 2 - 1;
        const a = Math.max(0, 1 - Math.sqrt(dx * dx + dy * dy));
        const v = Math.round(a * 255);
        disc.set([v, v, v, v], (y * D + x) * 4); // 白色，预乘
      }
    }
    this.uploadBytes(this.disc, D, D, disc, true);

    const BW = 64;
    const BH = 2;
    const beam = new Uint8Array(BW * BH * 4);
    for (let y = 0; y < BH; y++) {
      for (let x = 0; x < BW; x++) {
        const v = Math.round(beamProfile((x + 0.5) / BW) * 255);
        beam.set([v, v, v, v], (y * BW + x) * 4);
      }
    }
    this.uploadBytes(this.beam, BW, BH, beam, true);
  }

  private bindTexture(id: number): WebGLTexture {
    const gl = this.gl;
    let t = this.texs.get(id);
    if (!t) {
      t = gl.createTexture()!;
      this.texs.set(id, t);
    }
    gl.bindTexture(gl.TEXTURE_2D, t);
    return t;
  }

  private setParams(linear: boolean): void {
    const gl = this.gl;
    const f = linear ? gl.LINEAR : gl.NEAREST;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, f);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, f);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  private uploadBytes(id: number, w: number, h: number, data: Uint8Array, linear: boolean): void {
    const gl = this.gl;
    this.bindTexture(id);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); // 数据本来就是预乘的
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    this.setParams(linear);
  }

  private uploadSource(id: number, src: object): void {
    const gl = this.gl;
    this.bindTexture(id);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); // 画布是非预乘的，上传时预乘，和 Canvas2D 内部一致
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src as TexImageSource);
    this.setParams(false);
  }

  /** 把画布/图片变成纹理编号；同一个对象只上传一次，尺寸变了才重传。 */
  textureOf(src: object, w: number, h: number): number {
    let id = this.ids.get(src);
    const known = id === undefined ? undefined : this.sources.get(id);
    if (id !== undefined && known && known.w === w && known.h === h) return id;
    if (id === undefined) {
      id = this.next++;
      this.ids.set(src, id);
      this.purgeDead();
    }
    this.sources.set(id, { ref: weak(src), w, h });
    if (!this.lost) this.uploadSource(id, src);
    return id;
  }

  /** 季节切换会重建底图，旧画布被回收后别让纹理一直占着显存。 */
  private purgeDead(): void {
    if (this.sources.size < 16) return;
    for (const [id, s] of this.sources) {
      if (s.ref.deref() === undefined) {
        const t = this.texs.get(id);
        if (t) this.gl.deleteTexture(t);
        this.texs.delete(id);
        this.sources.delete(id);
      }
    }
  }

  private reuploadSources(): void {
    for (const [id, s] of this.sources) {
      const src = s.ref.deref();
      if (src) this.uploadSource(id, src);
      else this.sources.delete(id);
    }
  }

  clear(): void {
    if (this.lost) return;
    const gl = this.gl;
    gl.viewport(0, 0, this.cv.width, this.cv.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
  }

  flush(batch: SpriteBatch, width: number, height: number): void {
    if (this.lost || batch.quads === 0) return;
    const gl = this.gl;
    gl.viewport(0, 0, width, height);
    gl.useProgram(this.prog);
    gl.uniform2f(this.uSize, width, height);
    gl.uniform1i(this.uTex, 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.enable(gl.BLEND);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.bufferData(gl.ARRAY_BUFFER, batch.vertexView(), gl.STREAM_DRAW);
    gl.enableVertexAttribArray(this.aPos);
    gl.vertexAttribPointer(this.aPos, 2, gl.FLOAT, false, STRIDE, 0);
    gl.enableVertexAttribArray(this.aUv);
    gl.vertexAttribPointer(this.aUv, 2, gl.FLOAT, false, STRIDE, 8);
    gl.enableVertexAttribArray(this.aCol);
    gl.vertexAttribPointer(this.aCol, 4, gl.UNSIGNED_BYTE, true, STRIDE, 16);

    let blend = -1;
    for (const c of batch.calls) {
      const t = this.texs.get(c.tex);
      if (!t) continue;
      if (c.blend !== blend) {
        blend = c.blend;
        // 预乘 alpha：普通 = ONE, ONE_MINUS_SRC_ALPHA；Canvas 的 lighter = ONE, ONE
        gl.blendFunc(gl.ONE, blend === BLEND_ADD ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
      }
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.drawArrays(gl.TRIANGLES, c.firstQuad * VERTS_PER_QUAD, c.quads * VERTS_PER_QUAD);
    }
  }
}
```

- [ ] **Step 2: 类型检查**

Run: `npx tsc --noEmit`
Expected: 无输出。

- [ ] **Step 3: 提交**

```bash
git add client/src/gfx/gl.ts
git commit -m "M1: GLRenderer，WebGL 精灵合批绘制与上下文丢失恢复

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 11: createDrawContext 工厂

**Files:**
- Create: `client/src/gfx/index.ts`

- [ ] **Step 1: 写实现**

`client/src/gfx/index.ts`：

```ts
// 给一块画布选绘制上下文：优先 WebGL（GLContext2D），拿不到就退回原生 Canvas2D。
// 同一块画布只创建一次（main.ts 里背景和夜晚两个 NightRenderer 共用同一块画布）。

import { SpriteBatch } from "./batch";
import { GLContext2D } from "./context";
import { GLRenderer } from "./gl";

export type GfxKind = "gl" | "2d";

export interface DrawContext {
  ctx: CanvasRenderingContext2D;
  kind: GfxKind;
}

const made = new WeakMap<HTMLCanvasElement, DrawContext>();

export function createDrawContext(cv: HTMLCanvasElement, opts: { force?: GfxKind } = {}): DrawContext {
  const hit = made.get(cv);
  if (hit) return hit;
  let out: DrawContext | null = null;
  if (opts.force !== "2d") {
    const gl = cv.getContext("webgl", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
    }) as WebGLRenderingContext | null;
    if (gl) {
      const renderer = new GLRenderer(cv, gl);
      const ctx = new GLContext2D(new SpriteBatch(), renderer, renderer, cv);
      out = { ctx: ctx as unknown as CanvasRenderingContext2D, kind: "gl" };
    } else if (opts.force === "gl") {
      throw new Error("要求使用 WebGL，但这块画布拿不到 WebGL 上下文");
    }
  }
  if (!out) out = { ctx: cv.getContext("2d")!, kind: "2d" };
  if (cv.dataset) cv.dataset.gfx = out.kind;
  made.set(cv, out);
  return out;
}
```

- [ ] **Step 2: 类型检查**

Run: `npx tsc --noEmit`
Expected: 无输出。

- [ ] **Step 3: 提交**

```bash
git add client/src/gfx/index.ts
git commit -m "M1: createDrawContext，优先 WebGL、退回 Canvas2D

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 12: 渲染代码里的渐变改成 softDisc / headBeam，帧末提交

**Files:**
- Modify: `client/src/art/pixel.ts`
- Modify: `client/src/render/frame.ts`

- [ ] **Step 1: pixel.ts 加辅助函数**

在 `export type Ctx2D = CanvasRenderingContext2D;`（第 15 行）后面加：

```ts
/** GL 绘制上下文额外提供的能力；真正的 Canvas2D 上下文没有，调用前先探测，探测不到就走原来的渐变代码。 */
export interface GfxExt {
  softDisc(x: number, y: number, r: number, rgb: readonly [number, number, number], a: number): void;
  headBeam(corners: readonly number[], a: number): void;
  flush(): void;
}
const ext = (c: Ctx2D) => c as unknown as Partial<GfxExt>;

/** 柔边圆光斑：中心不透明度 a，到半径 r 线性衰减到 0（雾、警灯光晕）。 */
export function softDisc(c: Ctx2D, x: number, y: number, r: number, rgb: readonly [number, number, number], a: number) {
  const e = ext(c);
  if (e.softDisc) {
    e.softDisc(x, y, r, rgb, a);
    return;
  }
  const gr = c.createRadialGradient(x, y, 0, x, y, r);
  gr.addColorStop(0, `rgba(${rgb[0]},${rgb[1]},${rgb[2]},${a})`);
  gr.addColorStop(1, `rgba(${rgb[0]},${rgb[1]},${rgb[2]},0)`);
  c.fillStyle = gr;
  c.fillRect(x - r, y - r, r * 2, r * 2);
}

/** 提交本帧（GL 上下文才有；Canvas2D 是立即绘制，什么都不用做）。 */
export function gfxFlush(c: Ctx2D) {
  ext(c).flush?.();
}
```

- [ ] **Step 2: 警灯光晕**

`pixel.ts` 里 `drawPoliceLights` 末尾（约第 276–288 行）的这一段：

```ts
  if (glowK > 0.02 && (redOn || blueOn)) {
    const gx = hor ? x0 + along + 0.5 : x0 + 1.5;
    const gy = hor ? y0 + 1.5 : y0 + along + 0.5;
    const gr = c.createRadialGradient(gx, gy, 0, gx, gy, 9);
    const rgb = redOn ? "255,42,58" : "47,123,255";
    gr.addColorStop(0, `rgba(${rgb},${0.55 * glowK})`);
    gr.addColorStop(1, `rgba(${rgb},0)`);
    c.fillStyle = gr;
    c.fillRect(gx - 9, gy - 9, 18, 18);
  }
```

改成：

```ts
  if (glowK > 0.02 && (redOn || blueOn)) {
    const gx = hor ? x0 + along + 0.5 : x0 + 1.5;
    const gy = hor ? y0 + 1.5 : y0 + along + 0.5;
    softDisc(c, gx, gy, 9, redOn ? [255, 42, 58] : [47, 123, 255], 0.55 * glowK);
  }
```

- [ ] **Step 3: 车头灯**

`pixel.ts` 的 `headlight`，在算出 `ex`、`ey` 之后（`const ey = ...;` 这一行之后）、`const gr = c.createLinearGradient(...)` 之前插入：

```ts
  const e = ext(c);
  if (e.headBeam) {
    e.headBeam(
      hor ? [hx, hy - W0, ex, ey - W1, ex, ey + W1, hx, hy + W0] : [hx - W0, hy, ex - W1, ey, ex + W1, ey, hx + W0, hy],
      0.55 * k,
    );
    return;
  }
```

后面原有的渐变和路径代码不动，它们现在只有 Canvas2D 路径会走到。

- [ ] **Step 4: frame.ts 的雾**

`frame.ts` 顶部 import 里把 `softDisc`、`gfxFlush` 加进从 `"../art/pixel"` 取的名字（Task 2 搬迁后路径是 `../art/pixel`）。把雾的这一段（约第 755–762 行）：

```ts
        const gr = c.createRadialGradient(fx, fy, 0, fx, fy, 70);
        gr.addColorStop(0, "rgba(170,180,205,.24)");
        gr.addColorStop(1, "rgba(170,180,205,0)");
        c.fillStyle = gr;
        c.fillRect(fx - 70, fy - 70, 140, 140);
```

改成：

```ts
        softDisc(c, fx, fy, 70, [170, 180, 205], 0.24);
```

- [ ] **Step 5: frame.ts 帧末提交**

`NightRenderer.render()` 最后一行 `this.drawFx(now, wx);`（约第 672 行）后面加：

```ts
    gfxFlush(c);
```

- [ ] **Step 6: 验证 2D 路径完全没变**

Run: `npx tsc --noEmit && npx vitest run`
Expected: 全部通过。**2D 路径的绘制调用和之前逐条一致**（`softDisc` 的回退分支就是原来的渐变代码；`gfxFlush` 在原生上下文上什么都不做），所以不应有任何测试变化。

- [ ] **Step 7: 确认每帧路径上不再有渐变和路径调用**

Run: `grep -nE "createRadialGradient|createLinearGradient|beginPath|\.moveTo\(|\.lineTo\(" src/render/*.ts src/art/pixel.ts src/art/sprites4x.ts`
Expected: 只剩 `pixel.ts` 里的三处回退代码：`softDisc` 里的 `createRadialGradient`，`headlight` 回退分支里的 `createLinearGradient`、`beginPath`、`moveTo`、`lineTo`。`frame.ts`、`garage.ts`、`people.ts`、`parking.ts`、`sprites4x.ts` 里应该没有。

- [ ] **Step 8: 提交**

```bash
git add client/src/art/pixel.ts client/src/render/frame.ts
git commit -m "M1: 车头灯、警灯光晕、雾改走 softDisc/headBeam，帧末 gfxFlush

2D 路径保持原来的渐变代码，画面不变。

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 13: 入口改用 createDrawContext

**Files:**
- Modify: `client/src/main.ts`（两处 `new NightRenderer(cv, cv.getContext("2d")!, ...)`，约第 1242、1324 行）
- Modify: `client/src/lab/w4.ts`（两处，约第 112、202 行）

- [ ] **Step 1: main.ts**

顶部 import 区加：

```ts
import { createDrawContext, type GfxKind } from "./gfx";
```

在 `main.ts` 里模块级（靠近其它模块级常量的地方）加：

```ts
/** `?gfx=gl|2d` 强制选绘制后端，方便对照和排查；不写就自动（优先 WebGL）。 */
const gfxForce: GfxKind | undefined = (() => {
  const v = new URLSearchParams(location.search).get("gfx");
  return v === "gl" || v === "2d" ? v : undefined;
})();
```

两处创建渲染器：

```ts
const renderer = new NightRenderer(cv, cv.getContext("2d")!, city, layers, worldMargin);
```

都改成：

```ts
const renderer = new NightRenderer(cv, createDrawContext(cv, { force: gfxForce }).ctx, city, layers, worldMargin);
```

（两处在同一块画布上，`createDrawContext` 对同一块画布只创建一次，第二次返回同一个。）

- [ ] **Step 2: w4.ts**

顶部加 `import { createDrawContext } from "../gfx";`，两处 `new NightRenderer(cv, cv.getContext("2d")!, city, buildCity(city, "winter"))` 改成 `new NightRenderer(cv, createDrawContext(cv).ctx, city, buildCity(city, "winter"))`。

- [ ] **Step 3: 验证**

Run: `npx tsc --noEmit && npx vitest run && npm run build`
Expected: 全部通过。

- [ ] **Step 4: 提交**

```bash
git add client/src/main.ts client/src/lab/w4.ts
git commit -m "M1: 入口用 createDrawContext 创建夜晚渲染器，?gfx=gl|2d 可强制

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 14: 对照实验页与像素对照脚本

同一帧画面，分别用 Canvas2D 和 WebGL 画一遍，比较像素。**这一步才真正证明渲染器是对的。**

**Files:**
- Create: `client/gfx-lab.html`
- Create: `client/src/lab/gfx.ts`
- Create: `client/scripts/gfx-parity.mjs`

- [ ] **Step 1: 实验页**

`client/gfx-lab.html`：

```html
<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<title>gfx 对照（开发用）</title>
<style>body{margin:0;background:#101418}canvas{display:block;image-rendering:pixelated}</style>
</head>
<body>
<canvas id="cv"></canvas>
<script type="module" src="/src/lab/gfx.ts"></script>
</body>
</html>
```

`client/src/lab/gfx.ts`：

```ts
// gfx 对照台（开发用，不进正式构建）：固定随机种子，用真实 wasm 模拟到夜里，渲染一帧。
// 页面：/gfx-lab.html?gfx=2d|gl 。window.__gfx.capture() 重新渲染最后一帧并立刻把画布导出成 PNG
// （WebGL 画布不保留绘制缓冲，必须在同一个任务里读）。
// 玩法配置直接读仓库里的 config/gameplay.jsonc，不依赖后端。

import "../platform/register-web";
import type { Snapshot } from "../core/api/gen";
import { buildCityHD } from "../art/cityHD";
import type { CityData } from "../art/city";
import { createDrawContext, type GfxKind } from "../gfx";
import { EDGE_MARGIN_TILES, NightRenderer } from "../render/frame";
// @ts-ignore vite 的 ?raw 导入；有没有 vite/client 类型声明都不影响
import defaultConfig from "../../../config/gameplay.jsonc?raw";

function mulberry32(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Sim {
  default: () => Promise<unknown>;
  install_config: (c: string) => string;
  new_state_json: () => string;
  new_night: (state: string, ctx: string, seed: number) => void;
  tick: () => boolean;
  snapshot_json: () => string;
  city_json: () => string;
}

async function main() {
  const q = new URLSearchParams(location.search);
  const force = (q.get("gfx") as GfxKind | null) ?? undefined;
  Math.random = mulberry32(12345); // 车流、烟雾、雨丝都用 Math.random；种子固定两边才可比

  const sim = (await import("../wasm/web/sim.js")) as unknown as Sim;
  await sim.default();
  sim.install_config(defaultConfig as string);
  const city = JSON.parse(sim.city_json()) as CityData;
  sim.new_night(sim.new_state_json(), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), 20261121);
  for (let i = 0; i < 1200; i++) sim.tick(); // 18:00 + 1200×0.25 分钟 ≈ 23:00，已经天黑，有订单有司机
  const snap = JSON.parse(sim.snapshot_json()) as Snapshot;

  const cv = document.getElementById("cv") as HTMLCanvasElement;
  const { ctx, kind } = createDrawContext(cv, { force });
  const renderer = new NightRenderer(cv, ctx, city, buildCityHD(city, snap.season, EDGE_MARGIN_TILES), EDGE_MARGIN_TILES);
  renderer.startNight(snap.season, snap.wx);

  const frame = (i: number) =>
    renderer.render(1000 + i * 16, snap, snap.season, snap.wx, snap.dark, snap.car, null);
  for (let i = 0; i < 90; i++) frame(i); // 先跑 90 帧，让车流铺开

  (window as unknown as { __gfx: unknown }).__gfx = {
    kind,
    capture() {
      frame(90);
      return { url: cv.toDataURL("image/png"), width: cv.width, height: cv.height, quads: cv.dataset.quads ?? null, calls: cv.dataset.calls ?? null };
    },
  };
  document.documentElement.dataset.ready = "1";
}

void main();
```

- [ ] **Step 2: 对照脚本**

`client/scripts/gfx-parity.mjs`：

```js
// 同一帧画面，Canvas2D 和 WebGL 各画一遍，比像素。
// 先在 client/ 下起开发服务器：npm run dev -- --port 5198 --strictPort
// 再跑：node scripts/gfx-parity.mjs [输出目录] [基础地址]
// 阈值是首次实测前的预设：超限时先看输出目录里的 diff 图找原因，不要直接放宽阈值；
// 只有找到并解释了差异来源（例如矩形边缘的抗锯齿）才调整，并在提交说明里写清原因。
import { chromium } from "playwright-core";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const OUT = process.argv[2] ?? join(here, "..", "..", ".beluga", "reports", "gfx-parity");
const BASE = process.argv[3] ?? "http://localhost:5198";
mkdirSync(OUT, { recursive: true });

const MAX_BAD_FRACTION = 0.01; // 任一通道差超过 24 的像素占比
const MAX_MEAN_ABS = 1.0; // 平均每通道绝对差（0–255）
const CHANNEL_TOL = 24;

const chromePath = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const browser = await chromium.launch({
  headless: true,
  ...(existsSync(chromePath) ? { executablePath: chromePath } : {}),
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

async function capture(kind) {
  const page = await (await browser.newContext({ viewport: { width: 1400, height: 1700 } })).newPage();
  page.on("pageerror", (e) => console.error(`[${kind}] pageerror:`, e));
  page.on("console", (m) => { if (m.type() === "error") console.error(`[${kind}] console:`, m.text()); });
  await page.goto(`${BASE}/gfx-lab.html?gfx=${kind}`, { waitUntil: "networkidle" });
  await page.waitForSelector("html[data-ready='1']", { timeout: 60000 });
  const r = await page.evaluate(() => window.__gfx.capture());
  const actual = await page.evaluate(() => window.__gfx.kind);
  if (actual !== kind) throw new Error(`要 ${kind}，实际是 ${actual}（WebGL 不可用？）`);
  writeFileSync(join(OUT, `${kind}.png`), Buffer.from(r.url.split(",")[1], "base64"));
  await page.context().close();
  return r;
}

try {
  const a = await capture("2d");
  const b = await capture("gl");
  console.log(`2d: ${a.width}×${a.height}`);
  console.log(`gl: ${b.width}×${b.height}  四边形 ${b.quads}  绘制次数 ${b.calls}`);
  if (a.width !== b.width || a.height !== b.height) throw new Error("两边画布尺寸不同");

  // 在浏览器里算差异（不用在 Node 里解码 PNG）
  const page = await (await browser.newContext()).newPage();
  const m = await page.evaluate(async ({ u1, u2, tol }) => {
    const load = (u) => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = rej; i.src = u; });
    const [i1, i2] = await Promise.all([load(u1), load(u2)]);
    const w = i1.width, h = i1.height;
    const px = (img) => { const c = document.createElement("canvas"); c.width = w; c.height = h; const x = c.getContext("2d"); x.drawImage(img, 0, 0); return x.getImageData(0, 0, w, h).data; };
    const d1 = px(i1), d2 = px(i2);
    const out = document.createElement("canvas"); out.width = w; out.height = h;
    const ox = out.getContext("2d"); const od = ox.createImageData(w, h);
    let bad = 0, sum = 0;
    for (let i = 0; i < d1.length; i += 4) {
      const dr = Math.abs(d1[i] - d2[i]), dg = Math.abs(d1[i + 1] - d2[i + 1]), db = Math.abs(d1[i + 2] - d2[i + 2]);
      const mx = Math.max(dr, dg, db);
      sum += dr + dg + db;
      if (mx > tol) bad++;
      od.data[i] = Math.min(255, mx * 4); od.data[i + 1] = 0; od.data[i + 2] = 0; od.data[i + 3] = 255;
    }
    ox.putImageData(od, 0, 0);
    return { badFraction: bad / (w * h), meanAbs: sum / (w * h * 3), diff: out.toDataURL("image/png") };
  }, { u1: `data:image/png;base64,${(await import("node:fs")).readFileSync(join(OUT, "2d.png")).toString("base64")}`, u2: `data:image/png;base64,${(await import("node:fs")).readFileSync(join(OUT, "gl.png")).toString("base64")}`, tol: CHANNEL_TOL });
  writeFileSync(join(OUT, "diff.png"), Buffer.from(m.diff.split(",")[1], "base64"));

  console.log(`差异像素占比 ${(m.badFraction * 100).toFixed(3)}%（阈值 ${MAX_BAD_FRACTION * 100}%）`);
  console.log(`平均每通道绝对差 ${m.meanAbs.toFixed(3)}（阈值 ${MAX_MEAN_ABS}）`);
  console.log(`图片：${OUT}/{2d,gl,diff}.png`);
  if (m.badFraction > MAX_BAD_FRACTION || m.meanAbs > MAX_MEAN_ABS) {
    console.error("对照未通过：看 diff.png（红色越亮差得越多）");
    process.exitCode = 1;
  } else {
    console.log("对照通过");
  }
} finally {
  await browser.close();
}
```

- [ ] **Step 3: 类型检查与构建**

Run: `npx tsc --noEmit && npm run build`
Expected: 无错误。`gfx-lab.html` 不在 vite 的构建入口里（和其它 `*-lab.html` 一样只给开发服务器用）。

- [ ] **Step 4: 跑对照**

后台起开发服务器：`npm run dev -- --port 5198 --strictPort`。然后：

Run: `node scripts/gfx-parity.mjs`
Expected: 打印两边画布尺寸（1216×1536 附近）、`四边形 N 绘制次数 M`、差异像素占比和平均差异，最后输出 `对照通过`，退出码 0。

**如果没通过**，按下面顺序查，不要先放宽阈值：
1. 看 `diff.png`：差异集中在哪里。
2. 差异在底图整体（大面积红）：多半是纹理上传的预乘或坐标偏移，检查 `uploadSource` 的 `UNPACK_PREMULTIPLY_ALPHA_WEBGL` 和 `GLContext2D.drawImage` 的 uv。
3. 差异只在夜色和发光层：检查混合模式对应关系（`lighter` ↔ `ONE, ONE`）和 `globalAlpha` 是否乘进了顶点色。
4. 差异只在细小的矩形边缘（散点）：这是 Canvas2D 对非整数坐标矩形做抗锯齿、GL 不做造成的，量级小；确认后可以把阈值调到实测值上方一点点，并在提交说明里写明原因和实测数字。
5. 脚本报「要 gl，实际是 2d」：本机 Chrome 的 WebGL 不可用，换 `--use-gl=angle` 之类的参数试，或用 `playwright-core` 自带的 Chromium。

把 `四边形` 和 `绘制次数` 两个数字记下来，Task 15 要写进设计文档（M2 靠它们决定要不要做图集）。

- [ ] **Step 5: 提交**

```bash
git add client/gfx-lab.html client/src/lab/gfx.ts client/scripts/gfx-parity.mjs
git commit -m "M1: gfx 对照实验页与像素对照脚本

固定随机种子，同一帧夜景分别用 Canvas2D 和 WebGL 渲染，在浏览器里比像素并输出 diff 图。

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

### Task 15: M1 验收，设计文档修订

- [ ] **Step 1: 完整前端检查**

```bash
cd client && npx tsc --noEmit && npx vitest run && npm run build
```
Expected: 全部通过；vitest 数量 = M0 的 359 + 8（color）+ 4（batch）+ 15（context）= 386。

- [ ] **Step 2: 浏览器里肉眼看一遍**

开发服务器已在跑。分别打开 `http://localhost:5198/gfx-lab.html?gfx=2d` 和 `?gfx=gl`，各截一张图。
Expected: 两张图在肉眼上一致：底图、夜色、霓虹、车灯光束、烟、车和人都在，没有色块错位。控制台没有错误。

- [ ] **Step 3: 确认降级可用**

打开 `http://localhost:5198/gfx-lab.html?gfx=2d`，确认页面正常（这是 `GLContext2D` 不可用时的退路）。

- [ ] **Step 4: 把四处修订和实测数字写回设计文档**

编辑 `docs/superpowers/specs/2026-11-21-wechat-minigame-migration-design.md`：

1. 第 2 节代码组织的目录树里：
   - `src/platform/` 那行说明改成「平台适配的实现：web（fetch / localStorage / WebSocket）、wx（M2）；接口定义在 `core/platform.ts`」。
   - `src/art/` 那行改成「开局烘焙像素画的代码和 `pixel.ts` 原语」，并新增一行 `src/render/  夜晚场景：车流、人群、停车场、frame.ts（每帧向渲染器提交精灵）`。
2. 第 3 节渲染里：
   - 删掉 `gfx/Atlas` 那条，改成「**图集推迟到 M2**：M1 里底图、亮灯层、发光层各占一个纹理，其余是 `fillRect`；要不要把车和人烘焙成精灵，由 M2 的真机数据决定」。
   - 把 `gfx/Renderer` 那条改成：「`GLContext2D` 实现 Canvas2D 里每帧实际用到的子集（`fillRect`、`drawImage`、变换、透明度、`lighter`），让 `frame.ts` 基本不用改；渐变改为预烘焙的柔边圆和车头灯光束两张贴图」。
   - 把性能预算里的「每帧绘制提交 ≤ 10 次，精灵 ≤ 2000 个」改成实测值：「M1 在 Chromium 实测一帧 **N** 个四边形、**M** 次绘制提交（N、M 取 Task 14 的输出）；M2 在真机上测帧率后再定上限」。
3. 第 8 节里程碑表 M1 一行验收改成：「浏览器里 Canvas2D 与 WebGL 的同一帧像素对照通过（`scripts/gfx-parity.mjs`）」。

- [ ] **Step 5: 提交**

```bash
git add docs/superpowers/specs/2026-11-21-wechat-minigame-migration-design.md
git commit -m "Spec: 迁移设计按 M0/M1 实现情况修订（平台接口位置、render/art 划分、图集推迟、实测预算）

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

- [ ] **Step 6: 交付说明**

M0 + M1 完成。向用户汇报：测试数量、对照脚本的三个数字（差异占比、平均差异、四边形数与绘制次数）、做过的设计修订。**不要写「性能达标」**：M1 只证明了正确性，帧率要 M2 在真机上测。下一份计划（M2：小游戏壳、wx 平台层、真机帧率、图集取舍）在用户确认后再写。

---

## 自查记录

**设计文档覆盖：**
- §2 代码组织的 core / platform / art / gfx → Task 1–5、7–11；`ui/`、`screens/`、`web/`、`minigame/` 属于 M2 之后，本计划不涉及，已在「范围与后续计划」里说明。
- §3 渲染 → Task 7–14（图集按修订推迟）。
- §8 里程碑 M0、M1 → Part A、Part B；验收标准分别对应 Task 6、Task 14–15。
- §6 构建与测试里「渲染器用命令缓冲测试」→ Task 8、9 的纯数据测试；「画面对照」→ Task 14。

**类型与命名一致性：** `Platform`、`getPlatform`、`platformFetch`（Task 1 定义，Task 4 使用）；`SpriteBatch.quad(...)` 的 15 个参数顺序（Task 8 定义，Task 9 的 `fillRect`/`drawImage`/`softDisc`/`headBeam` 全部按这个顺序调用）；`TexturePool.white/disc/beam/textureOf` 和 `FlushSink.flush/clear`（Task 9 定义，Task 10 的 `GLRenderer` 实现）；`GfxExt.softDisc/headBeam/flush`（Task 12 在 `pixel.ts` 里定义，签名与 Task 9 的 `GLContext2D` 方法一致）；`createDrawContext(cv, { force })` 和 `GfxKind`（Task 11 定义，Task 13、14 使用）。

**已知的未验证点（需要在执行时核实，不是占位）：**
- Task 2 Step 4 的搬迁文件数、改写文件数是估计值，以脚本输出为准。
- Task 3 Step 2 的 6 个预期违规文件来自对源码的预扫描，若多报或少报，按该步骤的说明处理。
- Task 14 的两个对照阈值是预设值，首次实测后按该步骤的流程处理。

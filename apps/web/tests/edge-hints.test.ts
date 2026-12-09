import { describe, expect, it } from "vitest";
import type { MapFit } from "../../../platform/web/src/city/mapFit";
import { MH, MW, TS } from "../../../platform/web/src/city/city";
import { HD } from "../../../platform/web/src/city/cityHD";
import { bigBlockPitchTiles, computeMapFit, nearestBigColumnCenterX, verticalView } from "../../../platform/web/src/city/mapFit";
import { HScroll } from "../../../platform/web/src/ui/scroll";
import {
  blockCenterTile,
  blockKey,
  blockOfEntrance,
  blockOnScreen,
  EDGE_HINT_AGGREGATE_MS,
  EDGE_HINT_MAX_PER_SIDE,
  EDGE_HINT_TTL_MS,
  EdgeHintTracker,
  hitEdgeHint,
  type HintOrder,
  placeEdgeHints,
  projectToEdge,
  scrollTargetX,
  tileToScreen,
} from "../../../games/daijia/web/render/edgeHints";

// 真实城市的街区（同 map-fit.test.ts）：7 列 × 8 排（5×5 大街区），25–27 是河岸
const COLS: [number, number][] = [[0, 4], [6, 13], [15, 22], [24, 32], [34, 41], [43, 50], [52, 56]];
const ROWS: [number, number][] = [[0, 1], [3, 8], [10, 15], [17, 22], [25, 27], [31, 36], [38, 43], [45, 46]];
const BLOCKS = ROWS.flatMap(([y0, y1]) => COLS.map(([x0, x1]) => ({ x0, y0, x1, y1, z: y0 === 25 ? "river" : "res" })));
const PITCH = bigBlockPitchTiles(BLOCKS, "y");
const COLP = bigBlockPitchTiles(BLOCKS, "x");
const VV = verticalView(BLOCKS);
const BIG_COL_CENTER = nearestBigColumnCenterX(BLOCKS);
const block = (x0: number, y0: number) => BLOCKS.find((b) => b.x0 === x0 && b.y0 === y0)!;

/** 手机竖屏（设备像素，dpr 3），默认横向停在中间大列 */
const fitAt = (scrollX = BIG_COL_CENTER, w = 430, h = 932, dpr = 3) =>
  computeMapFit({ screenW: w * dpr, screenH: h * dpr, pitchTiles: PITCH, colPitchTiles: COLP, vertical: VV, scrollX, safeTop: 40 * dpr, safeBottom: 20 * dpr });

const ord = (id: number, vEnt: number, extra: Partial<HintOrder> = {}): HintOrder => ({ id, state: "wait", vEnt, vUp: false, vName: "夜店", fare: 50, kind: "normal", pat: 30, t0: 0, ...extra });
const tileOf = (x: number, y: number) => y * MW + x;

describe("反查街区", () => {
  it("出入口落在街区里：直接是那个街区", () => {
    expect(blockOfEntrance(BLOCKS, tileOf(6, 5), false)).toBe(block(6, 3));
    // (20,30) 是第 30 行的横路：vUp 时取下方的 31 排
    expect(blockOfEntrance(BLOCKS, tileOf(20, 30), true)).toBe(block(15, 31));
  });

  it("出入口在路上：vUp 取下方（+1 行）的街区，否则取上方", () => {
    // 第 2 行是横路（ROAD_R），(7,2) 在 3–8 排上面的路上
    expect(blockOfEntrance(BLOCKS, tileOf(7, 2), true)).toBe(block(6, 3));
    // 同一格，vUp = false 时取上方：(7,1) 在第 0–1 排的公园街区里
    expect(blockOfEntrance(BLOCKS, tileOf(7, 2), false)).toBe(block(6, 0));
    // (7,9) 是横路（第 9 行）：vUp=false 取上方的 3–8 排；vUp=true 取下方的 10–15 排
    expect(blockOfEntrance(BLOCKS, tileOf(7, 9), false)).toBe(block(6, 3));
    expect(blockOfEntrance(BLOCKS, tileOf(7, 9), true)).toBe(block(6, 10));
    // (14,9) 是竖路和横路的交叉口：两边都不是街区
    expect(blockOfEntrance(BLOCKS, tileOf(14, 9), false)).toBeNull();
  });

  it("找不到（越界或完全在路上）返回 null", () => {
    expect(blockOfEntrance([], tileOf(6, 5), false)).toBeNull();
    expect(blockOfEntrance(BLOCKS, -1, false)).toBeNull();
    expect(blockOfEntrance(BLOCKS, MW * MH, false)).toBeNull();
  });

  it("街区 id 稳定，中心按 x1 / y1 含端点", () => {
    expect(blockKey(block(15, 10))).toBe("15,10");
    expect(blockCenterTile(block(6, 3))).toEqual({ x: (6 + 13 + 1) / 2, y: (3 + 8 + 1) / 2 });
  });
});

describe("投影到边", () => {
  const inner = { x: 10, y: 20, w: 100, h: 200 };
  const c = { x: 60, y: 120 };
  it("左边：x 落在左边缘，y 取目标的 y 夹进内框", () => {
    expect(projectToEdge({ x: -500, y: 150 }, c, inner)).toEqual({ side: "left", x: 10, y: 150 });
    expect(projectToEdge({ x: -500, y: -300 }, c, inner)).toEqual({ side: "left", x: 10, y: 20 });
  });
  it("右边、上边、下边", () => {
    expect(projectToEdge({ x: 900, y: 150 }, c, inner)).toEqual({ side: "right", x: 110, y: 150 });
    expect(projectToEdge({ x: 80, y: -400 }, c, inner)).toEqual({ side: "top", x: 80, y: 20 });
    expect(projectToEdge({ x: 80, y: 900 }, c, inner)).toEqual({ side: "bottom", x: 80, y: 220 });
  });
  it("斜向目标：按射线先碰到的那条边", () => {
    // 射线很陡，先碰上 / 下边
    expect(projectToEdge({ x: 70, y: 900 }, c, inner)?.side).toBe("bottom");
    // 很平，先碰左 / 右边
    expect(projectToEdge({ x: -900, y: 130 }, c, inner)?.side).toBe("left");
  });
  it("已经在内框里（不需要提示）返回 null", () => {
    expect(projectToEdge({ x: 50, y: 100 }, c, inner)).toBeNull();
  });
});

describe("视口与屏幕坐标", () => {
  const fit = fitAt();
  it("tileToScreen 与 MapFit.visible 线性对应：视口左右边界映射到 0 / 屏幕宽", () => {
    const l = tileToScreen(fit.visible.x0, fit.visible.y0, fit.visible, 1000, 2000);
    const r = tileToScreen(fit.visible.x1, fit.visible.y1, fit.visible, 1000, 2000);
    expect(l.x).toBeCloseTo(0, 6);
    expect(l.y).toBeCloseTo(0, 6);
    expect(r.x).toBeCloseTo(1000, 6);
    expect(r.y).toBeCloseTo(2000, 6);
  });
  it("手机竖屏默认横向位置（停在中心大列 24–32）：中心大列在视口里，最左的大列（6–13）和小列（0–4）不在", () => {
    expect(blockOnScreen(block(24, 10), fit.visible)).toBe(true);
    expect(blockOnScreen(block(6, 10), fit.visible)).toBe(false);
    expect(blockOnScreen(block(0, 10), fit.visible)).toBe(false);
  });
});

describe("聚合、去重、消失", () => {
  const off = () => false; // 都在视口外
  const blocks = BLOCKS;

  it("同一街区的单合成一个提示，count 累加；一个单只弹一次（不重复）", () => {
    const tr = new EdgeHintTracker();
    const first = tr.update(1000, 0, [ord(1, tileOf(6, 5))], blocks, off);
    expect(first).toHaveLength(1);
    expect(first[0]!.count).toBe(1);
    const bounce = first[0]!.bounceAt;
    // 同一批单再来一帧：不新增、不重弹
    const again = tr.update(1100, 0, [ord(1, tileOf(6, 5))], blocks, off);
    expect(again[0]!.count).toBe(1);
    expect(again[0]!.bounceAt).toBe(bounce);
    // 同街区另外两单（在聚合窗口内）：并进来，计数 3，不重新弹跳
    const merged = tr.update(1000 + EDGE_HINT_AGGREGATE_MS - 100, 0, [ord(1, tileOf(6, 5)), ord(2, tileOf(7, 6)), ord(3, tileOf(8, 4))], blocks, off);
    expect(merged).toHaveLength(1);
    expect(merged[0]!.count).toBe(3);
    expect(merged[0]!.bounceAt).toBe(bounce);
  });

  it("超过聚合窗口的新单：重新弹跳一次", () => {
    const tr = new EdgeHintTracker();
    tr.update(1000, 0, [ord(1, tileOf(6, 5))], blocks, off);
    const late = tr.update(1000 + EDGE_HINT_AGGREGATE_MS + 10, 0, [ord(1, tileOf(6, 5)), ord(2, tileOf(6, 5))], blocks, off);
    expect(late[0]!.count).toBe(2);
    expect(late[0]!.bounceAt).toBe(1000 + EDGE_HINT_AGGREGATE_MS + 10);
  });

  it("不同街区各一个提示；非待接（接了 / 在路上）的单不算", () => {
    const tr = new EdgeHintTracker();
    const out = tr.update(0, 0, [ord(1, tileOf(6, 5)), ord(2, tileOf(20, 32)), ord(3, tileOf(6, 5), { state: "pick" })], blocks, off);
    expect(out.map((h) => h.key).sort()).toEqual(["15,31", "6,3"]);
    expect(out.find((h) => h.key === "6,3")!.count).toBe(1);
  });

  it("该街区的待接单都没了：提示收掉", () => {
    const tr = new EdgeHintTracker();
    tr.update(0, 0, [ord(1, tileOf(6, 5))], blocks, off);
    expect(tr.update(100, 0, [ord(1, tileOf(6, 5), { state: "pick" })], blocks, off)).toHaveLength(0);
  });

  it("没有新单超过 TTL 就收起；之后再来新单又会出现", () => {
    const tr = new EdgeHintTracker();
    tr.update(0, 0, [ord(1, tileOf(6, 5))], blocks, off);
    expect(tr.update(EDGE_HINT_TTL_MS - 1, 0, [ord(1, tileOf(6, 5))], blocks, off)).toHaveLength(1);
    expect(tr.update(EDGE_HINT_TTL_MS + 1, 0, [ord(1, tileOf(6, 5))], blocks, off)).toHaveLength(0);
    const back = tr.update(EDGE_HINT_TTL_MS + 50, 0, [ord(1, tileOf(6, 5)), ord(2, tileOf(6, 5))], blocks, off);
    expect(back).toHaveLength(1);
    expect(back[0]!.count).toBe(2);
  });

  it("进入视口：提示仍在但 onScreen，且不重新弹跳", () => {
    const tr = new EdgeHintTracker();
    const a = tr.update(0, 0, [ord(1, tileOf(6, 5))], blocks, off);
    const b = tr.update(200, 0, [ord(1, tileOf(6, 5))], blocks, () => true);
    expect(b[0]!.onScreen).toBe(true);
    expect(b[0]!.bounceAt).toBe(a[0]!.bounceAt);
  });

  it("紧迫度：取最紧迫那单的 ¥ / 剩余时间；VIP 与长途打标记", () => {
    const tr = new EdgeHintTracker();
    // 剩余（t = 10）：单 1 = 30 - 10 = 20（绿）；单 2 = 12 - (10 - 6) = 8（绿，刚好不 < 8）；单 3 = 6 - 10 = -4（红，已经超时但还没收）
    const out = tr.update(0, 10, [ord(1, tileOf(6, 5), { fare: 40 }), ord(2, tileOf(7, 6), { fare: 88, pat: 12, t0: 6, kind: "vip" }), ord(3, tileOf(8, 4), { pat: 6, t0: 0, kind: "long" })], blocks, off);
    expect(out[0]!.fare).toBe(50);
    expect(out[0]!.left).toBe(-4);
    expect(out[0]!.tier).toBe("urgent");
    expect(out[0]!.vip).toBe(true);
    expect(out[0]!.long).toBe(true);
    // 只有宽裕的单：绿
    const calm = new EdgeHintTracker().update(0, 10, [ord(1, tileOf(6, 5), { fare: 40 })], blocks, off);
    expect(calm[0]!.tier).toBe("ok");
    expect(calm[0]!.vip).toBe(false);
  });
});

describe("布局（摆到边缘、合并为 +N、命中）", () => {
  // 合成视口：只看到 x 24–33（中心大列），左边的 6–13、15–22 两列整个在视口外。竖向用真实的 verticalView。
  const real = fitAt();
  const fit: Pick<MapFit, "visible" | "safe"> = {
    visible: { x0: 24, x1: 33, y0: real.visible.y0, y1: real.visible.y1 },
    safe: real.safe,
  };
  const leftCol = [block(6, 3), block(6, 10), block(6, 31)];
  const hintsFor = (orders: HintOrder[]) => new EdgeHintTracker().update(0, 0, orders, BLOCKS, (b) => blockOnScreen(b, fit.visible));
  const W = 40;
  const widthOf = () => W;

  it("在左边的街区：提示摆在左边缘，并且不重叠", () => {
    const orders = leftCol.map((b, i) => ord(10 + i, tileOf(b.x0, b.y0), { fare: 30 + i }));
    const placed = placeEdgeHints(hintsFor(orders), fit, 430 * 3, 932 * 3, 3, widthOf);
    expect(placed.length).toBeGreaterThan(0);
    for (const p of placed) expect(p.side).toBe("left");
    const sorted = [...placed].sort((a, b) => a.rect.y - b.rect.y);
    for (let i = 1; i < sorted.length; i++) expect(sorted[i]!.rect.y).toBeGreaterThanOrEqual(sorted[i - 1]!.rect.y + sorted[i - 1]!.rect.h);
  });

  it("超过每边上限：多出来的合并成「+N」，目标是其中最紧迫的街区", () => {
    const hints = Array.from({ length: EDGE_HINT_MAX_PER_SIDE + 2 }, (_, i) => ({
      key: `k${i}`,
      block: leftCol[0]!,
      count: 1,
      fare: 10,
      name: "x",
      left: 20 - i,
      tier: "ok" as const,
      vip: false,
      long: false,
      bounceAt: 0,
      onScreen: false,
    }));
    // 同一街区（布局只看 block 的中心）：都摆在左边；超出的 2 个合成一个 +2
    const placed = placeEdgeHints(hints, fit, 430 * 3, 932 * 3, 3, widthOf);
    const more = placed.filter((p) => p.hint === null);
    expect(placed.filter((p) => p.hint !== null)).toHaveLength(EDGE_HINT_MAX_PER_SIDE);
    expect(more).toHaveLength(1);
    expect(more[0]!.more).toBe(2);
    expect(more[0]!.target).toEqual(leftCol[0]);
  });

  it("屏幕上的街区不摆", () => {
    const onScreenHint = { ...hintsFor([ord(1, tileOf(6, 5))])[0]!, onScreen: true };
    expect(placeEdgeHints([onScreenHint], fit, 430 * 3, 932 * 3, 3, widthOf)).toHaveLength(0);
  });

  it("命中：点在胶囊里返回它；点在外面返回 null", () => {
    const orders = [ord(10, tileOf(leftCol[0]!.x0, leftCol[0]!.y0))];
    const placed = placeEdgeHints(hintsFor(orders), fit, 430 * 3, 932 * 3, 3, widthOf);
    const p = placed[0]!;
    expect(hitEdgeHint(placed, p.rect.x + 2, p.rect.y + 2)?.key).toBe(p.key);
    expect(hitEdgeHint(placed, 200 * 3, 400 * 3)).toBeNull();
  });
});

describe("点击后滚到街区", () => {
  const fit = fitAt();
  it("目标是街区中心（横向），夹进可滚范围", () => {
    const b = block(6, 10);
    expect(scrollTargetX(b, fit)).toBeCloseTo(Math.min(fit.scrollMax, Math.max(fit.scrollMin, blockCenterTile(b).x)), 9);
    // 最左列的中心比可滚范围小 → 夹到 scrollMin
    expect(scrollTargetX(block(0, 0), fit)).toBe(fit.scrollMin);
  });

  it("用 HScroll.animateTo 平滑滚过去：到位后街区就在视口里，竖向不动", () => {
    const fit0 = fitAt();
    // 默认横向看不到最左的小列（0–4）；点它的提示后滚过去
    const b = block(0, 10);
    expect(blockOnScreen(b, fit0.visible)).toBe(false);
    const sc = new HScroll(fit0.scrollX, fit0.scrollMin, fit0.scrollMax);
    sc.animateTo(scrollTargetX(b, fit0));
    for (let i = 0; i < 200; i++) sc.step(16);
    expect(sc.x).toBeCloseTo(scrollTargetX(b, fit0), 9);
    const fit1 = fitAt(sc.x);
    expect(blockOnScreen(b, fit1.visible)).toBe(true);
    // 竖向视野由 verticalView 决定，与横向滚动无关
    expect(fit1.visible.y0).toBeCloseTo(fit0.visible.y0, 9);
    expect(fit1.visible.y1).toBeCloseTo(fit0.visible.y1, 9);
  });

  it("手指按下会取消滚动目标", () => {
    const sc = new HScroll(0, -100, 100);
    sc.animateTo(50);
    sc.down();
    sc.step(1000);
    expect(sc.x).toBe(0);
  });

  it("TS 与 HD 常量存在（渲染换算用）", () => {
    expect(TS * HD).toBeGreaterThan(0);
  });
});

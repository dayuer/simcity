import { describe, expect, it } from "vitest";
import { MH, MW, TS } from "../../../platform/web/src/city/city";
import { HD } from "../../../platform/web/src/city/cityHD";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import { bigBlockPitchTiles, BIG_BLOCK_MIN_TILES, blockRows, clampScrollX, computeMapFit, nearestBigColumnCenterX, scrollRange, scrollRangeY, verticalView, VISIBLE_BLOCK_COUNT } from "../../../platform/web/src/city/mapFit";
import { HScroll, INERTIA_MIN_V, INERTIA_TAU_MS, inertiaStep } from "../../../platform/web/src/ui/scroll";

// 真实城市的 56 个街区（x0,y0,x1,y1，含两端；7 列 × 8 排，来自 sim 的 city_json，见下面「和 sim 的 city_json 一致」的核对）：
// 5×5 大街区 + 两侧窄带 + 河岸（25–27 一排的 z 是 "river"，河水在 28–29 行）+ 上下公园。中心大列 24..32 宽 9，其它大列宽 8。
const COLS: [number, number][] = [[0, 4], [6, 13], [15, 22], [24, 32], [34, 41], [43, 50], [52, 56]];
const ROWS: [number, number][] = [[0, 1], [3, 8], [10, 15], [17, 22], [25, 27], [31, 36], [38, 43], [45, 46]];
const mkBlocks = (rows: [number, number][], cols: [number, number][], riverRows: number[] = []) =>
  rows.flatMap(([y0, y1]) => cols.map(([x0, x1]) => ({ x0, y0, x1, y1, z: riverRows.includes(y0) ? "river" : "res" })));
const BLOCKS = mkBlocks(ROWS, COLS, [25]);
const PITCH = bigBlockPitchTiles(BLOCKS, "y");
const COLP = bigBlockPitchTiles(BLOCKS, "x");
const VV = verticalView(BLOCKS);
const CX = nearestBigColumnCenterX(BLOCKS);

// 合成的 5×5 城市（参考 docs/superpowers/specs/2026-11-22-city-5x5-blocks.md §5：5 排大街区，河在第 3、4 排之间；
// 排高取现有城市的量级：8、7、7，河 3，7、8）。用它验证 5×5 合并后规则成立。
const ROWS55: [number, number][] = [[4, 11], [13, 19], [21, 27], [29, 31], [33, 39], [41, 48]];
const COLS55: [number, number][] = [[1, 6], [8, 13], [15, 20], [22, 27], [29, 34]];
const SYN55 = mkBlocks(ROWS55, COLS55, [29]);
const SYN55_MH = 50;
const MHOF = (b: typeof BLOCKS) => (b === SYN55 ? SYN55_MH : MH);

describe("大街区周期", () => {
  it("竖向：大街区是 3–8、10–15、17–22、31–36、38–43 五排（高度 ≥ 6），周期 7、7、8、7、7，平均 7.2", () => {
    expect(BIG_BLOCK_MIN_TILES).toBe(6);
    expect(PITCH).toBeCloseTo(7.2, 9);
  });
  it("横向：大列是 6–13、15–22、24–32（中心大列宽 9）、34–41、43–50 五列，周期 9、9、10、9、9，平均 9.2", () => {
    expect(COLP).toBeCloseTo(9.2, 9);
  });
  it("细条、边缘窄排、宽 4 的边列不算大街区；没有大街区时退回均分", () => {
    expect(bigBlockPitchTiles([{ x0: 0, y0: 0, x1: 3, y1: 2 }, { x0: 0, y0: 4, x1: 3, y1: 5 }], "y", 10)).toBe(5);
    expect(bigBlockPitchTiles([{ x0: 0, y0: 0, x1: 3, y1: 7 }], "y", 10)).toBe(10);
  });
});

describe("街区排表：大街区 + 河道，细条不算", () => {
  it("当前城市：3–8、10–15、17–22（大）、25–27（河岸）、31–36、38–43（大）共 6 排；0–1、45–46 上下公园不算", () => {
    expect(blockRows(BLOCKS).map((r) => [r.y0, r.y1, r.kind])).toEqual([[3, 9, "big"], [10, 16, "big"], [17, 23, "big"], [25, 28, "river"], [31, 37, "big"], [38, 44, "big"]]);
  });
  it("和 sim 的 city_json 一致：56 个街区（列带 / 排带 / z），城市 57×47", () => {
    const raw = JSON.parse(sim.city_json()) as { w: number; h: number; blocks: { x0: number; y0: number; x1: number; y1: number; z: string }[] };
    expect([raw.w, raw.h]).toEqual([MW, MH]);
    expect(raw.blocks).toHaveLength(56);
    const key = (b: { x0: number; y0: number; x1: number; y1: number }) => `${b.x0},${b.y0},${b.x1},${b.y1}`;
    expect(raw.blocks.map(key).sort()).toEqual(BLOCKS.map(key).sort());
    expect(raw.blocks.filter((b) => b.z === "river").map(key).sort()).toEqual(BLOCKS.filter((b) => b.z === "river").map(key).sort());
    // 真实数据上的视野 = 本文件用的视野
    expect(verticalView(raw.blocks, raw.h)).toEqual(verticalView(BLOCKS, MH));
  });
  it("合成 5×5：6 排 = 5 个大街区 + 河（第 3 排和第 4 排之间）", () => {
    expect(blockRows(SYN55).map((r) => r.kind)).toEqual(["big", "big", "big", "river", "big", "big"]);
  });
});

/** 屏幕上露出的街区块 / 世界格是不是路：世界格 y 在某个街区排（含外延排）内部才算街区。 */
const insideBlock = (v: ReturnType<typeof verticalView>, y: number) => v.blocks.some((r) => y > r.y0 && y < r.y1);

describe("竖向视野规则（verticalView）：露出的街区块恰好 6 块 = 半块 + 4 整块 + 半块（含河）", () => {
  it("合成 5×5：6 块恰是 5 个大街区 + 河，窗口以中心街区（第 3 排）为中心，上下两块被裁、边缘在街区内部", () => {
    const v = verticalView(SYN55, SYN55_MH);
    expect(VISIBLE_BLOCK_COUNT).toBe(6);
    expect(v.blocks).toHaveLength(6);
    expect(v.blocks.map((r) => r.kind)).toEqual(["big", "big", "big", "river", "big", "big"]);
    expect(v.centerY).toBe((21 + 28) / 2); // 第 3 排 y 21–27，右开 28
    expect(v.centerOffset).toBe(0);
    expect((v.top + v.bottom) / 2).toBeCloseTo(v.centerY, 9);
    // 顶部和底部块被裁，中间 4 块完整
    expect(v.blocks[0]!.frac).toBeLessThan(1);
    expect(v.blocks[5]!.frac).toBeLessThan(1);
    expect(v.blocks[0]!.frac).toBeGreaterThanOrEqual(0.2);
    expect(v.blocks[5]!.frac).toBeGreaterThanOrEqual(0.2);
    for (const r of v.blocks.slice(1, 5)) expect(r.frac).toBe(1);
    // 边缘落在街区内部，不在路上
    expect(insideBlock(v, v.top)).toBe(true);
    expect(insideBlock(v, v.bottom)).toBe(true);
    expect(v.span).toBeCloseTo(v.bottom - v.top, 9);
  });

  it("当前城市（5 个大街区 + 河岸，共 6 排）：恰好露 6 块 = 半 3–8 / 10–15 / 17–22 / 河 25–27 / 31–36 / 半 38–43，不需要外扩的公园带；边缘在街区内部", () => {
    expect(VV.short).toBe(false);
    expect(VV.blocks).toHaveLength(6);
    expect(VV.blocks.map((r) => r.kind)).toEqual(["big", "big", "big", "river", "big", "big"]);
    expect(VV.blocks.map((r) => [r.y0, r.y1])).toEqual([[3, 9], [10, 16], [17, 23], [25, 28], [31, 37], [38, 44]]);
    // 6 排全是真实排：窗口只有一种选法，边缘取在首 / 末排的中点（3–8 的中点 6、38–43 的中点 41）
    expect(VV.top).toBe(6);
    expect(VV.bottom).toBe(41);
    expect(VV.span).toBe(35);
    expect(VV.blocks[0]!.frac).toBe(0.5);
    expect(VV.blocks[5]!.frac).toBe(0.5);
    for (const r of VV.blocks.slice(1, 5)) expect(r.frac).toBe(1);
    expect(VV.centerY).toBe(20); // 中心大街区 = 第 3 排 17–22
    expect(insideBlock(VV, VV.top)).toBe(true);
    expect(insideBlock(VV, VV.bottom)).toBe(true);
    // 边缘在城市里，不需要外扩出来的公园带（0–1、45–46 是公园，窗口不碰它们）
    expect(VV.top).toBeGreaterThan(2);
    expect(VV.bottom).toBeLessThan(MH - 2);
  });

  it("当前城市的窗口不能以第 3 排大街区为中心：河岸排在第 4 位，上面 3 块、下面 2 块（窗口中心 23.5，偏离 centerY=20 共 3.5 格）——这是真实数字，不是理想值", () => {
    expect(VV.centerOffset).toBeCloseTo(3.5, 9);
    expect((VV.top + VV.bottom) / 2).toBeCloseTo(VV.centerY + VV.centerOffset, 9);
  });

  it("allowExtension 打开时（外延排也能当街区）也是 6 块（真实排已经够 6 排，不会用到外延排）", () => {
    const v = verticalView(BLOCKS, MH, true);
    expect(v.blocks).toHaveLength(6);
    expect(v.short).toBe(false);
  });

  it("centerOnMiddle：窗口严格以中心大街区（17–22 排）为中心，缩放不变，centerOffset 为 0", () => {
    const v = verticalView(BLOCKS, MH, false, true);
    expect((v.top + v.bottom) / 2).toBeCloseTo(v.centerY, 9);
    expect(v.centerOffset).toBe(0);
    expect(v.span).toBeGreaterThan(VV.span - 4.1);
    expect(v.span).toBeLessThan(VV.span + 4.1);
    expect(insideBlock(v, v.top)).toBe(true);
    expect(insideBlock(v, v.bottom)).toBe(true);
    // 当前城市严格居中只能露出 5 块（半 + 3 整 + 半），不会再返回没露出的块
    expect(v.blocks.every((r) => r.frac > 0)).toBe(true);
    expect(v.blocks).toHaveLength(5);
  });

  it("没有任何街区排时给一个退路", () => {
    expect(verticalView([]).blocks).toHaveLength(0);
  });
});

describe("computeMapFit（竖向用 verticalView）", () => {
  const fitFor = (blocks: typeof BLOCKS, w: number, h: number, dpr: number, safe = { t: 0, b: 0, l: 0, r: 0 }) => {
    const mh = MHOF(blocks);
    const vertical = verticalView(blocks, mh);
    return {
      vertical,
      f: computeMapFit({
        screenW: w * dpr,
        screenH: h * dpr,
        safeTop: safe.t * dpr,
        safeBottom: safe.b * dpr,
        safeLeft: safe.l * dpr,
        safeRight: safe.r * dpr,
        pitchTiles: bigBlockPitchTiles(blocks, "y", mh),
        colPitchTiles: bigBlockPitchTiles(blocks, "x", mh),
        vertical,
        scrollX: nearestBigColumnCenterX(blocks),
      }),
    };
  };
  const ratios: [string, number, number, number][] = [
    ["基准 430×932", 430, 932, 3],
    ["16:9 360×640", 360, 640, 3],
    ["19.5:9 390×844", 390, 844, 3],
    ["20:9 412×915", 412, 915, 2.625],
    ["21:9 360×840", 360, 840, 3],
    ["iPad 竖屏 768×1024", 768, 1024, 2],
    ["iPad 横屏 1024×768", 1024, 768, 2],
    ["手机横屏 844×390", 844, 390, 3],
  ];

  for (const [name, w, h, dpr] of ratios) {
    for (const [cname, blocks] of [["合成 5×5", SYN55], ["当前城市", BLOCKS]] as const) {
      it(`${name}｜${cname}：屏幕最上 / 最下一行对着的世界格在街区内部（不在路上），露出的街区块数 = verticalView 的块数（合成 5×5 和当前城市都是 6），缩放 = 屏幕高度 / 视野`, () => {
        const { vertical, f } = fitFor(blocks, w, h, dpr);
        expect(f.visible.y0).toBeCloseTo(vertical.top, 9);
        expect(f.visible.y1).toBeCloseTo(vertical.bottom, 9);
        expect(f.scale).toBeCloseTo((h * dpr) / (vertical.span * TS * HD), 9);
        expect(f.blocksV).toBe(6);
        const px = 0.5 / (f.scale * TS * HD);
        expect(insideBlock(vertical, f.visible.y0 + px)).toBe(true);
        expect(insideBlock(vertical, f.visible.y1 - px)).toBe(true);
        // 地图盖满屏幕（外扩到上限 40 格的极端横屏除外）
        if (f.margin < 40) {
          expect(f.view.y).toBeLessThanOrEqual(1);
          expect(f.view.y + f.view.h).toBeGreaterThanOrEqual(h * dpr - 1);
          expect(f.view.x).toBeLessThanOrEqual(1);
          expect(f.view.x + f.view.w).toBeGreaterThanOrEqual(w * dpr - 1);
        }
      });
    }
  }

  it("安全区不改变缩放和视野，只通过 safe 矩形告诉 HUD 往哪摆", () => {
    const a = fitFor(SYN55, 390, 844, 3, { t: 47, b: 34, l: 0, r: 0 }).f;
    const b = fitFor(SYN55, 390, 844, 3).f;
    expect(a.scale).toBe(b.scale);
    expect(a.view).toEqual(b.view);
    expect(a.safe.y).toBe(47 * 3);
    expect(a.safe.h).toBe((844 - 47 - 34) * 3);
    expect(fitFor(SYN55, 844, 390, 3, { t: 0, b: 21, l: 47, r: 47 }).f.safe.x).toBe(47 * 3);
  });

  it("窄屏横向看到的列数更少、宽屏更多，外扩只由竖向决定", () => {
    const base = fitFor(SYN55, 430, 932, 3).f;
    const narrow = fitFor(SYN55, 360, 840, 3).f;
    const tablet = fitFor(SYN55, 768, 1024, 2).f;
    expect(narrow.blocksH).toBeLessThan(base.blocksH);
    expect(tablet.blocksH).toBeGreaterThan(base.blocksH);
    expect(narrow.margin).toBe(base.margin);
  });

  it("纹理上限：地图画布边长不超过 maxTexture，超了就收小 margin 并标记 clamped", () => {
    const f = computeMapFit({ screenW: 844 * 3, screenH: 390 * 3, pitchTiles: PITCH, colPitchTiles: COLP, vertical: VV, maxTexture: 2048 });
    expect(f.mapW).toBeLessThanOrEqual(2048);
    expect(f.mapH).toBeLessThanOrEqual(2048);
    expect(f.clamped).toBe(true);
  });
});

describe("初始画面：街区居中，不是道路居中", () => {
  const inBigBlock = (x: number, y: number) =>
    BLOCKS.some((b) => x >= b.x0 && x < b.x1 + 1 && y >= b.y0 && y < b.y1 + 1 && b.x1 - b.x0 + 1 >= 6 && b.y1 - b.y0 + 1 >= 6);

  it("横向：离城市中心（28.5）最近的大列中心 = 中心大列 24–32（宽 9）的中心 28.5，正好在城市中线；5 个大列时就是第 3 列", () => {
    expect(CX).toBe(28.5);
    expect(CX).toBe(MW / 2);
    // 合成 5 列（6 宽、周期 7）：第 3 列 15–20 的中心 = 18；城市中心 15 离它最近或相等
    expect(nearestBigColumnCenterX(SYN55, 17.5)).toBe(18);
  });

  it("当前城市：中心大街区的中心（横向 28.5、竖向 20）在街区内部，不在路上", () => {
    expect(inBigBlock(CX, VV.centerY)).toBe(true);
    expect(inBigBlock(MW / 2, MH / 2)).toBe(false); // 旧做法（城市几何中心 28.5, 23.5）落在路 / 河岸之间
  });
});

describe("横向滚动范围", () => {
  const ph = (w: number, h: number, scrollX?: number, dpr = 3) =>
    computeMapFit({ screenW: w * dpr, screenH: h * dpr, pitchTiles: PITCH, colPitchTiles: COLP, vertical: VV, scrollX });

  it("默认居中；范围 = 地图（城市 + 两侧 margin）内屏幕边缘不越界", () => {
    const f = ph(430, 932);
    expect(f.scrollX).toBeCloseTo(MW / 2, 9);
    const vis = f.visible.x1 - f.visible.x0;
    expect(f.scrollMin).toBeCloseTo(-f.margin + vis / 2, 9);
    expect(f.scrollMax).toBeCloseTo(MW + f.margin - vis / 2, 9);
    expect(f.scrollMin).toBeLessThan(f.scrollMax);
  });

  it("clampScrollX：越界夹到两端，范围内原样", () => {
    const vis = ph(430, 932).visible.x1 - ph(430, 932).visible.x0;
    expect(clampScrollX(-100, vis, 4)).toBeCloseTo(-4 + vis / 2, 9);
    expect(clampScrollX(100, vis, 4)).toBeCloseTo(MW + 4 - vis / 2, 9);
    expect(clampScrollX(12.3, vis, 4)).toBe(12.3);
  });

  it("滚到两端时地图左 / 右边缘恰好贴着屏幕边缘，中间任何位置都盖满屏幕", () => {
    const f0 = ph(430, 932);
    const left = ph(430, 932, f0.scrollMin - 50);
    const right = ph(430, 932, f0.scrollMax + 50);
    expect(left.scrollX).toBe(f0.scrollMin);
    expect(left.view.x).toBeCloseTo(0, 0);
    expect(right.view.x + right.view.w).toBeCloseTo(430 * 3, 0);
    for (const x of [f0.scrollMin, 10, 15, 20, f0.scrollMax]) {
      const f = ph(430, 932, x);
      expect(f.view.x).toBeLessThanOrEqual(1);
      expect(f.view.x + f.view.w).toBeGreaterThanOrEqual(430 * 3 - 1);
    }
  });

  it("滚动不改变外扩格数、缩放和竖向位置（底图不用重烘）", () => {
    const a = ph(430, 932);
    const b = ph(430, 932, 5);
    expect(b.margin).toBe(a.margin);
    expect(b.scale).toBe(a.scale);
    expect(b.view.y).toBe(a.view.y);
    expect(b.mapW).toBe(a.mapW);
  });

  it("宽屏：屏幕比整张地图还宽时固定居中、不能滚；窄屏可滚范围更大", () => {
    expect(scrollRange(100, 4)).toEqual([MW / 2, MW / 2]);
    expect(clampScrollX(3, 100, 4)).toBe(MW / 2);
    // iPad 横屏：可滚范围 = 城市 + 两侧外扩 − 屏幕宽，比窄屏小得多
    const wide = ph(1024, 768, 3, 2);
    const wideVis = wide.visible.x1 - wide.visible.x0;
    expect(wide.scrollMax - wide.scrollMin).toBeCloseTo(MW + 2 * wide.margin - wideVis, 9);
    const narrow = ph(360, 840);
    const base = ph(430, 932);
    expect(narrow.scrollMax - narrow.scrollMin).toBeGreaterThan(base.scrollMax - base.scrollMin);
  });
});

describe("惯性与拖动", () => {
  it("惯性按指数衰减、位移是精确积分，最终停下，且不越界", () => {
    let x = 15;
    let v = 0.01; // 10 格/秒
    let t = 0;
    while (v !== 0 && t < 20000) {
      const r = inertiaStep(x, v, 16, 0, 30);
      expect(r.x).toBeGreaterThanOrEqual(x);
      x = r.x;
      v = r.v;
      t += 16;
    }
    expect(v).toBe(0);
    expect(t).toBeLessThan(4000);
    // 总位移 ≈ v0 * tau（扣掉速度低于停止阈值之后没走的那一小段）
    expect(x - 15).toBeGreaterThan((0.01 - INERTIA_MIN_V) * INERTIA_TAU_MS - 0.1);
    expect(x - 15).toBeLessThanOrEqual(0.01 * INERTIA_TAU_MS);
  });

  it("步长无关：16ms×2 和 32ms×1 走到同一处", () => {
    const a = inertiaStep(inertiaStep(10, 0.005, 16, 0, 30).x, inertiaStep(10, 0.005, 16, 0, 30).v, 16, 0, 30);
    const b = inertiaStep(10, 0.005, 32, 0, 30);
    expect(a.x).toBeCloseTo(b.x, 9);
    expect(a.v).toBeCloseTo(b.v, 9);
  });

  it("碰边界硬停（速度清零）", () => {
    expect(inertiaStep(29.9, 0.05, 16, 0, 30)).toEqual({ x: 30, v: 0 });
    expect(inertiaStep(0.1, -0.05, 16, 0, 30)).toEqual({ x: 0, v: 0 });
  });

  it("HScroll：拖动跟手并夹边界；快速拖完松手有惯性，停住再松手没有；新的触摸会打断惯性", () => {
    const s = new HScroll(15, 4, 26);
    s.down();
    s.drag(1, 1000);
    s.drag(1, 1016);
    s.drag(1, 1032);
    expect(s.x).toBeCloseTo(18, 9);
    s.up(1040);
    expect(s.v).toBeGreaterThan(0.03); // 约 1 格 / 16ms
    const x0 = s.x;
    s.step(16);
    expect(s.x).toBeGreaterThan(x0);
    s.down();
    expect(s.v).toBe(0);
    s.drag(-100, 2000);
    expect(s.x).toBe(4);
    s.up(2500); // 手指停住了很久
    expect(s.v).toBe(0);

    const t = new HScroll(15, 4, 26);
    t.down();
    t.drag(0.5, 100);
    t.drag(0.5, 116);
    t.up(300); // 最后一次移动已经过去 184ms
    expect(t.v).toBe(0);
  });

  it("HScroll.setBounds 会把当前位置夹进新范围", () => {
    const s = new HScroll(25, 0, 30);
    s.setBounds(0, 20);
    expect(s.x).toBe(20);
  });
});

describe("computeMapFit zoomOut", () => {
  const base = { screenW: 390, screenH: 844, pitchTiles: 10, colPitchTiles: 10 };
  it("缩小倍数按比例缩小地图，看到的世界范围按比例放大；默认和 <1 都当作 1", () => {
    const a = computeMapFit(base);
    const z = computeMapFit({ ...base, zoomOut: 1.3 });
    expect(z.scale).toBeCloseTo(a.scale / 1.3, 6);
    expect(z.visible.y1 - z.visible.y0).toBeCloseTo((a.visible.y1 - a.visible.y0) * 1.3, 4);
    expect(z.visible.x1 - z.visible.x0).toBeCloseTo((a.visible.x1 - a.visible.x0) * 1.3, 4);
    expect(computeMapFit({ ...base, zoomOut: 0.5 }).scale).toBeCloseTo(a.scale, 6);
  });
});

describe("computeMapFit zoom & scrollY & fixedMargin", () => {
  const base = { screenW: 780, screenH: 1506, pitchTiles: 7.2, colPitchTiles: 9.2, zoomOut: 1.3 };
  it("zoom=1.5 按比例放大地图 50% 并保持 fixedMargin 下的画布尺寸一致；scrollY 可在边界内平移视野", () => {
    const ref = computeMapFit(base);
    const zoomed = computeMapFit({ ...base, zoom: 1.5, fixedMargin: ref.margin });
    expect(zoomed.scale).toBeCloseTo(ref.scale * 1.5, 6);
    expect(zoomed.visible.y1 - zoomed.visible.y0).toBeCloseTo((ref.visible.y1 - ref.visible.y0) / 1.5, 4);
    expect(zoomed.visible.x1 - zoomed.visible.x0).toBeCloseTo((ref.visible.x1 - ref.visible.x0) / 1.5, 4);
    expect(zoomed.margin).toBe(ref.margin);
    expect(zoomed.mapW).toBe(ref.mapW);
    expect(zoomed.mapH).toBe(ref.mapH);

    const [yMin, yMax] = scrollRangeY(zoomed.visible.y1 - zoomed.visible.y0, ref.margin);
    expect(zoomed.scrollYMin).toBeCloseTo(yMin, 6);
    expect(zoomed.scrollYMax).toBeCloseTo(yMax, 6);
    const shifted = computeMapFit({ ...base, zoom: 1.5, fixedMargin: ref.margin, scrollY: yMin - 10 });
    expect(shifted.scrollY).toBeCloseTo(yMin, 6);
    expect(shifted.view.y).toBeGreaterThan(zoomed.view.y);

    const out = computeMapFit({ ...base, zoom: 0.75 });
    expect(out.scale).toBeCloseTo(ref.scale * 0.75, 6);
    expect(out.visible.y1 - out.visible.y0).toBeCloseTo((ref.visible.y1 - ref.visible.y0) / 0.75, 4);
    expect(out.visible.x1 - out.visible.x0).toBeCloseTo((ref.visible.x1 - ref.visible.x0) / 0.75, 4);
  });
});

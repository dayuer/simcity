// 地图视口：竖向 = 6 个大街区周期 = 整个屏幕高度：中间 5 个整排 + 上下各露出半排；宽度按各机型宽高比补齐（纯函数，不碰平台 API）。
//
// 量出来的城市（sim 的 city_json：57×47 格，每格 8 个世界单位；4 倍密度下每格 32 像素；5×5 大街区）：
//   纵向 8 排街区，y 范围（格，含两端）：0–1（公园）3–8 / 10–15 / 17–22（大）25–27（河岸，z 为 "river"，河水在 28–29 行）31–36 / 38–43（大）45–46（公园）。
//   大街区 = 有楼的街区排，高度 ≥ BIG_BLOCK_MIN_TILES = 6 格：3–8、10–15、17–22、31–36、38–43 五排；周期 7、7、8、7、7，平均 7.2 格。
//   横向 7 列：0–4 / 6–13 / 15–22 / 24–32（中心大列，宽 9）/ 34–41 / 43–50 / 52–56；大列周期 9、9、10、9、9，平均 9.2 格。
// 竖向规则（数据驱动，见 verticalView）：「街区排」= 有楼的大街区排 + 河道排（z 为 "river"）；公园、小吃街这类细条不算。
//   当前城市的街区排：3–8 / 10–15 / 17–22（大）/ 25–27（河）/ 31–36 / 38–43（大）共 6 排（0–1、45–46 公园不算）。
//   目标：屏幕上露出恰好 6 块街区（含河、含上下被裁的两块）：半块 + 4 整块 + 半块；上 / 下边缘必须落在街区内部（离块边界至少 20% 块高）。
//   边缘只能落在真实的街区排里：城市上下两侧外扩出来的世界（world.ts）整带都是公园（z 为 park），不是街区，
//   所以不能用外延排凑数（allowExtension 默认关）。
//   真实街区排少于 6 排时露不出 6 块：取全部真实排，窗口从第一排的中点到最后一排的中点，VerticalView.short 为 true。
//   当前城市（5 排大街区 + 河 = 6 排）恰好 6 块；河岸排在第 4 位，所以窗口中心偏离中心大街区 3.5 格（centerOffset）。
//   窗口优先以「中心大街区排」（有楼的排取中位）的中心为中心；不能时取边缘在排中点、中心偏离最小的窗口，偏离多少格在 centerOffset。
// 横向初始位置：离城市中心（x=28.5）最近的大列的中心；一样近取右边的（现在是中心大列 24–32 的中心 28.5，即第 3 列）。
// 横向：屏幕宽度 / 缩放得到可见格数，除以大列周期 9.2 格就是「横向大街区列数」（blocksH，如实返回）。
// 缩放只由屏幕高度决定。窄屏居中裁掉两边（不缩小竖向、不拉伸）；宽屏看到更多列，
// 宽度超过城市的部分让城市世界向两侧延伸。

import { H, MH, MW, TS, W, type Block } from "./city";
import { HD } from "./cityHD";

/**
 * 城市画布四周留的透明边（格）：郊区层从这里透出来。车开出城不会在城边一下子消失，
 * 而是顺着郊区那段路再开几格才出画面；进城的车也从城外开进来。
 */
export const EDGE_MARGIN_TILES = 4;

/** 竖向显示的街区块数（含河、含上下被裁的两块）；没传 vertical 时按这个数个 pitchTiles 高估。 */
export const VISIBLE_BLOCKS = 6;
/** 大街区的最小边长（格）：有楼的街区排 / 列至少这么高 / 宽，细条、河、边缘窄排不算。 */
export const BIG_BLOCK_MIN_TILES = 6;
/** 外扩上限（格），和 main.ts 的 updateWorldMargin 一致。 */
export const MAX_MARGIN_TILES = 40;

/**
 * 大街区周期（格）。axis "y" 取竖向各排，"x" 取横向各列：按起点（y0 / x0）去重得到排 / 列，
 * 尺寸 ≥ BIG_BLOCK_MIN_TILES 的是大街区，周期 = 到下一排 / 列起点的距离（最后一排用到城市边缘）。返回大街区周期的平均值。
 * 没有大街区（数据异常）时退回城市尺寸 / 排数。
 */
export function bigBlockPitchTiles(blocks: readonly Pick<Block, "x0" | "y0" | "x1" | "y1">[], axis: "x" | "y", size: number = axis === "y" ? MH : MW): number {
  const lo = (b: Pick<Block, "x0" | "y0" | "x1" | "y1">) => (axis === "y" ? b.y0 : b.x0);
  const hi = (b: Pick<Block, "x0" | "y0" | "x1" | "y1">) => (axis === "y" ? b.y1 : b.x1);
  const starts = [...new Set(blocks.map(lo))].sort((a, b) => a - b);
  const span = new Map<number, number>();
  for (const b of blocks) span.set(lo(b), Math.max(span.get(lo(b)) ?? 0, hi(b) - lo(b) + 1));
  const periods: number[] = [];
  starts.forEach((s0, i) => {
    if ((span.get(s0) ?? 0) >= BIG_BLOCK_MIN_TILES) periods.push((starts[i + 1] ?? size) - s0);
  });
  return periods.length > 0 ? periods.reduce((a, b) => a + b, 0) / periods.length : size / Math.max(1, starts.length);
}

/** 大街区的范围（只在 axis 方向上，格，右 / 下为开区间）。 */
export function bigBlockSpans(blocks: readonly Pick<Block, "x0" | "y0" | "x1" | "y1">[], axis: "x" | "y"): [number, number][] {
  const lo = (b: Pick<Block, "x0" | "y0" | "x1" | "y1">) => (axis === "y" ? b.y0 : b.x0);
  const hi = (b: Pick<Block, "x0" | "y0" | "x1" | "y1">) => (axis === "y" ? b.y1 : b.x1);
  const m = new Map<number, number>();
  for (const b of blocks) m.set(lo(b), Math.max(m.get(lo(b)) ?? 0, hi(b) + 1));
  return [...m.entries()].filter(([a, e]) => e - a >= BIG_BLOCK_MIN_TILES).sort((p, q) => p[0] - q[0]);
}

/** 竖向基准：中间那个大街区（按排序取中位，3 个取第 2 个）的中心 y（格）。没有大街区就用城市中心。 */
export function middleBigBlockCenterY(blocks: readonly Pick<Block, "x0" | "y0" | "x1" | "y1">[], mh: number = MH): number {
  const spans = bigBlockSpans(blocks, "y");
  if (spans.length === 0) return mh / 2;
  const [a, e] = spans[Math.floor(spans.length / 2)]!;
  return (a + e) / 2;
}

/** 横向初始位置：离 target（默认城市中心）最近的大列的中心 x（格）；一样近取右边的。没有大列就是 target。 */
export function nearestBigColumnCenterX(blocks: readonly Pick<Block, "x0" | "y0" | "x1" | "y1">[], target: number = MW / 2): number {
  let best = target;
  let bestD = Infinity;
  for (const [a, e] of bigBlockSpans(blocks, "x")) {
    const c = (a + e) / 2;
    const d = Math.abs(c - target);
    if (d < bestD || (d === bestD && c > best)) {
      best = c;
      bestD = d;
    }
  }
  return best;
}

/** 街区排：竖向一排街区（按 y0 去重）。kind: big = 有楼的大街区排（高度 ≥ 6），river = 河道排，ext = 视野里超出城市的外延排。 */
export interface BlockRow {
  y0: number;
  /** 右开。 */
  y1: number;
  kind: "big" | "river" | "ext";
}

/** 河道的识别：art/city.ts 里河道街区的 z 就是 "river"（drawCity 里 `b.z === "river"`），公园 / 小吃街细条（高度 < 6 且不是河）不算一块。 */
export const RIVER_ZONE = "river";

/** 街区排表：有楼的大街区排（高度 ≥ BIG_BLOCK_MIN_TILES）+ 河道排，按 y 排序。 */
export function blockRows(blocks: readonly (Pick<Block, "x0" | "y0" | "x1" | "y1"> & { z?: string })[]): BlockRow[] {
  const m = new Map<number, { y1: number; river: boolean }>();
  for (const b of blocks) {
    const cur = m.get(b.y0) ?? { y1: 0, river: false };
    cur.y1 = Math.max(cur.y1, b.y1 + 1);
    cur.river ||= b.z === RIVER_ZONE;
    m.set(b.y0, cur);
  }
  return [...m.entries()]
    .filter(([y0, v]) => v.river || v.y1 - y0 >= BIG_BLOCK_MIN_TILES)
    .sort((p, q) => p[0] - q[0])
    .map(([y0, v]) => ({ y0, y1: v.y1, kind: v.river ? "river" : "big" }));
}

export interface VerticalView {
  /** 竖向视野的上 / 下边缘（世界格）。 */
  top: number;
  bottom: number;
  /** 屏幕上露出的街区块（含河、含上下被裁的两块），自上而下，frac = 这块露出的比例。 */
  blocks: (BlockRow & { frac: number })[];
  /** 中心大街区排（有楼的大街区排取中位）的中心 y，及窗口中心偏离它多少格（0 = 恰好居中）。 */
  centerY: number;
  centerOffset: number;
  /** 视野高度（格）。 */
  span: number;
  /** 真实街区排不足 6 排，露出的块数少于 6。 */
  short: boolean;
}

/** 视野里恰好露出的街区块数：半块 + 4 整块 + 半块。 */
export const VISIBLE_BLOCK_COUNT = 6;
/** 边缘离街区边界至少这个比例的块高（不贴着路）。 */
const EDGE_INSET = 0.2;

/**
 * 竖向视野（数据驱动，不写死格数）：
 * 在街区排序列（真实排 + 向两端补的外延排：周期 = 真实排起点的平均间距、高度 = 大街区平均高度）里找连续 6 排 i..i+5，
 * 让上边缘落在第 i 排内部、下边缘落在第 i+5 排内部（离排边界至少 EDGE_INSET，所以不贴路），
 * 即相交的街区恰为 6 块：半块 + 4 整块 + 半块。优先让窗口以「中心大街区排」的中心为中心（恰好居中）；
 * 能居中的窗口里挑边缘最接近排中点的；都不能居中时，取边缘在排中点、中心偏离最小的窗口。
 */
export function verticalView(blocks: readonly (Pick<Block, "x0" | "y0" | "x1" | "y1"> & { z?: string })[], mh: number = MH, allowExtension = false, centerOnMiddle = false): VerticalView {
  const real = blockRows(blocks);
  const big = real.filter((r) => r.kind === "big");
  if (real.length === 0) {
    const p = mh / 6;
    return { top: 0, bottom: mh, blocks: [], centerY: mh / 2, centerOffset: 0, span: 6 * p, short: true };
  }
  const starts = real.map((r) => r.y0);
  const P = starts.length > 1 ? (starts[starts.length - 1]! - starts[0]!) / (starts.length - 1) : mh / 6;
  const Hbar = (big.length ? big : real).reduce((a, r) => a + (r.y1 - r.y0), 0) / (big.length ? big.length : real.length);
  const n = real.length;
  const K = allowExtension ? VISIBLE_BLOCK_COUNT : Math.min(VISIBLE_BLOCK_COUNT, n);
  const lowest = allowExtension ? -K : 0;
  const highest = allowExtension ? n : n - K;
  const rowAt = (i: number): BlockRow => {
    if (i >= 0 && i < n) return real[i]!;
    const y0 = i < 0 ? real[0]!.y0 + i * P : real[n - 1]!.y0 + (i - (n - 1)) * P;
    return { y0, y1: y0 + Hbar, kind: "ext" };
  };
  const mid = (r: BlockRow) => (r.y0 + r.y1) / 2;
  const cRow = big.length ? big[Math.floor(big.length / 2)]! : real[Math.floor(n / 2)]!;
  const C = mid(cRow);

  let best: { score: number; top: number; bottom: number; i: number; centered: boolean; off: number } | null = null;
  for (let i = lowest; i <= highest; i++) {
    const r0 = rowAt(i);
    const r1 = rowAt(i + K - 1);
    const a1 = r0.y0 + EDGE_INSET * (r0.y1 - r0.y0);
    const b1 = r0.y1 - EDGE_INSET * (r0.y1 - r0.y0);
    const a2 = r1.y0 + EDGE_INSET * (r1.y1 - r1.y0);
    const b2 = r1.y1 - EDGE_INSET * (r1.y1 - r1.y0);
    // 以 C 为中心：top = C - h, bottom = C + h
    const lo = Math.max(C - b1, a2 - C);
    const hi = Math.min(C - a1, b2 - C);
    if (lo <= hi && hi > 0) {
      const target = (C - mid(r0) + (mid(r1) - C)) / 2;
      const h = Math.min(hi, Math.max(lo, target));
      const score = Math.abs(C - h - mid(r0)) + Math.abs(C + h - mid(r1));
      if (!best || !best.centered || score < best.score) best = { score, top: C - h, bottom: C + h, i, centered: true, off: 0 };
    } else if (!best || !best.centered) {
      const top = mid(r0);
      const bottom = mid(r1);
      const off = (top + bottom) / 2 - C;
      const score = Math.abs(off);
      if (!best || score < best.score) best = { score, top, bottom, i, centered: false, off };
    }
  }
  let b = best!;
  if (centerOnMiddle && !b.centered) {
    // 小游戏要求窗口严格以中心大街区为中心（街区居中优先于「6 块、边缘在块内」）：
    // 保持缩放（半高 h0 = 原窗口的一半），在 h0 ± 2 格里找最近的、上下边缘都落在街区内部的半高；找不到就用 h0。
    const h0 = (b.bottom - b.top) / 2;
    const inRow = (y: number) => real.some((r) => y >= r.y0 + EDGE_INSET * (r.y1 - r.y0) && y <= r.y1 - EDGE_INSET * (r.y1 - r.y0));
    let h = h0;
    for (let d = 0; d <= 2.0001; d += 0.05) {
      const hit = [h0 - d, h0 + d].find((x) => x > 0 && inRow(C - x) && inRow(C + x));
      if (hit !== undefined) {
        h = hit;
        break;
      }
    }
    b = { ...b, top: C - h, bottom: C + h, centered: true, off: 0 };
  }
  const shown: (BlockRow & { frac: number })[] = [];
  for (let i = b.i; i < b.i + K; i++) {
    const r = rowAt(i);
    const vis = Math.min(r.y1, b.bottom) - Math.max(r.y0, b.top);
    shown.push({ ...r, frac: vis / (r.y1 - r.y0) });
  }
  // 严格居中时露出的块数可能少于 6（当前城市是 5 块：0.8 + 3 整 + 0.8），只返回真正露出的块
  const visibleBlocks = centerOnMiddle ? shown.filter((r) => r.frac > 0) : shown;
  return { top: b.top, bottom: b.bottom, blocks: visibleBlocks, centerY: C, centerOffset: b.off, span: b.bottom - b.top, short: K < VISIBLE_BLOCK_COUNT };
}

export interface MapFitInput {
  /** 屏幕大小（设备像素）。 */
  screenW: number;
  screenH: number;
  /** 安全区（设备像素）：刘海 / 圆角 / 底部横条占掉的边。 */
  safeTop?: number;
  safeBottom?: number;
  safeLeft?: number;
  safeRight?: number;
  /** 竖向大街区周期（格），见 bigBlockPitchTiles(blocks, "y")。 */
  pitchTiles: number;
  /** 横向大街区列周期（格），见 bigBlockPitchTiles(blocks, "x")。 */
  colPitchTiles: number;
  /**
   * 竖向视野（世界格）：上 / 下边缘的 y，见 verticalView。屏幕上边缘对着 top、下边缘对着 bottom，缩放 = 屏幕高度 / (bottom - top)。
   * 不传就用「VISIBLE_BLOCKS 个 pitchTiles 高、以 centerY（默认城市中心）居中」。
   */
  vertical?: { top: number; bottom: number; blocks?: readonly unknown[] };
  centerY?: number;
  /** 缩小倍数（≥1，默认 1）：竖向视野按这个倍数放大，地图相应缩小、看到更多街区；城市之外露出外扩的郊区。 */
  zoomOut?: number;
  /** 额外放大倍数（默认 1，>1 表示 zoom in，例如 1.5 表示放大 50%）。 */
  zoom?: number;
  /** 横向滚动位置：屏幕中心对着的世界 x（格，城市左上角为 0）；不传就是城市中心。会被夹进 [scrollMin, scrollMax]。 */
  scrollX?: number;
  /** 竖向滚动位置：屏幕中心对着的世界 y（格，城市左上角为 0）；不传就是 centerY。会被夹进 [scrollYMin, scrollYMax]。 */
  scrollY?: number;
  /** 锁定底图外扩格数（同一套已烘焙底图切换缩放时传 lay.margin，避免重烘或矩形错位）。 */
  fixedMargin?: number;
  /** GL 纹理边长上限；地图画布不能超过它（超了就收小 margin）。不传不限制。 */
  maxTexture?: number;
}

export interface MapFit {
  /** 地图像素 → 屏幕像素的缩放。 */
  scale: number;
  /** 城市四周外扩的格数（传给 buildCityHD / NightRenderer）。 */
  margin: number;
  /** 地图画布的像素大小（城市 + 外扩，4 倍密度）。 */
  mapW: number;
  mapH: number;
  /** 地图画布铺到屏幕上的矩形（设备像素，原点在屏幕左上；可以比屏幕大）。 */
  view: { x: number; y: number; w: number; h: number };
  /** 可见的世界范围（格，城市左上角为 0,0；可以是负数 / 超过 MW、MH）。 */
  visible: { x0: number; y0: number; x1: number; y1: number };
  /** 因为纹理上限把 margin 收小了，屏幕边缘有一部分没有地图。 */
  clamped: boolean;
  /** 夹取后的横向滚动位置，及可滚动范围（格）。屏幕宽于整张地图时 min = max = 城市中心。 */
  scrollX: number;
  scrollMin: number;
  scrollMax: number;
  /** 夹取后的竖向滚动位置，及可滚动范围（格）。 */
  scrollY: number;
  scrollYMin: number;
  scrollYMax: number;
  /** 竖向 / 横向实际可见的街区数（竖向恒为 6；横向按 7.5 格的真实列周期算）。 */
  blocksV: number;
  blocksH: number;
  /** 屏幕上的安全矩形（HUD 摆放用）。 */
  safe: { x: number; y: number; w: number; h: number };
}

/** 屏幕中心能滚到的世界 x 范围（格）：屏幕左右边缘不超出地图（城市 + 两侧外扩 margin）。屏幕比地图还宽时固定在城市中心。 */
export function scrollRange(visibleW: number, margin: number): [number, number] {
  const lo = -margin + visibleW / 2;
  const hi = MW + margin - visibleW / 2;
  return lo > hi ? [MW / 2, MW / 2] : [lo, hi];
}

/** 屏幕中心能滚到的世界 y 范围（格）：屏幕上下边缘不超出地图（城市 + 上下外扩 margin）。屏幕比地图还高时固定在城市中心。 */
export function scrollRangeY(visibleH: number, margin: number): [number, number] {
  const lo = -margin + visibleH / 2;
  const hi = MH + margin - visibleH / 2;
  return lo > hi ? [MH / 2, MH / 2] : [lo, hi];
}

/** 把横向滚动位置夹进 scrollRange。 */
export function clampScrollX(x: number, visibleW: number, margin: number): number {
  const [lo, hi] = scrollRange(visibleW, margin);
  return Math.min(hi, Math.max(lo, x));
}

export function computeMapFit(inp: MapFitInput): MapFit {
  const top = inp.safeTop ?? 0;
  const bottom = inp.safeBottom ?? 0;
  const left = inp.safeLeft ?? 0;
  const right = inp.safeRight ?? 0;
  const safe = { x: left, y: top, w: Math.max(1, inp.screenW - left - right), h: Math.max(1, inp.screenH - top - bottom) };

  const tilePx = TS * HD; // 地图像素 / 格
  const zoom = Math.max(0.25, inp.zoom ?? 1);
  const spanY = ((inp.vertical ? inp.vertical.bottom - inp.vertical.top : VISIBLE_BLOCKS * inp.pitchTiles) * Math.max(1, inp.zoomOut ?? 1)) / zoom;
  const scale = inp.screenH / (spanY * tilePx);
  const ptile = tilePx * scale; // 屏幕像素 / 格
  // 竖向：默认对齐 baseCenterY，传 scrollY 时围绕地图滚；横向：屏幕中心对着 scrollX（默认城市中心）
  const cx = inp.screenW / 2;
  const cy = inp.screenH / 2;
  const halfW = cx / ptile;
  const baseCenterY = inp.vertical ? (inp.vertical.top + inp.vertical.bottom) / 2 : (inp.centerY ?? MH / 2);
  let margin: number;
  let clamped = false;
  if (inp.fixedMargin !== undefined) {
    margin = inp.fixedMargin;
  } else {
    // 外扩格数只按「居中时」屏幕边缘超出城市多少来定，和滚动位置无关（渲染器的底图按它画好，滚动时不重烘）
    const need = Math.max(0, halfW - MW / 2, (inp.screenW - cx) / ptile - MW / 2, cy / ptile - baseCenterY, baseCenterY + (inp.screenH - cy) / ptile - MH);
    margin = Math.min(MAX_MARGIN_TILES, Math.max(EDGE_MARGIN_TILES, Math.ceil(need) + 2));
    if (inp.maxTexture !== undefined) {
      const cap = Math.floor((inp.maxTexture / HD - Math.max(W, H)) / (2 * TS));
      if (margin > cap) {
        margin = Math.max(0, cap);
        clamped = margin < Math.ceil(need);
      }
    }
  }
  const [scrollMin, scrollMax] = scrollRange(inp.screenW / ptile, margin);
  const scrollX = clampScrollX(inp.scrollX ?? MW / 2, inp.screenW / ptile, margin);
  const [scrollYMin, scrollYMax] = scrollRangeY(inp.screenH / ptile, margin);
  const scrollY = inp.scrollY === undefined ? baseCenterY : Math.min(scrollYMax, Math.max(scrollYMin, inp.scrollY));
  const visible = {
    x0: scrollX - halfW,
    x1: scrollX + (inp.screenW - cx) / ptile,
    y0: scrollY - cy / ptile,
    y1: scrollY + (inp.screenH - cy) / ptile,
  };
  const mapW = (W + 2 * margin * TS) * HD;
  const mapH = (H + 2 * margin * TS) * HD;
  const vw = mapW * scale;
  const vh = mapH * scale;
  return {
    scale,
    margin,
    mapW,
    mapH,
    // 地图画布的左边对着世界 x = -margin，上边对着世界 y = -margin
    view: { x: Math.round(cx + (-margin - scrollX) * ptile), y: Math.round(cy + (-margin - scrollY) * ptile), w: vw, h: vh },
    visible,
    clamped,
    scrollX,
    scrollMin,
    scrollMax,
    scrollY,
    scrollYMin,
    scrollYMax,
    blocksV: inp.vertical ? (inp.vertical.blocks?.length ?? VISIBLE_BLOCK_COUNT) : (visible.y1 - visible.y0) / inp.pitchTiles,
    blocksH: (visible.x1 - visible.x0) / inp.colPitchTiles,
    safe,
  };
}

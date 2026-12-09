import { describe, expect, it } from "vitest";
import { MH, MW } from "../../../platform/web/src/city/city";
import { blockGrid, intersects, PX_PER_TILE, TILE_TILES, TiledCity, type BlitFn, type CanvasLike, type LayerName } from "../../../platform/web/src/gfx/tiles";

interface Fake extends CanvasLike {
  px: Uint32Array;
}
const mk = (w = 0, h = 0): Fake => ({ width: w, height: h, px: new Uint32Array(w * h) });
const blit: BlitFn = (src, dst, sx, sy, w, h) => {
  const s = src as Fake;
  const d = dst as Fake;
  d.width = w;
  d.height = h;
  d.px = new Uint32Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) d.px[y * w + x] = s.px[(sy + y) * s.width + sx + x]!;
};
/** 每个像素都不同的整图（哈希），任何错位 / 重叠 / 缝都会让比对失败。 */
function source(margin: number, salt: number): Fake {
  const w = (MW + 2 * margin) * PX_PER_TILE;
  const h = (MH + 2 * margin) * PX_PER_TILE;
  const c = mk(w, h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) c.px[y * w + x] = (Math.imul(x + 1, 73856093) ^ Math.imul(y + 1, 19349663) ^ salt) >>> 0 || 1;
  return c;
}
const build = (margin: number, maxResident?: number, release?: (c: CanvasLike) => void) => {
  const src: Record<LayerName, Fake> = { base: source(margin, 1), lit: source(margin, 2), glowC: source(margin, 3) };
  const t = new TiledCity({ margin, mw: MW, mh: MH, sources: src, makeCanvas: () => mk(), blit, maxResident, release });
  return { t, src };
};

/** 软件版最近邻光栅：屏幕像素中心 → 地图像素 → 纹素。0 表示没有地图（黑）。 */
function renderWhole(src: Fake, scale: number, vx: number, vy: number, sw: number, sh: number): Uint32Array {
  const out = new Uint32Array(sw * sh);
  for (let y = 0; y < sh; y++) {
    const my = Math.floor((y + 0.5 - vy) / scale);
    if (my < 0 || my >= src.height) continue;
    for (let x = 0; x < sw; x++) {
      const mx = Math.floor((x + 0.5 - vx) / scale);
      if (mx >= 0 && mx < src.width) out[y * sw + x] = src.px[my * src.width + mx]!;
    }
  }
  return out;
}
/** 分块版：每块是地图像素里的整数矩形，块内用 (m - 块起点) / 块宽 作 UV，再取纹素；每个像素只属于一个块。 */
function renderTiled(t: TiledCity, layer: LayerName, margin: number, scale: number, vx: number, vy: number, sw: number, sh: number, hits?: Uint8Array): Uint32Array {
  const out = new Uint32Array(sw * sh);
  const view = { x0: (-vx) / scale / PX_PER_TILE - margin - 0.25, y0: (-vy) / scale / PX_PER_TILE - margin - 0.25, x1: (sw - vx) / scale / PX_PER_TILE - margin + 0.25, y1: (sh - vy) / scale / PX_PER_TILE - margin + 0.25 };
  for (const b of t.beginFrame(view)) {
    const tex = t.canvasOf(b, layer) as Fake;
    const rx0 = (b.rect.x0 + margin) * PX_PER_TILE;
    const ry0 = (b.rect.y0 + margin) * PX_PER_TILE;
    const rx1 = (b.rect.x1 + margin) * PX_PER_TILE;
    const ry1 = (b.rect.y1 + margin) * PX_PER_TILE;
    for (let y = 0; y < sh; y++) {
      const my = (y + 0.5 - vy) / scale;
      if (my < ry0 || my >= ry1) continue;
      for (let x = 0; x < sw; x++) {
        const mx = (x + 0.5 - vx) / scale;
        if (mx < rx0 || mx >= rx1) continue;
        const u = (mx - rx0) / tex.width;
        const v = (my - ry0) / tex.height;
        out[y * sw + x] = tex.px[Math.floor(v * tex.height) * tex.width + Math.floor(u * tex.width)]!;
        if (hits) hits[y * sw + x]!++;
      }
    }
  }
  return out;
}

describe("块网格", () => {
  it("块锚在世界原点：边界是 TILE_TILES 的整数倍，边缘块裁到地图范围，所有块恰好无缝无重叠地铺满地图", () => {
    for (const margin of [4, 7, 16, 22, 40]) {
      const map = { x0: -margin, y0: -margin, x1: MW + margin, y1: MH + margin };
      const g = blockGrid(map);
      let area = 0;
      for (const b of g) {
        area += (b.rect.x1 - b.rect.x0) * (b.rect.y1 - b.rect.y0);
        expect(b.rect.x1 - b.rect.x0).toBeLessThanOrEqual(TILE_TILES);
        expect(b.rect.x0 % TILE_TILES === 0 || b.rect.x0 === map.x0).toBe(true);
        expect(b.rect.y1 % TILE_TILES === 0 || b.rect.y1 === map.y1).toBe(true);
        expect(Number.isInteger(b.rect.x0 * PX_PER_TILE)).toBe(true);
      }
      expect(area).toBe((map.x1 - map.x0) * (map.y1 - map.y0));
      for (let i = 0; i < g.length; i++) for (let j = i + 1; j < g.length; j++) expect(intersects(g[i]!.rect, g[j]!.rect)).toBe(false);
    }
  });

  it("块 = (类型, 世界格坐标, 层图集)：现在只有 baked；块身份和 margin 无关", () => {
    const a = build(4).t;
    const b = build(22).t;
    expect(a.blocks.every((x) => x.type === "baked")).toBe(true);
    const key = (t: TiledCity) => new Set(t.blocks.map((x) => `${x.bx},${x.by}`));
    for (const k of key(a)) expect(key(b).has(k)).toBe(true);
    expect(a.blocks[0]!.layers).toEqual({});
  });
});

describe("分块拼装 = 整图（软件光栅逐像素比对）", () => {
  const SW = 150;
  const SH = 330;
  const cases: [string, number, number, number, number][] = [
    // [名字, margin, 缩放, 地图左上角在屏幕的 x, y]
    ["整数缩放 1×、居中", 4, 1, -480, -600],
    ["非整数缩放 2.31", 4, 2.31, -700, -90],
    ["非整数缩放 2.77，贴着块边界", 4, 2.77, -(16 + 4) * 32 * 2.77 + 0.4, -(32 + 4) * 32 * 2.77],
    ["2.77，边界差半个像素", 22, 2.77, -(16 + 22) * 32 * 2.77 - 0.5, -1500],
    ["大外扩 margin 22（边缘块被裁）", 22, 2.5, -30, -40],
    ["地图右下边缘附近", 4, 2.31, -(MW + 8) * 32 * 2.31 + 100, -(MH + 8) * 32 * 2.31 + 200],
  ];
  for (const [name, margin, scale, vx, vy] of cases) {
    it(name, () => {
      const { t, src } = build(margin);
      const hits = new Uint8Array(SW * SH);
      for (const layer of ["base", "lit", "glowC"] as const) {
        const whole = renderWhole(src[layer], scale, vx, vy, SW, SH);
        const tiled = renderTiled(t, layer, margin, scale, vx, vy, SW, SH, layer === "base" ? hits : undefined);
        let diff = 0;
        for (let i = 0; i < whole.length; i++) if (whole[i] !== tiled[i]) diff++;
        expect(diff).toBe(0);
      }
      // 有地图的像素恰好被一个块覆盖一次（没有缝、没有重叠）
      const whole = renderWhole(src.base, scale, vx, vy, SW, SH);
      for (let i = 0; i < whole.length; i++) expect(hits[i]).toBe(whole[i] ? 1 : 0);
    });
  }

  it("连续滚动 200 个位置（含每个块边界），分块和整图始终一致", () => {
    const margin = 4;
    const { t, src } = build(margin, 24);
    const scale = 2.77;
    let bad = 0;
    for (let i = 0; i < 200; i++) {
      const vx = -i * 7.3 - 20;
      const whole = renderWhole(src.base, scale, vx, -300, 80, 120);
      const tiled = renderTiled(t, "base", margin, scale, vx, -300, 80, 120);
      for (let k = 0; k < whole.length; k++) if (whole[k] !== tiled[k]) bad++;
    }
    expect(bad).toBe(0);
  });
});

describe("LRU 驻留", () => {
  it("不超过上限就不释放；超了释放最久没用的，并通知渲染器；本帧要画的不会被释放；再用会重新切出", () => {
    const released: CanvasLike[] = [];
    const { t } = build(4, 6, (c) => released.push(c));
    const view = (bx: number) => ({ x0: bx * TILE_TILES + 0.5, y0: -3.5, x1: bx * TILE_TILES + 1, y1: -3 });
    // 每次只看一块，三层都切出来 = 3 张画布
    for (const bx of [0, 1]) {
      for (const b of t.beginFrame(view(bx))) for (const l of ["base", "lit", "glowC"] as const) t.canvasOf(b, l);
    }
    expect(t.stats().resident).toBe(6);
    expect(released).toHaveLength(0);
    for (const b of t.beginFrame(view(2))) for (const l of ["base", "lit", "glowC"] as const) t.canvasOf(b, l);
    expect(t.stats().resident).toBe(9); // 本帧开始时还没超（6 ≤ 6），帧内新增的下一帧再淘汰
    t.beginFrame(view(2));
    expect(t.stats().resident).toBe(6);
    expect(released).toHaveLength(3);
    // 被淘汰的是最旧的块（bx=0），当前块还在
    const cur = t.blocks.find((b) => b.bx === 2 && b.by === -1)!;
    expect(Object.keys(cur.layers)).toHaveLength(3);
    const old = t.blocks.find((b) => b.bx === 0 && b.by === -1)!;
    expect(Object.keys(old.layers)).toHaveLength(0);
    // 再用旧块会重新切出
    const again = t.canvasOf(old, "base") as Fake;
    expect(again.width).toBe((old.rect.x1 - old.rect.x0) * PX_PER_TILE);
    const st = t.stats();
    expect(st.blocks).toBe(t.blocks.length);
    expect(st.residentBytes).toBeGreaterThan(0);
  });
});

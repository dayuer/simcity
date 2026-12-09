// 地图分块：把烘好的整张 4 倍底图 / 亮灯层 / 光晕层切成固定大小的块，每块一张独立纹理，
// 只画和视口相交的块，滚动时按需切出并上传、用 LRU 释放。
//
// 块的坐标系：世界格（城市左上角 = 0,0；外扩区域是负数 / 超过 MW、MH）。块网格锚在世界原点上：
// 块 (bx, by) 覆盖世界格 [bx*TILE_TILES, (bx+1)*TILE_TILES) × [by*TILE_TILES, (by+1)*TILE_TILES)，再裁到地图范围内
// （地图 = 城市 + 四周外扩 margin 格）。块的身份和 margin 无关，以后按街区类型组合渲染时块可以原样复用。
//
// 块大小 TILE_TILES = 16 格 = 128 世界单位 = 512 像素（4 倍密度，每格 32 像素）：
//   - 边长是整数格 × 32px，块边界永远落在整数像素上（切块、顶点和 UV 都是整数运算）；
//   - 远小于任何 GL 纹理上限（≤ 2048），不再受 MAX_TEXTURE_SIZE 约束；
//   - 手机竖屏（竖 6 个街区周期 ≈ 34 格宽 ≈ 15 格）一屏只和约 2×3 到 3×4 块相交，每层每帧 6–12 次绘制；
//   - 单块 512×512×4 = 1MB，三层一块 3MB，LRU 上限几十块也只有几十 MB。

export const TILE_TILES = 16;
/** 每格的像素数（4 倍密度）。 */
export const PX_PER_TILE = 32;

/** 块类型。现在只有把现有城市烘焙结果切开的 "baked"；按街区类型组合渲染是下一步，类型清单由那一步设计。 */
export type BlockType = "baked";
export type LayerName = "base" | "lit" | "glowC";
export const LAYER_NAMES: readonly LayerName[] = ["base", "lit", "glowC"];

/** 世界格的矩形（右、下开区间）。 */
export interface TileRect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** 块 = (类型, 世界格坐标, 层图集)。layers 是按需切出的纹理画布，被 LRU 释放后为 undefined。 */
export interface MapBlock {
  type: BlockType;
  bx: number;
  by: number;
  /** 裁到地图范围后的世界格范围。 */
  rect: TileRect;
  layers: Partial<Record<LayerName, CanvasLike>>;
}

export interface CanvasLike {
  width: number;
  height: number;
}

/** 把 src 的 (sx,sy,w,h) 拷到 dst 的 (0,0)。默认实现走 Canvas2D；测试里换成纯数组版本。 */
export type BlitFn = (src: CanvasLike, dst: CanvasLike, sx: number, sy: number, w: number, h: number) => void;

export const canvasBlit: BlitFn = (src, dst, sx, sy, w, h) => {
  dst.width = w;
  dst.height = h;
  const ctx = (dst as unknown as HTMLCanvasElement).getContext("2d")!;
  ctx.drawImage(src as unknown as CanvasImageSource, sx, sy, w, h, 0, 0, w, h);
};

export interface TiledCityOptions {
  /** 城市外扩格数：地图范围 = [-margin, MW+margin) × [-margin, MH+margin)。 */
  margin: number;
  mw: number;
  mh: number;
  /** 烘焙好的整层画布（像素 = (格 + margin) * 32）。 */
  sources: Record<LayerName, CanvasLike>;
  makeCanvas: () => CanvasLike;
  blit?: BlitFn;
  /** 释放一块纹理时通知渲染器删 GPU 纹理。 */
  release?: (c: CanvasLike) => void;
  /** 驻留画布（所有层加起来）上限。 */
  maxResident?: number;
}

export interface TileStats {
  /** 地图一共多少块。 */
  blocks: number;
  /** 当前驻留（已切出、占着纹理）的块层画布数。 */
  resident: number;
  residentBytes: number;
  /** 最近一帧和视口相交的块数。 */
  visible: number;
}

export class TiledCity {
  readonly map: TileRect;
  readonly blocks: MapBlock[] = [];
  private grid = new Map<string, MapBlock>();
  private lru = new Map<CanvasLike, { block: MapBlock; layer: LayerName }>(); // 插入顺序 = 最近使用顺序
  private visibleCount = 0;
  private opts: TiledCityOptions;
  private maxResident: number;

  constructor(opts: TiledCityOptions) {
    this.opts = opts;
    this.maxResident = opts.maxResident ?? 72;
    this.map = { x0: -opts.margin, y0: -opts.margin, x1: opts.mw + opts.margin, y1: opts.mh + opts.margin };
    for (const b of blockGrid(this.map)) {
      const blk: MapBlock = { type: "baked", bx: b.bx, by: b.by, rect: b.rect, layers: {} };
      this.blocks.push(blk);
      this.grid.set(`${b.bx},${b.by}`, blk);
    }
  }

  /** 和世界格矩形 view 相交的块（按行优先）。 */
  visibleBlocks(view: TileRect): MapBlock[] {
    return this.blocks.filter((b) => intersects(b.rect, view));
  }

  /** 取块某一层的纹理画布；没有就从整层画布里切出来（必要时先 LRU 淘汰）。 */
  canvasOf(b: MapBlock, layer: LayerName): CanvasLike {
    let c = b.layers[layer];
    if (c) {
      this.lru.delete(c); // 移到最近使用端
      this.lru.set(c, { block: b, layer });
      return c;
    }
    c = this.opts.makeCanvas();
    const r = b.rect;
    const m = this.opts.margin;
    (this.opts.blit ?? canvasBlit)(
      this.opts.sources[layer],
      c,
      (r.x0 + m) * PX_PER_TILE,
      (r.y0 + m) * PX_PER_TILE,
      (r.x1 - r.x0) * PX_PER_TILE,
      (r.y1 - r.y0) * PX_PER_TILE,
    );
    b.layers[layer] = c;
    this.lru.set(c, { block: b, layer });
    return c;
  }

  /**
   * 一帧开始前调用：按本帧要画的块更新「最近使用」，再把超出上限的最旧画布释放。
   * 本帧要画的块不会被淘汰（上限小于一帧用量时驻留数会临时超限）。
   */
  beginFrame(view: TileRect): MapBlock[] {
    const vis = this.visibleBlocks(view);
    this.visibleCount = vis.length;
    const keep = new Set(vis);
    for (const [c, info] of this.lru) {
      if (this.lru.size <= this.maxResident) break;
      if (keep.has(info.block)) continue;
      this.lru.delete(c);
      delete info.block.layers[info.layer];
      this.opts.release?.(c);
    }
    return vis;
  }

  /** 释放所有驻留在 GPU 的切片纹理（换季重烘底图时调用，防显存泄漏）。 */
  dispose(): void {
    for (const [c, info] of this.lru) {
      delete info.block.layers[info.layer];
      this.opts.release?.(c);
    }
    this.lru.clear();
  }

  stats(): TileStats {
    let bytes = 0;
    for (const c of this.lru.keys()) bytes += c.width * c.height * 4;
    return { blocks: this.blocks.length, resident: this.lru.size, residentBytes: bytes, visible: this.visibleCount };
  }
}

/** 地图范围被块网格切成的块（块边界落在 TILE_TILES 的整数倍上，边缘块裁到地图范围）。 */
export function blockGrid(map: TileRect): { bx: number; by: number; rect: TileRect }[] {
  const out: { bx: number; by: number; rect: TileRect }[] = [];
  const bx0 = Math.floor(map.x0 / TILE_TILES);
  const bx1 = Math.floor((map.x1 - 1) / TILE_TILES);
  const by0 = Math.floor(map.y0 / TILE_TILES);
  const by1 = Math.floor((map.y1 - 1) / TILE_TILES);
  for (let by = by0; by <= by1; by++) {
    for (let bx = bx0; bx <= bx1; bx++) {
      out.push({
        bx,
        by,
        rect: {
          x0: Math.max(map.x0, bx * TILE_TILES),
          y0: Math.max(map.y0, by * TILE_TILES),
          x1: Math.min(map.x1, (bx + 1) * TILE_TILES),
          y1: Math.min(map.y1, (by + 1) * TILE_TILES),
        },
      });
    }
  }
  return out;
}

export function intersects(a: TileRect, b: TileRect): boolean {
  return a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
}

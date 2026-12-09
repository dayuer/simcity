// 画布界面的舞台：持有当前节点树，负责排版、重画（有变化才画）和触摸转发。
// 绘制目标（GL 或 Canvas2D）由调用方通过 begin / end 接进来，所以这里不依赖任何平台对象。

import { TextCache, drawTree, type Ctx2, type TextBitmap, type TextRasterizer } from "./draw";
import { hitTest, layout, type UiNode } from "./layout";
import { ListScroll } from "./listScroll";
import { TapTracker } from "./touch";

export interface StageOpts {
  ctx: Ctx2;
  rasterizer: TextRasterizer;
  /** 逻辑尺寸（窗口宽高）与渲染比例（画布像素 / 逻辑像素）。 */
  w: number;
  h: number;
  scale: number;
  /** 开始一帧（清屏、设好视口）/ 结束一帧（提交）。 */
  begin(): void;
  end(): void;
  /** 文字贴图被缓存淘汰时释放对应的 GPU 纹理。 */
  release?(b: TextBitmap): void;
}

export class UiStage {
  private root: UiNode | null = null;
  private dirty = false;
  private readonly texts: TextCache;
  private readonly tap: TapTracker;
  private scrolls = new Map<string, ListScroll>();
  private activeScroll: ListScroll | null = null;

  constructor(private o: StageOpts) {
    // 淘汰一张文字贴图：先让 GL 释放它的纹理，再把画布回收复用（顺序不能反，否则复用画布时还挂着旧纹理）
    this.texts = new TextCache(o.rasterizer, 256, (b) => {
      o.release?.(b);
      o.rasterizer.recycle?.(b);
    });
    this.tap = new TapTracker(() => this.root);
  }

  /** 某个滚动容器当前的偏移；给界面构建函数在重建树时带上。 */
  scrollY(id: string): number {
    return this.scrolls.get(id)?.y ?? 0;
  }

  /** 把某个滚动容器复位到顶部（换页时用）。 */
  resetScroll(id: string): void {
    this.scrolls.delete(id);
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

  /** 换一棵树（每次状态变化重建整棵树，界面小，够快）。滚动偏移按节点 id 保留。 */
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

  /** 这个点上有没有可点击或可滚动的界面节点。夜里界面叠在地图上：命中就给界面，没命中让地图拖动。 */
  hits(x: number, y: number): boolean {
    return this.root !== null && (hitTest(this.root, x, y) !== null || this.scrollAt(x, y) !== null);
  }

  /** 返回指定 id 节点当前的排版矩形（逻辑像素）；找不到返回 null。 */
  rectOf(id: string): { x: number; y: number; w: number; h: number } | null {
    const find = (n: UiNode): UiNode | null => {
      if (n.id === id) return n;
      if (n.children) {
        for (const c of n.children) {
          const hit = find(c);
          if (hit) return hit;
        }
      }
      return null;
    };
    const hit = this.root ? find(this.root) : null;
    if (!hit || hit.x === undefined || hit.y === undefined || hit.rw === undefined || hit.rh === undefined) return null;
    return { x: hit.x, y: hit.y, w: hit.rw, h: hit.rh };
  }

  /** 不管有没有变化都画一遍（底下的地图每帧重画整屏时，叠在上面的界面也得每帧重画）。 */
  redraw(): boolean {
    this.dirty = true;
    return this.render();
  }

  /** 有变化才画；返回这一帧有没有画。 */
  render(): boolean {
    if (!this.dirty || !this.root) return false;
    this.dirty = false;
    this.o.begin();
    drawTree(this.o.ctx, this.root, { scale: this.o.scale, pressed: this.tap.pressed, texts: this.texts, viewH: this.o.h });
    this.o.end();
    return true;
  }

  down(x: number, y: number, now = 0): void {
    void now;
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

  cancel(): void {
    this.tap.cancel();
    this.activeScroll = null;
    this.dirty = true;
  }
}

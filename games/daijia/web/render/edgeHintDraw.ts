// 边缘订单提示的绘制层：自己有一张和屏幕等大的画布（设备像素），每帧 update 算提示与布局，paint 只在画面真的变了时重画。
// 逻辑在 edgeHints.ts，这里只管画、淡入淡出、弹跳，以及把触摸点换成要滚到的街区。
import type { MapFit } from "../../../../platform/web/src/city/mapFit";
import {
  blockOnScreen,
  EDGE_HINT_BOUNCE_MS,
  EDGE_HINT_FADE_MS,
  EdgeHintTracker,
  hitEdgeHint,
  placeEdgeHints,
  type BlockBox,
  type EdgeHint,
  type HintOrder,
  type PlacedEdgeHint,
  type Side,
} from "./edgeHints";

const TIER_FILL: Record<EdgeHint["tier"], string> = { ok: "#7be08a", warn: "#ffd24a", urgent: "#ff5d6c" };
const OUTLINE = "#0a0b14";
const INK = "#20203a";
const MORE_FILL = "#f4f1ff";
const ARROW: Record<Side, [number, number]> = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] };
/** 胶囊里各段的尺寸（CSS 像素，用时乘 dpr）。 */
const PAD_CSS = 7;
const ARROW_CSS = 12;
const BADGE_CSS = 16;

interface Shown {
  p: PlacedEdgeHint;
  /** 不透明度 0..1（淡入淡出）。 */
  a: number;
  /** 弹跳进度，量化到 1/12（避免每帧都重画）。0 = 不在弹跳。 */
  phase: number;
}

export class EdgeHintLayer {
  readonly canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private tracker = new EdgeHintTracker();
  private shown = new Map<string, Shown>();
  private placed: PlacedEdgeHint[] = [];
  private lastNow = 0;
  private sig = "";
  private dpr = 1;
  private w = 0;
  private h = 0;

  constructor(createCanvas: () => HTMLCanvasElement) {
    this.canvas = createCanvas();
    this.ctx = this.canvas.getContext("2d") as CanvasRenderingContext2D;
  }

  /** 每帧调用。t = 快照游戏时间，now = 真实毫秒，screenW/H 与 dpr 同 computeLayout（设备像素）。 */
  update(now: number, t: number, orders: readonly HintOrder[], blocks: readonly BlockBox[], fit: MapFit, screenW: number, screenH: number, dpr: number): void {
    if (screenW !== this.w || screenH !== this.h) {
      this.w = screenW;
      this.h = screenH;
      this.canvas.width = screenW;
      this.canvas.height = screenH;
      this.sig = "";
    }
    this.dpr = dpr;
    const dt = this.lastNow ? Math.min(100, now - this.lastNow) : 0;
    this.lastNow = now;
    const hints = this.tracker.update(now, t, orders, blocks, (b) => blockOnScreen(b, fit.visible));
    this.placed = placeEdgeHints(hints, fit, screenW, screenH, dpr, (h) => this.widthOf(h));
    const live = new Set(this.placed.map((p) => p.key));
    for (const p of this.placed) {
      const e = this.shown.get(p.key) ?? { p, a: 0, phase: 0 };
      e.p = p;
      if (p.hint) {
        const k = Math.min(1, Math.max(0, (now - p.hint.bounceAt) / EDGE_HINT_BOUNCE_MS));
        e.phase = k >= 1 ? 0 : Math.round(k * 12) / 12;
      }
      this.shown.set(p.key, e);
    }
    for (const [key, e] of this.shown) {
      const target = live.has(key) ? 1 : 0;
      const step = Math.min(Math.abs(target - e.a), dt / EDGE_HINT_FADE_MS);
      e.a += Math.sign(target - e.a) * step;
      if (target === 0 && e.a <= 0) this.shown.delete(key);
    }
  }

  /** 把当前画面画到画布上；画面没变返回 false（调用方就不用重新上传纹理）。 */
  paint(): boolean {
    const entries = [...this.shown.values()].filter((e) => e.a > 0.01);
    const sig = entries
      .map((e) => `${e.p.key}|${Math.round(e.p.rect.x)},${Math.round(e.p.rect.y)},${Math.round(e.p.rect.w)}|${Math.round(e.a * 8)}|${Math.round(e.phase * 12)}|${e.p.hint?.count ?? e.p.more}|${e.p.hint?.tier ?? ""}`)
      .join(";");
    if (sig === this.sig) return false;
    this.sig = sig;
    const c = this.ctx;
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.globalAlpha = 1;
    c.clearRect(0, 0, this.w, this.h);
    for (const e of entries) this.drawOne(e);
    c.globalAlpha = 1;
    return true;
  }

  /** 当前摆好的提示（设备像素）：只给测试 / 调试看（小游戏的测试构建把它挂到全局）。 */
  get placedHints(): PlacedEdgeHint[] {
    return this.placed;
  }

  /** 触摸点（设备像素）命中的提示所对应的街区；没命中返回 null。 */
  hitTest(x: number, y: number): PlacedEdgeHint | null {
    return hitEdgeHint(this.placed, x, y);
  }

  private label(h: EdgeHint): string {
    return `${h.name || "街区"} ¥${h.fare}${h.vip ? " VIP" : h.long ? " 长途" : ""}`;
  }

  private widthOf(h: EdgeHint): number {
    const d = this.dpr;
    this.ctx.font = `bold ${Math.round(12 * d)}px sans-serif`;
    const textW = this.ctx.measureText(this.label(h)).width;
    return ARROW_CSS * d + textW + PAD_CSS * 2 * d + (h.count > 1 ? BADGE_CSS * d + 4 * d : 0);
  }

  private pill(x: number, y: number, w: number, h: number) {
    const c = this.ctx;
    const r = h / 2;
    c.beginPath();
    c.moveTo(x + r, y);
    c.lineTo(x + w - r, y);
    c.arc(x + w - r, y + r, r, -Math.PI / 2, Math.PI / 2);
    c.lineTo(x + r, y + h);
    c.arc(x + r, y + r, r, Math.PI / 2, (Math.PI * 3) / 2);
    c.closePath();
  }

  private drawOne(e: Shown): void {
    const c = this.ctx;
    const d = this.dpr;
    const { p } = e;
    const [dx, dy] = ARROW[p.side];
    // 弹跳：朝屏幕里面弹一下再回来（sin 半个周期）
    const off = Math.sin(e.phase * Math.PI) * 6 * d;
    const r = { x: p.rect.x - dx * off, y: p.rect.y - dy * off, w: p.rect.w, h: p.rect.h };
    c.globalAlpha = e.a;
    if (!p.hint) {
      const label = `+${p.more}`;
      c.font = `bold ${Math.round(12 * d)}px sans-serif`;
      this.pill(r.x, r.y, r.w, r.h);
      c.fillStyle = MORE_FILL;
      c.fill();
      c.lineWidth = 2 * d;
      c.strokeStyle = OUTLINE;
      c.stroke();
      c.fillStyle = INK;
      c.textBaseline = "middle";
      c.textAlign = "center";
      c.fillText(label, r.x + r.w / 2, r.y + r.h / 2);
      c.textAlign = "start";
      c.globalAlpha = 1;
      return;
    }
    const h = p.hint;
    this.pill(r.x, r.y, r.w, r.h);
    c.fillStyle = TIER_FILL[h.tier];
    c.fill();
    c.lineWidth = 2 * d;
    c.strokeStyle = OUTLINE;
    c.stroke();
    // 箭头：朝街区所在的方向，画在胶囊的起始端（左 / 上）或末端（右 / 下）
    const cx = dx > 0 ? r.x + r.w - (ARROW_CSS * d) / 2 : r.x + (ARROW_CSS * d) / 2;
    const cy = r.y + r.h / 2;
    const s = 4.5 * d;
    c.beginPath();
    c.moveTo(cx + dx * s, cy + dy * s);
    c.lineTo(cx - dx * s * 0.6 - dy * s, cy - dy * s * 0.6 + dx * s);
    c.lineTo(cx - dx * s * 0.6 + dy * s, cy - dy * s * 0.6 - dx * s);
    c.closePath();
    c.fillStyle = INK;
    c.fill();
    // 文字：街区名 + 最紧迫的 ¥（+ 标签）
    c.font = `bold ${Math.round(12 * d)}px sans-serif`;
    c.fillStyle = INK;
    c.textBaseline = "middle";
    const textX = dx < 0 ? r.x + ARROW_CSS * d + PAD_CSS * d / 2 : r.x + PAD_CSS * d;
    c.fillText(this.label(h), textX, cy);
    // 数量角标：多于一单才有
    if (h.count > 1) {
      const bd = BADGE_CSS * d;
      const bx = r.x + r.w - bd - 4 * d;
      const by = cy - bd / 2;
      c.beginPath();
      c.arc(bx + bd / 2, by + bd / 2, bd / 2, 0, Math.PI * 2);
      c.fillStyle = OUTLINE;
      c.fill();
      c.font = `bold ${Math.round(11 * d)}px sans-serif`;
      c.fillStyle = "#ffffff";
      c.textAlign = "center";
      c.fillText(String(h.count), bx + bd / 2, cy + 0.5 * d);
      c.textAlign = "start";
    }
    c.globalAlpha = 1;
  }
}

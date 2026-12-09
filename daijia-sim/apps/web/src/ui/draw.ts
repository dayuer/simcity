// 把排好版的节点树画到 2D 上下文（原生 Canvas2D 或 GLContext2D 都行，只用 fillRect / drawImage / save / restore / 缩放）。
// 文字先整段光栅化成画布再贴图（GL 上下文没有 fillText），缓存在 TextCache 里。

import { PIXEL_ICONS } from "./icons";
import { COLOR, FONT } from "./theme";
import { LINE_HEIGHT, DEFAULT_SIZE, SHADOW, byZ, type UiNode } from "./layout";

export interface Ctx2 {
  fillStyle: string | CanvasGradient | CanvasPattern;
  globalAlpha: number;
  fillRect(x: number, y: number, w: number, h: number): void;
  drawImage(img: CanvasImageSource, ...r: number[]): void;
  save(): void;
  restore(): void;
}

/** 一张已光栅化的文字。 */
export interface TextBitmap {
  canvas: { width: number; height: number };
  /** 逻辑宽高（画布像素 / 缩放）。 */
  w: number;
  h: number;
}

export interface TextRasterizer {
  /** 量宽（逻辑像素），和 layout 用同一个。 */
  measure(text: string, size: number, font: string): number;
  /** 光栅化一行文字。 */
  raster(text: string, size: number, font: string, color: string): TextBitmap;
  /** 缓存淘汰了这张文字贴图：画布回收进池子，下次光栅化复用（小游戏里每次 createCanvas 都是新的原生画布，不回收会越建越多直到被系统杀掉）。 */
  recycle?(b: TextBitmap): void;
}

/** 文字缓存：键是 字符串+字体+字号+颜色，最近最少使用淘汰。 */
export class TextCache {
  private map = new Map<string, TextBitmap>();
  constructor(private r: TextRasterizer, private cap = 256, private onEvict?: (b: TextBitmap) => void) {}

  get(text: string, size: number, font: string, color: string): TextBitmap {
    const key = `${size}|${font}|${color}|${text}`;
    const hit = this.map.get(key);
    if (hit) {
      this.map.delete(key);
      this.map.set(key, hit);
      return hit;
    }
    const made = this.r.raster(text, size, font, color);
    this.map.set(key, made);
    if (this.map.size > this.cap) {
      const oldest = this.map.keys().next().value as string;
      const gone = this.map.get(oldest)!;
      this.map.delete(oldest);
      this.onEvict?.(gone);
    }
    return made;
  }

  get size(): number {
    return this.map.size;
  }
}


/**
 * 立体像素按钮 / 面板的外观，和 index.html 的 .px-btn、.px-panel 对应。
 * 节点矩形的底部 SHADOW 像素是投影，本体在上面；按下时本体下沉 3 像素。
 */
function drawBox(ctx: Ctx2, n: UiNode, pressed: boolean): void {
  const x = n.x!, y = n.y!, w = n.rw!, h = n.rh!;
  const look = n.style?.look;
  if (!look) {
    if (n.style?.fill) {
      ctx.fillStyle = n.style.fill;
      ctx.fillRect(x, y, w, h);
    }
    return;
  }
  const dis = n.disabled === true;
  const dy = pressed && !dis ? 3 : 0;
  const by = y + dy;
  const bh = h - SHADOW;
  ctx.fillStyle = COLOR.edge; // 投影
  ctx.fillRect(x, y + SHADOW, w, bh);
  if (look === "panel") {
    ctx.fillStyle = COLOR.edge;
    ctx.fillRect(x, y, w, bh);
    ctx.fillStyle = "#2e365c";
    ctx.fillRect(x + 3, y + 3, w - 6, bh - 6);
    ctx.fillStyle = n.style?.fill ?? COLOR.panelHud;
    ctx.fillRect(x + 5, y + 5, w - 10, bh - 10);
    return;
  }
  const [face, dark, light, border] = dis
    ? [COLOR.disabled, COLOR.disabledDark, COLOR.disabled, "#161826"]
    : look === "primary"
      ? [COLOR.amber, COLOR.amberDark, COLOR.amberLight, "#2a1700"]
      : [COLOR.secondary, COLOR.secondaryDark, COLOR.secondaryLight, COLOR.edge];
  ctx.fillStyle = border;
  ctx.fillRect(x, by, w, bh);
  ctx.fillStyle = face;
  ctx.fillRect(x + 3, by + 3, w - 6, bh - 6);
  ctx.fillStyle = light;
  ctx.fillRect(x + 3, by + 3, w - 6, 3);
  ctx.fillStyle = dark;
  const lip = dy ? 3 : 6;
  ctx.fillRect(x + 3, by + bh - 3 - lip, w - 6, lip);
}

export interface DrawOpts {
  /** 画布像素 / 逻辑像素。 */
  scale: number;
  pressed?: UiNode | null;
  texts: TextCache;
  /** 屏幕高度（逻辑像素）：给了就跳过完全在屏幕外的节点。长页面（账本）滚动时绝大部分节点在屏幕外，不画它们。 */
  viewH?: number;
}

/** 画一棵树（先父后子）。ctx 的变换由调用方保持为单位阵，这里自己乘 scale。 */
export function drawTree(ctx: Ctx2, root: UiNode, o: DrawOpts): void {
  const s = o.scale;
  const sx = (v: number) => v * s;
  // 把逻辑坐标换成画布坐标再画：一个缩放过的代理，整棵树只建一次（以前每个节点建一个，长页面每帧几百个）
  const proxy: Ctx2 = {
    get fillStyle() { return ctx.fillStyle; },
    set fillStyle(v) { ctx.fillStyle = v; },
    get globalAlpha() { return ctx.globalAlpha; },
    set globalAlpha(v) { ctx.globalAlpha = v; },
    fillRect: (x, y, w, h) => ctx.fillRect(sx(x), sx(y), sx(w), sx(h)),
    drawImage: (img, ...r) => ctx.drawImage(img, ...r),
    save: () => ctx.save(),
    restore: () => ctx.restore(),
  };
  const walk = (n: UiNode) => {
    if (n.x === undefined) return;
    // 完全在屏幕上下之外的节点（连同子树）跳过。非滚动节点的子节点都在它自己的矩形里；
    // 滚动容器的子节点会超出容器，但容器的矩形就是可视区，容器在屏幕外它的子节点也看不见，容器在屏幕内则逐个子节点各自判断
    if (o.viewH !== undefined && (n.y! + n.rh! < 0 || n.y! > o.viewH)) return;
    const pressed = o.pressed === n;
    drawBox(proxy, n, pressed);
    if (n.icon) {
      const def = PIXEL_ICONS[n.icon];
      if (def) {
        const pad = n.pad ?? 0;
        const iw = Math.max(1, n.rw! - pad * 2);
        const ih = Math.max(1, n.rh! - pad * 2);
        const ux = iw / def.size;
        const uy = ih / def.size;
        const ox = n.x! + pad;
        const oy = n.y! + pad + (pressed && n.style?.look && !n.disabled ? 3 : 0);
        for (const r of def.rects) {
          proxy.fillStyle = r.fill;
          proxy.fillRect(ox + r.x * ux, oy + r.y * uy, r.w * ux, r.h * uy);
        }
      }
    }
    if (n.text !== undefined && n.lines) {
      const size = n.style?.size ?? DEFAULT_SIZE;
      const font = n.style?.font ?? FONT.body;
      const color = n.disabled ? COLOR.onDisabled : (n.style?.color ?? COLOR.text);
      const pad = n.pad ?? 0;
      const lh = size * LINE_HEIGHT;
      const isBtn = n.style?.look === "primary" || n.style?.look === "secondary";
      const off = pressed && n.style?.look && !n.disabled ? 3 : 0;
      const baseY = isBtn
        ? n.y! + Math.max(4, (Math.max(0, n.rh! - SHADOW - 4) - n.lines.length * lh) / 2)
        : n.y! + pad;
      n.lines.forEach((line, i) => {
        if (!line) return;
        const bm = o.texts.get(line, size, font, color);
        const align = n.style?.textAlign ?? "left";
        const tx = align === "center" ? n.x! + (n.rw! - bm.w) / 2 : align === "right" ? n.x! + n.rw! - pad - bm.w : n.x! + pad;
        const ty = baseY + i * lh + (lh - bm.h) / 2 + off;
        ctx.drawImage(bm.canvas as CanvasImageSource, Math.round(tx * s), Math.round(ty * s), Math.round(bm.w * s), Math.round(bm.h * s));
      });
    }
    byZ(n.children).forEach(walk);
  };
  walk(root);
}

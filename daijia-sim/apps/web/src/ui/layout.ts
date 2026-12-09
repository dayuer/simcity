// 画布界面的布局与命中测试：纯函数，不碰 Canvas / WebGL，Node 里可测。
// 只有行、列两个方向，加内边距、间距、对齐、固定 / 填满 / 自适应尺寸，外加 grow 分剩余空间。

import type { PixelIconName } from "./icons";
import { FONT } from "./theme";

export type Size = number | "fill" | "fit";
export type Align = "start" | "center" | "end" | "stretch";
export type Justify = "start" | "center" | "end" | "between";

export interface Style {
  /** 底色。 */
  fill?: string;
  /** 文字颜色、字号（逻辑像素）、字体族。 */
  color?: string;
  size?: number;
  font?: string;
  /** 文字对齐（在节点宽度内）。 */
  textAlign?: "left" | "center" | "right";
  /** 控件外观。 */
  look?: "panel" | "primary" | "secondary";
}

export interface UiNode {
  id?: string;
  dir?: "row" | "col";
  w?: Size;
  h?: Size;
  /** 最小高度（允许文字折行时自动撑开，避免溢出矩形）。 */
  minH?: number;
  pad?: number;
  gap?: number;
  align?: Align;
  justify?: Justify;
  /** 在主轴方向分走剩余空间的份数。 */
  grow?: number;
  text?: string;
  /** 可选 16×16 像素图标（数据来自 hud/icons.ts，零纹理分配，直接按节点矩形缩放绘制）。 */
  icon?: PixelIconName;
  /** 最多行数，超出用省略号；缺省不限。 */
  maxLines?: number;
  style?: Style;
  children?: UiNode[];
  onTap?: () => void;
  /** 垂直滚动容器：y 是当前滚动偏移（像素，≥0）。只支持 dir 为 "col"。 */
  scroll?: { y: number };
  /** 布局结果：滚动容器的内容总高度。 */
  contentH?: number;
  disabled?: boolean;
  /** 叠放：不参与父节点的流式排版（不占空间、不算 gap / contentH），直接铺满父节点自己的矩形（滚动容器按可视矩形，不随滚动）。
   * 绘制和命中顺序由它在 children 里的位置决定（后画的先命中），一般放在最后。 */
  overlay?: boolean;
  /** 叠放层级：大的后画、先命中，缺省 0；同层保持 children 里的顺序。只影响绘制和命中，不影响布局。 */
  z?: number;
  /** 布局结果（逻辑像素，相对屏幕左上角）。 */
  x?: number;
  y?: number;
  rw?: number;
  rh?: number;
  /** 文字节点布局后的行。 */
  lines?: string[];
}

/** 量字宽：(文字, 字号, 字体) → 逻辑像素宽。 */
export type Measure = (text: string, size: number, font: string) => number;

/** 立体控件（style.look）底部的投影高度；容器要给它留位置，内容才不会压到投影上。 */
export const SHADOW = 4;
const shadowOf = (n: UiNode) => (n.style?.look ? SHADOW : 0);

export const DEFAULT_SIZE = 14;
export const LINE_HEIGHT = 1.35;

const sizeOf = (n: UiNode) => n.style?.size ?? DEFAULT_SIZE;
const fontOf = (n: UiNode) => n.style?.font ?? FONT.body;

/** 按宽度折行：逐字符累加（中文无空格，英文遇空格也只是普通字符，够用）。超出 maxLines 的末行加省略号。 */
export function wrapText(text: string, maxW: number, measure: Measure, size: number, font: string, maxLines = Infinity): string[] {
  const out: string[] = [];
  for (const para of text.split("\n")) {
    let line = "";
    for (const ch of para) {
      if (line && measure(line + ch, size, font) > maxW) {
        out.push(line);
        line = ch;
      } else {
        line += ch;
      }
    }
    out.push(line);
  }
  if (out.length > maxLines) {
    out.length = maxLines;
    let last = out[maxLines - 1]!;
    while (last && measure(last + "…", size, font) > maxW) last = last.slice(0, -1);
    out[maxLines - 1] = last + "…";
  }
  return out;
}

interface Natural {
  w: number;
  h: number;
}

/** 节点在给定可用宽度下的自然尺寸（不含 fill / grow 的伸展）。 */
function natural(n: UiNode, availW: number, measure: Measure): Natural {
  const pad = n.pad ?? 0;
  const innerAvail = Math.max(0, (typeof n.w === "number" ? n.w : availW) - pad * 2);
  let w: number;
  let h: number;
  if (n.text !== undefined) {
    const size = sizeOf(n);
    const lines = wrapText(n.text, innerAvail, measure, size, fontOf(n), n.maxLines);
    const widest = Math.max(0, ...lines.map((l) => measure(l, size, fontOf(n))));
    w = widest + pad * 2;
    h = lines.length * size * LINE_HEIGHT + pad * 2 + shadowOf(n);
  } else {
    const kids = (n.children ?? []).filter((c) => !c.overlay);
    const gap = n.gap ?? 0;
    const row = n.dir === "row";
    let main = 0;
    let cross = 0;
    // 行里带 grow 的子节点只能拿到「父宽 - 固定宽 - 间距」的份额，高度（文字折几行）要按这个宽度算，
    // 否则行高按整行宽度估小了，折行后的文字会画出面板外
    // w:0 + grow 是「自然宽度记 0、宽度全靠 grow 分」的写法（页签、并排按钮），和没写 w 一样按分到的宽度量高
    const isGrower = (c: UiNode) => (c.w === undefined || c.w === 0) && (c.grow ?? 0) > 0;
    let growSum = 0;
    let freeForGrow = innerAvail;
    if (row) {
      let fixed = gap * Math.max(0, kids.length - 1);
      kids.forEach((c) => {
        if (isGrower(c)) growSum += c.grow!;
        else fixed += typeof c.w === "number" ? c.w : natural(c, innerAvail, measure).w;
      });
      freeForGrow = Math.max(0, innerAvail - fixed);
    }
    kids.forEach((c, i) => {
      const grower = row && isGrower(c) && growSum > 0;
      const avail = grower ? (freeForGrow * c.grow!) / growSum : innerAvail;
      const cn = natural(grower ? { ...c, w: undefined } : c, avail, measure);
      const cw = grower ? avail : typeof c.w === "number" ? c.w : cn.w;
      const ch = typeof c.h === "number" ? c.h : cn.h;
      main += (row ? cw : ch) + (i ? gap : 0);
      cross = Math.max(cross, row ? ch : cw);
    });
    w = (row ? main : cross) + pad * 2;
    h = (row ? cross : main) + pad * 2 + shadowOf(n);
  }
  if (typeof n.w === "number") w = n.w;
  if (n.minH !== undefined) h = Math.max(h, n.minH);
  if (typeof n.h === "number") h = n.h;
  else if (n.scroll) h = 0; // 滚动容器的自然高度不随内容走，剩余空间靠 grow / fill 分给它
  return { w: n.w === "fill" ? availW : w, h };
}

/** 把节点树排进 (x, y, w, h)，结果写回节点的 x / y / rw / rh / lines。 */
export function layout(root: UiNode, x: number, y: number, w: number, h: number, measure: Measure): void {
  place(root, x, y, w, h, measure);
}

function place(n: UiNode, x: number, y: number, w: number, h: number, measure: Measure): void {
  n.x = x;
  n.y = y;
  n.rw = w;
  n.rh = h;
  const pad = n.pad ?? 0;
  if (n.text !== undefined) {
    n.lines = wrapText(n.text, Math.max(0, w - pad * 2), measure, sizeOf(n), fontOf(n), n.maxLines);
    return;
  }
  const kids = (n.children ?? []).filter((c) => !c.overlay);
  for (const c of n.children ?? []) if (c.overlay) place(c, x, y, w, h, measure);
  if (!kids.length) return;
  let vh = h;
  let vy = y;
  if (n.scroll) {
    const gap0 = n.gap ?? 0;
    const innerW0 = Math.max(0, w - pad * 2);
    let content = 0;
    kids.forEach((c, i) => {
      const ch = typeof c.h === "number" ? c.h : natural(c, innerW0, measure).h;
      content += ch + (i ? gap0 : 0);
    });
    n.contentH = content + pad * 2;
    vh = Math.max(h, n.contentH);
    const maxScroll = Math.max(0, n.contentH - h);
    vy = y - Math.min(maxScroll, Math.max(0, n.scroll.y));
  }
  const row = n.dir === "row";
  const gap = n.gap ?? 0;
  const innerW = Math.max(0, w - pad * 2);
  const innerH = Math.max(0, vh - pad * 2 - shadowOf(n));
  const mainSize = row ? innerW : innerH;
  const crossSize = row ? innerH : innerW;

  // 先按自然尺寸量主轴，再把剩余空间分给 fill / grow。
  const nat = kids.map((c) => natural(c, innerW, measure));
  const mainOf = (i: number): number => {
    const c = kids[i]!;
    const spec = row ? c.w : c.h;
    if (typeof spec === "number") return spec;
    // 带 grow 又没写主轴尺寸的节点从 0 起算（像 CSS 的 flex: 1）：否则长文字的自然宽度会把兄弟节点挤出父节点
    if (spec === undefined && (c.grow ?? 0) > 0) return 0;
    return row ? nat[i]!.w : nat[i]!.h;
  };
  const mains = kids.map((_, i) => mainOf(i));
  const used = mains.reduce((s, m) => s + m, 0) + gap * (kids.length - 1);
  const free = Math.max(0, mainSize - used);
  const growers = kids.map((c) => ((row ? c.w : c.h) === "fill" ? Math.max(c.grow ?? 0, 1) : c.grow ?? 0));
  const totalGrow = growers.reduce((s, g) => s + g, 0);
  if (totalGrow > 0) kids.forEach((_, i) => (mains[i]! += (free * growers[i]!) / totalGrow));

  const tail = totalGrow > 0 ? 0 : free;
  const justify = n.justify ?? "start";
  let cursor = justify === "center" ? tail / 2 : justify === "end" ? tail : 0;
  const between = justify === "between" && kids.length > 1 && totalGrow === 0 ? tail / (kids.length - 1) : 0;
  const align = n.align ?? "stretch";

  kids.forEach((c, i) => {
    const m = mains[i]!;
    const crossSpec = row ? c.h : c.w;
    let cs: number;
    if (typeof crossSpec === "number") cs = crossSpec;
    else if (crossSpec === "fill" || (crossSpec === undefined && align === "stretch")) cs = crossSize;
    else cs = Math.min(crossSize, row ? nat[i]!.h : nat[i]!.w);
    const off = align === "center" ? (crossSize - cs) / 2 : align === "end" ? crossSize - cs : 0;
    const cx = x + pad + (row ? cursor : off);
    const cy = vy + pad + (row ? off : cursor);
    place(c, cx, cy, row ? m : cs, row ? cs : m, measure);
    cursor += m + gap + between;
  });
}

const zKey = (n: UiNode) => (n.overlay ? 1e6 : 0) + (n.z ?? 0);

/** 按 z 稳定排序（overlay 总在同级非 overlay 之上）（缺省 0）；返回新数组，不动原顺序。 */
export function byZ(kids: UiNode[] | undefined): UiNode[] {
  if (!kids) return [];
  // 绝大多数节点的子节点都没有 z / overlay：不用排序，也不用复制（每帧每个节点都会调用，省掉大量分配）
  if (!kids.some((k) => k.z !== undefined || k.overlay)) return kids;
  return [...kids].sort((a, b) => zKey(a) - zKey(b));
}

/** 自上而下命中测试：返回最深的、可点击的（有 onTap 且没禁用）节点；禁用的节点不响应。 */
export function hitTest(root: UiNode, px: number, py: number): UiNode | null {
  const inside = (n: UiNode) =>
    n.x !== undefined && n.y !== undefined && px >= n.x && px < n.x + (n.rw ?? 0) && py >= n.y && py < n.y + (n.rh ?? 0);
  const walk = (n: UiNode): UiNode | null => {
    if (!inside(n)) return null;
    const kids = byZ(n.children);
    for (let i = kids.length - 1; i >= 0; i--) {
      const hit = walk(kids[i]!);
      if (hit) return hit;
    }
    return n.onTap && !n.disabled ? n : null;
  };
  return walk(root);
}

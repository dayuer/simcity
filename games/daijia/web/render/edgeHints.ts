// 边缘订单提示（设计稿 §6）：视口外的街区有待接单时，在屏幕对应边缘弹出一个小胶囊（方向 + 街区 + 数量 + 最紧迫的 ¥）；
// 点它横向滚到那个街区。这里只放纯逻辑：反查街区、街区中心投影到边、聚合 / 去重 / 消失、布局与命中。绘制在 edgeHintDraw.ts。
import { MH, MW, type Block } from "../../../../platform/web/src/city/city";
import type { MapFit } from "../../../../platform/web/src/city/mapFit";

// ---- 数值（UI 常量，集中在这一个文件；不进 config/games/daijia.jsonc：只影响提示怎么出现，不改玩法）----

/** 没有新单进来时，提示最多停留这么久（真实毫秒）；之后收起，地图上的气泡接管。 */
export const EDGE_HINT_TTL_MS = 6000;
/** 同一街区在这段时间内新来的单并进已弹出的提示（计数累加），不再重新弹跳。 */
export const EDGE_HINT_AGGREGATE_MS = 2500;
/** 每条边最多几个胶囊；多出来的合并成一个「+N」，点它滚到其中最紧迫的那个街区。 */
export const EDGE_HINT_MAX_PER_SIDE = 3;
/** 胶囊离屏幕安全区边缘的内缩（CSS 像素，用时乘 dpr）。 */
export const EDGE_HINT_INSET_CSS = 6;
/** 胶囊高度与上下间距（CSS 像素）。 */
export const EDGE_HINT_H_CSS = 30;
export const EDGE_HINT_GAP_CSS = 6;
/** 点击判定的移动容差（CSS 像素）：手指移动超过它就是拖动，不是点击。 */
export const EDGE_HINT_TAP_SLOP_CSS = 10;
/** 淡入 / 淡出时长（真实毫秒）与弹跳时长（真实毫秒）。 */
export const EDGE_HINT_FADE_MS = 250;
export const EDGE_HINT_BOUNCE_MS = 420;
/** 紧迫度分档：剩余时间（游戏时间单位，与 render/frame.ts 的气泡一致）小于 URGENT 为红，小于 WARN 为黄，其余绿。 */
export const EDGE_HINT_URGENT_LEFT = 4;
export const EDGE_HINT_WARN_LEFT = 8;

export type BlockBox = Pick<Block, "x0" | "y0" | "x1" | "y1">;
export type Side = "left" | "right" | "top" | "bottom";
export interface Rect { x: number; y: number; w: number; h: number }

/** 提示只需要订单的这几个字段（SnapOrder 的子集）。 */
export interface HintOrder {
  id: number;
  state: string;
  vEnt: number;
  vUp: boolean;
  vName: string;
  fare: number;
  kind: string;
  pat: number;
  t0: number;
}

/** 街区的稳定 id（同一街区在每个快照里都一样）。 */
export const blockKey = (b: BlockBox): string => `${b.x0},${b.y0}`;

/**
 * 订单所在的街区：出入口格子（vEnt）若落在某个街区里就是它；若出入口在路上（不在任何街区里），
 * 取 vUp 所在侧相邻的街区（vUp：出入口在地块北面，所以地块在出入口的南边，即下一行）；那边没有再试另一侧。
 * 格子下标 = y * MW + x，与 render/frame.ts 的气泡换算一致。都找不到返回 null。
 */
export function blockOfEntrance<B extends BlockBox>(blocks: readonly B[], ent: number, up: boolean, mw = MW, mh = MH): B | null {
  const inBlock = (t: number): B | null => {
    if (t < 0 || t >= mw * mh) return null;
    const x = t % mw;
    const y = Math.floor(t / mw);
    return blocks.find((b) => x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1) ?? null;
  };
  if (ent < 0 || ent >= mw * mh) return null;
  return inBlock(ent) ?? inBlock(up ? ent + mw : ent - mw) ?? inBlock(up ? ent - mw : ent + mw);
}

/** 街区中心（世界格，右 / 下为开区间：x1 / y1 含端点，所以 +1）。 */
export function blockCenterTile(b: BlockBox): { x: number; y: number } {
  return { x: (b.x0 + b.x1 + 1) / 2, y: (b.y0 + b.y1 + 1) / 2 };
}

/** 世界格 → 屏幕像素（与 MapFit.visible 线性对应；screenW / screenH 与算 fit 时的屏幕同单位）。 */
export function tileToScreen(wx: number, wy: number, vis: MapFit["visible"], screenW: number, screenH: number): { x: number; y: number } {
  return {
    x: ((wx - vis.x0) / (vis.x1 - vis.x0)) * screenW,
    y: ((wy - vis.y0) / (vis.y1 - vis.y0)) * screenH,
  };
}

/** 街区矩形是否和视口相交（相交就是「在视口里」，地图上的气泡接管，不出边缘提示）。 */
export function blockOnScreen(b: BlockBox, vis: MapFit["visible"]): boolean {
  return b.x1 + 1 > vis.x0 && b.x0 < vis.x1 && b.y1 + 1 > vis.y0 && b.y0 < vis.y1;
}

/**
 * 从屏幕中心向目标点连一条射线，与「内缩后的安全矩形 inner」求交，得到提示所在的边和位置。
 * 左 / 右边：x 落在那条边上，y 取目标的屏幕 y 夹进 inner；上 / 下边同理。目标已在 inner 里返回 null。
 */
export function projectToEdge(target: { x: number; y: number }, center: { x: number; y: number }, inner: Rect): { side: Side; x: number; y: number } | null {
  const x0 = inner.x;
  const x1 = inner.x + inner.w;
  const y0 = inner.y;
  const y1 = inner.y + inner.h;
  if (target.x >= x0 && target.x <= x1 && target.y >= y0 && target.y <= y1) return null;
  const dx = target.x - center.x;
  const dy = target.y - center.y;
  if (dx === 0 && dy === 0) return null;
  // 射线 center + s * (dx, dy) 第一次碰到四条边的 s（只考虑朝目标方向的边）
  const cands: { side: Side; s: number }[] = [];
  if (dx < 0) cands.push({ side: "left", s: (x0 - center.x) / dx });
  if (dx > 0) cands.push({ side: "right", s: (x1 - center.x) / dx });
  if (dy < 0) cands.push({ side: "top", s: (y0 - center.y) / dy });
  if (dy > 0) cands.push({ side: "bottom", s: (y1 - center.y) / dy });
  cands.sort((a, b) => a.s - b.s);
  const side = cands[0]!.side;
  const clampY = (y: number) => Math.min(y1, Math.max(y0, y));
  const clampX = (x: number) => Math.min(x1, Math.max(x0, x));
  if (side === "left") return { side, x: x0, y: clampY(target.y) };
  if (side === "right") return { side, x: x1, y: clampY(target.y) };
  if (side === "top") return { side, x: clampX(target.x), y: y0 };
  return { side, x: clampX(target.x), y: y1 };
}

/** 滚到街区中心所需的横向位置（世界格），夹进可滚范围。竖向不动。 */
export function scrollTargetX(b: BlockBox, fit: Pick<MapFit, "scrollMin" | "scrollMax">): number {
  return Math.min(fit.scrollMax, Math.max(fit.scrollMin, blockCenterTile(b).x));
}

/** 一个待显示的街区提示（聚合后）。 */
export interface EdgeHint {
  key: string;
  block: BlockBox;
  /** 这个街区还在待接的单数（角标）。 */
  count: number;
  /** 最紧迫那单的 ¥、名字（场所）、剩余时间（游戏时间）、紧迫档：决定颜色和文字。 */
  fare: number;
  name: string;
  left: number;
  tier: "ok" | "warn" | "urgent";
  vip: boolean;
  long: boolean;
  /** 最近一次弹出的真实时间（弹跳动画起点）。 */
  bounceAt: number;
  /** 街区当前是否在视口里（在视口里的提示不画，淡出）。 */
  onScreen: boolean;
}

interface LiveHint {
  block: BlockBox;
  bounceAt: number;
  lastNewAt: number;
}

/**
 * 边缘提示的状态机（每帧 update 一次）：
 * - 去重：每个待接单 id 只「弹出」一次（seen 集合；快照里消失的 id 清掉）；
 * - 聚合：同一街区的单合成一个提示，count = 该街区当前待接单数；在 EDGE_HINT_AGGREGATE_MS 之内新来的单并进去、不重新弹跳；
 * - 消失：该街区没有待接单了就收掉；没有新单超过 EDGE_HINT_TTL_MS 也收掉（之后再来新单才会重新出现）；
 * - 进入视口：提示仍保留（不重新弹），只是 onScreen = true，由绘制层淡出。
 */
export class EdgeHintTracker {
  private seen = new Set<number>();
  private live = new Map<string, LiveHint>();

  /**
   * orders：快照里的全部订单（只看 state === "wait" 的待接单）；t：快照的游戏时间（算剩余时间）；
   * now：真实毫秒；onScreen：街区是否在视口里。返回这一帧所有还活着的提示（含在视口里的，由调用方决定画不画）。
   */
  update(now: number, t: number, orders: readonly HintOrder[], blocks: readonly BlockBox[], onScreen: (b: BlockBox) => boolean): EdgeHint[] {
    const ids = new Set(orders.map((o) => o.id));
    for (const id of this.seen) if (!ids.has(id)) this.seen.delete(id);

    const groups = new Map<string, { block: BlockBox; list: HintOrder[]; fresh: number }>();
    for (const o of orders) {
      if (o.state !== "wait") continue;
      const b = blockOfEntrance(blocks, o.vEnt, o.vUp);
      if (!b) continue;
      const key = blockKey(b);
      const g = groups.get(key) ?? { block: b, list: [], fresh: 0 };
      g.list.push(o);
      if (!this.seen.has(o.id)) {
        this.seen.add(o.id);
        g.fresh++;
      }
      groups.set(key, g);
    }

    // 没有待接单的街区：收掉
    for (const k of [...this.live.keys()]) if (!groups.has(k)) this.live.delete(k);

    const out: EdgeHint[] = [];
    for (const [key, g] of groups) {
      let L = this.live.get(key);
      if (g.fresh > 0) {
        if (!L) {
          L = { block: g.block, bounceAt: now, lastNewAt: now };
          this.live.set(key, L);
        } else {
          if (now - L.bounceAt >= EDGE_HINT_AGGREGATE_MS) L.bounceAt = now;
          L.lastNewAt = now;
        }
      } else if (L && now - L.lastNewAt > EDGE_HINT_TTL_MS) {
        this.live.delete(key);
        L = undefined;
      }
      if (!L) continue;

      let u = g.list[0]!;
      let minLeft = Infinity;
      for (const o of g.list) {
        const left = o.pat - (t - o.t0);
        if (left < minLeft) {
          minLeft = left;
          u = o;
        }
      }
      out.push({
        key,
        block: g.block,
        count: g.list.length,
        fare: u.fare,
        name: u.vName,
        left: minLeft,
        tier: minLeft < EDGE_HINT_URGENT_LEFT ? "urgent" : minLeft < EDGE_HINT_WARN_LEFT ? "warn" : "ok",
        vip: g.list.some((o) => o.kind === "vip"),
        long: g.list.some((o) => o.kind === "long"),
        bounceAt: L.bounceAt,
        onScreen: onScreen(g.block),
      });
    }
    return out;
  }
}

/** 布局后的一个胶囊（或「+N」合并胶囊，hint 为 null）。rect 是设备像素。target 是点击后要滚到的街区。 */
export interface PlacedEdgeHint {
  key: string;
  side: Side;
  rect: Rect;
  hint: EdgeHint | null;
  /** 「+N」合并胶囊收起的个数（hint 为 null 时有效）。 */
  more: number;
  target: BlockBox;
}

/**
 * 把视口外的提示摆到四条边上（设备像素，屏幕 screenW×screenH，安全区取 fit.safe）：
 * 每条边按竖向（或横向）位置排序，相邻胶囊至少隔一个 h + gap；超过 maxPerSide 的合并成「+N」，目标是其中最紧迫的一个。
 * widthOf 给出每个提示胶囊的宽（由绘制层用文字量出来）。onScreen 的提示不摆。
 */
export function placeEdgeHints(
  hints: readonly EdgeHint[],
  fit: Pick<MapFit, "visible" | "safe">,
  screenW: number,
  screenH: number,
  dpr: number,
  widthOf: (h: EdgeHint) => number,
  maxPerSide = EDGE_HINT_MAX_PER_SIDE,
): PlacedEdgeHint[] {
  const inset = EDGE_HINT_INSET_CSS * dpr;
  const h = EDGE_HINT_H_CSS * dpr;
  const gap = EDGE_HINT_GAP_CSS * dpr;
  const safe = fit.safe;
  const inner: Rect = { x: safe.x + inset, y: safe.y + inset, w: safe.w - 2 * inset, h: safe.h - 2 * inset };
  const center = { x: screenW / 2, y: screenH / 2 };
  const bySide = new Map<Side, { hint: EdgeHint; y: number; x: number }[]>();
  for (const hint of hints) {
    if (hint.onScreen) continue;
    const p = projectToEdge(tileToScreen(blockCenterTile(hint.block).x, blockCenterTile(hint.block).y, fit.visible, screenW, screenH), center, inner);
    if (!p) continue;
    const list = bySide.get(p.side) ?? [];
    list.push({ hint, x: p.x, y: p.y });
    bySide.set(p.side, list);
  }
  const urgencyRank = { urgent: 0, warn: 1, ok: 2 } as const;
  const out: PlacedEdgeHint[] = [];
  for (const [side, list] of bySide) {
    // 留哪几个：紧迫的优先（同档按剩余时间近的、再按单数多的）；其余合并成一个「+N」
    const ranked = [...list].sort((a, b) => urgencyRank[a.hint.tier] - urgencyRank[b.hint.tier] || a.hint.left - b.hint.left || b.hint.count - a.hint.count);
    const shown = ranked.slice(0, maxPerSide);
    const rest = ranked.slice(maxPerSide);
    // 沿边排序后竖向（左右边）/ 横向（上下边）错开
    const vertical = side === "left" || side === "right";
    const lo = vertical ? inner.y + h / 2 : inner.x;
    const hi = vertical ? inner.y + inner.h - h / 2 : inner.x + inner.w;
    const along = [...shown].sort((a, b) => (vertical ? a.y - b.y : a.x - b.x));
    const pos: number[] = [];
    along.forEach((it, i) => {
      const want = Math.min(hi, Math.max(lo, vertical ? it.y : it.x));
      pos.push(i === 0 ? Math.max(lo, want) : Math.max(want, pos[i - 1]! + h + gap));
    });
    // 整体超出下边 / 右边时往回推
    for (let i = pos.length - 1; i >= 0; i--) {
      const max = i === pos.length - 1 ? hi : pos[i + 1]! - h - gap;
      if (pos[i]! > max) pos[i] = max;
    }
    along.forEach((it, i) => {
      const w = widthOf(it.hint);
      const c = pos[i]!;
      const edge = side === "left" ? inner.x : side === "right" ? inner.x + inner.w - w : 0;
      const rect: Rect = vertical
        ? { x: edge, y: c - h / 2, w, h }
        : { x: c - w / 2, y: side === "top" ? inner.y : inner.y + inner.h - h, w, h };
      out.push({ key: it.hint.key, side, rect, hint: it.hint, more: 0, target: it.hint.block });
    });
    if (rest.length > 0) {
      const top = rest[0]!;
      const label = `+${rest.length}`;
      const w = Math.max(h, label.length * h * 0.6 + h * 0.6);
      const c = vertical ? Math.min(hi, Math.max(lo, top.y)) : Math.min(hi, Math.max(lo, top.x));
      const rect: Rect = vertical
        ? { x: side === "left" ? inner.x : inner.x + inner.w - w, y: c - h / 2, w, h }
        : { x: c - w / 2, y: side === "top" ? inner.y : inner.y + inner.h - h, w, h };
      out.push({ key: `more-${side}`, side, rect, hint: null, more: rest.length, target: top.hint.block });
    }
  }
  return out;
}

/** 点到的胶囊对应的街区（设备像素坐标）；没点到返回 null。 */
export function hitEdgeHint(placed: readonly PlacedEdgeHint[], x: number, y: number): PlacedEdgeHint | null {
  for (const p of placed) {
    if (x >= p.rect.x && x <= p.rect.x + p.rect.w && y >= p.rect.y && y <= p.rect.y + p.rect.h) return p;
  }
  return null;
}

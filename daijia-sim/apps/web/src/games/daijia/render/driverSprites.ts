// 地图上司机贴图的取舍：几百上千个司机时，排队等单的司机会叠在同一个点上，没必要每人画一张。
// 同一位置的空闲 / 休息司机合成一张贴图，记个人数；贴图总数再封顶，保证每帧绘制量有上限。
// 纯函数，Node 里可测；frame.ts 负责画。

/** 一帧最多画多少张司机贴图（渲染预算，不是玩法数值）。 */
export const MAX_DRIVER_SPRITES = 300;

export interface DriverPos {
  x: number;
  y: number;
  dx: number;
  dy: number;
}

export interface DriverSprite<D> {
  /** 代表这张贴图的司机（合并组里取第一个；被选中的司机总是代表）。 */
  d: D;
  pos: DriverPos;
  /** 这张贴图代表几个司机（1 = 没合并，不画数字）。 */
  count: number;
}

export interface DriverPlan<D> {
  sprites: DriverSprite<D>[];
  /** 因为超过封顶而没画的司机数。 */
  hidden: number;
}

const MERGEABLE = new Set(["idle", "rest"]);

export function planDriverSprites<D extends { id: number; state: string }>(
  drivers: readonly D[],
  posOf: (d: D) => DriverPos,
  opts: { max?: number; selectedId?: number | null } = {},
): DriverPlan<D> {
  const max = opts.max ?? MAX_DRIVER_SPRITES;
  const all: DriverSprite<D>[] = [];
  const groups = new Map<string, DriverSprite<D>>();
  for (const d of drivers) {
    const pos = posOf(d);
    if (MERGEABLE.has(d.state)) {
      const key = `${d.state}:${Math.round(pos.x)},${Math.round(pos.y)}`;
      const g = groups.get(key);
      if (g) {
        g.count += 1;
        if (d.id === opts.selectedId) g.d = d; // 被选中的司机要能画出选中框
        continue;
      }
      const s: DriverSprite<D> = { d, pos, count: 1 };
      groups.set(key, s);
      all.push(s);
    } else {
      all.push({ d, pos, count: 1 });
    }
  }
  if (all.length <= max) return { sprites: all, hidden: 0 };

  // 超过封顶：被选中的、在路上跑的优先，然后是人多的合并组，最后是单个空闲
  const rank = (s: DriverSprite<D>) => (s.d.id === opts.selectedId ? 3 : MERGEABLE.has(s.d.state) ? (s.count > 1 ? 1 : 0) : 2);
  const keep = new Set(
    all
      .map((s, i) => ({ s, i }))
      .sort((a, b) => rank(b.s) - rank(a.s) || b.s.count - a.s.count || a.i - b.i)
      .slice(0, max)
      .map((e) => e.i),
  );
  const sprites = all.filter((_, i) => keep.has(i));
  const hidden = all.reduce((n, s, i) => (keep.has(i) ? n : n + s.count), 0);
  return { sprites, hidden };
}

// 地图上的其他车队装饰骑手（纯视觉：根据片区在线车队生成，沿道路循环骑行）。

import type { OnlinePlayer } from "./types";

export interface RivalRider {
  playerId: number;
  paletteIdx: number;
  tile: number;
  prevTile: number;
  frac: number;
  speed: number;
}


export function syncRivalRiders(
  existing: RivalRider[],
  online: OnlinePlayer[],
  myPlayerId: number | null,
  roadTiles: number[],
): RivalRider[] {
  if (roadTiles.length === 0) return [];
  const others = online.filter((p) => p.playerId !== myPlayerId).slice(0, 8);
  const byId = new Map(existing.map((r) => [r.playerId, r]));

  return others.map((p, idx) => {
    const prev = byId.get(p.playerId);
    if (prev) return prev;
    const startTile = roadTiles[(p.playerId * 7 + idx * 13) % roadTiles.length];
    return {
      playerId: p.playerId,
      paletteIdx: Math.abs(p.playerId) % 4,
      tile: startTile,
      prevTile: startTile,
      frac: (idx * 0.25) % 1,
      speed: 0.045 + (idx % 3) * 0.01,
    };
  });
}

/**
 * 骑手沿路随机走。mapW 是城市的宽（格），邻格是 ±1 / ±mapW；
 * closed 是今晚封着的格子（封桥），骑手不进封着的格子，已经在里面的可以走出来。
 */
export function stepRivalRiders(
  riders: RivalRider[],
  roadSet: Set<number>,
  dtScale = 1,
  mapW = 30,
  closed?: ReadonlySet<number>,
): void {
  const NB = [1, -1, mapW, -mapW];
  for (const r of riders) {
    r.frac += r.speed * dtScale;
    if (r.frac >= 1) {
      r.frac -= 1;
      const leaving = closed?.has(r.tile) ?? false;
      const candidates = NB.map((d) => r.tile + d).filter((t) => roadSet.has(t) && (leaving || !closed?.has(t)));
      const nonBack = candidates.filter((t) => t !== r.prevTile);
      const pool = nonBack.length > 0 ? nonBack : candidates;
      r.prevTile = r.tile;
      if (pool.length > 0) {
        r.tile = pool[Math.floor(Math.random() * pool.length)];
      }
    }
  }
}

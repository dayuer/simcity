//! 寻路：按路格通行成本的 Dijkstra 距离场 + 贪心回溯路径（原型 field/pathTo 的加权版）。
//! 同一目的地缓存距离场；封闭的格子（夜间施工）当作不可走。
//!
//! 通行成本是「进入这一格」的代价，单位十分之一格，畅通 = [`FREE`]。所有格子都是 FREE 时，
//! 距离 = 原型 BFS 格数 × 10，回溯走出的路径和原型逐格相同（见测试 `uniform_cost_matches_bfs`）。

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Arc;

use crate::{city_for_seed, City, MAP_SEED};
use crate::{MAP_H, MAP_W};

/// 四邻偏移，顺序与原型 NB 一致（右、左、下、上）。
pub const NB: [i32; 4] = [1, -1, MAP_W as i32, -(MAP_W as i32)];

/// 畅通路格的通行成本（十分之一格）。
pub const FREE: u8 = 10;

/// 一晚的寻路状态：绑定本局城市 + 封闭格 + 每格通行成本 + 每个目的地的距离场缓存。
pub struct PathGrid {
    city: Arc<City>,
    closed: BTreeSet<u32>,
    cost: Vec<u8>,
    fields: BTreeMap<u32, Vec<i32>>,
}

impl Default for PathGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl PathGrid {
    pub fn new() -> Self {
        Self::for_city(city_for_seed(MAP_SEED))
    }

    pub fn for_city(city: Arc<City>) -> Self {
        PathGrid {
            city,
            closed: BTreeSet::new(),
            cost: vec![FREE; (MAP_W * MAP_H) as usize],
            fields: BTreeMap::new(),
        }
    }

    /// 每格通行成本（下标 = 格子）。
    pub fn costs(&self) -> &[u8] {
        &self.cost
    }

    /// 换一份成本表；和现在逐格相同时什么都不做（不清缓存）。成本必须 ≥ 1。
    pub fn set_costs(&mut self, cost: &[u8]) {
        assert_eq!(cost.len(), self.cost.len(), "成本表必须覆盖整张地图");
        assert!(cost.iter().all(|&c| c >= 1), "通行成本必须 ≥ 1");
        if self.cost[..] != *cost {
            self.cost.copy_from_slice(cost);
            self.fields.clear();
        }
    }

    pub fn clear_closed(&mut self) {
        self.closed.clear();
        self.fields.clear();
    }

    /// 今晚封掉一个格子（桥面施工）。
    pub fn close(&mut self, i: u32) {
        self.closed.insert(i);
        self.fields.clear();
    }

    /// 这个格子今晚封着吗。
    pub fn is_closed(&self, i: u32) -> bool {
        self.closed.contains(&i)
    }

    /// 封着的格子（快照用，BTreeSet 保证顺序稳定）。
    pub fn closed_tiles(&self) -> Vec<u32> {
        self.closed.iter().copied().collect()
    }

    fn is_road(c: &City, i: u32) -> bool {
        let g = c.grid[i as usize];
        g == 1 || g == 3
    }

    /// 到 dst 的距离场（成本单位，走不到是 -1）。所有格子畅通时 = BFS 格数 × FREE。
    /// 优先队列按 (距离, 格子下标) 出队，平局规则固定，原生和 WASM 一致。
    pub fn field(&mut self, dst: u32) -> &Vec<i32> {
        if self.fields.contains_key(&dst) {
            return self.fields.get(&dst).expect("刚刚确认过存在");
        }
        let c = &self.city;
        let n = (MAP_W * MAP_H) as usize;
        let mut d = vec![-1i32; n];
        let mut done = vec![false; n];
        let mut q = BinaryHeap::new();
        d[dst as usize] = 0;
        q.push(Reverse((0i32, dst)));
        while let Some(Reverse((dc, cur))) = q.pop() {
            if done[cur as usize] {
                continue;
            }
            done[cur as usize] = true;
            // 从 cur 一侧的邻格走进 cur，要付 cur 的进入成本
            let step = dc + i32::from(self.cost[cur as usize]);
            let cx = cur % MAP_W;
            for &o in NB.iter() {
                let nb = cur as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if (o == 1 && cx == MAP_W - 1) || (o == -1 && cx == 0) {
                    continue;
                }
                if done[nb as usize] || !Self::is_road(c, nb) || self.closed.contains(&nb) {
                    continue;
                }
                let cur_d = d[nb as usize];
                if cur_d < 0 || step < cur_d {
                    d[nb as usize] = step;
                    q.push(Reverse((step, nb)));
                }
            }
        }
        self.fields.entry(dst).or_insert(d)
    }

    /// 从 src 走到 dst 的格子序列。站在封闭格上时先跨到能走的邻格。
    pub fn path_to(&mut self, src: u32, dst: u32) -> Vec<u32> {
        let f = self.field(dst).clone();
        if f[src as usize] < 0 {
            // 原型：站的地方被封了，先看看邻格有没有能走的
            for &o in NB.iter() {
                let nb = src as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if f[nb as usize] >= 0 {
                    let mut p = vec![src];
                    p.extend(self.path_to(nb, dst));
                    return p;
                }
            }
            return vec![src];
        }
        let mut p = vec![src];
        let mut cur = src;
        let mut last_o = 0i32;
        while cur != dst {
            let cx = cur % MAP_W;
            let mut nxt: i32 = -1;
            // 上一步的方向优先（原型 lastO），其余按 NB 顺序
            for &o in order_after(last_o).iter() {
                let nb = cur as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if (o == 1 && cx == MAP_W - 1) || (o == -1 && cx == 0) {
                    continue;
                }
                // 下一格 nb 是 cur 在最短路上的后继：cur 的距离 = 进入 nb 的成本 + nb 的距离
                if f[nb as usize] >= 0
                    && f[nb as usize] + i32::from(self.cost[nb as usize]) == f[cur as usize]
                {
                    nxt = nb as i32;
                    last_o = o;
                    break;
                }
            }
            if nxt < 0 {
                break;
            }
            p.push(nxt as u32);
            cur = nxt as u32;
        }
        p
    }
}

/// lastO 优先的邻格顺序。
fn order_after(last_o: i32) -> Vec<i32> {
    if last_o == 0 {
        return NB.to_vec();
    }
    let mut v = vec![last_o];
    v.extend(NB.iter().copied().filter(|o| *o != last_o));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use simcore::rng::Rng;
    use crate::city;

    /// 改成 Dijkstra 之前的原型 BFS（逐字保留），作为「全畅通时行为不变」的对照。
    fn bfs_field(closed: &BTreeSet<u32>, dst: u32) -> Vec<i16> {
        let c = city();
        let n = (MAP_W * MAP_H) as usize;
        let mut d = vec![-1i16; n];
        let mut q = vec![0u32; n];
        let (mut h, mut t) = (0usize, 0usize);
        d[dst as usize] = 0;
        q[t] = dst;
        t += 1;
        while h < t {
            let cur = q[h];
            h += 1;
            let cx = cur % MAP_W;
            for &o in NB.iter() {
                let nb = cur as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if (o == 1 && cx == MAP_W - 1) || (o == -1 && cx == 0) {
                    continue;
                }
                if d[nb as usize] >= 0 || !PathGrid::is_road(c, nb) || closed.contains(&nb) {
                    continue;
                }
                d[nb as usize] = d[cur as usize] + 1;
                q[t] = nb;
                t += 1;
            }
        }
        d
    }

    fn bfs_path(closed: &BTreeSet<u32>, src: u32, dst: u32) -> Vec<u32> {
        let f = bfs_field(closed, dst);
        if f[src as usize] < 0 {
            for &o in NB.iter() {
                let nb = src as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if f[nb as usize] >= 0 {
                    let mut p = vec![src];
                    p.extend(bfs_path(closed, nb, dst));
                    return p;
                }
            }
            return vec![src];
        }
        let mut p = vec![src];
        let mut cur = src;
        let mut last_o = 0i32;
        while cur != dst {
            let cx = cur % MAP_W;
            let mut nxt: i32 = -1;
            for &o in order_after(last_o).iter() {
                let nb = cur as i32 + o;
                if nb < 0 || nb as u32 >= MAP_W * MAP_H {
                    continue;
                }
                let nb = nb as u32;
                if (o == 1 && cx == MAP_W - 1) || (o == -1 && cx == 0) {
                    continue;
                }
                if f[nb as usize] == f[cur as usize] - 1 {
                    nxt = nb as i32;
                    last_o = o;
                    break;
                }
            }
            if nxt < 0 {
                break;
            }
            p.push(nxt as u32);
            cur = nxt as u32;
        }
        p
    }

    fn tile(x: u32, y: u32) -> u32 {
        y * MAP_W + x
    }

    /// 一条路径的总成本（不含起点）。
    fn path_cost(g: &PathGrid, p: &[u32]) -> i32 {
        p[1..].iter().map(|&t| i32::from(g.costs()[t as usize])).sum()
    }

    #[test]
    fn uniform_cost_matches_bfs() {
        let c = city();
        let mut rng = Rng::new(7);
        // 不封路、封中山大桥两种情况各抽 200 对起止点
        for close_bridge in [false, true] {
            let mut g = PathGrid::new();
            if close_bridge {
                for &col in crate::BRIDGES[1].cols {
                    for r in crate::RIVER {
                        g.close(r * MAP_W + col);
                    }
                }
            }
            let closed = g.closed.clone();
            for _ in 0..200 {
                let src = c.road_tiles[rng.below(c.road_tiles.len() as u32) as usize];
                let dst = c.road_tiles[rng.below(c.road_tiles.len() as u32) as usize];
                let want = bfs_field(&closed, dst);
                let got = g.field(dst).clone();
                for i in 0..want.len() {
                    let w = if want[i] < 0 { -1 } else { i32::from(want[i]) * i32::from(FREE) };
                    assert_eq!(got[i], w, "dst {dst} 格 {i} 的距离");
                }
                assert_eq!(g.path_to(src, dst), bfs_path(&closed, src, dst), "{src} → {dst}");
            }
        }
    }

    #[test]
    fn weighted_path_is_contiguous_and_cost_matches_field() {
        let c = city();
        let mut rng = Rng::new(11);
        let mut g = PathGrid::new();
        let mut cost = vec![FREE; (MAP_W * MAP_H) as usize];
        for &t in &c.road_tiles {
            cost[t as usize] = [10u8, 13, 17, 25][rng.below(4) as usize];
        }
        g.set_costs(&cost);
        for _ in 0..200 {
            let src = c.road_tiles[rng.below(c.road_tiles.len() as u32) as usize];
            let dst = c.road_tiles[rng.below(c.road_tiles.len() as u32) as usize];
            let p = g.path_to(src, dst);
            assert_eq!(p[0], src);
            assert_eq!(*p.last().unwrap(), dst);
            for w in p.windows(2) {
                assert!(NB.contains(&(w[1] as i32 - w[0] as i32)), "相邻格 {w:?} 必须是四邻");
            }
            let f = g.field(dst)[src as usize];
            assert_eq!(path_cost(&g, &p), f, "{src} → {dst} 路径成本 = 距离场");
        }
    }

    #[test]
    fn jammed_lane_is_avoided_when_parallel_lane_is_clear() {
        // 第 23、24 行都是横向道路（双向四车道大道）。把第 23 行 6..=12 列堵死，
        // 从 (5,23) 到 (13,23) 应该换到第 24 行绕过去：10 + 8×10 + 10 = 100 < 直走 7×25 + 10。
        let c = city();
        for x in 5..=13 {
            assert!(PathGrid::is_road(c, tile(x, 23)) && PathGrid::is_road(c, tile(x, 24)));
        }
        let mut g = PathGrid::new();
        let (src, dst) = (tile(5, 23), tile(13, 23));
        assert_eq!(g.field(dst)[src as usize], 8 * i32::from(FREE));
        let mut cost = vec![FREE; (MAP_W * MAP_H) as usize];
        for x in 6..=12 {
            cost[tile(x, 23) as usize] = 25;
        }
        g.set_costs(&cost);
        assert_eq!(g.field(dst)[src as usize], 100);
        let p = g.path_to(src, dst);
        assert!(p.iter().all(|&t| cost[t as usize] == FREE), "绕行路线不该踩堵的格子：{p:?}");
        assert_eq!(path_cost(&g, &p), 100);
    }

    #[test]
    fn set_costs_only_clears_cache_when_table_changes() {
        let c = city();
        let mut g = PathGrid::new();
        let dst = c.road_tiles[3];
        g.field(dst);
        g.set_costs(&vec![FREE; (MAP_W * MAP_H) as usize]);
        assert_eq!(g.fields.len(), 1, "成本表没变，距离场缓存应保留");
        let mut cost = vec![FREE; (MAP_W * MAP_H) as usize];
        cost[c.road_tiles[9] as usize] = 17;
        g.set_costs(&cost);
        assert!(g.fields.is_empty(), "成本表变了，缓存必须清掉");
    }

    #[test]
    fn path_is_contiguous_and_ends_at_dst() {
        let mut g = PathGrid::new();
        let c = city();
        let dst = c.lots[c.hq].ent;
        let src = c.road_tiles[40];
        let p = g.path_to(src, dst);
        assert_eq!(p[0], src);
        assert_eq!(*p.last().unwrap(), dst);
        for w in p.windows(2) {
            let d = w[1] as i32 - w[0] as i32;
            assert!(NB.contains(&d), "相邻格 {w:?} 必须是四邻");
        }
    }

    #[test]
    fn path_length_matches_field_distance() {
        let mut g = PathGrid::new();
        let c = city();
        let dst = c.road_tiles[100];
        let src = c.road_tiles[7];
        let p = g.path_to(src, dst);
        let f = g.field(dst);
        assert_eq!((p.len() - 1) as i32 * i32::from(FREE), f[src as usize]);
    }
}

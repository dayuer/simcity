//! 城市路况：路格通行成本的档位状态（docs/superpowers/specs/2026-11-21-weighted-roads.md §3）。
//!
//! 这里只放「城市怎么被压堵」的机制：商圈影响半径的距离衰减表、散场爆单和封桥两个事件位、
//! 压力 → 档位 → 通行成本的换算。压力本身怎么算（商圈高峰曲线、爆单加压、绕行压力）是各剧本的事：
//! 剧本算出每格压力后交给 [`RoadState::apply_pressure`]（入口在各剧本的 night 模块）。整个过程不读随机数。
//!
//! 道路物理（档位表、时段、阈值）读 [`crate::config`]；商圈高峰的权重和爆单加压读剧本自己的配置。

use crate::config;
use crate::path::FREE;
use crate::{City, Zone, MAP_H, MAP_W};

/// 有需求曲线、会让周边路变堵的商圈（顺序固定；`reach` 和 `bursts` 里的下标都是这里的位置）。
pub const ZONES: [Zone; 5] = [Zone::Food, Zone::Night, Zone::Snack, Zone::Cbd, Zone::Hotel];

/// 一晚的路况状态。
#[derive(Debug, Clone, Default)]
pub struct RoadState {
    /// 路格 × 商圈的距离衰减：(格子, ZONES 下标, 衰减 0..1)。开夜时算一次。
    reach: Vec<(u32, usize, f64)>,
    /// 上一次重算所在的路况时段；还没算过是 None。
    epoch: Option<i64>,
    /// 正在影响路况的散场爆单：(ZONES 下标, 结束时刻)。
    bursts: Vec<(usize, f64)>,
    /// 今晚封着的桥（BRIDGES 下标）。
    bridge: Option<usize>,
    /// 事件变了，下一次重算必须发生。
    dirty: bool,
    /// 每格当前档位 0–3（快照用）。
    level: Vec<u8>,
}

impl RoadState {
    /// 按商圈影响半径（曼哈顿距离，游戏配置的 `roads.zone_radius`）预计算衰减表。
    pub fn for_city(c: &City, zone_radius: u32) -> Self {
        let r = zone_radius as i32;
        let mut reach = Vec::new();
        for &t in &c.road_tiles {
            let (tx, ty) = ((t % MAP_W) as i32, (t / MAP_W) as i32);
            for (zi, &z) in ZONES.iter().enumerate() {
                let d = c
                    .lots
                    .iter()
                    .filter(|l| l.z == z)
                    .map(|l| (l.ex as i32 - tx).abs() + (l.ey as i32 - ty).abs())
                    .min();
                if let Some(d) = d.filter(|&d| d <= r) {
                    reach.push((t, zi, 1.0 - f64::from(d) / f64::from(r + 1)));
                }
            }
        }
        RoadState { reach, level: vec![0; (MAP_W * MAP_H) as usize], ..Default::default() }
    }

    /// 散场爆单开始：这些商圈周边接下来 `dur_min` 分钟更堵（持续时间是剧本配置，如 `roads.burst_dur`）。
    /// 同一商圈重复点到只延后结束时刻。
    pub fn on_burst(&mut self, zones: &[&str], at: f64, dur_min: u32) {
        let until = at + f64::from(dur_min);
        for k in zones {
            if let Some(zi) = ZONES.iter().position(|z| z.as_str() == *k) {
                match self.bursts.iter_mut().find(|(i, _)| *i == zi) {
                    Some(b) => b.1 = b.1.max(until),
                    None => self.bursts.push((zi, until)),
                }
            }
        }
        self.dirty = true;
    }

    /// 封桥开始 / 结束。
    pub fn set_bridge(&mut self, b: Option<usize>) {
        self.bridge = b;
        self.dirty = true;
    }

    /// 过掉已经结束的散场爆单；有变化（需要重算）返回 true。
    pub fn expire_bursts(&mut self, t: f64) -> bool {
        let before = self.bursts.len();
        self.bursts.retain(|&(_, until)| t < until);
        let changed = self.bursts.len() != before;
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// 还要不要重算成本表：跨进了新的路况时段、或者事件有变化。
    pub fn needs_recompute(&self, epoch: i64) -> bool {
        self.epoch != Some(epoch) || self.dirty
    }

    /// 记下「这个时段已经算过」，清掉事件变化标记。
    pub fn mark_computed(&mut self, epoch: i64) {
        self.epoch = Some(epoch);
        self.dirty = false;
    }

    /// 把剧本算好的每格压力按城市配置分档（`roads.level_at`），记下档位，
    /// 返回每格的通行成本（`roads.level_cost`；畅通格是 [`FREE`]）。交给寻路网格 `set_costs`。
    pub fn apply_pressure(&mut self, pressure: &[f64], road_tiles: &[u32]) -> Vec<u8> {
        let rc = &config::cfg().roads;
        let mut cost = vec![FREE; pressure.len()];
        let mut level = vec![0u8; pressure.len()];
        for &tile in road_tiles {
            let v = pressure[tile as usize];
            let l = rc.level_at.iter().filter(|&&a| v >= a).count();
            level[tile as usize] = l as u8;
            cost[tile as usize] = rc.level_cost[l];
        }
        self.level = level;
        cost
    }

    /// 正在生效的散场爆单：(ZONES 下标, 结束时刻)。
    pub fn bursts(&self) -> &[(usize, f64)] {
        &self.bursts
    }

    /// 路格 × 商圈的距离衰减表。
    pub fn reach(&self) -> &[(u32, usize, f64)] {
        &self.reach
    }

    /// 今晚封着的桥（BRIDGES 下标）。
    pub fn bridge(&self) -> Option<usize> {
        self.bridge
    }

    /// 每格当前档位 0–3。
    pub fn level(&self) -> &[u8] {
        &self.level
    }

    /// 非畅通的路格：[格子, 档位, 通行成本]，按格子升序。
    pub fn congestion(&self) -> Vec<(u32, u8, u8)> {
        let lc = &config::cfg().roads.level_cost;
        self.level
            .iter()
            .enumerate()
            .filter(|(_, &l)| l > 0)
            .map(|(i, &l)| (i as u32, l, lc[l as usize]))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city;

    #[test]
    fn reach_only_covers_tiles_within_zone_radius_with_linear_decay() {
        let c = city();
        let r = 3u32;
        let rs = RoadState::for_city(c, r);
        let max_r = r as i32;
        // 衰减表里的每格都真的在某个商圈 r 格内，且衰减值 = 1 − d/(r+1)
        for &(tile, zi, k) in rs.reach() {
            let (tx, ty) = ((tile % MAP_W) as i32, (tile / MAP_W) as i32);
            let d = c
                .lots
                .iter()
                .filter(|l| l.z == ZONES[zi])
                .map(|l| (l.ex as i32 - tx).abs() + (l.ey as i32 - ty).abs())
                .min()
                .expect("表里的格必须能算出距离");
            assert!(d <= max_r, "tile {tile} 距离 {d} 超出半径 {max_r}");
            let expect = 1.0 - f64::from(d) / f64::from(max_r + 1);
            assert!((k - expect).abs() < 1e-12, "tile {tile} 衰减 {k} ≠ {expect}");
        }
        // 半径缩到 1，表变小；半径覆盖不到的商圈没有条目
        let tight = RoadState::for_city(c, 0);
        assert!(tight.reach().iter().all(|&(_, _, k)| (k - 1.0).abs() < 1e-12));
    }

    #[test]
    fn bursts_merge_by_zone_and_expire() {
        let c = city();
        let mut rs = RoadState::for_city(c, 3);
        rs.on_burst(&["snack", "night"], 1500.0, 30);
        rs.on_burst(&["snack"], 1510.0, 30);
        // 同一商圈取最晚的结束时刻，两条不重复合并成一条
        assert_eq!(rs.bursts(), &[(2, 1540.0), (1, 1530.0)]);
        assert!(!rs.expire_bursts(1520.0), "还没到期不算变化");
        assert!(rs.expire_bursts(1535.0), "过掉酒吧街的爆单算变化");
        assert_eq!(rs.bursts(), &[(2, 1540.0)]);
        assert!(rs.expire_bursts(1540.0));
        assert!(rs.bursts().is_empty());
    }

    #[test]
    fn apply_pressure_levels_and_costs_follow_city_config() {
        let c = city();
        let mut rs = RoadState::for_city(c, 3);
        let n = (MAP_W * MAP_H) as usize;
        let mut p = vec![0.0; n];
        // level_at = [0.45, 0.8, 1.2]，level_cost = [10, 13, 17, 25]
        p[c.road_tiles[0] as usize] = 0.44;
        p[c.road_tiles[1] as usize] = 0.45;
        p[c.road_tiles[2] as usize] = 1.19;
        p[c.road_tiles[3] as usize] = 9.0;
        let cost = rs.apply_pressure(&p, &c.road_tiles);
        assert_eq!(cost.len(), n);
        assert_eq!(cost[c.road_tiles[0] as usize], 10);
        assert_eq!(cost[c.road_tiles[1] as usize], 13);
        assert_eq!(cost[c.road_tiles[2] as usize], 17);
        assert_eq!(cost[c.road_tiles[3] as usize], 25);
        assert_eq!(rs.level()[c.road_tiles[1] as usize], 1);
        assert_eq!(rs.level()[c.road_tiles[3] as usize], 3);
        // congestion 只列非畅通格、按格子升序
        let cg = rs.congestion();
        assert_eq!(cg.len(), 3);
        assert!(cg.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(cg[0], (c.road_tiles[1], 1, 13));
    }

    #[test]
    fn recompute_gate_tracks_epoch_and_dirty() {
        let c = city();
        let mut rs = RoadState::for_city(c, 3);
        assert!(rs.needs_recompute(0), "还没算过要算");
        rs.mark_computed(0);
        assert!(!rs.needs_recompute(0), "同时段不用重算");
        assert!(rs.needs_recompute(1), "跨时段要算");
        rs.set_bridge(Some(1));
        assert!(rs.needs_recompute(0), "封桥后同时段也要算");
        rs.mark_computed(0);
        rs.on_burst(&["food"], 100.0, 30);
        assert!(rs.needs_recompute(0), "爆单后同时段也要算");
    }
}

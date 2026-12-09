//! 每个街区都要保证司机可达：
//! - 每个地块（住宅、场所、总部）的出入口都在路面上；
//! - 从总部门口、城市四边每个入口出发，都能沿路面开到每个地块门口；
//! - 夜里施工封掉任意一座过河桥（三座逐一试）时，以上照样成立。
//!
//! 司机寻路走的是路面四邻 BFS（night/path.rs），这里用同样的规则独立再算一遍。

use std::collections::{BTreeSet, VecDeque};

use city::{city, BRIDGES, RIVER};
use city::{MAP_H, MAP_W};

/// 从 start 沿路面（去掉 closed）能到的所有格子。
fn reach(roads: &BTreeSet<u32>, closed: &BTreeSet<u32>, start: u32) -> BTreeSet<u32> {
    let mut seen = BTreeSet::new();
    if !roads.contains(&start) || closed.contains(&start) {
        return seen;
    }
    let mut q = VecDeque::from([start]);
    seen.insert(start);
    while let Some(t) = q.pop_front() {
        let x = t % MAP_W;
        let y = t / MAP_W;
        let mut nb = Vec::with_capacity(4);
        if x + 1 < MAP_W {
            nb.push(t + 1);
        }
        if x > 0 {
            nb.push(t - 1);
        }
        if y + 1 < MAP_H {
            nb.push(t + MAP_W);
        }
        if y > 0 {
            nb.push(t - MAP_W);
        }
        for n in nb {
            if roads.contains(&n) && !closed.contains(&n) && seen.insert(n) {
                q.push_back(n);
            }
        }
    }
    seen
}

#[test]
fn every_lot_entrance_is_on_the_road() {
    let c = city();
    let roads: BTreeSet<u32> = c.road_tiles.iter().copied().collect();
    for (i, l) in c.lots.iter().enumerate() {
        assert!(roads.contains(&l.ent), "地块 {i}（{}）的出入口 ({}, {}) 不在路面上", l.name, l.ent % MAP_W, l.ent / MAP_W);
    }
}

#[test]
fn every_lot_is_reachable_from_hq_and_every_edge_entry() {
    let c = city();
    let roads: BTreeSet<u32> = c.road_tiles.iter().copied().collect();
    let hq_ent = c.lots[c.hq].ent;
    let mut starts = vec![hq_ent];
    starts.extend(c.exits.iter().copied());
    assert!(!c.exits.is_empty());

    // 不封桥 + 三座桥各封一次
    let mut closures: Vec<(&str, BTreeSet<u32>)> = vec![("不封桥", BTreeSet::new())];
    for b in BRIDGES.iter() {
        let mut s = BTreeSet::new();
        for &col in b.cols {
            for r in RIVER {
                s.insert(r * MAP_W + col);
            }
        }
        closures.push((b.n, s));
    }

    for (label, closed) in &closures {
        for &s in &starts {
            let got = reach(&roads, closed, s);
            for (i, l) in c.lots.iter().enumerate() {
                assert!(
                    got.contains(&l.ent),
                    "{label}：从 ({}, {}) 出发到不了地块 {i}（{}）门口 ({}, {})",
                    s % MAP_W,
                    s / MAP_W,
                    l.name,
                    l.ent % MAP_W,
                    l.ent / MAP_W
                );
            }
        }
    }
}

#[test]
fn every_block_has_at_least_one_lot_entrance_or_is_scenery() {
    // 每个有楼的街区（住宅/场所/总部）至少有一个地块，地块门口都在街区四周的路上
    let c = city();
    for b in &c.blocks {
        let z = format!("{:?}", b.z).to_lowercase();
        if z == "park" || z == "river" {
            continue;
        }
        let lots: Vec<_> = c
            .lots
            .iter()
            .filter(|l| l.x0 >= b.x0 && l.x1 <= b.x1 && l.y0 >= b.y0 && l.y1 <= b.y1)
            .collect();
        assert!(!lots.is_empty(), "街区 {z} ({},{})-({},{}) 里没有任何可去的地块", b.x0, b.y0, b.x1, b.y1);
        for l in lots {
            let ex = l.ent % MAP_W;
            let ey = l.ent / MAP_W;
            let touches = (ex + 1 >= b.x0 && ex <= b.x1 + 1) && (ey + 1 >= b.y0 && ey <= b.y1 + 1);
            assert!(touches, "地块 {} 的门口 ({ex},{ey}) 不在它所在街区的边上", l.name);
        }
    }
}

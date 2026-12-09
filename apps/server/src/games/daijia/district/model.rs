//! 片区、商圈固定定义与数据结构（规格 §3）。

use serde::Serialize;

/// 每个片区的商圈总数。
pub const TURF_COUNT: usize = 12;

/// 每个片区新玩家分配上限（规格 3.1）。
pub const DISTRICT_SOFT_CAP: i64 = 40;

/// 赛季结算时触发合并的活跃玩家下限（规格 3.1）。
pub const MERGE_ACTIVE_MIN: i64 = 10;

/// 每名玩家最多同时占领的商圈数（规格 3.2）。
pub const MAX_TURFS_PER_PLAYER: i64 = 3;

/// 单个商圈的固定定义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TurfDef {
    pub slot: i16,
    pub category: &'static str,
    pub name: &'static str,
}

/// 12 个商圈的固定架空名字（规格 3.2：餐饮街 3、酒吧街 3、夜宵街 2、商务区 2、酒店区 2）。
pub const TURF_SLOTS: [TurfDef; TURF_COUNT] = [
    TurfDef { slot: 0, category: "餐饮街", name: "餐饮街·北口" },
    TurfDef { slot: 1, category: "餐饮街", name: "餐饮街·中段" },
    TurfDef { slot: 2, category: "餐饮街", name: "餐饮街·南巷" },
    TurfDef { slot: 3, category: "酒吧街", name: "酒吧街·东段" },
    TurfDef { slot: 4, category: "酒吧街", name: "酒吧街·西段" },
    TurfDef { slot: 5, category: "酒吧街", name: "酒吧街·霓虹湾" },
    TurfDef { slot: 6, category: "夜宵街", name: "夜宵街·老码头" },
    TurfDef { slot: 7, category: "夜宵街", name: "夜宵街·烟火巷" },
    TurfDef { slot: 8, category: "商务区", name: "商务区·银座" },
    TurfDef { slot: 9, category: "商务区", name: "商务区·云谷" },
    TurfDef { slot: 10, category: "酒店区", name: "酒店区·江畔" },
    TurfDef { slot: 11, category: "酒店区", name: "酒店区·星辉" },
];

/// 按槽位编号查找商圈定义。
pub fn turf_def(slot: i16) -> Option<&'static TurfDef> {
    usize::try_from(slot).ok().and_then(|i| TURF_SLOTS.get(i))
}

/// 商圈名字（槽位越界时返回占位名）。
pub fn turf_name(slot: i16) -> &'static str {
    turf_def(slot).map_or("未知商圈", |t| t.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn turf_slots_match_spec_distribution() {
        assert_eq!(TURF_SLOTS.len(), 12);
        let names: HashSet<&str> = TURF_SLOTS.iter().map(|t| t.name).collect();
        assert_eq!(names.len(), 12, "商圈名不可重复");
        for (idx, t) in TURF_SLOTS.iter().enumerate() {
            assert_eq!(t.slot as usize, idx);
        }
        let count = |cat: &str| TURF_SLOTS.iter().filter(|t| t.category == cat).count();
        assert_eq!(count("餐饮街"), 3);
        assert_eq!(count("酒吧街"), 3);
        assert_eq!(count("夜宵街"), 2);
        assert_eq!(count("商务区"), 2);
        assert_eq!(count("酒店区"), 2);
    }
}

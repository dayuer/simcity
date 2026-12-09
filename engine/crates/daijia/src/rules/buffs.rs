//! 里程碑 BUFF：累计净赚跨过里程碑（或打完一章）时三选一，可叠层。

use crate::config::cfg;
use serde::Serialize;

/// 一种 BUFF。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BuffDef {
    pub n: &'static str,
    pub d: &'static str,
}

/// BUFF 表（key 与原型 BUFFS 一致）。
pub const BUFFS: [(&str, BuffDef); 7] = [
    ("brand", BuffDef { n: "金字招牌", d: "车费 +10%" }),
    ("owl", BuffDef { n: "夜猫子", d: "23:00–02:00 的订单 +15%" }),
    ("vip", BuffDef { n: "抢手货", d: "VIP 单出现的机会 +50%" }),
    ("iron", BuffDef { n: "铁人司机", d: "司机累得慢 15%" }),
    ("eyes", BuffDef { n: "眼观六路", d: "自动派单能派到更远，距离 +30%" }),
    ("word", BuffDef { n: "口口相传", d: "每晚多 30 个新用户" }),
    ("loyal", BuffDef { n: "熟客满城", d: "老客每晚流失率 -0.4%" }),
];


/// 第 `idx` 个（0 起）里程碑的累计净赚门槛。
pub fn milestone_at(idx: u32) -> i64 {
    if (idx as usize) < cfg().chapters.milestones.len() {
        cfg().chapters.milestones[idx as usize]
    } else {
        let k = f64::from(idx - cfg().chapters.milestones.len() as u32 + 1);
        (100_000.0 * libm::pow(2.5, k)) as i64
    }
}

/// 按 key 找 BUFF。
pub fn buff_def(key: &str) -> Option<&'static BuffDef> {
    BUFFS.iter().find(|(k, _)| *k == key).map(|(_, d)| d)
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn milestones_escalate() {
        assert_eq!(milestone_at(0), 3500);
        assert_eq!(milestone_at(3), 100000);
        assert_eq!(milestone_at(4), 250000);
        assert_eq!(milestone_at(5), 625000);
    }

    #[test]
    fn buff_keys_are_stable() {
        assert_eq!(BUFFS.len(), 7);
        assert_eq!(cfg().economy.buff_max, 3);
        assert_eq!(buff_def("owl").unwrap().n, "夜猫子");
    }
}

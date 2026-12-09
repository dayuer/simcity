//! 装备与系统（花钱买断的升级）。顺序与原型 UPS 一致。

use serde::Serialize;

/// 一种装备/系统。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpDef {
    pub n: &'static str,
    pub d: &'static str,
}

/// 装备表（DS-170：电动车改为司机个人购买，不再是公司装备；W3 加行车记录仪）。
pub const UPS: [(&str, UpDef); 4] = [
    (
        "manager",
        UpDef {
            n: "司管",
            d: "司机疲劳到 70% 就自动安排去歇，歇好了自己回热区。不用你盯着谁累了。",
        },
    ),
    (
        "heat",
        UpDef {
            n: "热区预测",
            d: "地图显示热力，空闲司机去接下来最火的地方蹲单。",
        },
    ),
    (
        "station",
        UpDef {
            n: "司机驿站",
            d: "在热区设歇脚点，司机歇 15 分钟就能恢复原来 30 分钟的体力。",
        },
    ),
    (
        "dashcam",
        UpDef {
            n: "行车记录仪",
            d: "给每辆服务车配行车记录仪。客人诬赖剐蹭时据理力争，录像一放就清楚（胜率大增）。",
        },
    ),
];

/// 装备的价格。司管是岗位（配置 staff.manager_setup_cost），其余读 equipment.costs。
pub fn up_cost(key: &str) -> Option<i64> {
    if key == "manager" {
        return Some(crate::config::cfg().staff.manager_setup_cost);
    }
    crate::config::cfg().equipment.costs.get(key).copied()
}

/// 按 key 找装备。
pub fn up_def(key: &str) -> Option<&'static UpDef> {
    UPS.iter().find(|(k, _)| *k == key).map(|(_, d)| d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_match_source() {
        assert_eq!(UPS.len(), 4);
        // main：保险改由司机出后公司现金变厚，司管提到 ¥6,000
        // 司管已改成岗位：价格来自 staff.manager_setup_cost（不再在 equipment.costs 里）
        assert_eq!(up_cost("manager"), Some(crate::config::cfg().staff.manager_setup_cost));
        assert!(!crate::config::cfg().equipment.costs.contains_key("manager"));
        assert_eq!(up_cost("station"), Some(1500));
        // W3 行车记录仪：诬赖剐蹭据理力争的胜率从 0.35 提到 0.85
        assert_eq!(up_cost("dashcam"), Some(800));
        // 自动派单改版：调度中心不再单卖（反向断言）。
        assert!(up_def("center").is_none());
    }
}

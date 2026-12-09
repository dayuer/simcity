//! 运营手段（拉新 / 留存 / 司机三类，白天开关，收工结算）。

use serde::Serialize;

/// 一种运营手段的定义（文案）。每晚固定成本 `fixed` 和口碑门槛 `minRate` 的数值在配置里（ops 组）；`cost` 只是给玩家看的文案，
/// 真正按单/按人结算的规则在夜晚结算里（DS-39）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OpDef {
    pub cat: &'static str,
    pub n: &'static str,
    pub d: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<&'static str>,
}

/// 运营手段表（key 与原型 OPS 的顺序一致；「接入万象出行入口」随服务商合同删掉，D7）。
pub const OPS: [(&str, OpDef); 12] = [
    (
        "coupon",
        OpDef {
            cat: "拉新",
            n: "新人首单立减",
            d: "新客首单减 ¥15，每晚多约 25 个新用户。",
            cost: Some("约 ¥80/晚"),
        },
    ),
    (
        "ground",
        OpDef {
            cat: "拉新",
            n: "门口地推扫码",
            d: "地推在酒吧街、餐饮街门口扫码送券。新用户 +30/晚，这两条街单量 +15%。",
            cost: None,
        },
    ),
    (
        "referral",
        OpDef {
            cat: "拉新",
            n: "老带新邀请有礼",
            d: "老客邀请朋友，双方各得 ¥10 券。每晚新增约为用户数的 2%。",
            cost: Some("每个邀请新客 ¥12"),
        },
    ),
    (
        "partner_food",
        OpDef {
            cat: "拉新",
            n: "签约餐饮酒楼",
            d: "店员帮客人叫你家代驾。餐饮街单量 +30%，客人多等 4 分钟。",
            cost: Some("每单返店家 ¥3"),
        },
    ),
    (
        "partner_night",
        OpDef {
            cat: "拉新",
            n: "签约酒吧KTV",
            d: "服务员给客人推你家代驾。酒吧街单量 +30%，客人多等 4 分钟。",
            cost: Some("每单返店家 ¥3"),
        },
    ),
    (
        "enterprise",
        OpDef {
            cat: "拉新",
            n: "企业月结客户",
            d: "商务区公司应酬完直接记账，商务区单量 +40%。口碑跌破 ★4.6 会解约。",
            cost: Some("免费"),
        },
    ),
    (
        "member",
        OpDef {
            cat: "留存",
            n: "会员储值卡",
            d: "充 300 送 50。老客每晚流失率 -1.2%，复购单量 +8%。",
            cost: None,
        },
    ),
    (
        "recall",
        OpDef {
            cat: "留存",
            n: "沉睡用户召回券",
            d: "给一阵子没下单的老客发券，每晚流失率 -1%。",
            cost: None,
        },
    ),
    (
        "surge",
        OpDef {
            cat: "留存",
            n: "恶劣天气加价",
            d: "雨雪天车费 ×1.3，单量 -10%，口碑略降。",
            cost: Some("免费"),
        },
    ),
    (
        "rush",
        OpDef {
            cat: "司机",
            n: "冲单奖励",
            d: "一晚跑满 8 单奖 ¥30，达标司机士气 +8。",
            cost: Some("每个达标司机 ¥30"),
        },
    ),
    (
        "peak",
        OpDef {
            cat: "司机",
            n: "高峰补贴",
            d: "22:00–01:00 每单补司机 ¥3，全员士气 +4/晚。",
            cost: Some("高峰每单 ¥3"),
        },
    ),
    (
        "shuttle",
        OpDef {
            cat: "司机",
            n: "夜班接驳车",
            d: "面包车沿主路接送完单的司机，回城时间减半，骑回热区也快一倍。",
            cost: None,
        },
    ),
];

/// 按 key 找运营手段。
pub fn op_def(key: &str) -> Option<&'static OpDef> {
    OPS.iter().find(|(k, _)| *k == key).map(|(_, d)| d)
}

/// 运营手段每晚的固定成本（配置 ops.fixed）。
pub fn op_fixed(key: &str) -> Option<i64> {
    crate::config::cfg().ops.fixed.get(key).copied()
}

/// 运营手段要求的最低口碑（配置 ops.min_rate；企业月结）。
pub fn op_min_rate(key: &str) -> Option<f64> {
    crate::config::cfg().ops.min_rate.get(key).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_three_categories() {
        // 「接入万象出行入口」随服务商合同删掉（历史线任务 11 / D7），原型侧比对同步剔掉
        assert_eq!(OPS.len(), 12);
        assert_eq!(OPS.iter().filter(|(_, d)| d.cat == "拉新").count(), 6);
        assert_eq!(OPS.iter().filter(|(_, d)| d.cat == "留存").count(), 3);
        assert_eq!(OPS.iter().filter(|(_, d)| d.cat == "司机").count(), 3);
        assert!(op_fixed("shuttle") == Some(75));
        assert!(op_def("nope").is_none());
    }
}

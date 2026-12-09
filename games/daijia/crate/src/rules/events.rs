//! 夜间突发事件：散场爆单、酒驾夜查加成、桥梁夜间施工封闭。

use serde::Serialize;

/// 一晚可能抽到的突发事件。`kind` 为 None 表示散场爆单。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NightEvent {
    /// 触发时刻范围 [低, 高]，实际在这个范围内随机。
    pub at: [f64; 2],
    /// 爆单的商圈候选。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<&'static [&'static str]>,
    /// 爆单的单数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<u32>,
    /// "boost"（单量加成）或 "close"（封桥）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    /// 加成/封闭持续的分钟数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dur: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mult: Option<f64>,
    pub msg: &'static str,
}

/// 突发事件池（每晚随机抽 0–2 个，原型 NIGHT_EVENTS）。
pub const NIGHT_EVENTS: [NightEvent; 6] = [
    NightEvent {
        at: [22.3 * 60.0, 23.0 * 60.0],
        z: Some(&["night"]),
        n: Some(7),
        kind: None,
        dur: None,
        mult: None,
        msg: "体育馆演唱会散场，酒吧街涌来一群人",
    },
    NightEvent {
        at: [20.5 * 60.0, 21.5 * 60.0],
        z: Some(&["food"]),
        n: Some(5),
        kind: None,
        dur: None,
        mult: None,
        msg: "餐饮街一场婚宴刚散",
    },
    NightEvent {
        at: [22.0 * 60.0, 25.0 * 60.0],
        z: Some(&["night"]),
        n: Some(4),
        kind: None,
        dur: None,
        mult: None,
        msg: "酒吧街有场生日局散了",
    },
    NightEvent {
        at: [22.0 * 60.0, 24.5 * 60.0],
        z: Some(&["snack"]),
        n: Some(5),
        kind: None,
        dur: None,
        mult: None,
        msg: "夜宵街的球迷看完球赛",
    },
    NightEvent {
        at: [21.0 * 60.0, 24.0 * 60.0],
        z: None,
        n: None,
        kind: Some("boost"),
        dur: Some(120),
        mult: Some(1.35),
        msg: "交警在主干道夜查酒驾，自己开车的人都不敢了，两小时内单量 +35%",
    },
    NightEvent {
        at: [20.5 * 60.0, 23.0 * 60.0],
        z: None,
        n: None,
        kind: Some("close"),
        dur: Some(200),
        mult: None,
        msg: "",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_has_two_burst_events_and_two_specials() {
        assert_eq!(NIGHT_EVENTS.len(), 6);
        assert_eq!(NIGHT_EVENTS.iter().filter(|e| e.z.is_some()).count(), 4);
        assert_eq!(NIGHT_EVENTS.iter().filter(|e| e.kind == Some("boost")).count(), 1);
        assert_eq!(NIGHT_EVENTS.iter().filter(|e| e.kind == Some("close")).count(), 1);
    }
}

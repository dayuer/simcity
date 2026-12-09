//! 早上 10 点的经营卡片。`op` 型卡同意后开启一个运营手段，`k` 型卡各有各的效果
//! （效果在白天的命令层实现）。动态文案（带店名、人数的）由展示层生成。

use serde::Serialize;

/// 一张经营卡片的定义。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardDef {
    /// 同意后开启的运营手段 key。
    pub op: Option<&'static str>,
    /// 特殊卡片 key（complainTake / license / media）。
    pub k: Option<&'static str>,
    /// 至少第几章才会出现（0 = 不限）。
    #[serde(rename = "minCh")]
    pub min_ch: u32,
}

/// 经营卡池（顺序与原型 CARDS 一致；出现条件除 min_ch 外还有各自的 need）。
/// 「接入万象出行入口」卡随服务商合同删掉（历史线任务 11 / D7），原型侧比对同步剔掉。
pub const CARDS: [CardDef; 15] = [
    CardDef { op: Some("coupon"), k: None, min_ch: 0 },
    CardDef { op: Some("ground"), k: None, min_ch: 0 },
    CardDef { op: Some("referral"), k: None, min_ch: 0 },
    CardDef { op: Some("partner_food"), k: None, min_ch: 0 },
    CardDef { op: Some("partner_night"), k: None, min_ch: 0 },
    CardDef { op: Some("enterprise"), k: None, min_ch: 0 },
    CardDef { op: Some("member"), k: None, min_ch: 0 },
    CardDef { op: Some("recall"), k: None, min_ch: 0 },
    CardDef { op: Some("surge"), k: None, min_ch: 0 },
    CardDef { op: Some("rush"), k: None, min_ch: 0 },
    CardDef { op: Some("peak"), k: None, min_ch: 0 },
    CardDef { op: Some("shuttle"), k: None, min_ch: 0 },
    CardDef { k: Some("complainTake"), min_ch: 0, op: None },
    CardDef { k: Some("license"), min_ch: 4, op: None },
    CardDef { k: Some("media"), min_ch: 2, op: None },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_matches_source_counts() {
        assert_eq!(CARDS.len(), 15);
        assert_eq!(CARDS.iter().filter(|c| c.op.is_some()).count(), 12);
        assert_eq!(CARDS.iter().filter(|c| c.k.is_some()).count(), 3);
        assert_eq!(CARDS.iter().find(|c| c.k == Some("license")).unwrap().min_ch, 4);
    }
}

//! 夜晚中途的拍板事件（暂停时间等玩家决定，15 分钟不决定走默认项 def）。
//! 自动派单改版（rw-spec 2026-11-20 §5）：默认项不再是硬编码第二项，每个事件自带 def；
//! 选项数可到 3；新增 6 个客户/服务问题事件，按章解锁。
//! W3（江城第一 §3.2「客人难缠」）：加入拒付、诬赖剐蹭、违规要求、大客户挑剔四类，部分路径会记投诉（W4 接官司）；v58 移除客人吐车里（vomit）事件。

use serde::Serialize;

/// 一个拍板事件的定义。效果在夜晚模拟里实现（DS-39）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DecisionDef {
    pub k: &'static str,
    /// 要有一个在岗的司机才会出。
    #[serde(rename = "needD")]
    pub need_d: bool,
    /// 优先挑哪种状态的司机当主角。
    pub prefer: Option<&'static [&'static str]>,
    /// 需要几个空闲司机（酒店包车要 2 个）。
    #[serde(rename = "needFree")]
    pub need_free: u32,
    /// 选项数（2 或 3；Decide.choice 按它校验）。
    pub n_opts: u32,
    /// 超时/批量跑的默认选项（0 = 第一项）。原有 7 个事件的 def = 1，行为与旧版一致。
    pub def: u32,
    /// 解锁章节（0 基；st.ch >= min_ch 才进拍板池）。
    pub min_ch: u32,
}

/// 拍板事件池。前 6 个为日常拍板（v58 移除 vomit；subsidy/poach 还需要对手在场）；
/// 6..=11 是改版新增的客户/服务问题（rw-spec §5.1）；12..=15 是 W3 的难缠客人（§3.2）。
pub const DECISIONS: [DecisionDef; 16] = [
    DecisionDef { k: "leave", need_d: true, prefer: None, need_free: 0, n_opts: 2, def: 1, min_ch: 0 },
    DecisionDef { k: "subsidy", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 1, min_ch: 0 },
    DecisionDef { k: "charter", need_d: false, prefer: None, need_free: 2, n_opts: 2, def: 1, min_ch: 0 },
    DecisionDef { k: "complain", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 1, min_ch: 0 },
    DecisionDef { k: "live", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 1, min_ch: 0 },
    DecisionDef { k: "poach", need_d: true, prefer: None, need_free: 0, n_opts: 2, def: 1, min_ch: 0 },
    // —— 客户问题 ——
    // 迟到安抚：某单等了 ≥10 分钟仍没派出去（每单至多 1 次）。1–2 章。
    DecisionDef { k: "lateCare", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 0, min_ch: 0 },
    // 司机摔伤：恶劣天气且有在岗司机，到点摇 20%。1–2 章。
    DecisionDef { k: "hurt", need_d: true, prefer: None, need_free: 0, n_opts: 2, def: 0, min_ch: 0 },
    // 半路抛锚：有行程中的单，到点摇 3%；当事单 = 已行驶最久的一单。3 章。
    DecisionDef { k: "breakdown", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 0, min_ch: 2 },
    // 服务态度投诉：今晚 ≥3 单且有 ★<4.75 的在岗司机（每夜至多 1 次）。3 章。
    DecisionDef { k: "rude", need_d: true, prefer: None, need_free: 0, n_opts: 3, def: 0, min_ch: 2 },
    // 车损索赔：今晚已有长途单完成，到点摇 8%；当事司机 = 最后一单长途的接单司机。5 章。
    DecisionDef { k: "damage", need_d: false, prefer: None, need_free: 0, n_opts: 3, def: 0, min_ch: 4 },
    // 交通事故：今晚已有长途单完成，到点摇 0.8%；当事司机同上。5 章。
    DecisionDef { k: "accident", need_d: false, prefer: None, need_free: 0, n_opts: 2, def: 0, min_ch: 4 },
    // —— W3 难缠客人（江城第一 §3.2）——
    // 拒付逃单：客人到点不付钱，到点摇 30%。默认走 C 拉黑记车牌（不花钱：半夜
    // 追一个醉汉不现实，纯自动玩家也不该被默认选项掏空）。1–2 章。
    DecisionDef { k: "fareDodge", need_d: true, prefer: Some(&["driving"]), need_free: 0, n_opts: 3, def: 2, min_ch: 0 },
    // 诬赖剐蹭：客人下车后说车被刮了要赔钱，到点摇 35%；据理力争的胜率看有没有行车记录仪。1–2 章。
    DecisionDef { k: "scratch", need_d: true, prefer: None, need_free: 0, n_opts: 3, def: 0, min_ch: 0 },
    // 违规要求：客人催司机超速/闯禁区。2 章。
    DecisionDef { k: "illegalAsk", need_d: true, prefer: Some(&["driving"]), need_free: 0, n_opts: 2, def: 1, min_ch: 1 },
    // 大客户挑剔：企业月结客户迟到一次就威胁换供应商（需要企业月结开着）。3 章。
    DecisionDef { k: "vipPicky", need_d: false, prefer: None, need_free: 0, n_opts: 3, def: 0, min_ch: 2 },
];

/// 诬赖剐蹭「据理力争」的胜率（W3）：没行车记录仪时各执一词，约三成半能掰回来；
/// 装了记录仪（DS-212）录像一放就清楚，接近九成。
pub fn scratch_win_p(dashcam: bool) -> f64 {
    if dashcam {
        0.85
    } else {
        0.35
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_matches_source_counts() {
        assert_eq!(DECISIONS.len(), 16);
        assert_eq!(DECISIONS.iter().filter(|d| d.need_d).count(), 7);
        assert_eq!(DECISIONS.iter().find(|d| d.k == "charter").unwrap().need_free, 2);
        // 原有 6 个日常拍板默认项还是第二项（行为不变）
        for d in &DECISIONS[..6] {
            assert_eq!(d.def, 1, "{} 的默认项应仍是第二项", d.k);
            assert_eq!(d.n_opts, 2);
        }
        for d in &DECISIONS[6..] {
            // illegalAsk 默认按规矩开（B）；fareDodge 默认拉黑记车牌（C，不花钱）；其余默认第一项
            let want = match d.k {
                "illegalAsk" => 1,
                "fareDodge" => 2,
                _ => 0,
            };
            assert_eq!(d.def, want, "{} 的默认项", d.k);
        }
        // 按章解锁：1–2 章 lateCare/hurt/fareDodge/scratch；2 章 illegalAsk；3 章 breakdown/rude/vipPicky；5 章 damage/accident
        assert_eq!(DECISIONS.iter().filter(|d| d.min_ch == 0).count(), 10);
        assert_eq!(DECISIONS[6].k, "lateCare");
        assert_eq!(DECISIONS[7].k, "hurt");
        assert_eq!(DECISIONS[8].k, "breakdown");
        assert_eq!(DECISIONS[9].k, "rude");
        assert_eq!(DECISIONS[10].k, "damage");
        assert_eq!(DECISIONS[11].k, "accident");
        assert_eq!(DECISIONS[12].k, "fareDodge");
        assert_eq!(DECISIONS[13].k, "scratch");
        assert_eq!(DECISIONS[14].k, "illegalAsk");
        assert_eq!(DECISIONS[15].k, "vipPicky");
        // 据理力争的胜率：有记录仪明显更高（DS-212 的装备接上后用）
        assert!(scratch_win_p(true) > scratch_win_p(false) + 0.4);
        assert!((scratch_win_p(false) - 0.35).abs() < 1e-9);
    }
}

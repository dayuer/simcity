//! W4 事故与保险分层赔付（江城第一 §3.3）。
//!
//! - 发生：每完成一单（真正开过客人的车）摇一次，概率随**疲劳、雨雪、夜深、
//!   司机等级**上下浮动；有轻（剐蹭）有重（伤人）。
//! - 赔付照真实顺序：**车主的交强险和商业三者险先赔 → 代驾责任险（在保时）补
//!   → 再不够才是公司和司机**。没买、保险方解约或这个司机出险满时
//!   （`rules::insurance::covers`），那一层为 0，剩余部分公司自掏。
//! - 数值为初值，平衡回归归 DS-218。

use crate::config::cfg;
use simcore::rng::Rng;
use crate::rules::tiers::DriverTier;

/// 疲劳系数：fat 0 → 0.6，fat 1 → 2.0（线性）。
pub fn fatigue_k(fat: f64) -> f64 {
    0.6 + 1.4 * fat.clamp(0.0, 1.0)
}

/// 雨雪夜路系数：按 city.jsonc weather 的 `acc`（晴/多云 1.0，雾 1.25，雨 1.6，暴雨/雪 2.2）。
/// 事故系数是天气的物理影响，属于城市事实，不再写死在这里。
pub fn weather_k(wx: &str) -> f64 {
    city::config::cfg()
        .weather
        .iter()
        .find(|w| w.key == wx)
        .map(|w| w.acc)
        .unwrap_or(1.0)
}

/// 夜深系数：22 点前 0.8，22–24 点 1.0，0–2 点 1.5，2 点后 1.8（t 为游戏分钟，1080 = 18:00）。
pub fn late_k(t: f64) -> f64 {
    if t < 1320.0 {
        0.8
    } else if t < 1440.0 {
        1.0
    } else if t < 1680.0 {
        1.5
    } else {
        1.8
    }
}

/// 司机等级系数：青铜 1.5 / 白银 1.2 / 黄金 1.0 / 王者 0.7。
pub fn tier_k(tier: DriverTier) -> f64 {
    match tier {
        DriverTier::Bronze => 1.5,
        DriverTier::Silver => 1.2,
        DriverTier::Gold => 1.0,
        DriverTier::King => 0.7,
    }
}

/// 一单的事故概率（各系数连乘）。
pub fn trip_p(fat: f64, wx: &str, t: f64, tier: DriverTier) -> f64 {
    cfg().accident.trip_base_p * fatigue_k(fat) * weather_k(wx) * late_k(t) * tier_k(tier)
}

/// 摇一次定损额（元，含两端）。
pub fn roll_claim(rng: &mut Rng, heavy: bool) -> i64 {
    let (lo, hi) = if heavy { cfg().accident.heavy_claim } else { cfg().accident.light_claim };
    lo + i64::from(rng.below((hi - lo + 1) as u32))
}

/// 四层赔付的分摊结果（元）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layers {
    /// 车主交强险出。
    pub jqx: i64,
    /// 车主商业三者险出。
    pub biz: i64,
    /// 代驾责任险出（没按单买时为 0）。
    pub chauffeur: i64,
    /// 剩下公司和司机分摊的部分。
    pub rest: i64,
}

/// 按真实赔付顺序分层：交强险 → 三者险 → 代驾责任险 → 剩余。
/// 轻事故（剐蹭、财损）走交强险财产限额；重事故（伤人）走死伤残限额。
/// 车主没买商业三者险（40% 的车主只买了交强险）时第二层为 0，
/// 缺口由代驾责任险补——这就是「保险不是成本而是保护」。
/// `chauffeur_on` = 出事司机在保（`rules::insurance::covers`），不在保时第三层为 0。
pub fn settle(claim: i64, heavy: bool, owner_has_biz: bool, chauffeur_on: bool) -> Layers {
    let jqx_lim = if heavy { cfg().accident.jqx_injury_limit } else { cfg().accident.jqx_prop_limit };
    let jqx = claim.min(jqx_lim);
    let biz = if owner_has_biz {
        (claim - jqx).clamp(0, cfg().accident.biz_limit)
    } else {
        0
    };
    let chauffeur = if chauffeur_on {
        (claim - jqx - biz).clamp(0, cfg().accident.chauffeur_limit)
    } else {
        0
    };
    let rest = (claim - jqx - biz - chauffeur).max(0);
    Layers { jqx, biz, chauffeur, rest }
}

/// 公司和司机怎么分剩余赔款：司机担一成、封顶 ¥5,000，其余公司担。
/// 返回（公司, 司机）。
pub fn split_rest(rest: i64) -> (i64, i64) {
    if rest <= 0 {
        return (0, 0);
    }
    let driver = ((rest as f64 * cfg().accident.driver_share).round() as i64).min(cfg().accident.driver_share_cap);
    (rest - driver, driver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_move_the_probability_the_intended_way() {
        let base = trip_p(0.5, "sun", 1400.0, DriverTier::Gold);
        // 疲劳：累的司机更容易出事
        assert!(trip_p(1.0, "sun", 1400.0, DriverTier::Gold) > base);
        assert!(trip_p(0.0, "sun", 1400.0, DriverTier::Gold) < base);
        // 雨雪：坏天气更容易
        assert!(trip_p(0.5, "rain", 1400.0, DriverTier::Gold) > base);
        assert!(trip_p(0.5, "snow", 1400.0, DriverTier::Gold) > trip_p(0.5, "rain", 1400.0, DriverTier::Gold));
        assert!(trip_p(0.5, "fog", 1400.0, DriverTier::Gold) > base);
        // 夜深：越晚越容易
        assert!(trip_p(0.5, "sun", 1500.0, DriverTier::Gold) > base);
        assert!(trip_p(0.5, "sun", 1700.0, DriverTier::Gold) > trip_p(0.5, "sun", 1500.0, DriverTier::Gold));
        assert!(trip_p(0.5, "sun", 1100.0, DriverTier::Gold) < base);
        // 等级：青铜最容易，王者最少
        assert!(trip_p(0.5, "sun", 1400.0, DriverTier::Bronze) > base);
        assert!(trip_p(0.5, "sun", 1400.0, DriverTier::King) < base);
    }

    #[test]
    fn payout_layers_fill_in_real_order() {
        // 轻事故小额定损：车主两层全兜住，代驾责任险和公司都不用出
        let l = settle(6_000, false, true, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (2_000, 4_000, 0, 0));
        // 车主只买了交强险：剐蹭 15,000 交强险只赔 2,000，缺口由代驾责任险补，公司不出
        let l = settle(15_000, false, false, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (2_000, 0, 13_000, 0));
        // 车主有商业三者险：剐蹭 15,000 车主两层全兜住
        let l = settle(15_000, false, true, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (2_000, 13_000, 0, 0));
        // 重事故中额：交强险(死伤残 18 万) → 三者险 → 代驾责任险补到 58 万，公司不出
        let l = settle(500_000, true, true, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (180_000, 100_000, 220_000, 0));
        // 重事故且车主只有交强险：代驾责任险补到 68 万
        let l = settle(500_000, true, false, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (180_000, 0, 320_000, 0));
        // 重事故巨额定损：四层全吃满，剩余公司和司机分摊
        let l = settle(1_000_000, true, true, true);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (180_000, 100_000, 700_000, 20_000));
        let (company, driver) = split_rest(l.rest);
        assert_eq!(company + driver, 20_000);
        assert_eq!(driver, 2_000);
    }

    #[test]
    fn without_chauffeur_insurance_the_company_pays() {
        // 同一笔重事故，关掉代驾责任险：第三层为 0，剩余全落在公司和司机头上
        let on = settle(500_000, true, true, true);
        let off = settle(500_000, true, true, false);
        assert_eq!(off.chauffeur, 0);
        assert_eq!(off.jqx + off.biz, on.jqx + on.biz);
        assert_eq!(off.rest, 220_000);
        // 车主只买了交强险又关掉代驾责任险：剐蹭缺口 ¥13,000 公司和司机自付
        let l = settle(15_000, false, false, false);
        assert_eq!((l.jqx, l.biz, l.chauffeur, l.rest), (2_000, 0, 0, 13_000));
    }

    #[test]
    fn driver_share_is_ten_percent_capped() {
        assert_eq!(split_rest(0), (0, 0));
        assert_eq!(split_rest(3_000), (2_700, 300));
        assert_eq!(split_rest(220_000), (215_000, 5_000));
    }
}

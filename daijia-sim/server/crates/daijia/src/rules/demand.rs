//! 各商圈的需求曲线（以分钟为中心的高斯）和全城的几个积分量。
//! 指数用 libm，原生和 WASM 结果一致。

use crate::config::cfg;
use std::sync::OnceLock;

use city::Zone;


/// 一个商圈的需求曲线参数：`w * exp(-((t-c)^2) / (2 s^2))`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoneDemand {
    pub w: f64,
    pub c: f64,
    pub s: f64,
}

/// 曲线表：基准曲线（按配置顺序）和每个商圈 × 周几 × 夏季 × 节日 的调整后曲线。
/// 都来自 `cfg().demand`，进程内算一次。
struct Tables {
    zd: Vec<(Zone, ZoneDemand)>,
    ctx: Vec<[[[ZoneDemand; 2]; 2]; 7]>,
}

fn apply(d: ZoneDemand, a: &crate::config::CurveAdj) -> ZoneDemand {
    ZoneDemand {
        w: d.w * a.w,
        c: a.c_h.map(|h| h * 60.0).unwrap_or(d.c + a.dc),
        s: a.s_abs.unwrap_or(d.s * a.s),
    }
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let dm = &cfg().demand;
        let zd: Vec<(Zone, ZoneDemand)> = dm
            .curves
            .iter()
            .map(|cv| {
                let z = Zone::from_key(&cv.zone).expect("配置校验过商圈名");
                (z, ZoneDemand { w: cv.w, c: cv.c_h * 60.0, s: cv.s })
            })
            .collect();
        let ctx = zd
            .iter()
            .map(|&(z, base)| {
                let mut out = [[[base; 2]; 2]; 7];
                for (dow, d_slot) in out.iter_mut().enumerate() {
                    let by_dow = match dm.dow[dow].get(z.as_str()) {
                        Some(a) => apply(base, a),
                        None => base,
                    };
                    for (s_idx, s_slot) in d_slot.iter_mut().enumerate() {
                        for (h_idx, val) in s_slot.iter_mut().enumerate() {
                            let mut d = by_dow;
                            if s_idx == 1 {
                                if let Some(a) = dm.summer.get(z.as_str()) {
                                    d = apply(d, a);
                                }
                            }
                            if h_idx == 1 {
                                d.c += dm.holiday_dc;
                                d.s *= dm.holiday_s;
                            }
                            *val = d;
                        }
                    }
                }
                out
            })
            .collect();
        Tables { zd, ctx }
    })
}

/// 各商圈的基准曲线参数，按配置里的顺序（全夜积分按这个顺序累加）。
pub fn zd() -> &'static [(Zone, ZoneDemand)] {
    &tables().zd
}

fn zone_idx(zone: Zone) -> usize {
    tables().zd.iter().position(|(z, _)| *z == zone).expect("商圈有曲线")
}

/// 按星期几（0 = 周一 .. 6 = 周日）调整后的某商圈需求曲线（`cfg().demand.dow`）。
pub fn curve_for_dow(zone: Zone, dow: usize) -> ZoneDemand {
    tables().ctx[zone_idx(zone)][dow % 7][0][0]
}

/// 某商圈在 t 分钟（可以是小数，热区预测会往后看）的相对需求强度（基准曲线）。
pub fn g(zone: Zone, t: f64) -> f64 {
    let d = tables().zd[zone_idx(zone)].1;
    let dt = t - d.c;
    d.w * libm::exp(-(dt * dt) / (2.0 * d.s * d.s))
}

/// 按星期几、是否夏季夜宵季、是否节日调整某商圈的需求曲线
/// （`cfg().demand` 的 dow、summer、holiday_dc / holiday_s）。
pub fn curve_for_context(zone: Zone, dow: usize, is_summer: bool, is_holiday: bool) -> ZoneDemand {
    tables().ctx[zone_idx(zone)][dow % 7][usize::from(is_summer)][usize::from(is_holiday)]
}

/// 按星期几、夏季夜宵季与节日计算某商圈在 t 分钟的需求强度。
pub fn g_for_context(zone: Zone, t: f64, dow: usize, is_summer: bool, is_holiday: bool) -> f64 {
    let d = curve_for_context(zone, dow, is_summer, is_holiday);
    let dt = t - d.c;
    d.w * libm::exp(-(dt * dt) / (2.0 * d.s * d.s))
}

/// 按星期几（0..7）计算某商圈在 t 分钟的需求强度。
pub fn g_for_dow(zone: Zone, t: f64, dow: usize) -> f64 {
    g_for_context(zone, t, dow, false, false)
}

/// 全夜所有商圈的强度总和（基准曲线）。进程内算一次。
pub fn gz() -> f64 {
    static GZ: OnceLock<f64> = OnceLock::new();
    *GZ.get_or_init(|| {
        let mut sum = 0.0;
        for t in cfg().night.night_start..cfg().night.spawn_end {
            for &(z, _) in zd().iter() {
                sum += g(z, f64::from(t));
            }
        }
        sum
    })
}

/// 按星期几、夏季夜宵季与节日的全夜需求曲线积分总和（spawn 概率分母）。
pub fn gz_for_context(dow: usize, is_summer: bool, is_holiday: bool) -> f64 {
    static GZ_CTX: OnceLock<[[[f64; 2]; 2]; 7]> = OnceLock::new();
    let table = GZ_CTX.get_or_init(|| {
        let mut out = [[[0.0; 2]; 2]; 7];
        for (d, d_slot) in out.iter_mut().enumerate() {
            for (s_idx, s_slot) in d_slot.iter_mut().enumerate() {
                for (h_idx, val) in s_slot.iter_mut().enumerate() {
                    let mut sum = 0.0;
                    for t in cfg().night.night_start..cfg().night.spawn_end {
                        for &(z, _) in zd().iter() {
                            sum += g_for_context(z, f64::from(t), d, s_idx == 1, h_idx == 1);
                        }
                    }
                    *val = sum;
                }
            }
        }
        out
    });
    table[dow % 7][usize::from(is_summer)][usize::from(is_holiday)]
}

/// 按星期几（0..7）的全夜需求曲线积分总和（基准季节/非节日）。
pub fn gz_for_dow(dow: usize) -> f64 {
    gz_for_context(dow, false, false)
}

/// 曲线强度的峰值（热区展示用，t 每 5 分钟采样）。
pub fn gmax() -> f64 {
    static GMAX: OnceLock<f64> = OnceLock::new();
    *GMAX.get_or_init(|| {
        let mut m = 0.0f64;
        let mut t = cfg().night.night_start;
        while t < cfg().night.spawn_end {
            for &(z, _) in zd().iter() {
                m = m.max(g(z, f64::from(t)));
            }
            t += 5;
        }
        m
    })
}

/// 按星期几、夏季夜宵季与节日的曲线强度峰值（司机找热区的归一化分母用，
/// 与 gmax 同款 5 分钟采样）。出单用 g_for_context，找热区也必须用它（DS-248）。
pub fn gmax_for_context(dow: usize, is_summer: bool, is_holiday: bool) -> f64 {
    static GMAX_CTX: OnceLock<[[[f64; 2]; 2]; 7]> = OnceLock::new();
    let table = GMAX_CTX.get_or_init(|| {
        let mut out = [[[0.0f64; 2]; 2]; 7];
        for (d, d_slot) in out.iter_mut().enumerate() {
            for (s_idx, s_slot) in d_slot.iter_mut().enumerate() {
                for (h_idx, val) in s_slot.iter_mut().enumerate() {
                    let mut m = 0.0f64;
                    let mut t = cfg().night.night_start;
                    while t < cfg().night.spawn_end {
                        for &(z, _) in zd().iter() {
                            m = m.max(g_for_context(z, f64::from(t), d, s_idx == 1, h_idx == 1));
                        }
                        t += 5;
                    }
                    *val = m;
                }
            }
        }
        out
    });
    table[dow % 7][usize::from(is_summer)][usize::from(is_holiday)]
}

/// 夜猫子时段（`cfg().demand.owl_from..owl_to`）的订单占全夜的比例。
pub fn owl_share() -> f64 {
    static OWL: OnceLock<f64> = OnceLock::new();
    *OWL.get_or_init(|| {
        let mut sum = 0.0;
        for t in cfg().demand.owl_from..cfg().demand.owl_to {
            for &(z, _) in zd().iter() {
                sum += g(z, f64::from(t));
            }
        }
        sum / gz()
    })
}

/// 城市代驾渗透率按周缓慢上升（行业年增约 8%，每周约 +0.15%），封顶 `penetration_cap`。
/// 这是代驾渗透率的增长（按开业的周数），不是日历；数值在 `demand` 组。
pub fn penetration_mult(day: u32) -> f64 {
    let dm = &cfg().demand;
    let week = day.saturating_sub(1) / 7;
    libm::pow(dm.penetration_yearly, week as f64 / 52.0).min(dm.penetration_cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_are_in_the_right_order() {
        // 酒吧街最热、酒店区最冷（酒店的峰值正好是它的 w）
        let night_peak = (cfg().night.night_start..cfg().night.spawn_end).map(|t| g(Zone::Night, f64::from(t))).fold(f64::MIN, f64::max);
        let hotel_peak = (cfg().night.night_start..cfg().night.spawn_end).map(|t| g(Zone::Hotel, f64::from(t))).fold(f64::MIN, f64::max);
        assert!(night_peak > 1.0);
        let hotel_w = cfg().demand.curves.iter().find(|c| c.zone == "hotel").unwrap().w;
        assert!((hotel_peak - hotel_w).abs() < 1e-9);
    }

    #[test]
    fn owl_share_is_a_sane_fraction() {
        let o = owl_share();
        assert!(o > 0.3 && o < 0.55, "夜猫子占比应在 0.3–0.55 之间，得到 {o}");
    }

    fn share_between(dow: usize, start_min: i32, end_min: i32) -> f64 {
        let mut sum = 0.0;
        for t in start_min..end_min {
            for &(z, _) in zd().iter() {
                sum += g_for_dow(z, f64::from(t), dow);
            }
        }
        sum / gz_for_dow(dow)
    }

    #[test]
    fn weekday_weekend_curves_match_w1_spec() {

        // 周六总单量 > 周四 > 周一
        let m = &cfg().economy.dow_mult;
        assert!(m[5] > m[3] && m[3] > m[0]);

        // 周五、周六 00:00–02:00 的单量占比高于周一
        let mon_late = share_between(0, 24 * 60, 26 * 60);
        let fri_late = share_between(4, 24 * 60, 26 * 60);
        let sat_late = share_between(5, 24 * 60, 26 * 60);
        assert!(fri_late > mon_late, "周五 00–02 占比 {fri_late} 应高于周一 {mon_late}");
        assert!(sat_late > mon_late, "周六 00–02 占比 {sat_late} 应高于周一 {mon_late}");

        // 周日 23 点后单量占比最低
        let sun_after23 = share_between(6, 23 * 60, cfg().night.spawn_end);
        for d in 0..6 {
            let other = share_between(d, 23 * 60, cfg().night.spawn_end);
            assert!(
                sun_after23 < other,
                "周日 23 点后占比 {sun_after23} 应低于星期 {d} 的 {other}"
            );
        }

        // 05:30 前最后 10 分钟占全夜极低（< 0.5%），05:30 后不再出新单
        let tail_share = share_between(5, 29 * 60 + 20, cfg().night.spawn_end);
        assert!(tail_share < 0.005, "05:20–05:30 占比应极低，得到 {tail_share}");
    }
}

//! 江城的天气、气温和城市事件：`city::day(n, map_seed)` 里的事实抽法（D5）。
//!
//! 一切都是纯函数：同一天对同一座城（同一个 `map_seed`）永远是同一套事实，
//! 对所有剧本、所有局相同。种子 `mix(map_seed, x, salt)` 是 `simcore::fnv1a64`
//! 对 `(map_seed, n, salt)` 的小端字节取低 32 位，每种事件一个 salt 常量。
//!
//! - 天气：按当月权重抽 key，消耗 1 个 `frac()`。
//! - 气温：当月区间里均匀抽当日的低点（区间高点取当月高点），消耗 1 个 `frac()`；
//!   雪天整体压到 `climate.snow_cap` 以下，雨天和暴雨整体减 `climate.rain_minus`。
//! - 赛事夜（`match_night`）：表内每轮前 `match_night_skip_first` 天不出、
//!   法定假日放假日不出，然后 `frac() < match_night_p`。
//! - 政策冲击（`policy_shock`）：按 ISO 周抽，命中一次连续 `policy_weeks` 周；
//!   判定某天是否冲击时回看含当周的最近 `policy_weeks` 个周。

use simcore::hash::fnv1a64;
use simcore::rng::Rng;
use std::sync::OnceLock;

use crate::calendar::{self, TOTAL_DAYS};
use crate::config;

/// 天气的 salt（"WX"）。
const SALT_WEATHER: u32 = 0x5758_0000;
/// 气温的 salt（"TEMP" 截断）。
const SALT_TEMP: u32 = 0x7E_4D50;
/// 赛事夜的 salt（"MATC"）。
const SALT_MATCH: u32 = 0x4D41_5443;
/// 政策冲击的 salt（"POLI"）。
const SALT_POLICY: u32 = 0x504F_4C49;

/// `mix(map_seed, x, salt)`：三个 u32 拼成小端字节流，fnv1a64 取低 32 位。
fn mix(map_seed: u32, x: u32, salt: u32) -> u32 {
    let mut b = [0u8; 12];
    b[0..4].copy_from_slice(&map_seed.to_le_bytes());
    b[4..8].copy_from_slice(&x.to_le_bytes());
    b[8..12].copy_from_slice(&salt.to_le_bytes());
    (fnv1a64(&b) & 0xFFFF_FFFF) as u32
}

/// 每个月的天气权重表，key leak 成 'static。进程内只建一次。
fn month_tables() -> &'static [Vec<(&'static str, u32)>] {
    static TABLE: OnceLock<Vec<Vec<(&'static str, u32)>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let cfg = config::installed_cfg();
        cfg.climate
            .months
            .iter()
            .map(|m| m.wx.iter().map(|(k, w)| (leak(k), *w)).collect())
            .collect()
    })
}

fn leak(k: &str) -> &'static str {
    Box::leak(k.to_string().into_boxed_str())
}

/// 抽 `n` 这天（公历月 `month`，1 起）的天气和气温区间。
/// 返回 `(天气 key, [低, 高])`。
pub fn forecast(map_seed: u32, n: u32, month: u8) -> (&'static str, (i32, i32)) {
    let cfg = config::installed_cfg();
    let tables = month_tables();
    let m = &tables[usize::from(month - 1)];
    let mc = &cfg.climate.months[usize::from(month - 1)];

    // 天气：按权重扣减
    let mut rng = Rng::new(mix(map_seed, n, SALT_WEATHER));
    let total: u32 = m.iter().map(|x| x.1).sum();
    let mut r = rng.frac() * f64::from(total);
    let mut key = m[0].0;
    for &(k, w) in m.iter() {
        r -= f64::from(w);
        if r < 0.0 {
            key = k;
            break;
        }
    }

    // 气温：当月区间里均匀抽当日的低点；高点取当月高点。
    let mut rng = Rng::new(mix(map_seed, n, SALT_TEMP));
    let (lo, hi) = mc.t;
    let mut tlo = f64::from(lo) + rng.frac() * f64::from(hi - lo);
    let mut thi = f64::from(hi);
    if key == "snow" {
        let cap = f64::from(cfg.climate.snow_cap);
        tlo = tlo.min(cap);
        thi = thi.min(cap);
    }
    if key == "rain" || key == "storm" {
        let d = f64::from(cfg.climate.rain_minus);
        tlo -= d;
        thi -= d;
    }
    (key, (tlo.round() as i32, thi.round() as i32))
}

/// `n` 这天的城市事件 key（可能同时有赛事夜和政策冲击）。
/// `is_off_day` 由调用方传：当天是法定假日放假日时赛事夜不出。
pub fn events_of(map_seed: u32, n: u32, is_off_day: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if is_match_night(map_seed, n, is_off_day) {
        out.push("match_night");
    }
    if is_policy_shock(map_seed, n) {
        out.push("policy_shock");
    }
    out
}

/// 赛事夜：表内每轮前 `match_night_skip_first` 天不出、法定假日放假日不出，
/// 然后 `frac() < match_night_p`。
pub fn is_match_night(map_seed: u32, n: u32, is_off_day: bool) -> bool {
    let cfg = &config::installed_cfg().events;
    let k = n % TOTAL_DAYS;
    if k < cfg.match_night_skip_first || is_off_day {
        return false;
    }
    let mut rng = Rng::new(mix(map_seed, n, SALT_MATCH));
    rng.frac() < cfg.match_night_p
}

/// 政策冲击：当周或前 `policy_weeks - 1` 个周里有命中（且那一周 >= `policy_from_week`）。
/// 周号用「绝对周」：`(年 - 2010) * 53 + ISO 周号`，跨年保持相邻（不存在的
/// 第 53 周永远抽不中，不影响连续性）。
pub fn is_policy_shock(map_seed: u32, n: u32) -> bool {
    let cfg = &config::installed_cfg().events;
    let week = abs_week(n);
    let start = week.saturating_sub(cfg.policy_weeks - 1);
    (start..=week).any(|w| {
        if w < cfg.policy_from_week {
            return false;
        }
        let mut rng = Rng::new(mix(map_seed, w, SALT_POLICY));
        rng.frac() < cfg.policy_p
    })
}

/// `n` 这天的绝对周号（ISO 周，跨年相邻）。
fn abs_week(n: u32) -> u32 {
    let (year, yday, weekday, _) = calendar::locate(n);
    (year - calendar::FIRST_YEAR) * 53 + iso_week_in_year(year, yday, weekday)
}

/// 某年的 ISO 周数：52 或 53（1 月 1 日是周四，或闰年且 1 月 1 日是周三）。
fn weeks_in_year(year: u32, jan1_weekday: u8) -> u32 {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    // jan1_weekday: 0 = 周一 … 3 = 周四, 2 = 周三
    if jan1_weekday == 3 || (leap && jan1_weekday == 2) {
        53
    } else {
        52
    }
}

/// ISO 8601 周号（1..=53）。`yday` 1 起，`weekday` 0 = 周一。
/// 1 月 1–3 日属于上一年最后一周时，用上一年的周数。
fn iso_week_in_year(year: u32, yday: u16, weekday: u8) -> u32 {
    let dow = u16::from(weekday) + 1; // ISO：1 = 周一 … 7 = 周日
    let w = (yday + 10 - dow) / 7;
    if w < 1 {
        weeks_in_year(year - 1, calendar::jan1_weekday_of(year - 1))
    } else if u32::from(w) > weeks_in_year(year, calendar::jan1_weekday_of(year)) {
        1
    } else {
        u32::from(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::day;

    /// 同一 (map_seed, n) 两次调用结果相同。
    #[test]
    fn deterministic_per_seed_and_day() {
        for n in [0u32, 1, 486, 3000, 6208, 6209, 10_000] {
            let a = day(n, 42);
            let b = day(n, 42);
            assert_eq!(a.weather, b.weather);
            assert_eq!(a.temp, b.temp);
            assert_eq!(a.events, b.events);
        }
    }

    /// 不同 map_seed 的 6209 天天气序列不同。
    #[test]
    fn different_seeds_differ() {
        let a: Vec<_> = (0..TOTAL_DAYS).map(|n| day(n, 1).weather).collect();
        let b: Vec<_> = (0..TOTAL_DAYS).map(|n| day(n, 2).weather).collect();
        assert_ne!(a, b);
        let diffs = a.iter().zip(b.iter()).filter(|(x, y)| x != y).count();
        assert!(diffs > 500, "两个种子的天气序列差异太小：{diffs}");
    }

    /// 1000 个种子：雪只出现在 12–2 月；6、7 月雨和暴雨比例高于 9、10 月；
    /// 气温在规则允许的范围内（雪天整体 ≤ snow_cap，雨天和暴雨整体 -3）。
    #[test]
    fn climate_statistics_over_1000_seeds() {
        let cfg = config::installed_cfg();
        let mut snow_days = [0u64; 12];
        let mut wet_days = [0u64; 12]; // 雨+暴雨
        let mut total = [0u64; 12];
        let mut snow_violation = 0u64;
        let mut temp_violation = 0u64;
        for seed in 1..=1000u32 {
            for n in 0..TOTAL_DAYS {
                let (_, _, _, month) = calendar::locate(n);
                let (wx, temp) = forecast(seed, n, month);
                let m = usize::from(month - 1);
                total[m] += 1;
                if wx == "snow" {
                    snow_days[m] += 1;
                    if !(m == 0 || m == 1 || m == 11) {
                        snow_violation += 1;
                    }
                }
                if wx == "rain" || wx == "storm" {
                    wet_days[m] += 1;
                }
                let (lo, hi) = cfg.climate.months[m].t;
                let (tlo, thi) = temp;
                let minus = cfg.climate.rain_minus;
                let ok = if wx == "snow" {
                    thi <= cfg.climate.snow_cap && tlo <= thi
                } else if wx == "rain" || wx == "storm" {
                    lo - minus <= tlo && thi <= hi - minus && tlo <= thi
                } else {
                    lo <= tlo && thi <= hi && tlo <= thi
                };
                if !ok {
                    temp_violation += 1;
                }
            }
        }
        assert_eq!(snow_violation, 0, "12–2 月之外抽到了雪");
        assert_eq!(temp_violation, 0, "气温越界");
        // 12、1、2 月都出过雪
        assert!(snow_days[0] > 0 && snow_days[1] > 0 && snow_days[11] > 0);
        // 6、7 月（下标 5、6）雨+暴雨比例高于 9、10 月（下标 8、9）
        let share = |m: usize| wet_days[m] as f64 / total[m] as f64;
        for summer in [5, 6] {
            for autumn in [8, 9] {
                assert!(
                    share(summer) > share(autumn),
                    "{}月雨+暴雨比例 {:.3} 应高于 {}月 {:.3}",
                    summer + 1,
                    share(summer),
                    autumn + 1,
                    share(autumn)
                );
            }
        }
    }

    /// 赛事夜不出现在法定假日放假日，也不出现在每轮的前 skip_first 天。
    #[test]
    fn match_night_skips_holidays_and_first_days() {
        let cfg = &config::installed_cfg().events;
        for seed in 1..=50u32 {
            for n in 0..TOTAL_DAYS {
                let info = day(n, seed);
                let has = info.events.contains(&"match_night");
                if info.holiday.is_some_and(|h| h.off) {
                    assert!(!has, "seed={seed} n={n} 放假日出了赛事夜");
                }
                if n % TOTAL_DAYS < cfg.match_night_skip_first {
                    assert!(!has, "seed={seed} n={n} 每轮开头出了赛事夜");
                }
            }
        }
    }

    /// 政策冲击按周连续：独立重算每周命中表，每天的冲击状态必须等于
    /// 「含当周的最近 policy_weeks 个周里有命中」；命中周起连续 policy_weeks 周都有冲击。
    #[test]
    fn policy_shock_is_week_continuous() {
        let cfg = &config::installed_cfg().events;
        let seed = 7u32;
        // 每周命中表（抽足够多的周）
        let mut hit = std::collections::BTreeMap::new();
        let mut week_of_day = Vec::with_capacity(TOTAL_DAYS as usize);
        for n in 0..TOTAL_DAYS {
            let w = abs_week(n);
            week_of_day.push(w);
            hit.entry(w).or_insert_with(|| {
                let mut rng = Rng::new(mix(seed, w, SALT_POLICY));
                rng.frac() < cfg.policy_p
            });
        }
        for n in 0..TOTAL_DAYS {
            let w = week_of_day[n as usize];
            let start = w.saturating_sub(cfg.policy_weeks - 1);
            let expect = (start..=w).any(|x| x >= cfg.policy_from_week && hit.get(&x).copied().unwrap_or(false));
            let got = day(n, seed).events.contains(&"policy_shock");
            assert_eq!(got, expect, "n={n} 周 {w} 政策冲击状态和按周的独立重算不一致");
        }
        // 至少有一个命中周（1000+ 周里 p=0.04，命中若干次）
        let hit_weeks: Vec<u32> = hit
            .iter()
            .filter(|x| *x.1 && *x.0 >= cfg.policy_from_week)
            .map(|x| *x.0)
            .collect();
        assert!(!hit_weeks.is_empty(), "整个表里没有命中过政策冲击，测试失效");
        // 第一个命中周起的 policy_weeks 周内，每一天都受冲击
        let w = hit_weeks[0];
        let n0 = (0..TOTAL_DAYS).find(|&n| abs_week(n) == w).expect("命中周在表内");
        for dw in 0..cfg.policy_weeks {
            for dd in 0..7u32 {
                let n = n0 + dw * 7 + dd;
                if n < TOTAL_DAYS && abs_week(n) == w + dw {
                    assert!(
                        day(n, seed).events.contains(&"policy_shock"),
                        "命中周 {w} 起第 {dw} 周第 {dd} 天应有政策冲击"
                    );
                }
            }
        }
    }
}

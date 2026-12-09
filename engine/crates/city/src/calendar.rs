//! 江城日历：`day(n, map_seed) -> DayInfo` 只查表，不依赖任何日期库。
//!
//! - 日期序号 `n`：江城元年一月一日（2010-01-01）为 0，一天加 1。表里是
//!   2010–2026 共 [`TOTAL_DAYS`] 天；`n` 超过最后一天后从 2010-01-01 重新轮：
//!   `k = n % TOTAL_DAYS` 决定查表日期，`cycle = n / TOTAL_DAYS`。
//! - 江城纪年：`year_no = 1 + (表内年份 - 2010) + cycle * 17`。
//! - `map_seed` 目前未使用（天气和城市事件在下一步接入）。
//!
//! 第一次调用时把 `config/city.jsonc` 的 `calendar.years` 展开成每年一个
//! [`YearTable`]（`OnceLock`），`day()` 二分查年，再在年内查农历和假期。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config;

/// 表内总天数（2010–2026，17 年）。
pub const TOTAL_DAYS: u32 = 6209;
/// 表覆盖的年份起点（江城元年）。
pub const FIRST_YEAR: u32 = 2010;
/// 表覆盖的年数。
pub const YEARS: u32 = 17;

/// 农历。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Lunar {
    /// 农历月 1..=12。
    pub month: u8,
    /// 农历日 1..=30。
    pub day: u8,
    /// 是否闰月。
    pub leap: bool,
}

/// 一个法定假日（或调休上班日）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct HolidayInfo {
    /// key 见 `city.jsonc` 的 `holidays`。
    pub key: &'static str,
    /// 放假（false 表示这是该假期的调休上班日）。
    pub off: bool,
    /// 放假的第几天，从 1 起；调休上班日为 0。
    pub index: u8,
    /// 这次假期一共放几天。
    pub len: u8,
}

/// 季节（按公历月：3–5 春、6–8 夏、9–11 秋、12–2 冬）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, rename_all = "lowercase")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

/// 江城一天的城市事实。不含任何业务字段；天气、气温、城市事件在下一步接入。
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DayInfo {
    /// 日期序号。
    pub n: u32,
    /// 江城纪年。
    pub year_no: u32,
    /// 公历月 1..=12。
    pub month: u8,
    /// 公历日 1..=31。
    pub day: u8,
    /// 星期，0 = 周一 … 6 = 周日。
    pub weekday: u8,
    /// 农历。
    pub lunar: Lunar,
    /// 上不上班（含调休）。
    pub is_workday: bool,
    pub season: Season,
    pub holiday: Option<HolidayInfo>,
    /// 当天的非假期节点 key（除夕不放假的年份也在这里），按配置顺序。
    pub festivals: Vec<&'static str>,
    /// 当天气温区间（下一步由当月气候和天气抽出）。
    pub temp: (i32, i32),
    /// 天气 key（下一步接入）。
    pub weather: &'static str,
    /// 城市事件 key：match_night、policy_shock（下一步接入）。
    pub events: Vec<&'static str>,
}

/// 法定假日（或调休上班日）的一天。
struct LegalDay {
    yday: u16,
    key: &'static str,
    off: bool,
    index: u8,
    len: u8,
}

/// 一年的展开表。
struct YearTable {
    year: u32,
    /// 本年第 0 天（1 月 1 日）的全局序号（第一轮内）。
    first_n: u32,
    /// 本年天数。
    days: u16,
    /// 1 月 1 日的星期，0 = 周一。
    jan1_weekday: u8,
    /// 累计天数：`cum[m]` 是 1..=m 月的总天数，`cum[0] = 0`。
    cum: [u16; 13],
    /// 农历月起始：`(起始年内第几天（可为负，首月从上一年开始）, 农历月, 是否闰月)`，
    /// 按起始日升序。农历日 = yday − 起始 + 1。
    lunar_starts: Vec<(i32, u8, bool)>,
    /// 法定假日逐日表，按 yday 升序。
    legal_days: Vec<LegalDay>,
    /// 冬至的年内第几天。
    dongzhi_yday: u16,
}

static TABLE: OnceLock<Table> = OnceLock::new();

struct Table {
    years: Vec<YearTable>,
    /// festivals 配置的 key（装好后 leak 成 'static）。
    fest_keys: Vec<&'static str>,
}

fn table() -> &'static Table {
    TABLE.get_or_init(build)
}

/// 把配置展开成查表用的年表。只在进程内跑一次。
fn build() -> Table {
    let cfg = config::installed_cfg();
    let mut years = Vec::with_capacity(cfg.calendar.years.len());
    let mut first_n = 0u32;
    for y in &cfg.calendar.years {
        let days = u16::try_from(days_in_year(y.year)).expect("年天数合理");
        let mut cum = [0u16; 13];
        for m in 1..=12u8 {
            cum[usize::from(m)] = cum[usize::from(m) - 1] + u16::from(config::days_in_month(y.year, m));
        }
        debug_assert_eq!(cum[12], days);

        // 农历月起始。首月覆盖 1 月 1 日，它的起点可能在前一年：
        // 起点 yday = 1 − (lunar_first_day − 1)，其余 = 当月累计 + 日。
        let mut lunar_starts = Vec::with_capacity(y.lunar_months.len());
        for (i, &(m, d, lmonth, leap)) in y.lunar_months.iter().enumerate() {
            let start = if i == 0 {
                2 - i32::from(y.lunar_first_day)
            } else {
                i32::from(cum[usize::from(m) - 1] + u16::from(d))
            };
            lunar_starts.push((start, lmonth, leap));
        }

        // 法定假日逐日表（off 段带 index/len，work 段 index = 0）。
        let mut legal_days = Vec::new();
        for seg in &y.legal {
            let key: &'static str = leak_key(&seg.key);
            let len = u8::try_from(seg.off.len()).expect("单段放假日不超过 255 天");
            for (i, &(m, d)) in seg.off.iter().enumerate() {
                let yday = cum[usize::from(m) - 1] + u16::from(d);
                legal_days.push(LegalDay { yday, key, off: true, index: i as u8 + 1, len });
            }
            for &(m, d) in &seg.work {
                let yday = cum[usize::from(m) - 1] + u16::from(d);
                legal_days.push(LegalDay { yday, key, off: false, index: 0, len });
            }
        }
        legal_days.sort_by_key(|x| x.yday);

        let dongzhi_yday = cum[usize::from(y.dongzhi.0) - 1] + u16::from(y.dongzhi.1);

        years.push(YearTable {
            year: y.year,
            first_n,
            days,
            jan1_weekday: y.jan1_weekday,
            cum,
            lunar_starts,
            legal_days,
            dongzhi_yday,
        });
        first_n += u32::from(days);
    }
    debug_assert_eq!(first_n, TOTAL_DAYS, "表内总天数应为 {}", TOTAL_DAYS);
    let fest_keys = cfg.festivals.iter().map(|f| leak_key(&f.key)).collect();
    Table { years, fest_keys }
}

/// 配置 key 进程内只有一份、装好不再变，leak 成 'static 供 `DayInfo` 引用。
fn leak_key(k: &str) -> &'static str {
    Box::leak(k.to_string().into_boxed_str())
}

fn days_in_year(y: u32) -> u32 {
    if y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) {
        366
    } else {
        365
    }
}

/// 年内第几天的农历（yday 1 起）。
fn lunar_at(y: &YearTable, yday: u16) -> Lunar {
    let li = match y.lunar_starts.binary_search_by(|x| x.0.cmp(&(i32::from(yday)))) {
        Ok(i) => i,
        Err(i) => i - 1,
    };
    let (start, month, leap) = y.lunar_starts[li];
    Lunar { month, day: (i32::from(yday) - start + 1) as u8, leap }
}

/// `year_idx` 年 `yday` 的下一天的农历；跨年取下一年（表尾回绕到表首）的 1 月 1 日。
fn next_day_lunar(t: &Table, year_idx: usize, yday: u16) -> Lunar {
    let y = &t.years[year_idx];
    if yday < y.days {
        lunar_at(y, yday + 1)
    } else {
        let next = &t.years[(year_idx + 1) % t.years.len()];
        lunar_at(next, 1)
    }
}

/// 二分查年：`k`（轮内的天序号）所在的年下标。
fn year_index(t: &Table, k: u32) -> usize {
    match t.years.binary_search_by(|y| y.first_n.cmp(&k)) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

/// 日期序号 `n` 的一天：城市事实（日期、农历、假期、天气、城市事件），
/// 由 `(n, map_seed)` 完全决定，是纯函数。
pub fn day(n: u32, map_seed: u32) -> DayInfo {
    let t = table();
    let k = n % TOTAL_DAYS;
    let cycle = n / TOTAL_DAYS;
    let idx = year_index(t, k);
    let y = &t.years[idx];
    let yday = (k - y.first_n) as u16 + 1; // 1 起
    debug_assert!((1..=y.days).contains(&yday), "yday {} 超出 {} 年范围", yday, y.year);

    // 公历月日
    let month = (1..=12u8).find(|&m| y.cum[m as usize] >= yday).expect("yday 在年内");
    let mday = (yday - y.cum[(month - 1) as usize]) as u8;

    // 星期
    let weekday = ((u16::from(y.jan1_weekday) + yday - 1) % 7) as u8;

    let lunar = lunar_at(y, yday);

    // 法定假日
    let legal = y.legal_days.iter().find(|x| x.yday == yday);
    let holiday = legal.map(|x| HolidayInfo { key: x.key, off: x.off, index: x.index, len: x.len });
    let is_workday = match legal {
        Some(x) => !x.off,
        None => weekday < 5,
    };

    // 季节
    let season = match month {
        3..=5 => Season::Spring,
        6..=8 => Season::Summer,
        9..=11 => Season::Autumn,
        _ => Season::Winter,
    };

    let festivals = festivals_of(t, idx, yday, month, mday, &lunar);

    // 天气和城市事件（纯函数，由 map_seed + n 决定）
    let (weather, temp) = crate::weather::forecast(map_seed, n, month);
    let events = crate::weather::events_of(map_seed, n, holiday.is_some_and(|h| h.off));

    DayInfo {
        n,
        year_no: 1 + (y.year - FIRST_YEAR) + cycle * YEARS,
        month,
        day: mday,
        weekday,
        lunar,
        is_workday,
        season,
        holiday,
        festivals,
        temp,
        weather,
        events,
    }
}

/// 日期序号 `n` 的表内日期：`（年, 年内第几天（1 起）, 星期 0 = 周一, 公历月）`。
pub(crate) fn locate(n: u32) -> (u32, u16, u8, u8) {
    let t = table();
    let k = n % TOTAL_DAYS;
    let y = &t.years[year_index(t, k)];
    let yday = (k - y.first_n) as u16 + 1;
    let weekday = ((u16::from(y.jan1_weekday) + yday - 1) % 7) as u8;
    let month = (1..=12u8).find(|&m| y.cum[m as usize] >= yday).expect("yday 在年内");
    (y.year, yday, weekday, month)
}

/// 表内某年 1 月 1 日的星期（0 = 周一）。年份不在表内时返回 4（周五）。
pub(crate) fn jan1_weekday_of(year: u32) -> u8 {
    if year < FIRST_YEAR {
        return 4;
    }
    let t = table();
    t.years
        .get((year - FIRST_YEAR) as usize)
        .map(|y| y.jan1_weekday)
        .unwrap_or(4)
}

/// 公历月日 → 日期序号（把江城纪年折进表内的年份，`year_no` 对 17 取模）。
/// 日期不存在（月日超界）时返回 `None`。
pub fn ordinal(year_no: u32, month: u8, day: u8) -> Option<u32> {
    if year_no == 0 {
        return None;
    }
    let t = table();
    let idx = ((year_no - 1) % YEARS) as usize;
    let y = t.years.get(idx)?;
    if month == 0 || month > 12 {
        return None;
    }
    if day == 0 || u16::from(day) > u16::from(config::days_in_month(y.year, month)) {
        return None;
    }
    Some(y.first_n + u32::from(y.cum[(month - 1) as usize] + u16::from(day) - 1))
}

/// 当天的非假期节点 key，按配置顺序。
fn festivals_of(t: &Table, year_idx: usize, yday: u16, month: u8, mday: u8, lunar: &Lunar) -> Vec<&'static str> {
    let cfg = config::installed_cfg();
    let y = &cfg.calendar.years[year_idx];
    let tab = &t.years[year_idx];
    let mut out = Vec::new();
    for (i, f) in cfg.festivals.iter().enumerate() {
        if let Some(since) = f.since {
            if y.year < since {
                continue;
            }
        }
        let hit = match f.kind.as_str() {
            "lunar" => {
                let (m, d) = f.md.expect("validate 已保证 md 存在");
                lunar.month == m && lunar.day == d && !lunar.leap
            }
            "lunar_eve" => next_day_lunar(t, year_idx, yday) == Lunar { month: 1, day: 1, leap: false },
            "lunar_range" => {
                let (fm, fd) = f.from.expect("validate 已保证 from 存在");
                let (_, td) = f.to.expect("validate 已保证 to 存在");
                lunar.month == fm && !lunar.leap && (fd..=td).contains(&lunar.day)
            }
            "solar" => {
                let (m, d) = f.md.expect("validate 已保证 md 存在");
                month == m && mday == d
            }
            "dongzhi" => yday == tab.dongzhi_yday,
            _ => false,
        };
        if hit {
            out.push(t.fest_keys[i]);
        }
    }
    out
}

//! 生成 `config/city.jsonc` 的 `calendar.years`（2010–2026，每年一个对象）。
//!
//! 数据全部取自 tyme4rs 1.5.1：
//! - 法定假日/调休：`SolarDay::get_legal_holiday()`（国务院办公厅放假通知的转录，覆盖 2001–2027）
//! - 农历月起始：`SolarDay::get_lunar_day()`
//! - 冬至：`SolarTerm::from_name(.., "冬至").get_solar_day()`
//!
//! 运行：`cd tools/calendar && cargo run --release > /tmp/calendar-years.json`
//!
//! 输出格式（每年一项）：
//! - `jan1_weekday`：1 月 1 日的星期，0 = 周一 … 6 = 周日
//! - `lunar_first_day`：1 月 1 日是所在农历月的第几天（1 起）
//! - `lunar_months`：`[公历月, 公历日, 农历月, 是否闰月]`。首项固定 [1,1,..]（覆盖 1 月 1 日
//!   的那个农历月，它的实际起点可能在前一年 12 月，用 `lunar_first_day` 表达）；其余项是
//!   当年内新开始的农历月。
//! - `dongzhi`：冬至 `[公历月, 公历日]`
//! - `legal`：按 key 聚合。`off` 放假日、`work` 调休上班日，坐标是本年内的 `[月, 日]`。
//!   国庆中秋连放的窗口拆成 `guoqing`/`zhongqiu` 两段：农历八月十五那天归 `zhongqiu`，
//!   其余归 `guoqing`（tyme4rs 在 2012/2017/2023 只把八月十五标成「中秋节」，与此规则一致）。
//!   跨年的元旦（前一年 12 月的放假日/调休日）裁剪进各自年份。2015 年还有一段
//!   「抗战胜利日」（9/3–9/5），key 为 `kangzhan`。
//!
//! tyme4rs 1.5.1 的转录和官方通知有 4 天不一致（2026-12 人工核对，逐字对照通知原文 +
//! chinese-calendar 独立证实），按通知修正，见 `OVERRIDES` 和
//! `docs/knowledge/o2o/江城日历数据来源.md`。

use std::collections::BTreeMap;

use tyme4rs::tyme::solar::{SolarDay, SolarTerm};
use tyme4rs::tyme::Culture;

const FIRST_YEAR: isize = 2010;
const LAST_YEAR: isize = 2026;

/// tyme4rs 1.5.1 与国务院通知不一致的 4 天，以通知为准（`None` = 删掉 tyme 的条目）：
/// - 2013-04-07（日）、2013-10-12（六）：国办发明电〔2012〕33号要求调休上班，tyme 缺条目
///   （gov.cn 原文未被收录，见维基文库/人民网转载；chinese-calendar 独立证实）。
/// - 2012-05-02（三）、2012-10-08（一）：国办发明电〔2011〕45号只列 4/28、9/29 上班，
///   tyme 多标了这两天；它们本来就是普通工作日，删除后 `is_workday` 不变。
const OVERRIDES: &[(isize, usize, usize, Option<(bool, &'static str)>)] = &[
    (2013, 4, 7, Some((true, "清明节"))),
    (2013, 10, 12, Some((true, "国庆节"))),
    (2012, 5, 2, None),
    (2012, 10, 8, None),
];

/// tyme4rs `LegalHoliday::get_name()` → 配置 key。
fn key_of_name(name: &str) -> Option<&'static str> {
    match name {
        "元旦" => Some("yuandan"),
        "春节" => Some("chunjie"),
        "清明节" => Some("qingming"),
        "劳动节" => Some("laodong"),
        "端午节" => Some("duanwu"),
        "中秋节" => Some("zhongqiu"),
        "国庆节" => Some("guoqing"),
        // 连放窗口：放假日按八月十五拆（见模块注释），调休上班日归 guoqing
        "国庆中秋" => None,
        "抗战胜利日" => Some("kangzhan"),
        other => panic!("未知的法定假日名称：{other}"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Day {
    year: isize,
    month: usize,
    day: usize,
}

impl Day {
    fn solar(&self) -> SolarDay {
        SolarDay::from_ymd(self.year, self.month, self.day)
    }

    /// 绝对序数（自 2000-01-01 起的天数），只用于差值
    fn ord(&self) -> i64 {
        let mut n = 0i64;
        for y in 2000..self.year {
            n += if leap(y) { 366 } else { 365 };
        }
        let cum: [usize; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let leap_fix = if leap(self.year) && self.month > 2 { 1 } else { 0 };
        n + (cum[self.month - 1] + leap_fix + self.day - 1) as i64
    }

    /// 0 = 周一 … 6 = 周日
    fn weekday(&self) -> usize {
        (self.solar().get_week().get_index() + 6) % 7
    }

    /// 农历 (月, 日, 是否闰月)
    fn lunar(&self) -> (usize, usize, bool) {
        let l = self.solar().get_lunar_day();
        let m = l.get_lunar_month();
        (m.get_month(), l.get_day(), m.is_leap())
    }

    fn md(&self) -> [usize; 2] {
        [self.month, self.day]
    }
}

fn leap(y: isize) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: isize, m: usize) -> usize {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap(y) {
                29
            } else {
                28
            }
        }
        _ => unreachable!(),
    }
}

fn main() {
    // 每一天的法定假日信息：(是否上班, tyme 名称)。前后各多取一年，跨年元旦段不丢。
    let mut legal_of: BTreeMap<Day, (bool, String)> = BTreeMap::new();
    for y in (FIRST_YEAR - 1)..=(LAST_YEAR + 1) {
        for m in 1..=12 {
            for d in 1..=days_in_month(y, m) {
                let day = Day { year: y, month: m, day: d };
                if let Some(h) = day.solar().get_legal_holiday() {
                    legal_of.insert(day, (h.is_work(), h.get_name()));
                }
            }
        }
    }

    // 人工核对发现的修正（见 OVERRIDES 注释）
    for &(y, m, d, v) in OVERRIDES {
        let day = Day { year: y, month: m, day: d };
        match v {
            Some((is_work, name)) => {
                legal_of.insert(day, (is_work, name.to_string()));
            }
            None => {
                assert!(legal_of.remove(&day).is_some(), "override 目标 {day:?} 没有 tyme 条目");
            }
        }
    }

    let mut years = Vec::new();
    for y in FIRST_YEAR..=LAST_YEAR {
        years.push(gen_year(y, &legal_of));
    }

    // 全局自检：2010–2026 总天数 6209
    let total: i64 = (FIRST_YEAR..=LAST_YEAR)
        .map(|y| (1..=12).map(|m| days_in_month(y, m) as i64).sum::<i64>())
        .sum();
    assert_eq!(total, 6209, "2010–2026 总天数应为 6209");

    let out = serde_json::to_string_pretty(&serde_json::Value::Array(years)).unwrap();
    println!("{out}");
}

fn gen_year(y: isize, legal_of: &BTreeMap<Day, (bool, String)>) -> serde_json::Value {
    let jan1 = Day { year: y, month: 1, day: 1 };

    // --- 星期 ---
    let jan1_weekday = jan1.weekday();

    // --- 农历 ---
    let (lm, _, leap0) = jan1.lunar();
    let lunar_first_day = jan1.solar().get_lunar_day().get_day();
    let mut lunar_months = vec![vec![
        serde_json::json!(1),
        serde_json::json!(1),
        serde_json::json!(lm),
        serde_json::json!(leap0),
    ]];
    for m in 1..=12 {
        for d in 1..=days_in_month(y, m) {
            if m == 1 && d == 1 {
                continue; // 首项已固定为 [1,1,..]
            }
            let day = Day { year: y, month: m, day: d };
            let (lmonth, lday, lleap) = day.lunar();
            if lday == 1 {
                lunar_months.push(vec![
                    serde_json::json!(m),
                    serde_json::json!(d),
                    serde_json::json!(lmonth),
                    serde_json::json!(lleap),
                ]);
            }
        }
    }

    // 自检：农历月号从首项起逐项 +1（12 之后回到 1），日期严格递增。
    // 条目数 = 首项 + 当年内新开始的农历月：12..=14（14 = 2011 年，首项冬月起于前一年 12 月初）。
    assert!((12..=14).contains(&lunar_months.len()), "{y} 农历月数量不对：{}", lunar_months.len());
    for w in lunar_months.windows(2) {
        let (am_no, bm_no, bleap) = (w[0][2].as_u64().unwrap(), w[1][2].as_u64().unwrap(), w[1][3].as_bool().unwrap());
        // 闰月重复同一个月号（四月 → 闰四月），其余逐项 +1（12 之后回到 1）
        let expect = if bleap && bm_no == am_no {
            bm_no
        } else if am_no == 12 {
            1
        } else {
            am_no + 1
        };
        assert_eq!(bm_no, expect, "{y} 农历月号不连续");
        let (am, ad) = (w[0][0].as_u64().unwrap(), w[0][1].as_u64().unwrap());
        let (bm, bd) = (w[1][0].as_u64().unwrap(), w[1][1].as_u64().unwrap());
        assert!(
            (bm > am) || (bm == am && bd > ad),
            "{y} 农历月起始日期不递增：{am}-{ad} → {bm}-{bd}"
        );
    }

    // --- 冬至 ---
    let mut dongzhi = None;
    for yy in [y, y + 1] {
        let s = SolarTerm::from_name(yy, "冬至").get_solar_day();
        if s.get_year() == y {
            assert_eq!(s.get_month(), 12, "{y} 冬至应在 12 月");
            dongzhi = Some(serde_json::json!([s.get_month() as usize, s.get_day()]));
        }
    }
    let dongzhi = dongzhi.expect("冬至必须落在当年 12 月");

    // --- 法定假日（按 key 聚合，跨年段按年裁剪）---
    let mut year_days: Vec<Day> = legal_of.keys().filter(|d| d.year == y).copied().collect();
    year_days.sort();

    // 放假日窗口：日期连续的放假日归一个窗口
    let mut windows: Vec<Vec<Day>> = vec![];
    for d in year_days.iter().filter(|d| !legal_of[*d].0) {
        match windows.last_mut() {
            Some(w) if d.ord() - w.last().unwrap().ord() == 1 => w.push(*d),
            _ => windows.push(vec![*d]),
        }
    }

    // 窗口 → 段：每个窗口生成独立的 legal 条目（同 key 一年有多个窗口时各自成条目，
    // 比如本年元旦 + 下一年元旦溢出到 12 月的放假日）。
    // 同一窗口里 guoqing/zhongqiu 并存时：八月十五那天归 zhongqiu，其余归 guoqing。
    struct Seg {
        key: &'static str,
        off: Vec<Day>,
        work: Vec<Day>,
    }
    let mut segs: Vec<Seg> = vec![];
    for w in &windows {
        let mut parts: BTreeMap<&'static str, Vec<Day>> = BTreeMap::new();
        for d in w {
            let (_, name) = &legal_of[d];
            let key = match name.as_str() {
                "国庆中秋" => {
                    let (lmonth, lday, lleap) = d.lunar();
                    if lmonth == 8 && lday == 15 && !lleap {
                        "zhongqiu"
                    } else {
                        "guoqing"
                    }
                }
                n => key_of_name(n).expect("未知的放假日名称"),
            };
            parts.entry(key).or_default().push(*d);
        }
        for (key, mut days) in parts {
            days.sort();
            segs.push(Seg { key, off: days, work: vec![] });
        }
    }
    segs.sort_by_key(|s| s.off[0].ord());

    // 调休上班日：归到同 key、日期最近的段
    for d in year_days.iter().filter(|d| legal_of[*d].0) {
        let (_, name) = &legal_of[d];
        let key = match name.as_str() {
            "国庆中秋" => "guoqing",
            n => key_of_name(n).expect("未知的调休上班日名称"),
        };
        let seg = segs
            .iter_mut()
            .filter(|s| s.key == key)
            .min_by_key(|s| s.off.iter().map(|o| (o.ord() - d.ord()).abs()).min().unwrap())
            .unwrap_or_else(|| panic!("{y} {key} 调休上班日 {d:?} 找不到对应的放假日段"));
        if d.weekday() < 5 {
            eprintln!("# 警告：{y} {key} 调休上班日 {:?} 落在周一至周五", d.md());
        }
        seg.work.push(*d);
    }

    let mut legal = Vec::new();
    for s in &segs {
        legal.push(serde_json::json!({
            "key": s.key,
            "off": s.off.iter().map(|d| d.md()).collect::<Vec<_>>(),
            "work": s.work.iter().map(|d| d.md()).collect::<Vec<_>>(),
        }));
    }

    // 自检：春节段含正月初一；中秋段含八月十五；同一天只在一个段里
    let mut seen = std::collections::BTreeSet::new();
    for s in &segs {
        for d in &s.off {
            assert!(seen.insert(*d), "{y} 同一天出现在两个段里：{d:?}");
        }
        match s.key {
            "chunjie" => assert!(
                s.off.iter().any(|d| { let (m, dd, lp) = d.lunar(); m == 1 && dd == 1 && !lp }),
                "{y} 春节段应包含正月初一"
            ),
            "zhongqiu" => assert!(
                s.off.iter().any(|d| { let (m, dd, lp) = d.lunar(); m == 8 && dd == 15 && !lp }),
                "{y} 中秋段应包含八月十五"
            ),
            _ => {}
        }
    }

    // stderr 摘要（供人工核对，stdout 只留 JSON）
    for seg in &legal {
        let key = seg["key"].as_str().unwrap();
        let off = seg["off"].as_array().unwrap();
        let work = seg["work"].as_array().unwrap();
        let fmt_md = |list: &Vec<serde_json::Value>| {
            list.iter()
                .map(|md| format!("{:02}-{:02}", md[0].as_u64().unwrap(), md[1].as_u64().unwrap()))
                .collect::<Vec<_>>()
                .join(",")
        };
        eprintln!("# {y} {key}: off({}) [{}] work({}) [{}]", off.len(), fmt_md(off), work.len(), fmt_md(work));
    }

    serde_json::json!({
        "year": y,
        "jan1_weekday": jan1_weekday,
        "lunar_first_day": lunar_first_day,
        "lunar_months": lunar_months,
        "dongzhi": dongzhi,
        "legal": legal,
    })
}

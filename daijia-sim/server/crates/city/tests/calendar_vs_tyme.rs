//! 逐日对照：2010–2026 共 6209 天，星期、农历（含闰月）、放假/上班全部和
//! tyme4rs 1.5.1 一致——除 4 天按国务院通知修正（见
//! `docs/knowledge/o2o/江城日历数据来源.md`）。
//! 另断言：除夕/元宵/七夕/重阳/小年/冬至逐年正确；`since` 之前的年份不出电商
//! 节点；`day(6209)` 的月日等于 `day(0)` 且 year_no 为 18；`ordinal(2,5,2) ==
//! Some(486)`；每个 `HolidayInfo` 的 index 从 1 连续到 len。

use tyme4rs::tyme::solar::{SolarDay, SolarTerm};

/// tyme4rs 1.5.1 与官方通知不一致的 4 天：`(年, 月, 日, 通知的 is_workday, 通知的 holiday)`。
/// 依据（通知文号 + 链接）见知识文档；这 4 天按通知断言，不和 tyme 比。
/// 通知真值里的 holiday：`(key, off)`。
type NoticeHoliday = Option<(&'static str, bool)>;
/// tyme4rs 1.5.1 与官方通知不一致的 4 天：`(年, 月, 日, 通知的 is_workday, 通知的 holiday)`。
/// 依据（通知文号 + 链接）见知识文档；这 4 天按通知断言，不和 tyme 比。
const NOTICE_OVERRIDES: &[(isize, u32, u32, bool, NoticeHoliday)] = &[
    (2013, 4, 7, true, Some(("qingming", false))), // 清明调休上班，tyme 缺条目
    (2013, 10, 12, true, Some(("guoqing", false))), // 国庆调休上班，tyme 缺条目
    (2012, 5, 2, true, None), // 普通工作日，tyme 多标劳动节
    (2012, 10, 8, true, None), // 普通工作日，tyme 多标国庆
];

fn days_in_month(y: isize, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => unreachable!(),
    }
}

#[test]
fn every_day_2010_2026_matches_tyme() {
    let mut n = 0u32;
    for y in 2010..=2026isize {
        for m in 1..=12u32 {
            for d in 1..=days_in_month(y, m) {
                let info = city::calendar::day(n, 1);
                let s = SolarDay::from_ymd(y, m as usize, d as usize);
                assert_eq!(info.n, n, "n={n}");
                assert_eq!((info.month as u32, info.day as u32), (m, d), "n={n}");
                assert_eq!(info.weekday as u32, (s.get_week().get_index() as u32 + 6) % 7, "{y}-{m}-{d} 星期");
                let l = s.get_lunar_day();
                let lm = l.get_lunar_month();
                assert_eq!(
                    (info.lunar.month as u32, info.lunar.day as u32, info.lunar.leap),
                    (lm.get_month() as u32, l.get_day() as u32, lm.is_leap()),
                    "{y}-{m}-{d} 农历"
                );

                let ovd = NOTICE_OVERRIDES.iter().find(|x| x.0 == y && x.1 == m && x.2 == d);
                match ovd {
                    Some((_, _, _, want_work, want_holiday)) => {
                        // 通知真值（tyme4rs 错，见知识文档）
                        assert_eq!(info.is_workday, *want_work, "{y}-{m}-{d} 上班（通知真值）");
                        let want = want_holiday.map(|(k, off)| (k, off));
                        let got = info.holiday.as_ref().map(|h| (h.key, h.off));
                        assert_eq!(got, want, "{y}-{m}-{d} 假期（通知真值）");
                    }
                    None => {
                        let legal = s.get_legal_holiday();
                        let expect_work = match &legal {
                            Some(h) => h.is_work(),
                            None => (info.weekday as u32) < 5,
                        };
                        assert_eq!(info.is_workday, expect_work, "{y}-{m}-{d} 上班");
                        assert_eq!(
                            info.holiday.as_ref().map(|h| h.off),
                            legal.as_ref().map(|h| !h.is_work()),
                            "{y}-{m}-{d} 假期"
                        );
                    }
                }
                n += 1;
            }
        }
    }
    assert_eq!(n, 6209);
}

/// 每个放假日（HolidayInfo.off）的 index 从 1 连续到 len，调休上班日 index = 0。
#[test]
fn holiday_index_len_matches_segments() {
    for year_no in 1..=17u32 {
        for m in 1..=12u8 {
            for d in 1..=days_in_month(2009 + year_no as isize, m as u32) as u8 {
                let info = city::calendar::day(city::calendar::ordinal(year_no, m, d).unwrap(), 1);
                if let Some(h) = &info.holiday {
                    assert!(
                        !h.off || (h.index >= 1 && h.index <= h.len),
                        "{year_no}-{m}-{d} index {} 超出 1..={}",
                        h.index, h.len
                    );
                    assert!(h.off || h.index == 0, "{year_no}-{m}-{d} 调休上班日 index 应为 0");
                }
            }
        }
    }
}

/// 每个春节段前的腊月末日在 festivals 里有 chuxi，且农历是腊月最后一天。
#[test]
fn chuxi_is_lunar_eve_every_year() {
    for n in 0..6209u32 {
        let info = city::calendar::day(n, 1);
        let next = city::calendar::day(n + 1, 1);
        let is_eve = next.lunar.month == 1 && next.lunar.day == 1 && !next.lunar.leap;
        if is_eve {
            assert!(
                info.festivals.contains(&"chuxi"),
                "n={n}（{}-{}-{}）是正月初一前一天，festivals 里没有 chuxi：{:?}",
                info.year_no, info.month, info.day, info.festivals
            );
        }
    }
    // 17 年里每年都有一次除夕。
    let mut per_year = [0usize; 17];
    for n in 0..6209u32 {
        let info = city::calendar::day(n, 1);
        let next = city::calendar::day(n + 1, 1);
        if next.lunar.month == 1 && next.lunar.day == 1 && !next.lunar.leap {
            per_year[(info.year_no - 1) as usize] += 1;
        }
    }
    for (i, c) in per_year.iter().enumerate() {
        assert_eq!(*c, 1, "江城{}年应有且只有一次除夕", i + 1);
    }
}

/// 元宵、七夕、重阳、小年逐年落在配置的农历日上；每年各一次。
#[test]
fn lunar_festivals_every_year() {
    for n in 0..6209u32 {
        let info = city::calendar::day(n, 1);
        let (m, d, leap) = (info.lunar.month, info.lunar.day, info.lunar.leap);
        if !leap && d == 15 && m == 1 {
            assert!(info.festivals.contains(&"yuanxiao"), "n={n} 正月十五应有 yuanxiao：{:?}", info.festivals);
        }
        if !leap && d == 7 && m == 7 {
            assert!(info.festivals.contains(&"qixi"), "n={n} 七月初七应有 qixi：{:?}", info.festivals);
        }
        if !leap && d == 9 && m == 9 {
            assert!(info.festivals.contains(&"chongyang"), "n={n} 九月初九应有 chongyang：{:?}", info.festivals);
        }
        if !leap && d == 23 && m == 12 {
            assert!(info.festivals.contains(&"xiaonian"), "n={n} 腊月廿三应有 xiaonian：{:?}", info.festivals);
        }
    }
    for year_no in 1..=17u32 {
        for key in ["yuanxiao", "qixi", "chongyang", "xiaonian"] {
            let count = (0..6209u32)
                .filter(|&n| {
                    let i = city::calendar::day(n, 1);
                    i.year_no == year_no && i.festivals.contains(&key)
                })
                .count();
            assert_eq!(count, 1, "江城{year_no}年 `{key}` 应有且只有一次");
        }
    }
}

/// 冬至逐年和 tyme4rs 节气一致，当天 festivals 有 dongzhi。
#[test]
fn dongzhi_matches_tyme_every_year() {
    for y in 2010..=2026isize {
        // 节气的年份约定：from_name(yy, "冬至") 的年份取 yy 或 yy+1（见生成工具）。
        let s = (y..=y + 1)
            .map(|yy| SolarTerm::from_name(yy, "冬至").get_solar_day())
            .find(|d| d.get_year() == y)
            .expect("冬至应落在当年");
        let n = city::calendar::ordinal((y - 2009) as u32, s.get_month() as u8, s.get_day() as u8).expect("冬至在表内");
        let info = city::calendar::day(n, 1);
        assert!(
            info.festivals.contains(&"dongzhi"),
            "{y} 冬至（{}-{}-{}）festivals 里没有 dongzhi：{:?}",
            info.month, info.day, info.weekday, info.festivals
        );
    }
}

/// 电商节点 `since` 之前的年份不出现；起之后的年份出现。
#[test]
fn ecommerce_festivals_respect_since() {
    for y in 2010..=2026 {
        let n618 = city::calendar::ordinal(y - 2009, 6, 18).unwrap();
        let got618 = city::calendar::day(n618, 1).festivals.contains(&"s618");
        assert_eq!(got618, y >= 2013, "{y}-06-18 s618 出现状态错误");
        let n1111 = city::calendar::ordinal(y - 2009, 11, 11).unwrap();
        assert!(city::calendar::day(n1111, 1).festivals.contains(&"shuang11"), "{y}-11-11 应有 shuang11");
        let n1212 = city::calendar::ordinal(y - 2009, 12, 12).unwrap();
        let got1212 = city::calendar::day(n1212, 1).festivals.contains(&"shuang12");
        assert_eq!(got1212, y >= 2012, "{y}-12-12 shuang12 出现状态错误");
        // 年货节（2016 起）：扫全年，腊月初八到廿三里出现。
        let count = (0..6209u32)
            .filter(|&n| {
                let i = city::calendar::day(n, 1);
                i.year_no as i32 == y as i32 - 2009 && i.festivals.contains(&"nianhuo")
            })
            .count();
        assert_eq!(count > 0, y >= 2016, "{y} 年 nianhuo 出现状态错误（{count} 次）");
    }
}

/// `day(6209)` 的月日等于 `day(0)`，year_no 为 18（第一轮结束、第二轮开始）。
#[test]
fn wrap_around_day_6209() {
    let a = city::calendar::day(0, 7);
    let b = city::calendar::day(6209, 7);
    assert_eq!((b.month, b.day), (a.month, a.day));
    assert_eq!(b.year_no, 18);
    assert_eq!(a.year_no, 1);
    // 星期按表读：n=6208 是 2026-12-31（周四），n=6209 回绕成 2010-01-01（周五），
    // 恰好衔接，但代码只查表、不依赖这一点。
    assert_eq!(city::calendar::day(6208, 7).weekday, 3);
    assert_eq!(a.weekday, 4);
    assert_eq!(b.weekday, a.weekday);
    // 第二轮第一天的事实和第一轮第一天一致（天气未接入，map_seed 无关）。
    let b2 = city::calendar::day(6209 + 365, 7);
    let a2 = city::calendar::day(365, 7);
    assert_eq!((b2.month, b2.day, b2.lunar, b2.holiday), (a2.month, a2.day, a2.lunar, a2.holiday));
}

/// `ordinal(2, 5, 2) == Some(486)`（江城二年五月二日 = 2011-05-02）。
#[test]
fn ordinal_start_day() {
    assert_eq!(city::calendar::ordinal(2, 5, 2), Some(486));
    // 反向一致：day(486) 的月日就是 5 月 2 日。
    let info = city::calendar::day(486, 1);
    assert_eq!((info.year_no, info.month, info.day), (2, 5, 2));
    // 非法日期返回 None。
    assert_eq!(city::calendar::ordinal(1, 2, 30), None);
    assert_eq!(city::calendar::ordinal(1, 13, 1), None);
    assert_eq!(city::calendar::ordinal(0, 1, 1), None);
}

/// 抽查几个关键日期的事实（含 4 天修正和 2015 抗战段）。
#[test]
fn spot_check_known_days() {
    // 2014-01-31 = 正月初一，春节第 1 天，除夕是前一天。
    let n = city::calendar::ordinal(5, 1, 31).unwrap();
    let info = city::calendar::day(n, 1);
    assert_eq!((info.lunar.month, info.lunar.day), (1, 1));
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("chunjie", true, 1, 7)));
    assert!(!info.festivals.contains(&"chuxi"), "正月初一不该是除夕");

    // 2013-04-07 清明调休上班（tyme 缺条目，按通知）。
    let n = city::calendar::ordinal(4, 4, 7).unwrap();
    let info = city::calendar::day(n, 1);
    assert!(info.is_workday);
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("qingming", false, 0, 3)));

    // 2012-05-02 是普通工作日，没有节日标注。
    let n = city::calendar::ordinal(3, 5, 2).unwrap();
    let info = city::calendar::day(n, 1);
    assert!(info.is_workday);
    assert_eq!(info.holiday, None);

    // 2015-09-03 抗战胜利日放假（kangzhan 段），9/6 调休上班。
    let n = city::calendar::ordinal(6, 9, 3).unwrap();
    let info = city::calendar::day(n, 1);
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("kangzhan", true, 1, 3)));
    let n = city::calendar::ordinal(6, 9, 6).unwrap();
    let info = city::calendar::day(n, 1);
    assert!(info.is_workday);
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("kangzhan", false, 0, 3)));

    // 2020-01-31 疫情延长春节假期，仍放假且是春节第 8 天。
    let n = city::calendar::ordinal(11, 1, 31).unwrap();
    let info = city::calendar::day(n, 1);
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("chunjie", true, 8, 10)));

    // 2026-02-17 正月初一，春节 9 天段（2/15–23）。
    let n = city::calendar::ordinal(17, 2, 17).unwrap();
    let info = city::calendar::day(n, 1);
    assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("chunjie", true, 3, 9)));
}

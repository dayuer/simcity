//! 代驾的日历：把江城的城市事实（`city::calendar::DayInfo`，由 `config/city.jsonc`
//! 和地图种子决定）和代驾对它的反应（`config` 里 `calendar` 组的倍率、提示、爆单）
//! 合在一起（计划 D6–D8）。
//!
//! - 日期：一律读存档字段 `st.date`（城市日期序号；每晚收工 +1，跳年时直接跳到
//!   下一章开局日，历史线 D1）。`day` 只是「打了几晚」的单调计数，不再换算日期。
//! - 天气和城市事件不再用夜晚种子抽：同一天对所有剧本、所有局是同一套事实（D5）。
//! - 需求星期：上班日取自己的星期，调休上班的周末取 `shifted_workday_dow`，
//!   放假日按 `holiday_dow` / `holiday_last_dow`（D8）。
//! - 反应合并（D7）：节点的 key 在前（名字更具体）、法定假日在后；
//!   `dem` 相乘、`zone` 逐项相乘、`bursts` 顺次拼接，名字和提示取第一个配了的；
//!   季节、天气、腊月上班日、赛事夜、政策冲击在同一处叠乘。

use std::collections::BTreeMap;

use city::calendar::{DayInfo, Season};

use crate::config::{cfg, BurstCfg, ReactOn};

/// 存档当前的城市事实（日期、星期、农历、假期、天气、城市事件）。
pub fn day_info(st: &crate::types::State) -> DayInfo {
    city::calendar::day(st.date, st.map_seed)
}

/// 季节的 key（和 city.jsonc seasons、序列化值一致）。
pub fn season_key(s: Season) -> &'static str {
    match s {
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Autumn => "autumn",
        Season::Winter => "winter",
    }
}

/// 需求星期（D8）：0 = 周一 … 6 = 周日。
pub fn demand_dow(info: &DayInfo) -> usize {
    let c = &cfg().calendar;
    let wd = usize::from(info.weekday);
    match wd {
        5 | 6 => {
            if info.is_workday {
                // 调休上班的周六、周日按工作日里的中段取
                usize::from(c.shifted_workday_dow)
            } else {
                wd
            }
        }
        _ => {
            if info.is_workday {
                wd
            } else {
                // 周一到周五的法定假日放假日：假期最后一天按周日取（返程晚、收得早），
                // 其余放假日按周六取
                let last = info.holiday.is_some_and(|h| h.off && h.index == h.len);
                usize::from(if last { c.holiday_last_dow } else { c.holiday_dow })
            }
        }
    }
}

/// 代驾对一天的反应：显示名、提示、总单量倍率、商圈倍率、爆单、要不要按节日曲线。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct React {
    /// 当天的日子名（节点名或法定假日名，配置里的 `n` 覆盖）。
    pub name: Option<String>,
    /// 一句话提示（节日提示优先，天气提示兜底）。
    pub tip: Option<String>,
    /// 总单量倍率（天气和节日的 `dem` 相乘后的结果）。
    pub dem: f64,
    /// 只有节日部分的倍率（不含天气；节日卡显示用）。
    pub hol_dem: f64,
    /// 各商圈的单量倍率（季节、天气、节日、腊月上班日、赛事夜、政策冲击逐项相乘）。
    pub zone: BTreeMap<String, f64>,
    /// 当晚的固定爆单（节日的和赛事夜的按顺序拼在一起）。
    pub bursts: Vec<BurstCfg>,
    /// 当天有配置了的节日 key 在生效（放假日或节点）——需求曲线按节日形状取。
    pub is_hol: bool,
}

/// 把一层商圈倍率乘进合并结果。
fn merge_zone(zone: &mut BTreeMap<String, f64>, add: &BTreeMap<String, f64>) {
    for (k, v) in add {
        *zone.entry(k.clone()).or_insert(1.0) *= v;
    }
}

fn merge_zone_one(zone: &mut BTreeMap<String, f64>, k: &str, v: f64) {
    *zone.entry(k.to_string()).or_insert(1.0) *= v;
}

/// `on` 的判定：只对多天法定假日的放假日有意义（节点的 `holiday` 为空时只有 all 生效）。
fn reacts_on(on: ReactOn, hol: Option<city::calendar::HolidayInfo>) -> bool {
    match on {
        ReactOn::All => true,
        ReactOn::First => hol.is_some_and(|h| h.off && h.index == 1),
        ReactOn::Last => hol.is_some_and(|h| h.off && h.index == h.len),
        ReactOn::Mid => hol.is_some_and(|h| h.off && h.index > 1 && h.index < h.len),
    }
}

/// 合成第 `info` 天的代驾反应（D7）：季节、天气、法定假日、节点、腊月上班日、
/// 赛事夜、政策冲击全部在这里叠乘。
pub fn react(info: &DayInfo) -> React {
    let c = &cfg();
    let cal = &c.calendar;
    let city = city::config::cfg();
    let mut r = React { dem: 1.0, hol_dem: 1.0, ..Default::default() };

    // 季节（商圈倍率）
    if let Some(s) = cal.season_react.get(season_key(info.season)) {
        merge_zone(&mut r.zone, &s.zone);
    }
    // 天气（总单量倍率、商圈倍率；提示只做兜底）
    if let Some(w) = cal.weather_react.get(info.weather) {
        r.dem *= w.dem;
        merge_zone(&mut r.zone, &w.zone);
        if !w.tip.is_empty() {
            r.tip = Some(w.tip.clone());
        }
    }

    // 当天的日子 key：节点在前（名字更具体），法定假日的放假日在后
    let mut day_keys: Vec<&'static str> = info.festivals.clone();
    if let Some(h) = info.holiday.filter(|h| h.off) {
        day_keys.push(h.key);
    }
    for k in &day_keys {
        if r.name.is_none() {
            // 显示名：节点用 festivals 的名字，法定假日用 holidays 的名字
            r.name = city
                .holidays
                .get(*k)
                .cloned()
                .or_else(|| city.festivals.iter().find(|f| f.key == *k).map(|f| f.n.clone()));
        }
        let Some(e) = cal.holiday_react.get(*k) else { continue };
        // 节日曲线（is_hol）只看 key 配了没有：国庆第 3 天没有第一天的加成，
        // 但它仍是假期，需求曲线还是节日形状。数值加成才按 on 过滤。
        r.is_hol = true;
        if !reacts_on(e.on, info.holiday) {
            continue;
        }
        if let Some(n) = &e.n {
            r.name = Some(n.clone());
        }
        if let Some(tip) = &e.tip {
            r.tip = Some(tip.clone());
        }
        r.dem *= e.dem;
        r.hol_dem *= e.dem;
        merge_zone(&mut r.zone, &e.zone);
        r.bursts.extend(e.bursts.iter().cloned());
    }

    // 农历腊月的上班日：商务区年宴集中（原冬季工作日加成并入）
    if info.lunar.month == 12 && info.is_workday {
        merge_zone_one(&mut r.zone, "cbd", cal.layue_workday_cbd_mult);
    }
    // 城市事件：赛事夜（酒吧街加成 + 爆单）、政策冲击（商务区下降）
    if info.events.contains(&"match_night") {
        merge_zone_one(&mut r.zone, "night", cal.match_night_zone_mult);
        r.bursts.extend(cal.match_react.bursts.iter().cloned());
    }
    if info.events.contains(&"policy_shock") {
        merge_zone_one(&mut r.zone, "cbd", cal.policy_cbd_mult);
    }
    r
}

/// 某个商圈的合并倍率（没配的商圈按 1）。
pub fn zone_mult(r: &React, z: city::Zone) -> f64 {
    r.zone.get(z.as_str()).copied().unwrap_or(1.0)
}

const CN_DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

/// 汉字数字（1..=9999，日常日期够用）。
fn cn_num(v: u32) -> String {
    let d = |x: u32| CN_DIGITS[x as usize];
    if v >= 100 {
        let r = v % 100;
        let mut out = d(v / 100).to_string();
        out.push('百');
        if r > 0 {
            if r < 10 {
                out.push('零');
                out.push_str(d(r));
            } else {
                out.push_str(&cn_num(r));
            }
        }
        out
    } else if v >= 10 {
        let mut out = String::new();
        if v / 10 > 1 {
            out.push_str(d(v / 10));
        }
        out.push('十');
        if !v.is_multiple_of(10) {
            out.push_str(d(v % 10));
        }
        out
    } else {
        d(v).to_string()
    }
}

/// 玩家可见的日期（D1）：「江城二年 五月二日（三月三十）周一」——公历月日，括号里是农历。
pub fn format_date(info: &DayInfo) -> String {
    // 农历的初几：1–10 日带「初」字（初三、初十），十一以上不加
    let lday = u32::from(info.lunar.day);
    let lday_cn = if lday <= 10 { format!("初{}", cn_num(lday)) } else { cn_num(lday) };
    let lunar = if info.lunar.leap {
        format!("闰{}月{}", cn_num(u32::from(info.lunar.month)), lday_cn)
    } else {
        format!("{}月{}", cn_num(u32::from(info.lunar.month)), lday_cn)
    };
    format!(
        "江城{}年 {}月{}日（{}）{}",
        cn_num(info.year_no),
        cn_num(u32::from(info.month)),
        cn_num(u32::from(info.day)),
        lunar,
        crate::rules::constants::DOW[usize::from(info.weekday)],
    )
}


/// 存档当前晚的日历信息和代驾反应（给客户端；预报 = 问 `st.date + 1`，见 json.rs 的兼容层）。
/// `info` 是城市事实（DayInfo，camelCase），其余是代驾的反应（D9）。
pub fn day_info_value(st: &crate::types::State) -> serde_json::Value {
    let info = day_info(st);
    let react = react(&info);
    // 当天的时代头条（era，任务 17）：头条栏按日期显示，没有的日子不占位
    let headlines: Vec<String> = crate::config::cfg()
        .headlines
        .iter()
        .filter(|h| st.date == city::calendar::ordinal(h.date.y, h.date.m, h.date.d).unwrap_or(u32::MAX))
        .map(|h| h.era.clone())
        .collect();
    serde_json::json!({
        "info": info,
        "date": format_date(&info),
        "name": react.name,
        "tip": react.tip,
        "dem": react.dem,
        "holDem": react.hol_dem,
        "zone": react.zone,
        "isHol": react.is_hol,
        "demandDow": demand_dow(&info),
        "headlines": headlines,
    })
}

/// 从明天（`st.date + 1`）起往后最多扫 60 天，返回最近 `n` 个有 holiday_react 的日子
/// （「下一个节日」的经营页预告用）。
pub fn next_holidays_value(st: &crate::types::State, n: u32) -> serde_json::Value {
    let mut out = Vec::new();
    for off in 1..=60u32 {
        let mut probe = st.clone();
        probe.date += off;
        let info = day_info(&probe);
        let react = react(&info);
        if react.is_hol {
            out.push(serde_json::json!({
                // day 是客户端文案用的「第几晚」：跳年落地前 day 和 date 同步 +1，直接加偏移
                "day": st.day + off,
                "date": format_date(&info),
                "name": react.name,
                "tip": react.tip,
            }));
            if out.len() >= n as usize {
                break;
            }
        }
    }
    serde_json::Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::new_state;

    fn st_with_seed(seed: u32) -> crate::types::State {
        let mut st = new_state();
        st.map_seed = seed;
        st
    }

    /// 江城纪年日期 → 序号（测试钉真实日期用）。
    fn ord(y: u32, m: u8, d: u8) -> u32 {
        city::calendar::ordinal(y, m, d).expect("测试用的日期必须合法")
    }

    /// 把存档挪到某年某月某日（day 与 date 同步推，开局 day=1 ↔ 江城二年五月二日）。
    fn st_at(y: u32, m: u8, d: u8) -> crate::types::State {
        let mut st = new_state();
        st.date = ord(y, m, d);
        st.day = st.date - ord(2, 5, 2) + 1;
        st
    }

    #[test]
    fn first_night_is_jiangcheng_2_5_2_monday() {
        let st = new_state();
        let info = day_info(&st);
        assert_eq!((info.year_no, info.month, info.day), (2, 5, 2));
        assert_eq!(info.weekday, 0, "开局是周一");
        assert_eq!(format_date(&info), "江城二年 五月二日（三月三十）周一");
        // 劳动节假期最后一天
        assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index, h.len)), Some(("laodong", true, 3, 3)));
        assert_eq!(react(&info).name.as_deref(), Some("劳动节"));
    }

    #[test]
    fn date_advances_one_day_per_night() {
        // 开局在 5/2；把存档挪到 5/6，收工后 day 和 date 一起 +1（历史线任务 2）
        let st = st_at(2, 5, 6);
        let ctx = crate::types::NightCtx { owned_slots: vec![], fare_bonus_pct: 0 };
        let res = crate::night::run_night(&st, &ctx, 7, &[]);
        assert_eq!(res.state.date, ord(2, 5, 7));
        assert_eq!(res.state.day, st.day + 1);
        let info = day_info(&res.state);
        assert_eq!((info.month, info.day), (5, 7));
        let st7 = st_at(2, 5, 8);
        assert_eq!(day_info(&st7).weekday, 6, "江城二年五月八日是周日");
    }

    #[test]
    fn weather_depends_on_map_seed_and_date_only() {
        // 同一 (map_seed, date) 永远同一套天气；夜晚种子不参与（day_info 的入参里没有它）
        let st = st_with_seed(7);
        let a = day_info(&st);
        let b = day_info(&st);
        assert_eq!(a.weather, b.weather);
        assert_eq!(a.temp, b.temp);
        assert_eq!(a.events, b.events);
        // map_seed 变了天气序列才会变
        let diffs = (0..6209u32)
            .filter(|&n| city::calendar::day(n, 1).weather != city::calendar::day(n, 2).weather)
            .count();
        assert!(diffs > 500);
    }

    #[test]
    fn react_merges_holiday_and_festival_keys() {
        // 江城三年除夕（2012-01-22）：既是春节假期第 1 天，又是除夕节点
        let st = st_at(3, 1, 22);
        let info = day_info(&st);
        assert_eq!(info.holiday.map(|h| (h.key, h.off, h.index)), Some(("chunjie", true, 1)));
        assert!(info.festivals.contains(&"chuxi"), "除夕也是节点：{:?}", info.festivals);
        let r = react(&info);
        assert!(r.is_hol);
        // 名字取第一个 key（节点在前）→ 除夕；提示取节日的
        assert_eq!(r.name.as_deref(), Some("除夕"));
        // dem = 天气 × 春节 1.2 × 除夕 2.0
        let wx = crate::config::cfg().calendar.weather_react.get(info.weather).map(|w| w.dem).unwrap_or(1.0);
        assert!((r.dem / wx - 2.4).abs() < 1e-9, "除天气外应为 2.4，得到 {}", r.dem / wx);
    }

    #[test]
    fn demand_dow_maps_holidays_and_shifted_workdays() {
        // 调休上班的周六（2011-10-08）按周四取
        let i = day_info(&st_at(2, 10, 8));
        assert!(i.is_workday && i.weekday == 5);
        assert_eq!(demand_dow(&i), 3);

        // 周三的法定假日放假日（2011-10-05，国庆中段）按周六取
        let i = day_info(&st_at(2, 10, 5));
        assert!(!i.is_workday && i.weekday == 2, "weekday 2 = 周三");
        assert_eq!(demand_dow(&i), 5);

        // 假期最后一天（2011-10-07，周五）按周日取
        assert_eq!(demand_dow(&day_info(&st_at(2, 10, 7))), 6);

        // 放假的周六取自己的星期
        assert_eq!(demand_dow(&day_info(&st_at(2, 5, 7))), 5);

        // 平常上班日取自己的星期
        assert_eq!(demand_dow(&day_info(&st_at(2, 5, 10))), 1);
    }

    #[test]
    fn cn_num_reads_naturally() {
        assert_eq!(cn_num(1), "一");
        assert_eq!(cn_num(2), "二");
        assert_eq!(cn_num(10), "十");
        assert_eq!(cn_num(18), "十八");
        assert_eq!(cn_num(21), "二十一");
        assert_eq!(cn_num(30), "三十");
        assert_eq!(cn_num(105), "一百零五");
    }
}

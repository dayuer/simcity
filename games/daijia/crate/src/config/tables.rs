//! 配置里的表（价目表、抽成档、司机等级、渠道）。数值在 config/games/daijia.jsonc。

use serde::{Deserialize, Serialize};

use super::Config;
use crate::rules::tiers::DriverTier;

/// 一档简易定价。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PriceTier {
    pub n: String,
    pub mult: f64,
    pub dem: f64,
    pub d: String,
}

/// 一套价格方案（参考 e代驾 的阶梯计价）：
/// 起步价按下单时段分四档、含 `base_km` 公里；超出后每 `block_km` 公里加 `block_fee` 元，不足一段按一段算；
/// 司机到达后免费等 `wait_free_min` 分钟，超出每分钟 `wait_per_min` 元；长途单另收返程费。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FarePlan {
    pub n: String,
    /// 四个时段的起步价，顺序同 `Fare::tier_from_min`。
    pub base: [i64; 4],
    pub base_km: f64,
    pub block_km: f64,
    pub block_fee: i64,
    pub wait_free_min: f64,
    pub wait_per_min: f64,
    pub return_pct: f64,
    pub dem: f64,
    pub mult: f64,
    pub d: String,
}

/// 一档公司抽成。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TakeTier {
    pub v: f64,
    pub n: String,
    pub d: String,
}

/// 车费相关：价目表、抽成档、兼职上线概率。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Fare {
    pub prices: Vec<PriceTier>,
    pub tier_from_min: [f64; 4],
    pub tier_labels: [String; 4],
    pub plans: Vec<FarePlan>,
    pub takes: Vec<TakeTier>,
    pub online_base: f64,
    pub online_per_yuan: f64,
    pub online_cap: f64,
    pub online_bad_wx_mult: f64,
    pub online_floor: f64,
    pub newcomer_hourly_base: f64,
    pub take_fallback: f64,
}

/// 单个司机等级。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TierDef {
    pub tier: DriverTier,
    pub key: String,
    pub name: String,
    /// 最低星级门槛。
    pub min_stars: f64,
    /// 最低累计完成单数门槛。
    pub min_orders: u32,
    /// 能否接 VIP 与长途单。
    pub vip_long: bool,
    /// 自动派单时的 ETA 优先减免（游戏分钟）。
    pub dispatch_bonus: f64,
}

/// 司机等级表。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Tiers {
    /// 从青铜到王者，顺序必须和 `DriverTier` 一致。
    pub defs: Vec<TierDef>,
    /// 熟手入职自带累计单数取自 defs[该下标].min_orders。
    pub senior_init_tier: usize,
}

impl Tiers {
    /// 熟手招聘（★4.85）自带的累计单数。
    pub fn senior_init_orders(&self) -> u32 {
        self.defs[self.senior_init_tier].min_orders
    }
}

/// 一个跨界渠道（连横）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChannelDef {
    pub key: String,
    pub name: String,
    pub desc: String,
    pub cost: i64,
    pub demand_mult: f64,
    pub zones: Vec<String>,
    pub zone_mult: f64,
}

/// 代驾对日历的反应（城市事实在 config/city.jsonc）：
/// 开局日、需求星期映射、季节/天气/节日的倍率和提示、赛事夜与政策冲击的倍率。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Calendar {
    /// 开局日：第 1 晚的江城纪年日期。
    pub start: StartDay,
    /// 调休上班的周六、周日按这一天的星期取需求曲线（0 = 周一）。
    pub shifted_workday_dow: u8,
    /// 法定假日落在周一到周五的放假日按这一天的星期取需求曲线。
    pub holiday_dow: u8,
    /// 假期最后一天按这一天的星期取需求曲线。
    pub holiday_last_dow: u8,
    /// 季节反应，key = city.jsonc seasons 的季节。
    pub season_react: std::collections::BTreeMap<String, SeasonReact>,
    /// 天气反应，key = city.jsonc weather 的天气。
    pub weather_react: std::collections::BTreeMap<String, WeatherReact>,
    /// 节日反应，key = city.jsonc 的 holidays 或 festivals。
    pub holiday_react: std::collections::BTreeMap<String, HolidayReact>,
    /// 赛事夜酒吧街单量倍率（是否赛事夜是城市事实，在 city.jsonc events）。
    pub match_night_zone_mult: f64,
    /// 赛事夜的爆单。
    pub match_react: MatchReact,
    /// 农历腊月上班日的商务区单量倍率。
    pub layue_workday_cbd_mult: f64,
    /// 政策冲击的商务区单量倍率（是否冲击是城市事实，在 city.jsonc events）。
    pub policy_cbd_mult: f64,
}

/// 开局日。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StartDay {
    /// 江城纪年。
    pub year_no: u32,
    /// 公历月 1..=12。
    pub month: u8,
    /// 公历日。
    pub day: u8,
}

/// 一个季节的代驾反应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SeasonReact {
    /// 各商圈的单量倍率（缺省为 1）。
    pub zone: std::collections::BTreeMap<String, f64>,
    /// 一句话说明（给前端图例）。
    #[serde(default)]
    pub note: String,
}

/// 一种天气的代驾反应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WeatherReact {
    /// 总单量倍率。
    pub dem: f64,
    /// 各商圈的单量倍率（缺省为 1）。
    #[serde(default)]
    pub zone: std::collections::BTreeMap<String, f64>,
    /// 一句话提示。
    #[serde(default)]
    pub tip: String,
}

/// 一次爆单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BurstCfg {
    /// 触发时刻（游戏分钟，24*60 = 00:00）。
    pub at: i32,
    /// 在哪些商圈各冒一单（同一商圈重复出现会多冒）。
    pub z: Vec<String>,
    /// 总单数。
    pub n: u32,
    /// 提示语。
    pub msg: String,
}

/// 多天假期里哪几天生效。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ReactOn {
    /// 每个放假日。
    #[default]
    All,
    /// 第 1 天。
    First,
    /// 最后一天。
    Last,
    /// 中间的天。
    Mid,
}

/// 一个法定假日或节点的代驾反应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct HolidayReact {
    /// 覆盖显示名（缺省用 city.jsonc 的名字）。
    #[serde(default)]
    pub n: Option<String>,
    /// 全城单量倍率。
    #[serde(default = "default_dem")]
    pub dem: f64,
    /// 各商圈的单量倍率（缺省为 1）。
    #[serde(default)]
    pub zone: std::collections::BTreeMap<String, f64>,
    /// 一句话提示。
    #[serde(default)]
    pub tip: Option<String>,
    /// 固定爆单。
    #[serde(default)]
    pub bursts: Vec<BurstCfg>,
    /// 多天假期里哪几天生效（默认 all）。
    #[serde(default)]
    pub on: ReactOn,
}

fn default_dem() -> f64 {
    1.0
}

/// 赛事夜的爆单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MatchReact {
    #[serde(default)]
    pub bursts: Vec<BurstCfg>,
}

/// 表的合法性检查。
pub fn validate(c: &Config) -> Result<(), String> {
    let f = &c.fare;
    if f.plans.len() != 3 || f.prices.len() != 3 {
        return Err("fare：plans 和 prices 都必须正好 3 项（对应旧存档 price 0/1/2）".into());
    }
    if f.takes.len() != 4 {
        return Err("fare.takes：必须正好 4 档".into());
    }
    if f.tier_from_min.windows(2).any(|w| w[0] >= w[1]) {
        return Err("fare.tier_from_min：必须严格递增".into());
    }
    for (i, p) in f.plans.iter().enumerate() {
        if p.block_km <= 0.0 {
            return Err(format!("fare.plans[{i}].block_km 必须大于 0"));
        }
        if p.base.iter().any(|b| *b < 0) {
            return Err(format!("fare.plans[{i}].base 不能有负数"));
        }
    }
    for (i, t) in f.takes.iter().enumerate() {
        if !(0.0..1.0).contains(&t.v) {
            return Err(format!("fare.takes[{i}].v = {}：抽成必须在 0（含）到 1（不含）之间", t.v));
        }
    }
    if f.online_base > f.online_cap || f.online_floor > f.online_cap {
        return Err("fare：online_base / online_floor 不能大于 online_cap".into());
    }
    let cal = &c.calendar;
    // 开局日必须落在 city 的日历表里
    if city::calendar::ordinal(cal.start.year_no, cal.start.month, cal.start.day).is_none() {
        return Err(format!(
            "calendar.start：江城{}年{}月{}日 不在 city.jsonc 的日历表里",
            cal.start.year_no, cal.start.month, cal.start.day
        ));
    }
    for (name, d) in [
        ("shifted_workday_dow", cal.shifted_workday_dow),
        ("holiday_dow", cal.holiday_dow),
        ("holiday_last_dow", cal.holiday_last_dow),
    ] {
        if d > 6 {
            return Err(format!("calendar.{name}：必须是 0..=6（0 = 周一），得到 {d}"));
        }
    }
    // 反应的 key 必须是 city 已定义的事实 key
    let city = city::config::cfg();
    let fact_keys = |k: &str| -> bool {
        city.holidays.contains_key(k) || city.festivals.iter().any(|f| f.key == k)
    };
    for k in cal.holiday_react.keys() {
        if !fact_keys(k) {
            return Err(format!("calendar.holiday_react：key `{k}` 不在 city.jsonc 的 holidays 或 festivals 里"));
        }
    }
    for k in cal.season_react.keys() {
        if !city.seasons.iter().any(|s| &s.k == k) {
            return Err(format!("calendar.season_react：key `{k}` 不在 city.jsonc 的 seasons 里"));
        }
    }
    for k in cal.weather_react.keys() {
        if !city.weather.iter().any(|w| &w.key == k) {
            return Err(format!("calendar.weather_react：key `{k}` 不在 city.jsonc 的 weather 里"));
        }
    }
    for (k, e) in &cal.holiday_react {
        if e.dem <= 0.0 {
            return Err(format!("calendar.holiday_react.{k}：dem 必须大于 0"));
        }
        for b in &e.bursts {
            if b.z.is_empty() || b.n == 0 {
                return Err(format!("calendar.holiday_react.{k}：爆单必须有商圈且单数大于 0"));
            }
        }
    }
    for b in &cal.match_react.bursts {
        if b.z.is_empty() || b.n == 0 {
            return Err("calendar.match_react：爆单必须有商圈且单数大于 0".into());
        }
    }
    if cal.match_night_zone_mult <= 0.0 || cal.layue_workday_cbd_mult <= 0.0 || cal.policy_cbd_mult <= 0.0 {
        return Err("calendar：match_night_zone_mult、layue_workday_cbd_mult、policy_cbd_mult 必须大于 0".into());
    }
    let dm = &c.demand;
    if dm.penetration_yearly <= 0.0 {
        return Err("demand.penetration_yearly：必须大于 0".into());
    }
    let t = &c.tiers;
    if t.defs.len() != DriverTier::ALL.len() {
        return Err("tiers.defs：必须正好 4 级".into());
    }
    for (i, d) in t.defs.iter().enumerate() {
        if d.tier.idx() != i {
            return Err(format!("tiers.defs[{i}]：tier 必须按 bronze/silver/gold/king 顺序"));
        }
    }
    if t.senior_init_tier >= t.defs.len() {
        return Err("tiers.senior_init_tier：下标越界".into());
    }
    let mut keys = std::collections::BTreeSet::new();
    for ch in &c.alliance.channels {
        if !keys.insert(ch.key.as_str()) {
            return Err(format!("alliance.channels：key `{}` 重复", ch.key));
        }
        if ch.cost < 0 || ch.demand_mult <= 0.0 || ch.zone_mult <= 0.0 {
            return Err(format!("alliance.channels[{}]：cost 不能为负，倍率必须大于 0", ch.key));
        }
    }
    if keys.len() != 4 {
        return Err("alliance.channels：必须有 insurance / bank / dealer4s / liquor 四个渠道".into());
    }
    for k in ["insurance", "bank", "dealer4s", "liquor"] {
        if !keys.contains(k) {
            return Err(format!("alliance.channels：缺少渠道 `{k}`"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_config() -> Config {
        super::super::parse("测试", crate::config::DEFAULT_JSONC).expect("仓库默认配置必须合法")
    }

    #[test]
    fn holiday_react_keys_must_exist_in_city() {
        let mut c = default_config();
        c.calendar
            .holiday_react
            .insert("bad_key".into(), serde_json::from_str("{}").expect("空对象也是合法反应"));
        let err = c.validate().expect_err("未定义的节日 key 必须被校验拦下");
        assert!(err.contains("bad_key"), "错误信息要点名 key：{err}");
    }

    #[test]
    fn weather_react_keys_must_exist_in_city() {
        let mut c = default_config();
        c.calendar
            .weather_react
            .insert("hailstorm".into(), serde_json::from_str("{\"dem\": 1.0}").expect("合法反应"));
        let err = c.validate().expect_err("未定义的天气 key 必须被校验拦下");
        assert!(err.contains("hailstorm"), "错误信息要点名 key：{err}");
    }

    #[test]
    fn start_must_be_in_city_table() {
        let mut c = default_config();
        c.calendar.start = StartDay { year_no: 2, month: 13, day: 1 };
        let err = c.validate().expect_err("表外的开局日必须被校验拦下");
        assert!(err.contains("calendar.start"), "错误信息要点名 calendar.start：{err}");
    }

    #[test]
    fn default_config_passes_validation() {
        default_config().validate().expect("仓库默认配置必须通过校验");
    }
}

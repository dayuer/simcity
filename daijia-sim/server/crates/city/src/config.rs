//! 城市事实配置（单一来源）。
//!
//! 城市本身的数（道路物理、地图比例、交通方式基础速度，以及 2010–2026 的日历表、节日、季节、
//! 天气物理、逐月气候和城市事件）写在仓库根目录的 `config/city.jsonc` 里（带注释的 JSON），
//! 和剧本数值（`config/games/<剧本>.jsonc`）是两份配置：
//! - 编译时把它嵌进 city 作为**默认配置**（golden、确定性检查、单元测试都用它）；
//! - 服务器启动时用 `GAME_CONFIG_DIR` 目录下的 `city.jsonc` 覆盖（由各剧本的配置安装入口负责读），
//!   缺的字段回落到默认配置的值，文件不存在、JSON 写错、字段名拼错（未知字段）、类型不对、
//!   数值越界都会**启动失败并说明哪一项**；
//! - 浏览器端的 wasm 不主动装默认值：必须先装配置（剧本的 `install_config(city, game)`），
//!   两端用哈希核对是同一份，对不上就拒绝运行。
//!
//! 全进程只有一份配置（`OnceLock`），装好以后不能再改。写法和各剧本的配置模块一致：
//! 深合并覆盖、按组校验、规范化 JSON 的 FNV-1a-64 哈希。
//!
//! 日历数据由 `tools/calendar` 从 tyme4rs 生成，人工核对记录在
//! `docs/knowledge/o2o/江城日历数据来源.md`。

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// 仓库里的默认城市配置（带注释的 JSON）。
pub const DEFAULT_JSONC: &str = include_str!("../../../../config/city.jsonc");

/// 地图比例。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapCfg {
    /// 每个地块折算的公里数。
    pub km_per_tile: f64,
}

/// 交通方式的基础速度（格/分钟；天气、疲劳等倍率由各剧本自己乘）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Travel {
    /// 骑车基础速度。
    pub bike_speed: f64,
    /// 载客开车的速度（开的是下单人的车）。
    pub car_speed: f64,
}

/// 路况的道路物理（docs/superpowers/specs/2026-11-21-weighted-roads.md §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roads {
    /// 总开关；关掉时所有路格成本 = 10。
    pub enabled: bool,
    /// 畅通 / 缓行 / 拥堵 / 严重四档的通行成本（十分之一格）。
    pub level_cost: [u8; 4],
    /// 路况时段（游戏分钟），每段重算一次成本表。
    pub epoch_min: u32,
    /// 压力分档阈值（缓行 / 拥堵 / 严重）。
    pub level_at: [f64; 3],
    /// 封桥时另外两座桥的绕行压力。
    pub detour_add: f64,
    /// 绕行压力覆盖桥两头几格。
    pub bridge_spill: u32,
}

/// 全部城市事实。字段顺序就是哈希顺序（规范化 JSON 按声明顺序序列化）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub map: MapCfg,
    pub travel: Travel,
    pub roads: Roads,
    pub calendar: CalendarCfg,
    pub seasons: Vec<SeasonCfg>,
    pub weather: Vec<WeatherCfg>,
    pub climate: ClimateCfg,
    pub events: EventsCfg,
    pub festivals: Vec<FestivalCfg>,
    /// 法定假日 key → 中文名。
    pub holidays: BTreeMap<String, String>,
}

/// 旧名：日历相关代码按 `CityCfg` 引用整份城市配置。
pub type CityCfg = Config;

/// 一个季节的 key 和名字。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeasonCfg {
    /// 与 `calendar::Season` 的序列化值一致：spring/summer/autumn/winter。
    pub k: String,
    /// 显示名。
    pub n: String,
}

/// 一种天气的物理影响。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherCfg {
    pub key: String,
    /// 显示名。
    pub n: String,
    /// 骑车速度倍率。
    pub bike: f64,
    /// 开车速度倍率。
    pub car: f64,
    /// 夜色加深。
    pub dark: f64,
    /// 事故系数。
    pub acc: f64,
}

/// 逐月气候。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClimateCfg {
    /// 雪天的气温上限。
    pub snow_cap: i32,
    /// 雨和暴雨的降温（两种天气都减这么多）。
    pub rain_minus: i32,
    /// 12 个月：`t` 当月平均最低/最高气温（取整），`wx` 天气权重。
    pub months: Vec<MonthCfg>,
}

/// 一个月的气候。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonthCfg {
    /// 当月气温区间 `[低, 高]`。
    pub t: (i32, i32),
    /// 天气权重 `[key, weight]`，抽天气时按顺序扣减。
    pub wx: Vec<(String, u32)>,
}

/// 城市事件参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventsCfg {
    /// 赛事夜概率。
    pub match_night_p: f64,
    /// 表内每轮前这么多天不出赛事夜。
    pub match_night_skip_first: u32,
    /// 政策冲击从表内第几周开始。
    pub policy_from_week: u32,
    /// 政策冲击每周命中概率。
    pub policy_p: f64,
    /// 政策冲击一次持续几周。
    pub policy_weeks: u32,
}

/// 日历年表。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarCfg {
    pub first_year: u32,
    pub years: Vec<YearCfg>,
}

/// 一年的日历事实。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YearCfg {
    pub year: u32,
    /// 1 月 1 日的星期，0 = 周一 … 6 = 周日。
    pub jan1_weekday: u8,
    /// 1 月 1 日是所在农历月的第几天（1 起）。
    pub lunar_first_day: u8,
    /// 农历月起始：`[公历月, 公历日, 农历月, 是否闰月]`。首项固定 `[1,1,..]`，
    /// 是覆盖 1 月 1 日的那个农历月（起点可能在前一年 12 月）。
    pub lunar_months: Vec<(u8, u8, u8, bool)>,
    /// 冬至 `[公历月, 公历日]`。
    pub dongzhi: (u8, u8),
    /// 法定假日段。同 key 一年可以有多段（跨年元旦）。
    pub legal: Vec<LegalSegCfg>,
}

/// 一段法定假日：`off` 放假日、`work` 调休上班日，坐标是本年内的 `[月, 日]`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegalSegCfg {
    pub key: String,
    pub off: Vec<(u8, u8)>,
    pub work: Vec<(u8, u8)>,
}

/// 一个不放假的节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FestivalCfg {
    pub key: String,
    /// 显示名。
    pub n: String,
    /// `lunar`（农历月日）/ `lunar_eve`（正月初一前一天）/ `solar`（公历月日）/
    /// `lunar_range`（农历月的日期区间）/ `dongzhi`（冬至日）。
    pub kind: String,
    /// `lunar` / `solar` 的月日。
    #[serde(default)]
    pub md: Option<(u8, u8)>,
    /// `lunar_range` 的起止（含两端）。
    #[serde(default)]
    pub from: Option<(u8, u8)>,
    #[serde(default)]
    pub to: Option<(u8, u8)>,
    /// 从哪一年起存在；没有就是 2010 年起就有。
    #[serde(default)]
    pub since: Option<u32>,
}


const GROUPS: &[&str] = &["map", "travel", "roads", "calendar", "seasons", "weather", "climate", "events", "festivals", "holidays"];

/// 装好的配置和它的哈希。
struct Installed {
    cfg: Config,
    canonical: String,
    hash: String,
    /// 是不是没人显式装、被 `cfg()` 用默认值顶上的。
    implicit_default: bool,
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();

/// 去掉 `//` 行注释和 `/* */` 块注释（字符串里的不动），让 JSONC 能交给 serde_json。
/// 注释被替换成空格，行号保持不变，方便错误信息定位。
pub fn strip_comments(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
        } else if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                if b[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn parse_value(label: &str, jsonc: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(&strip_comments(jsonc)).map_err(|e| format!("{label}：JSON 格式错误（第 {} 行第 {} 列）：{e}", e.line(), e.column()))
}

/// 把 `over` 深度合并到 `base` 上：对象逐键合并，其余（数组、标量）整体替换。
fn merge(base: &mut serde_json::Value, over: serde_json::Value) {
    match (base, over) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (slot, v) => *slot = v,
    }
}

/// 解析一份城市配置：缺的字段用默认配置补，未知字段 / 类型不对 / 越界都报错。
/// `label` 只用在错误信息里（文件名之类）。
pub fn parse(label: &str, jsonc: &str) -> Result<Config, String> {
    let mut base = parse_value("内置默认城市配置", DEFAULT_JSONC)?;
    let over = parse_value(label, jsonc)?;
    if !over.is_object() {
        return Err(format!("{label}：顶层必须是 JSON 对象"));
    }
    merge(&mut base, over);
    // 按组反序列化，错误信息带上是哪一组。
    let obj = base.as_object().expect("合并后仍是对象");
    for k in obj.keys() {
        if !GROUPS.contains(&k.as_str()) {
            return Err(format!("{label}：未知配置组 `{k}`（可用：{}）", GROUPS.join("、")));
        }
    }
    for g in GROUPS {
        let v = obj.get(*g).ok_or_else(|| format!("{label}：缺少配置组 `{g}`"))?;
        check_group(label, g, v)?;
    }
    let cfg: Config = serde_json::from_value(base).map_err(|e| format!("{label}：{e}"))?;
    cfg.validate().map_err(|e| format!("{label}：{e}"))?;
    Ok(cfg)
}

fn check_group(label: &str, g: &str, v: &serde_json::Value) -> Result<(), String> {
    macro_rules! chk {
        ($t:ty) => {
            serde_json::from_value::<$t>(v.clone()).map(|_| ()).map_err(|e| format!("{label}：配置组 `{g}`：{e}"))
        };
    }
    match g {
        "map" => chk!(MapCfg),
        "travel" => chk!(Travel),
        "roads" => chk!(Roads),
        "calendar" => chk!(CalendarCfg),
        "seasons" => chk!(Vec<SeasonCfg>),
        "weather" => chk!(Vec<WeatherCfg>),
        "climate" => chk!(ClimateCfg),
        "events" => chk!(EventsCfg),
        "festivals" => chk!(Vec<FestivalCfg>),
        "holidays" => chk!(BTreeMap<String, String>),
        _ => Ok(()),
    }
}

fn hash_of(cfg: &Config) -> (String, String) {
    let canonical = serde_json::to_string(cfg).expect("配置序列化");
    let hash = format!("{:016x}", simcore::hash::fnv1a64(canonical.as_bytes()));
    (canonical, hash)
}

fn make(cfg: Config, implicit_default: bool) -> Installed {
    let (canonical, hash) = hash_of(&cfg);
    Installed { cfg, canonical, hash, implicit_default }
}

/// 只校验城市配置文本（JSONC），不安装到全局。成功返回规范化后的配置哈希，失败返回错误列表。
pub fn validate_jsonc(jsonc_text: &str) -> Result<String, Vec<String>> {
    let cfg = parse("city.jsonc", jsonc_text).map_err(|e| vec![e])?;
    let (_canonical, hash) = hash_of(&cfg);
    Ok(hash)
}

/// 装一份城市配置（整个进程只能装一次）。返回哈希。
/// 已经装过且内容一样则幂等返回；内容不同、或者已经被默认值顶用过则报错。
pub fn install(label: &str, jsonc: &str) -> Result<String, String> {
    let cfg = parse(label, jsonc)?;
    let new = make(cfg, false);
    let hash = new.hash.clone();
    match INSTALLED.set(new) {
        Ok(()) => Ok(hash),
        Err(_) => {
            let cur = INSTALLED.get().expect("刚刚 set 失败说明已有");
            if cur.hash == hash {
                Ok(hash)
            } else if cur.implicit_default {
                Err("城市配置装得太晚：city 已经在用内置默认配置跑过了（道路或日历已经查过表），必须在第一次调用之前装配置".to_string())
            } else {
                Err(format!("已经装过另一份城市配置（哈希 {}），同一进程不能换配置", cur.hash))
            }
        }
    }
}

/// 显式装内置默认城市配置（check / 测试 / 平衡回归用）。
pub fn install_default() -> Result<String, String> {
    install("内置默认城市配置", DEFAULT_JSONC)
}

fn installed() -> &'static Installed {
    #[cfg(target_arch = "wasm32")]
    {
        INSTALLED
            .get()
            .expect("城市配置还没加载：必须先调用剧本的 install_config(city, game)，再使用 sim")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        INSTALLED.get_or_init(|| {
            let cfg = parse("内置默认城市配置", DEFAULT_JSONC).expect("仓库里的默认城市配置必须合法");
            make(cfg, true)
        })
    }
}

/// 当前生效的城市配置。原生端没装过就用内置默认配置；wasm 端没装会直接报错。
pub fn cfg() -> &'static Config {
    &installed().cfg
}

/// 当前城市配置的哈希（规范化 JSON 的 FNV-1a-64，十六进制）。两端必须一样。
pub fn config_hash() -> &'static str {
    &installed().hash
}

/// 供 `calendar`、`weather` 用：装好后的配置。
pub(crate) fn installed_cfg() -> &'static Config {
    cfg()
}

/// 当前城市配置的规范化 JSON（合并默认值之后的完整配置；服务器发给浏览器的就是它）。
pub fn config_canonical_json() -> &'static str {
    &installed().canonical
}

impl Config {
    /// 数值合法性检查：档位表不倒挂、时段和速度为正等。
    pub fn validate(&self) -> Result<(), String> {
        let lc = &self.roads.level_cost;
        if lc[0] != 10 || lc.windows(2).any(|w| w[0] > w[1]) {
            return Err(format!("roads.level_cost = {lc:?}：第一项必须是 10，且单调不减"));
        }
        if self.roads.epoch_min == 0 {
            return Err("roads.epoch_min：必须 ≥ 1".into());
        }
        let la = &self.roads.level_at;
        if la.iter().any(|v| !v.is_finite() || *v <= 0.0) || la.windows(2).any(|w| w[0] >= w[1]) {
            return Err(format!("roads.level_at = {la:?}：必须是正数且严格递增"));
        }
        for (k, v) in [("bike_speed", self.travel.bike_speed), ("car_speed", self.travel.car_speed)] {
            if v <= 0.0 || !v.is_finite() {
                return Err(format!("travel.{k} 必须大于 0"));
            }
        }
        if self.map.km_per_tile <= 0.0 || !self.map.km_per_tile.is_finite() {
            return Err("map.km_per_tile 必须大于 0".into());
        }
        if self.roads.detour_add < 0.0 {
            return Err("roads.detour_add 不能是负数".into());
        }
        validate(self)
    }
}

/// 结构校验。规则来自计划：
/// 日历年齐全且连续；每年 `lunar_months` 首项是 1 月 1 日；同一天不出现在两个
/// legal 段；festivals 的 key 唯一；holidays 覆盖 legal 里出现的所有 key。
pub fn validate(cfg: &CityCfg) -> Result<(), String> {
    let cal = &cfg.calendar;
    // 与 calendar::{FIRST_YEAR, YEARS, TOTAL_DAYS} 常量一致：17 年齐全且连续。
    if cal.first_year != crate::calendar::FIRST_YEAR {
        return Err(format!("calendar：first_year 必须是 {}，实际 {}", crate::calendar::FIRST_YEAR, cal.first_year));
    }
    if cal.years.len() as u32 != crate::calendar::YEARS {
        return Err(format!("calendar：必须齐全 {} 年，实际 {}", crate::calendar::YEARS, cal.years.len()));
    }
    for (i, y) in cal.years.iter().enumerate() {
        let want = cal.first_year + i as u32;
        if y.year != want {
            return Err(format!("calendar：年份不连续，第 {} 项应为 {}，实际 {}", i + 1, want, y.year));
        }
        if y.jan1_weekday > 6 {
            return Err(format!("{}：jan1_weekday 应在 0..=6", y.year));
        }
        if !(1..=31).contains(&y.lunar_first_day) {
            return Err(format!("{}：lunar_first_day 应在 1..=31", y.year));
        }
        // 农历月起始：首项是 1 月 1 日，日期递增，月号连续（闰月重复同号）。
        let lms = &y.lunar_months;
        if !(12..=14).contains(&lms.len()) {
            return Err(format!("{}：lunar_months 应有 12–14 项，实际 {}", y.year, lms.len()));
        }
        if lms[0].0 != 1 || lms[0].1 != 1 {
            return Err(format!("{}：lunar_months 首项必须是 [1,1,..]", y.year));
        }
        for w in lms.windows(2) {
            let (a, b, bleap) = (w[0].2, w[1].2, w[1].3);
            let expect = if bleap && b == a {
                b
            } else if a == 12 {
                1
            } else {
                a + 1
            };
            if b != expect {
                return Err(format!("{}：农历月号不连续（{} 后是 {}）", y.year, a, b));
            }
            let (am, ad) = (w[0].0, w[0].1);
            let (bm, bd) = (w[1].0, w[1].1);
            if !(bm > am || (bm == am && bd > ad)) {
                return Err(format!("{}：农历月起始日期不递增（{am}-{ad} → {bm}-{bd}）", y.year));
            }
        }
        // legal：key 在 holidays 里；日期在当月范围内；同一天不出现在两个段。
        for seg in &y.legal {
            if !cfg.holidays.contains_key(&seg.key) {
                return Err(format!("{}：legal 的 key `{}` 不在 holidays 里", y.year, seg.key));
            }
            if seg.off.is_empty() {
                return Err(format!("{}：legal 的 `{}` 段 off 为空", y.year, seg.key));
            }
            for (list, name) in [(&seg.off, "off"), (&seg.work, "work")] {
                for &(m, d) in list {
                    if m == 0 || m > 12 || d == 0 || d > days_in_month(y.year, m) {
                        return Err(format!("{}：`{}` 段的 {} 日期 {}-{m} 非法", y.year, seg.key, name, d));
                    }
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for seg in &y.legal {
            for &(m, d) in seg.off.iter().chain(seg.work.iter()) {
                if !seen.insert((m, d)) {
                    return Err(format!("{}：同一天出现在两个 legal 段（{m}-{d}）", y.year));
                }
            }
        }
        // 冬至在 12 月。
        if y.dongzhi.0 != 12 {
            return Err(format!("{}：dongzhi 应在 12 月", y.year));
        }
    }
    // festivals：key 唯一；kind 和字段匹配。
    let mut fest_keys = std::collections::BTreeSet::new();
    for f in &cfg.festivals {
        if !fest_keys.insert(&f.key) {
            return Err(format!("festivals：key `{}` 重复", f.key));
        }
        let md_needed = matches!(f.kind.as_str(), "lunar" | "solar");
        let range_needed = f.kind == "lunar_range";
        if md_needed != f.md.is_some() {
            return Err(format!("festivals：`{}` 的 kind `{}` 需要/不需要 md", f.key, f.kind));
        }
        if range_needed != (f.from.is_some() && f.to.is_some()) {
            return Err(format!("festivals：`{}` 的 kind `{}` 需要/不需要 from+to", f.key, f.kind));
        }
        if range_needed && f.from.unwrap().0 != f.to.unwrap().0 {
            return Err(format!("festivals：`{}` 的 from/to 必须在同一个农历月", f.key));
        }
        if !(md_needed || range_needed) && (f.md.is_some() || f.from.is_some() || f.to.is_some()) {
            return Err(format!("festivals：`{}` 的 kind `{}` 不该带 md/from/to", f.key, f.kind));
        }
    }
    validate_city_facts(cfg)?;
    Ok(())
}

/// seasons / weather / climate / events 的校验。
fn validate_city_facts(cfg: &CityCfg) -> Result<(), String> {
    // seasons：春夏秋冬四项，key 与 calendar::Season 的序列化值一致。
    let want = ["spring", "summer", "autumn", "winter"];
    if cfg.seasons.len() != want.len() {
        return Err(format!("seasons：必须有 {} 项，实际 {}", want.len(), cfg.seasons.len()));
    }
    for (s, k) in cfg.seasons.iter().zip(want) {
        if s.k != k {
            return Err(format!("seasons：key 应为 {k}，实际 `{}`", s.k));
        }
    }
    // weather：key 唯一。
    let mut wx_keys = std::collections::BTreeSet::new();
    for w in &cfg.weather {
        if !wx_keys.insert(&w.key) {
            return Err(format!("weather：key `{}` 重复", w.key));
        }
    }
    if wx_keys.is_empty() {
        return Err("weather：不能为空".into());
    }
    // climate：12 个月；气温区间合法；wx 的 key 在 weather 里、权重和大于 0；
    // 雪（key `snow`）只能出现在 12–2 月。
    let months = &cfg.climate.months;
    if months.len() != 12 {
        return Err(format!("climate：months 必须是 12 项，实际 {}", months.len()));
    }
    for (i, m) in months.iter().enumerate() {
        if m.t.0 > m.t.1 {
            return Err(format!("climate：{}.月 t 区间反了（{} > {}）", i + 1, m.t.0, m.t.1));
        }
        let total: u32 = m.wx.iter().map(|x| x.1).sum();
        if total == 0 {
            return Err(format!("climate：{}.月 wx 权重全为 0", i + 1));
        }
        for (k, w) in &m.wx {
            if !wx_keys.contains(k) {
                return Err(format!("climate：{}.月的天气 key `{}` 不在 weather 里", i + 1, k));
            }
            if *w == 0 {
                return Err(format!("climate：{}.月 key `{}` 权重为 0（删掉这一项）", i + 1, k));
            }
            // 月份下标 0..11 对应 1..12 月；雪只允许 12、1、2 月（下标 11、0、1）。
            if k == "snow" && !(i == 0 || i == 1 || i == 11) {
                return Err(format!("climate：{}.月不允许雪（雪只在 12–2 月）", i + 1));
            }
        }
    }
    // events：概率范围、周参数。
    if !(0.0..=1.0).contains(&cfg.events.match_night_p) || !(0.0..=1.0).contains(&cfg.events.policy_p) {
        return Err("events：match_night_p、policy_p 必须是 0 到 1 的概率".into());
    }
    if cfg.events.policy_weeks == 0 {
        return Err("events：policy_weeks 必须大于 0".into());
    }
    Ok(())
}

pub(crate) fn days_in_month(y: u32, m: u8) -> u8 {
    const CUM: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if m == 2 && y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) {
        29
    } else {
        CUM[(m - 1) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar;

    #[test]
    fn default_config_parses_and_roundtrips() {
        let c = parse("默认", DEFAULT_JSONC).expect("默认城市配置合法");
        assert_eq!(&c, cfg());
        // 规范化 JSON 再解析一遍，结果和哈希都不变
        let canon = serde_json::to_string(&c).unwrap();
        let again = parse("canon", &canon).expect("规范化 JSON 也能解析");
        assert_eq!(again, c);
        assert_eq!(serde_json::to_string(&again).unwrap(), canon);
    }

    #[test]
    fn partial_file_falls_back_to_defaults_for_missing_fields() {
        let c = parse("局部", r#"{ "travel": { "bike_speed": 1.8 } }"#).unwrap();
        assert_eq!(c.travel.bike_speed, 1.8);
        // 没写的字段取默认
        assert_eq!(c.travel.car_speed, cfg().travel.car_speed);
        assert_eq!(c.roads.level_cost, cfg().roads.level_cost);
        assert_eq!(c.map.km_per_tile, cfg().map.km_per_tile);
    }

    #[test]
    fn unknown_field_and_group_are_rejected() {
        let e = parse("坏文件.jsonc", r#"{ "roads": { "level_cots": [10, 13, 17, 25] } }"#).unwrap_err();
        assert!(e.contains("坏文件.jsonc") && e.contains("roads") && e.contains("level_cots"), "{e}");
        let e = parse("x", r#"{ "demand": {} }"#).unwrap_err();
        assert!(e.contains("未知配置组") && e.contains("demand"), "{e}");
        // 剧本的玩法数值组不属于城市配置
        let e = parse("x", r#"{ "economy": {} }"#).unwrap_err();
        assert!(e.contains("economy"), "{e}");
    }

    #[test]
    fn wrong_type_and_bad_json_are_rejected() {
        let e = parse("x", r#"{ "travel": { "bike_speed": "快" } }"#).unwrap_err();
        assert!(e.contains("travel"), "{e}");
        let e = parse("x", "{ 这不是 json ").unwrap_err();
        assert!(e.contains("JSON 格式错误"), "{e}");
        assert!(parse("x", "[]").is_err());
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        let e = parse("x", r#"{ "roads": { "level_cost": [12, 13, 17, 25] } }"#).unwrap_err();
        assert!(e.contains("roads.level_cost"), "{e}");
        let e = parse("x", r#"{ "roads": { "level_cost": [10, 17, 13, 25] } }"#).unwrap_err();
        assert!(e.contains("roads.level_cost"), "{e}");
        let e = parse("x", r#"{ "roads": { "level_at": [0.8, 0.45, 1.2] } }"#).unwrap_err();
        assert!(e.contains("roads.level_at"), "{e}");
        let e = parse("x", r#"{ "roads": { "epoch_min": 0 } }"#).unwrap_err();
        assert!(e.contains("roads.epoch_min"), "{e}");
        let e = parse("x", r#"{ "travel": { "car_speed": 0.0 } }"#).unwrap_err();
        assert!(e.contains("travel.car_speed"), "{e}");
        let e = parse("x", r#"{ "map": { "km_per_tile": 0 } }"#).unwrap_err();
        assert!(e.contains("map.km_per_tile"), "{e}");
    }

    #[test]
    fn hash_is_stable_hex() {
        let h = config_hash();
        assert_eq!(h.len(), 16);
        assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(h, config_hash());
        // 改一个数，哈希必须变
        let mut over = cfg().clone();
        over.roads.detour_add = 0.7;
        let (_, h2) = hash_of(&over);
        assert_ne!(h, h2);
    }

    #[test]
    fn validate_jsonc_matches_install_hash() {
        let h = validate_jsonc(DEFAULT_JSONC).expect("默认配置合法");
        assert_eq!(h, config_hash());
    }


    #[test]
    fn default_config_passes_validate() {
        let cfg = parse("内置默认配置", DEFAULT_JSONC).expect("默认配置必须合法");
        assert_eq!(cfg.calendar.first_year, 2010);
        assert_eq!(cfg.calendar.years.len(), 17);
        assert_eq!(cfg.calendar.years[0].year, 2010);
        assert_eq!(cfg.calendar.years[16].year, 2026);
        assert_eq!(cfg.festivals.len(), 13);
        assert_eq!(cfg.holidays.len(), 8);
    }

    #[test]
    fn duplicate_festival_key_fails() {
        let mut cfg = parse("内置默认配置", DEFAULT_JSONC).unwrap();
        let f = cfg.festivals[0].clone();
        cfg.festivals.push(f);
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn missing_holiday_key_fails() {
        let mut cfg = parse("内置默认配置", DEFAULT_JSONC).unwrap();
        cfg.holidays.remove("kangzhan");
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn year_count_must_be_contiguous() {
        let mut cfg = parse("内置默认配置", DEFAULT_JSONC).unwrap();
        cfg.calendar.years.truncate(16);
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn day_in_two_segments_fails() {
        let mut cfg = parse("内置默认配置", DEFAULT_JSONC).unwrap();
        let mut seg = cfg.calendar.years[0].legal[0].clone();
        seg.key = "chunjie".into();
        seg.work.clear();
        seg.work.push(seg.off[0]);
        cfg.calendar.years[0].legal.push(seg);
        assert!(validate(&cfg).is_err());
    }

    #[test]
    fn install_rejects_different_config_after_use() {
        // 其他测试可能已经触发过隐式安装；这里只验证 install 的幂等分支。
        let _ = calendar::day(0, 1);
        let h1 = install("内置默认配置", DEFAULT_JSONC);
        assert!(h1.is_ok(), "同一份配置重复 install 应幂等");
    }

    /// calendar::TOTAL_DAYS 必须等于表的实际总天数。
    #[test]
    fn total_days_matches_table() {
        let cfg = cfg();
        let total: u32 = cfg
            .calendar
            .years
            .iter()
            .map(|y| (1..=12u8).map(|m| u32::from(days_in_month(y.year, m))).sum::<u32>())
            .sum();
        assert_eq!(total, calendar::TOTAL_DAYS);
        assert_eq!(calendar::TOTAL_DAYS, 6209);
    }
}

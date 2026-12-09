//! 玩法数值配置（单一来源）。
//!
//! 代驾剧本的玩法数值都写在仓库根目录的 `config/games/daijia.jsonc` 里（带注释的 JSON）；
//! 城市本身的数（道路物理、地图比例、交通速度）在 `config/city.jsonc`，由 [`city::config`] 管。
//! 对外只有一个合成哈希：`config_hash()` = `fnv1a64(city_hash + ":" + game_hash)`。
//!
//! - 编译时把两份默认配置嵌进 sim（check、golden、determinism、单元测试、小游戏都用它们）；
//! - 服务器启动时用环境变量 `GAME_CONFIG_DIR=<目录>` 指向另一份配置所在目录
//!   （目录下有 `city.jsonc` 和 `games/daijia.jsonc`，缺哪个用哪个的默认值），
//!   文件里可以只写想改的字段，没写的回落到默认配置的值；
//!   文件不存在、JSON 写错、字段名拼错（未知字段）、类型不对、数值越界都会**启动失败并说明哪一项**；
//! - 浏览器端的 wasm 不主动装默认值：必须先从服务器拉到两份配置并 `install_config(city, game)`，
//!   否则任何 sim 调用都会报错；两端用 `config_hash()` 校验是同一份，对不上就拒绝运行。
//!
//! 全进程每个配置只有一份（`OnceLock`），装好以后不能再改。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

mod groups;
mod tables;
pub use groups::{
    Accident, Alliance, Carry, CaseWeight, ChapterDef, Characters, Chapters, ChapterEvents, Cmp, ContractDef, Contracts, Headline, RuleChange, RuleEffect, CurveAdj, CurveCfg, Demand, Dispatch, Drivers, Economy, Equipment, FatalCfg, FatalDate, FatalOptions, Goal, Incident, Insurance, ChronicleCfg,
    JumpDef, JumpEvent, JumpKind, Lawsuit, Ledger, MarketStep, Narrative, NarratorTexts, Night, Ops, WaveEventDay, ScreenCfg, OpsEffects, Orders, Platform, Refill, Reputation, Retention, ReturnTrip, Rivals, Roads, Staff, System, Targets, Title, TitleTier, Wave, Ymd, ZoneWeight,
};
pub use tables::{
    BurstCfg, Calendar, ChannelDef, Fare, FarePlan, HolidayReact, MatchReact, PriceTier, ReactOn, SeasonReact,
    StartDay, TakeTier, TierDef, Tiers, WeatherReact,
};

/// 仓库里的默认配置（带注释的 JSON）。
pub const DEFAULT_JSONC: &str = include_str!("../../../../../config/games/daijia.jsonc");

/// 全部玩法数值。字段分组即配置文件里的顶层键。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub economy: Economy,
    pub ops: Ops,
    pub equipment: Equipment,
    pub staff: Staff,
    pub system: System,
    pub refill: Refill,
    pub night: Night,
    pub roads: Roads,
    pub demand: Demand,
    pub orders: Orders,
    pub drivers: Drivers,
    pub dispatch: Dispatch,
    pub incident: Incident,
    pub accident: Accident,
    pub return_trip: ReturnTrip,
    pub lawsuit: Lawsuit,
    pub alliance: Alliance,
    pub rivals: Rivals,
    pub characters: Characters,
    pub ledger: Ledger,
    pub retention: Retention,
    pub reputation: Reputation,
    pub platform: Platform,
    pub chapters: Chapters,
    pub contracts: Contracts,
    pub chapter_events: ChapterEvents,
    /// 代驾责任险（历史线任务 18）。
    pub insurance: Insurance,
    pub narrative: Narrative,
    pub fare: Fare,
    pub tiers: Tiers,
    pub calendar: Calendar,
    pub title: Title,
    /// 纪年里的当天头条（era；任务 17）。
    #[serde(default)]
    pub headlines: Vec<Headline>,
    /// 通关大事记（任务 20）。
    pub chronicle: ChronicleCfg,
}

/// 装好的配置和它的哈希。
struct Installed {
    cfg: Config,
    canonical: String,
    /// 剧本配置自己的哈希（不含城市部分）。
    game_hash: String,
    /// 对外只有一个合成哈希：fnv1a64(city_hash + ":" + game_hash)。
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

/// 解析一份配置：缺的字段用默认配置补，未知字段 / 类型不对 / 越界都报错。
/// `label` 只用在错误信息里（文件名之类）。
pub fn parse(label: &str, jsonc: &str) -> Result<Config, String> {
    let mut base = parse_value("内置默认配置", DEFAULT_JSONC)?;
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

const GROUPS: &[&str] = &[
    "economy", "ops", "equipment", "staff", "system", "refill", "night", "roads", "demand", "orders", "drivers", "dispatch", "incident", "accident",
    "return_trip", "lawsuit", "alliance", "rivals", "characters", "ledger", "retention", "reputation", "platform", "chapters", "contracts", "chapter_events", "insurance", "narrative", "fare", "tiers",
    "calendar", "title", "headlines", "chronicle",
];

fn check_group(label: &str, g: &str, v: &serde_json::Value) -> Result<(), String> {
    macro_rules! chk {
        ($t:ty) => {
            serde_json::from_value::<$t>(v.clone()).map(|_| ()).map_err(|e| format!("{label}：配置组 `{g}`：{e}"))
        };
    }
    match g {
        "economy" => chk!(Economy),
        "ops" => chk!(Ops),
        "equipment" => chk!(Equipment),
        "staff" => chk!(Staff),
        "system" => chk!(System),
        "refill" => chk!(Refill),
        "night" => chk!(Night),
        "roads" => chk!(Roads),
        "demand" => chk!(Demand),
        "orders" => chk!(Orders),
        "drivers" => chk!(Drivers),
        "dispatch" => chk!(Dispatch),
        "incident" => chk!(Incident),
        "accident" => chk!(Accident),
        "return_trip" => chk!(ReturnTrip),
        "lawsuit" => chk!(Lawsuit),
        "alliance" => chk!(Alliance),
        "rivals" => chk!(Rivals),
        "characters" => chk!(Characters),
        "ledger" => chk!(Ledger),
        "retention" => chk!(Retention),
        "reputation" => chk!(Reputation),
        "platform" => chk!(Platform),
        "chapters" => chk!(Chapters),
        "contracts" => chk!(Contracts),
        "chapter_events" => chk!(ChapterEvents),
        "narrative" => chk!(Narrative),
        "fare" => chk!(Fare),
        "tiers" => chk!(Tiers),
        "calendar" => chk!(Calendar),
        "title" => chk!(Title),
        "headlines" => chk!(std::vec::Vec<Headline>),
        _ => Ok(()),
    }
}

fn hash_of(cfg: &Config) -> (String, String) {
    let canonical = serde_json::to_string(cfg).expect("配置序列化");
    let hash = format!("{:016x}", simcore::hash::fnv1a64(canonical.as_bytes()));
    (canonical, hash)
}

/// 对外唯一的合成哈希：fnv1a64(city_hash + ":" + game_hash)，16 位十六进制。
fn composite_hash(city_hash: &str, game_hash: &str) -> String {
    format!("{:016x}", simcore::hash::fnv1a64(format!("{city_hash}:{game_hash}").as_bytes()))
}

fn make(cfg: Config, implicit_default: bool) -> Installed {
    let (canonical, game_hash) = hash_of(&cfg);
    let hash = composite_hash(city::config::config_hash(), &game_hash);
    Installed { cfg, canonical, game_hash, hash, implicit_default }
}

/// 只校验玩法配置文本（JSONC），不安装到全局。成功返回合成配置哈希
/// （城市部分按当前进程生效的城市配置算），失败返回错误列表。
pub fn validate_jsonc(jsonc_text: &str) -> Result<String, Vec<String>> {
    let cfg = parse("games/daijia.jsonc", jsonc_text).map_err(|e| vec![e])?;
    let (_canonical, game_hash) = hash_of(&cfg);
    Ok(composite_hash(city::config::config_hash(), &game_hash))
}

/// 导出玩法配置的 JSON Schema（仅服务端 `schema` 特性启用）。
#[cfg(feature = "schema")]
pub fn json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Config)).expect("Config schema 序列化")
}

/// 装一份配置（整个进程只能装一次）。返回哈希。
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
                Err("配置装得太晚：sim 已经在用内置默认配置跑过了，必须在第一次调用 sim 之前装配置".to_string())
            } else {
                Err(format!("已经装过另一份配置（哈希 {}），同一进程不能换配置", cur.hash))
            }
        }
    }
}

/// 显式装内置默认配置（check / 测试 / 平衡回归用）。
pub fn install_default() -> Result<String, String> {
    install("内置默认配置", DEFAULT_JSONC)
}

/// 装城市和剧本两份配置（服务端和 wasm 用）：`city_jsonc` / `game_jsonc` 是带注释的 JSON 文本，
/// 传 `None` 用编译进二进制的默认值。返回合成哈希 [`config_hash`]。
/// 任意一份装不上（JSON 错、字段错、越界）都整体失败。城市那份先装：合成哈希在装剧本时合成。
pub fn install_all(city_jsonc: Option<&str>, game_jsonc: Option<&str>) -> Result<String, String> {
    match city_jsonc {
        Some(c) => city::config::install("city.jsonc", c)?,
        None => city::config::install_default()?,
    };
    match game_jsonc {
        Some(g) => install("games/daijia.jsonc", g)?,
        None => install_default()?,
    };
    Ok(config_hash().to_string())
}

fn installed() -> &'static Installed {
    #[cfg(target_arch = "wasm32")]
    {
        INSTALLED
            .get()
            .expect("玩法配置还没加载：必须先调用 install_config(city, game) 装上两份配置，再使用 sim")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        INSTALLED.get_or_init(|| {
            let cfg = parse("内置默认配置", DEFAULT_JSONC).expect("仓库里的默认配置必须合法");
            make(cfg, true)
        })
    }
}

/// 当前生效的玩法配置。原生端没装过就用内置默认配置；wasm 端没装会直接报错。
pub fn cfg() -> &'static Config {
    &installed().cfg
}

/// 当前配置的合成哈希（fnv1a64(city_hash + ":" + game_hash)，16 位十六进制）。两端必须一样。
pub fn config_hash() -> &'static str {
    &installed().hash
}

/// 剧本配置自己的哈希（不含城市部分）。对外校验只用 [`config_hash`]。
pub fn game_config_hash() -> &'static str {
    &installed().game_hash
}

/// 当前剧本配置的规范化 JSON（合并默认值之后的完整配置；城市那份用 [`city::config::config_canonical_json`]）。
pub fn config_canonical_json() -> &'static str {
    &installed().canonical
}

impl Config {
    /// 数值合法性检查：概率在 0..=1、区间不倒挂、数组长度对得上等。
    pub fn validate(&self) -> Result<(), String> {
        tables::validate(self)?;
        groups::validate(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses_and_roundtrips() {
        let c = parse("默认", DEFAULT_JSONC).expect("默认配置合法");
        assert_eq!(&c, cfg());
        // 规范化 JSON 再解析一遍，结果和哈希都不变
        let canon = serde_json::to_string(&c).unwrap();
        let again = parse("canon", &canon).expect("规范化 JSON 也能解析");
        assert_eq!(again, c);
        assert_eq!(serde_json::to_string(&again).unwrap(), canon);
    }

    #[test]
    fn comments_are_stripped_but_not_inside_strings() {
        let s = strip_comments("{ \"a\": \"x // y\", // 尾注释\n \"b\": 1 /* 块\n注释 */ }");
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["a"], "x // y");
        assert_eq!(v["b"], 1);
    }

    #[test]
    fn partial_file_falls_back_to_defaults_for_missing_fields() {
        let c = parse("局部", r#"{ "economy": { "hire_cost": 777 } }"#).unwrap();
        assert_eq!(c.economy.hire_cost, 777);
        // 没写的字段取默认
        assert_eq!(c.economy.ads_cost, cfg().economy.ads_cost);
        assert_eq!(c.alliance.channels, cfg().alliance.channels);
    }

    #[test]
    fn unknown_field_and_group_are_rejected_with_location() {
        let e = parse("坏文件.jsonc", r#"{ "economy": { "hire_cots": 1 } }"#).unwrap_err();
        assert!(e.contains("坏文件.jsonc") && e.contains("economy") && e.contains("hire_cots"), "{e}");
        let e = parse("x", r#"{ "econmy": {} }"#).unwrap_err();
        assert!(e.contains("econmy"), "{e}");
    }

    #[test]
    fn kernel_groups_are_validated() {
        let e = parse("x", r#"{ "demand": { "curves": [{"zone": "park", "w": 1.0, "c_h": 20.0, "s": 60.0}] } }"#).unwrap_err();
        assert!(e.contains("demand.curves"), "{e}");
        let e = parse("x", r#"{ "demand": { "dow": [{}, {}, {}] } }"#).unwrap_err();
        assert!(e.contains("demand.dow"), "{e}");
        let e = parse("x", r#"{ "demand": { "summer": { "moon": {"dc": 1.0} } } }"#).unwrap_err();
        assert!(e.contains("demand.summer.moon"), "{e}");
        let e = parse("x", r#"{ "orders": { "vip_p": 1.5 } }"#).unwrap_err();
        assert!(e.contains("orders.vip_p"), "{e}");
        let e = parse("x", r#"{ "drivers": { "ebike_mult": 0.0 } }"#).unwrap_err();
        assert!(e.contains("drivers.ebike_mult"), "{e}");
        let e = parse("x", r#"{ "return_trip": { "offline_share": 2.0 } }"#).unwrap_err();
        assert!(e.contains("return_trip.offline_share"), "{e}");
        // 局部覆盖嵌套组：只改一个字段，其余照默认
        let c = parse("x", r#"{ "ops": { "effects": { "peak_bonus": 5.0 } } }"#).unwrap();
        assert_eq!(c.ops.effects.peak_bonus, 5.0);
        assert_eq!(c.ops.effects.shuttle_away, cfg().ops.effects.shuttle_away);
    }

    #[test]
    fn wrong_type_and_bad_json_are_rejected() {
        let e = parse("x", r#"{ "economy": { "hire_cost": "很贵" } }"#).unwrap_err();
        assert!(e.contains("economy"), "{e}");
        let e = parse("x", "{ 这不是 json ").unwrap_err();
        assert!(e.contains("JSON 格式错误"), "{e}");
        assert!(parse("x", "[]").is_err());
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        let e = parse("x", r#"{ "accident": { "trip_base_p": 1.5 } }"#).unwrap_err();
        assert!(e.contains("accident.trip_base_p"), "{e}");
        let e = parse("x", r#"{ "night": { "night_end": 1700 } }"#).unwrap_err();
        assert!(e.contains("night"), "{e}");
        // 道路物理（level_cost / level_at / epoch_min）搬去了 city::config，这里只留剧本的权重和加压
        let e = parse("x", r#"{ "roads": { "zone_weight": { "food": -0.5 } } }"#).unwrap_err();
        assert!(e.contains("roads.zone_weight.food"), "{e}");
        let e = parse("x", r#"{ "roads": { "burst_add": -1.0 } }"#).unwrap_err();
        assert!(e.contains("roads.burst_add"), "{e}");
        // 搬走的字段成了未知字段
        let e = parse("x", r#"{ "roads": { "level_cost": [10, 13, 17, 25] } }"#).unwrap_err();
        assert!(e.contains("level_cost"), "{e}");
        let e = parse("x", r#"{ "night": { "km_per_tile": 0.3 } }"#).unwrap_err();
        assert!(e.contains("km_per_tile"), "{e}");
        let e = parse("x", r#"{ "fare": { "takes": [] } }"#).unwrap_err();
        assert!(e.contains("takes"), "{e}");
    }

    #[test]
    fn dispatch_group_defaults_and_validation() {
        let d = &cfg().dispatch;
        assert_eq!(d.batch_win, 1.0);
        assert_eq!(d.surge_levels, vec![1.0, 1.1, 1.2, 1.3, 1.5]);
        assert!(d.surge_cap_options.contains(&d.surge_cap_default));
        // 档位必须从 1.0 起严格递增
        let bad = r#"{ "dispatch": { "surge_levels": [1.0, 1.3, 1.2] } }"#;
        assert!(parse("坏档位", bad).unwrap_err().contains("dispatch.surge_levels"));
        // 默认上限必须在可选项里
        let bad2 = r#"{ "dispatch": { "surge_cap_default": 1.4 } }"#;
        assert!(parse("坏上限", bad2).unwrap_err().contains("dispatch.surge_cap_default"));
        // 窗长必须为正、且是 0.25（tick）的整数倍
        let bad3 = r#"{ "dispatch": { "batch_win": 0.3 } }"#;
        assert!(parse("坏窗长", bad3).unwrap_err().contains("dispatch.batch_win"));
        // 偏远单公里线不能是负数（疲劳率已并入 drivers 组，不在这里配）
        let bad4 = r#"{ "dispatch": { "remote_km": -1.0 } }"#;
        assert!(parse("坏偏远线", bad4).unwrap_err().contains("dispatch.remote_km"));
        // 上线时长不能是负数、班次时长必须为正
        let bad5 = r#"{ "night": { "ramp_up_min": -1.0 } }"#;
        assert!(parse("坏上线曲线", bad5).unwrap_err().contains("night.ramp_up_min"));
        let bad6 = r#"{ "night": { "shift_min": 0.0 } }"#;
        assert!(parse("坏班次", bad6).unwrap_err().contains("night.shift_min"));
    }

    #[test]
    fn staff_and_system_groups_defaults_and_validation() {
        let c = cfg();
        assert_eq!(c.staff.manager_setup_cost, 6000);
        assert_eq!(c.staff.manager_span, 8);
        assert_eq!(c.staff.case_weight.heavy_accident, 5);
        assert_eq!(c.system.fee_tiers, vec![[0.0, 0.3], [1500.0, 0.4], [3000.0, 2.9]]);
        assert!(!c.equipment.costs.contains_key("manager"));
        // 档位起点必须从 0 起、严格递增
        let e = parse("x", r#"{ "system": { "fee_tiers": [[100, 0.6], [1500, 1.0]] } }"#).unwrap_err();
        assert!(e.contains("system.fee_tiers"), "{e}");
        let e = parse("x", r#"{ "system": { "fee_tiers": [[0, 0.6], [1500, 1.0], [1500, 1.5]] } }"#).unwrap_err();
        assert!(e.contains("system.fee_tiers"), "{e}");
        let e = parse("x", r#"{ "system": { "fee_tiers": [] } }"#).unwrap_err();
        assert!(e.contains("system.fee_tiers"), "{e}");
        // 管理半径、客服处理量、升级晚数都不能是 0
        let e = parse("x", r#"{ "staff": { "manager_span": 0 } }"#).unwrap_err();
        assert!(e.contains("staff.manager_span"), "{e}");
        let e = parse("x", r#"{ "staff": { "cs_cases": 0 } }"#).unwrap_err();
        assert!(e.contains("staff.cs_cases"), "{e}");
        let e = parse("x", r#"{ "staff": { "escalate_nights": 0 } }"#).unwrap_err();
        assert!(e.contains("staff.escalate_nights"), "{e}");
        let e = parse("x", r#"{ "staff": { "manager_wage": -1 } }"#).unwrap_err();
        assert!(e.contains("staff.manager_wage"), "{e}");
        let e = parse("x", r#"{ "staff": { "case_weight": { "complaint": 0 } } }"#).unwrap_err();
        assert!(e.contains("staff.case_weight"), "{e}");
        // 局部覆盖：只改一个字段，其余照默认
        let c = parse("x", r#"{ "staff": { "manager_span": 10 }, "system": { "heat_per_order": 0.5 } }"#).unwrap();
        assert_eq!(c.staff.manager_span, 10);
        assert_eq!(c.staff.manager_wage, cfg().staff.manager_wage);
        assert_eq!(c.system.heat_per_order, 0.5);
    }

    #[test]
    fn overriding_one_number_changes_hash_and_channel_fee() {
        let base = parse("默认", DEFAULT_JSONC).unwrap();
        let mut over = base.clone();
        over.alliance.channels[0].cost = 1234;
        let h = |c: &Config| simcore::hash::fnv1a64(serde_json::to_string(c).unwrap().as_bytes());
        assert_ne!(h(&base), h(&over));
        // 渠道默认签约费 5000，结盟费 2500（价格分支定的值）
        assert!(base.alliance.channels.iter().all(|c| c.cost == 5000));
        assert_eq!(base.alliance.alliance_fee, 2500);
    }

    #[test]
    fn rivals_and_platform_late_competition_defaults_and_validation() {
        let c = cfg();
        // rivals 默认值校验
        assert_eq!(c.rivals.share_from, 0.25);
        assert_eq!(c.rivals.share_to, 0.45);
        assert_eq!(c.rivals.leader_bonus, 0.2);
        assert_eq!(c.rivals.act_threat_k, 0.8);
        assert_eq!(c.rivals.act_p_cap, 0.95);
        assert_eq!(c.rivals.target_threat, 0.6);
        assert_eq!(c.rivals.gang_threat, 0.8);
        assert_eq!(c.rivals.gang_p, 0.3);
        assert_eq!(c.rivals.follow_fare, 0.88);
        assert_eq!(c.rivals.service_rate, 4.6);
        assert_eq!(c.rivals.loyal_sub, 4);
        assert_eq!(c.rivals.war_burn, 400);
        assert_eq!(c.rivals.war_exit_cash, 1000);
        assert_eq!(c.rivals.war_max_nights, 10);
        assert_eq!(c.rivals.war_cooldown, 14);
        assert_eq!(c.rivals.poach_targets, 3);
        assert_eq!(c.rivals.retain_bonus, 300);
        assert_eq!(c.rivals.poach_leave_base, 0.5);
        assert_eq!(c.rivals.poach_leave_per_morale, 0.01);
        assert_eq!(c.rivals.poach_leave_gold_bonus, 0.1);
        assert_eq!(c.rivals.poach_leave_range, [0.1, 0.8]);
        assert_eq!(c.rivals.entrant_gap_weeks, 6);
        assert_eq!(c.rivals.entrant_cash, [20000, 40000]);
        assert_eq!(c.rivals.entrant_promo_nights, 4);
        assert!(!c.rivals.entrant_names.is_empty());
        assert_eq!(c.rivals.independent_rivals_range, [2, 4]);

        // rivals helper 计算验证
        assert!((c.rivals.calc_threat(0.22, false) - 0.0).abs() < 1e-9);
        assert!((c.rivals.calc_threat(0.45, true) - 1.0).abs() < 1e-9);
        assert!((c.rivals.calc_act_p(0.0) - c.rivals.act_p).abs() < 1e-9);
        assert!((c.rivals.calc_act_p(1.0) - 0.95).abs() < 1e-9);
        // 士气 50 的普通司机离职率 = 0.5
        assert!((c.rivals.calc_poach_leave_p(50, false, 1.0) - 0.5).abs() < 1e-9);
        // 士气 90 的黄金司机离职率 = 0.5 - 0.4 - 0.1 = 0.0 -> clamp 到 0.1
        assert!((c.rivals.calc_poach_leave_p(90, true, 1.0) - 0.1).abs() < 1e-9);

        // platform 默认值校验

        // rivals 非法值拦截
        let e = parse("x", r#"{ "rivals": { "share_from": 0.5, "share_to": 0.4 } }"#).unwrap_err();
        assert!(e.contains("share_from"), "{e}");
        let e = parse("x", r#"{ "rivals": { "service_rate": 6.0 } }"#).unwrap_err();
        assert!(e.contains("service_rate"), "{e}");
        let e = parse("x", r#"{ "rivals": { "war_burn": 0 } }"#).unwrap_err();
        assert!(e.contains("war_burn"), "{e}");
        let e = parse("x", r#"{ "rivals": { "poach_leave_range": [0.8, 0.2] } }"#).unwrap_err();
        assert!(e.contains("poach_leave_range"), "{e}");
        let e = parse("x", r#"{ "rivals": { "entrant_names": [] } }"#).unwrap_err();
        assert!(e.contains("entrant_names"), "{e}");

        // platform 非法值拦截
        let e = parse("x", r#"{ "platform": { "waves": [ { "key": "w", "name": "W", "enter": {"y":6,"m":10,"d":1}, "ebb": {"y":6,"m":7,"d":1}, "walkin_mult_by_week": [0.8], "walkin_mult_after": 0.9, "snatch_p": 0, "snatch_p_squat": 0, "morale_delta_subsidy": 0, "morale_delta_ebb": 0, "subsidy_event_p": 0, "ebb_event_p": 0 } ] } }"#).unwrap_err();
        assert!(e.contains("进场日必须早于停补日"), "{e}");
    }

    #[test]
    fn hash_is_stable_hex() {
        let h = config_hash();
        assert_eq!(h.len(), 16);
        assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(h, config_hash());
    }

    #[test]
    fn config_hash_is_the_composite_of_city_and_game() {
        // 对外唯一哈希 = fnv1a64(city_hash + ":" + game_hash)
        let expect = composite_hash(city::config::config_hash(), game_config_hash());
        assert_eq!(config_hash(), expect);
        // 城市部分来自 city::config 的当前值
        assert_eq!(city::config::config_hash().len(), 16);
        // 城市配置变化会改变合成哈希
        let other = composite_hash("0123456789abcdef", game_config_hash());
        assert_ne!(config_hash(), other);
    }
}

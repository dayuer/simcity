//! 人物与记忆系统（W8 / DS-233，《江城第一》第 5 节）。
//! - 有名有姓有脾气的老司机、调度员小周、对手老板、平台地区经理宋明远、合作饭店陈老板。
//! - 记忆跨周保存在 `State.memories` 中；被开除的司机记入 `State.departed_drivers`，
//!   几周后会被同城对手招走并出现在对手事件与新闻中；帮过的饭店会在双周续约时给优惠。

use crate::config::cfg;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use simcore::rng::Rng;
use crate::types::{Driver, State};

pub const DISPATCHER_NAME: &str = "小周";
pub const PLATFORM_MANAGER_NAME: &str = "宋明远";
pub const MERCHANT_BOSS_NAME: &str = "陈老板（聚福楼）";


/// 司机脾气性格（决定对话口吻）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DriverTemper {
    /// 稳重老练，嘴上不说心里有数。
    #[default]
    Steady,
    /// 爆脾气，受不了委屈但讲义气。
    Hothead,
    /// 精明算账，最看重时薪和抽成。
    Sharp,
    /// 热心肠，爱带新人也爱护熟客。
    Warm,
}

/// 按司机 id 确定性分配脾气，与开局四位老司机人设对齐。
pub fn temper_for_driver(id: u32) -> DriverTemper {
    match id % 4 {
        1 => DriverTemper::Steady,
        2 => DriverTemper::Sharp,
        3 => DriverTemper::Hothead,
        _ => DriverTemper::Warm,
    }
}

pub fn temper_label(t: DriverTemper) -> &'static str {
    match t {
        DriverTemper::Steady => "稳重老练",
        DriverTemper::Hothead => "直爽爆脾气",
        DriverTemper::Sharp => "精明算账",
        DriverTemper::Warm => "热心肠",
    }
}

/// 对手公司老板名字。
pub fn rival_boss_name(rival_id: &str) -> &'static str {
    match rival_id {
        "jbkp" => "赵大勇",
        "jisu" => "刘振东",
        "xingtu" => "林志远",
        _ => "王老板",
    }
}

/// 司机离队原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DepartureReason {
    Fired,
    Poached,
    Quit,
}

/// 离队司机档案（用于跨周追踪「开除的人去了对手家」）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DepartedDriver {
    pub id: u32,
    pub name: String,
    pub stars: f64,
    pub orders: u32,
    pub reason: DepartureReason,
    pub day_left: u32,
    pub rival_id: Option<String>,
    pub joined_rival_day: Option<u32>,
    #[serde(default)]
    pub reported: bool,
}

/// 某位人物对玩家的记忆与态度（跨周保存）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PersonMemory {
    pub id: String,
    pub name: String,
    pub role: String,
    /// 好感度（-100..=100）。
    pub affinity: i32,
    /// 近期记住的关键事件标签（最多保留 6 条，新的在前）。
    pub tags: Vec<String>,
    pub last_day: u32,
    pub last_note: String,
}

/// 开局初始化核心人物记忆台账。
pub fn initial_memories() -> BTreeMap<String, PersonMemory> {
    let mut m = BTreeMap::new();
    m.insert(
        "zhou".into(),
        PersonMemory {
            id: "zhou".into(),
            name: DISPATCHER_NAME.into(),
            role: "调度员".into(),
            affinity: 10,
            tags: vec!["第1天跟着老板创业".into()],
            last_day: 1,
            last_note: "刚拉起四名司机，今晚准备开张。".into(),
        },
    );
    m.insert(
        "merchant:jufu".into(),
        PersonMemory {
            id: "merchant:jufu".into(),
            name: MERCHANT_BOSS_NAME.into(),
            role: "合作商户".into(),
            affinity: 0,
            tags: Vec::new(),
            last_day: 1,
            last_note: "餐饮街老饭店，看重代驾是不是帮店里兜底。".into(),
        },
    );
    for (rid, rname) in [
        ("jbkp", "江北快跑"),
        ("jisu", "极速代驾"),
        ("xingtu", "星途代驾"),
    ] {
        let boss = rival_boss_name(rid);
        m.insert(
            format!("rival:{rid}"),
            PersonMemory {
                id: format!("rival:{rid}"),
                name: format!("{boss}（{rname}）"),
                role: "对手老板".into(),
                affinity: 0,
                tags: Vec::new(),
                last_day: 1,
                last_note: "同城同行，各跑各的片区。".into(),
            },
        );
    }
    m
}

/// 更新或新建一条人物记忆。
pub fn record_memory(
    st: &mut State,
    id: &str,
    name: &str,
    role: &str,
    delta: i32,
    tag: impl Into<String>,
    note: impl Into<String>,
) {
    let day = st.day;
    let tag_str = tag.into();
    let note_str = note.into();
    let entry = st
        .memories
        .entry(id.to_string())
        .or_insert_with(|| PersonMemory {
            id: id.to_string(),
            name: name.to_string(),
            role: role.to_string(),
            affinity: 0,
            tags: Vec::new(),
            last_day: day,
            last_note: String::new(),
        });
    entry.name = name.to_string();
    entry.role = role.to_string();
    entry.affinity = (entry.affinity + delta).clamp(-100, 100);
    entry.last_day = day;
    entry.last_note = note_str;
    if !tag_str.is_empty() {
        entry.tags.insert(0, tag_str);
        if entry.tags.len() > cfg().characters.memory_tags_max {
            entry.tags.truncate(cfg().characters.memory_tags_max);
        }
    }
}

/// 记录离队司机（开除、被挖角、自主离职）。
pub fn record_departed_driver(st: &mut State, d: &Driver, reason: DepartureReason) {
    st.departed_drivers.push(DepartedDriver {
        id: d.id,
        name: d.name.clone(),
        stars: d.stars,
        orders: d.orders,
        reason,
        day_left: st.day,
        rival_id: None,
        joined_rival_day: None,
        reported: false,
    });
    let (delta, tag, note) = match reason {
        DepartureReason::Fired => (
            -40,
            format!("第{}天被开除", st.day),
            "心里憋着一口气，转身就去打听同行行情。".to_string(),
        ),
        DepartureReason::Poached => (
            -15,
            format!("第{}天被同行挖走", st.day),
            "嫌这边单少或待遇不够，跳槽去了别家。".to_string(),
        ),
        DepartureReason::Quit => (
            -20,
            format!("第{}天离职走人", st.day),
            "士气耗尽，摘下工牌不干了。".to_string(),
        ),
    };
    record_memory(
        st,
        &format!("driver:{}", d.id),
        &d.name,
        "离队司机",
        delta,
        tag,
        note,
    );
}

/// 每晚检查：被开除的司机在之后几周（>= FIRED_TO_RIVAL_DAYS）投靠某家活跃对手，
/// 增加对手司机数并在对手动态里刷出事件。
pub fn step_departed_drivers_to_rivals(st: &mut State, rng: &mut Rng) -> Vec<String> {
    let mut events = Vec::new();
    let active_rivals: Vec<usize> = st
        .rivals
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.acquired)
        .map(|(i, _)| i)
        .collect();
    if active_rivals.is_empty() {
        return events;
    }

    let day = st.day;
    let mut joined: Vec<(usize, String, String, String, u32)> = Vec::new();
    for dep in &mut st.departed_drivers {
        if dep.reason == DepartureReason::Fired
            && dep.rival_id.is_none()
            && day >= dep.day_left + cfg().characters.fired_to_rival_days
        {
            let ri = active_rivals[rng.js_below(active_rivals.len() as u32) as usize];
            let r = &mut st.rivals[ri];
            r.drivers += 1;
            dep.rival_id = Some(r.id.clone());
            dep.joined_rival_day = Some(day);
            dep.reported = true;
            joined.push((ri, r.id.clone(), r.name.clone(), dep.name.clone(), dep.day_left));
        }
    }

    for (_ri, rid, rname, dname, day_left) in joined {
        let boss = rival_boss_name(&rid);
        let msg = format!(
            "【旧将倒戈】第{day_left}天被你开除的「{dname}」转投「{rname}」（老板{boss}），帮对手抢熟客单！"
        );
        events.push(msg.clone());
        st.rival_news.insert(0, format!("第{day}晚：{msg}"));
        if st.rival_news.len() > cfg().rivals.rival_news_max {
            st.rival_news.truncate(cfg().rivals.rival_news_max);
        }
        record_memory(
            st,
            &format!("rival:{rid}"),
            &format!("{boss}（{rname}）"),
            "对手老板",
            -8,
            format!("第{day}天收留你开除的{dname}"),
            format!("「你开除的{dname}现在在我们车队跑得挺欢，多谢相让。」"),
        );
    }

    events
}

/// 计算并写入商户续约优惠记忆，不直接改动 `cash`，供夜间与独立单测复用。
pub(crate) fn settle_merchant_renewal(st: &mut State) -> Option<(i64, String)> {
    let has_partner = st.ops.get("partner_food").copied().unwrap_or(false)
        || st.ops.get("partner_night").copied().unwrap_or(false);
    if !has_partner || st.merchant_helped == 0 || st.day <= 1 || !st.day.is_multiple_of(14) {
        return None;
    }
    let bonus = (i64::from(st.merchant_helped) * 150).min(450);
    let day = st.day;
    record_memory(
        st,
        "merchant:jufu",
        MERCHANT_BOSS_NAME,
        "合作商户",
        6,
        format!("第{day}天续约优惠¥{bonus}"),
        format!("「上次多亏你帮店里兜着难缠客人，这期续约给你让利 ¥{bonus}！」"),
    );
    let msg = format!(
        "【商户续约】聚福楼陈老板记得你帮过忙，续约时主动给返佣优惠 ¥{bonus}。"
    );
    Some((bonus, msg))
}

/// 每 14 天商户续约日：若此前在事件里帮过饭店老板兜底，陈老板续约时给优惠返现（单独调用时记入白天现金流）。
pub fn step_merchant_renewal(st: &mut State) -> Option<String> {
    let (bonus, msg) = settle_merchant_renewal(st)?;
    st.record_day_cash(crate::ledger::CashCat::Events, bonus);
    Some(msg)
}

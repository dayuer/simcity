//! 大平台按日期进场（历史线 D6）：
//! - **市场台阶** `platform.market`：飞鸽代驾是常驻的自营平台，从进场日起生效，
//!   压低全城散客单量、按 `poach_p` 挖人；江城八年起抽成 15% → 20%，挖人概率相应降低。
//! - **补贴波** `platform.waves`：快马（江城六年 7/28 进场、10/1 停补）和万象（第 5 章）
//!   各有一段窗口，每个波只有一轮（多轮补贴战已删）。
//!
//! 抢单概率、士气冲击、挖人事件概率都从所在波读。

use crate::config::cfg;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use simcore::rng::Rng;
use crate::types::{MorningCard, State};

/// 大平台当前阶段（沿用原状态机：没进场 / 补贴中 / 已停补）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlatformPhase {
    #[default]
    PreEntry,
    Subsidy,
    Ebb,
}

/// 江城纪年日期 → 序号（配置日期都经 validate 保证合法）。
fn ord(d: &crate::config::Ymd) -> u32 {
    city::calendar::ordinal(d.y, d.m, d.d).expect("validate 保证 platform 日期合法")
}

/// 当前日期生效的市场台阶（从 `from` 起生效，取日期最近的一档）。
pub fn market_step(st: &State) -> Option<&'static crate::config::MarketStep> {
    cfg()
        .platform
        .market
        .iter()
        .rev()
        .find(|m| st.date >= ord(&m.from))
}

/// 市场台阶对全城散客单量的倍率（没有生效台阶 = 1.0）。
/// 自己做了叫单小程序（第 2 章「三条路」之一）回补一部分：加回 `app_recover`，最多补到 1.0（任务 15）。
pub fn market_walkin_mult(st: &State) -> f64 {
    let m = market_step(st).map_or(1.0, |m| m.walkin_mult);
    if st.own_app {
        (m + cfg().chapter_events.fork.app_recover).min(1.0)
    } else {
        m
    }
}

/// 市场台阶每晚挖走士气最低司机的概率（飞鸽常驻挖人；没有生效台阶 = 0）。
pub fn market_poach_p(st: &State) -> f64 {
    market_step(st).map_or(0.0, |m| m.poach_p)
}

/// 今晚是不是补贴波的事件日（历史线任务 16：快马波窗口内、飞鸽全城免单的周三这类）。
/// 波进场（Subsidy）且日期在事件窗口内、星期对上才算。
pub fn event_day(st: &State) -> Option<&'static crate::config::WaveEventDay> {
    let w = active_wave(st)?;
    if st.platform_phase != PlatformPhase::Subsidy {
        return None;
    }
    let info = crate::calendar::day_info(st);
    let today = st.date;
    w.event_days.iter().find(|ev| {
        info.weekday as u8 == ev.weekday
            && today >= ord(&ev.from)
            && today <= ord(&ev.to)
    })
}

/// 事件日的全城需求倍率（非事件日 = 1.0）。
pub fn event_dem_mult(st: &State) -> f64 {
    event_day(st).map_or(1.0, |ev| ev.dem)
}

/// 事件日自家电话单需求的倍率（分流；非事件日 = 1.0）。
pub fn event_walkin_mult(st: &State) -> f64 {
    event_day(st).map_or(1.0, |ev| ev.walkin)
}

/// 当前日期落在哪个补贴波的窗口里（进场日 ≤ date）。波按进场日升序，取最近一个已进场的。
pub fn active_wave(st: &State) -> Option<&'static crate::config::Wave> {
    cfg().platform.waves.iter().rev().find(|w| st.date >= ord(&w.enter))
}

/// 对手平台抢单概率：只在补贴波窗口里非零（波外不抢单，蹲点抢的单独算）。
pub fn snatch_p(st: &State) -> f64 {
    match (active_wave(st), st.platform_phase) {
        (Some(w), PlatformPhase::Subsidy) => w.snatch_p,
        _ => 0.0,
    }
}

/// 对手平台对蹲守商圈的抢单概率（蹲点的老概率见 night.rs）。
pub fn snatch_p_squat(st: &State) -> f64 {
    match (active_wave(st), st.platform_phase) {
        (Some(w), PlatformPhase::Subsidy) => w.snatch_p_squat,
        _ => 0.0,
    }
}

/// 结合状态返回大平台当前阶段（历史线起阶段只在 `st.platform_phase` 里，不再按天数推导）。
pub fn effective_platform_phase(st: &State) -> PlatformPhase {
    st.platform_phase
}

/// 补贴波对在岗司机士气的每晚冲击（波外为 0）。
pub fn platform_driver_morale_delta_for(st: &State) -> i64 {
    match (active_wave(st), st.platform_phase) {
        (Some(w), PlatformPhase::Subsidy) => w.morale_delta_subsidy,
        (Some(w), PlatformPhase::Ebb) => w.morale_delta_ebb,
        _ => 0,
    }
}

/// 大平台（所在波 + 市场台阶）对全城散客单量的倍率：
/// 波的周倍率（从进场那周起按 7 天一周查表，排完用 walkin_mult_after）
/// × 市场台阶倍率；应对策略修正（跟着烧减半、合纵减 1/3）保留。
pub fn platform_walkin_mult_with_state(st: &State) -> f64 {
    let m = market_walkin_mult(st);
    let Some(w) = active_wave(st) else { return m };
    let base = match st.platform_phase {
        PlatformPhase::PreEntry => return m,
        PlatformPhase::Subsidy => {
            let week = ((st.date.saturating_sub(ord(&w.enter))) / 7) as usize;
            w.walkin_mult_by_week.get(week).copied().unwrap_or(w.walkin_mult_after)
        }
        PlatformPhase::Ebb => w.walkin_mult_after,
    };
    let mut mult = base * m;
    // 应对策略修正
    if st.platform_strategy == Some(0) {
        // 跟着烧：散客单少掉一半（跌幅减半）
        mult = 1.0 - (1.0 - mult) * 0.5;
    } else if st.platform_strategy == Some(3) {
        // 合纵抱团：散客少掉 1/3（跌幅变成 2/3）
        mult = 1.0 - (1.0 - mult) * (2.0 / 3.0);
    }
    mult.clamp(0.1, 1.0)
}

fn push_platform_news(st: &mut State, events: &mut Vec<String>, msg: String) {
    events.push(msg.clone());
    st.platform_news.insert(0, format!("第{}晚：{}", st.day, msg));
    if st.platform_news.len() > cfg().platform.news_max {
        st.platform_news.truncate(cfg().platform.news_max);
    }
}

/// 时代事件的头条（进场 / 停补）。文字的任务 17 搬进配置 `era` 纪年表；这里是过渡写法。
fn push_era_news(
    st: &mut State,
    events: &mut Vec<String>,
    notes: &mut Vec<String>,
    wave_name: &str,
    kind: &str,
) {
    let headline = match kind {
        "enter" => format!(
            "【全城新闻】{wave_name}带着大额补贴杀进江城代驾！散客单明显被抢走，平台还开出保底时薪挖角司机。请在明早拍板应对策略！"
        ),
        _ => format!(
            "【全城新闻】{wave_name}的补贴退潮，抽成上调，散客单与司机、商户开始回流。"
        ),
    };
    events.push(headline.clone());
    notes.push(headline.clone());
    push_platform_news(st, events, headline);
}

/// 日期推进后同步 `st.platform_phase`：波进场出拍板卡，到停补日退潮并结算回流。
/// 一个波走完后，下一个波的进场日到了会先回到 `PreEntry` 再进 `Subsidy`。
pub fn sync_platform_phase(st: &mut State, events: &mut Vec<String>, notes: &mut Vec<String>) {
    let Some(w) = active_wave(st) else { return };
    let p = &cfg().platform;
    // 换波了：回到未进场，旧的叛逃用户就地留在那边（不再回流给上一波）
    if st.platform_wave != w.key {
        st.platform_wave = w.key.clone();
        st.platform_phase = PlatformPhase::PreEntry;
    }

    let enter = ord(&w.enter);
    let ebb = ord(&w.ebb);
    match st.platform_phase {
        PlatformPhase::PreEntry if st.date >= enter && st.date < ebb => {
            st.platform_phase = PlatformPhase::Subsidy;
            st.morning_q.insert(0, MorningCard::PlatformWar { wave: w.key.clone() });
            push_era_news(st, events, notes, &w.name, "enter");
        }
        PlatformPhase::Subsidy if st.date >= ebb => {
            st.platform_phase = PlatformPhase::Ebb;
            // 用户退潮回流：随口碑和平均等车时长浮动（DS-308），其余永久留在平台
            let rating_star = st.rating as f64 / 10.0;
            let return_rate = p.calc_return_share(rating_star, st.avg_pickup);
            let returning = (st.wanxiang_users as f64 * return_rate).round() as i64;
            st.users += returning;
            st.wanxiang_users = 0;
            push_era_news(st, events, notes, &w.name, "ebb");
        }
        _ => {}
    }
}

/// 每晚收工时执行大平台的确定性动态：补贴波内挖人 / 退潮回流；波外飞鸽常驻挖人。
/// 返回（平台动态，narrator 白描句）：动态进平台新闻和夜报，白描只进夜报。
pub fn step_platform_night(st: &mut State, rng: &mut Rng) -> (Vec<String>, Vec<String>) {
    let p = &cfg().platform;
    let mut events = Vec::new();
    let mut narration = Vec::new();
    let wave = active_wave(st);
    let in_wave = matches!((wave, st.platform_phase), (Some(_), PlatformPhase::Subsidy));
    let who = wave.map(|w| w.name.as_str()).unwrap_or("飞鸽代驾");
    // 飞鸽（没有波在窗口里）挖走司机时，夜报多一句白描（历史线任务 15）
    let feige_narrator = if in_wave {
        None
    } else {
        Some(cfg().narrative.narrator.poach_feige.as_str())
    };
    match st.platform_phase {
        PlatformPhase::PreEntry => {
            // 没有波生效：飞鸽常驻挖人（市场台阶的 poach_p 当每晚事件概率）
            if !in_wave {
                if let Some(line) = try_poach(st, rng, market_poach_p(st), p, who, feige_narrator, &mut events) {
                    narration.push(line);
                }
            }
        }
        PlatformPhase::Subsidy => {
            let event_p = if in_wave {
                wave.map(|w| w.subsidy_event_p).unwrap_or(0.0)
            } else {
                market_poach_p(st)
            };
            if let Some(line) = try_poach(st, rng, event_p, p, who, feige_narrator, &mut events) {
                narration.push(line);
            }
        }
        PlatformPhase::Ebb => {
            let event_p = wave.map(|w| w.ebb_event_p).unwrap_or(0.0);
            if rng.frac() < event_p && !st.drivers.is_empty() {
                if let Some((di, _)) = st
                    .drivers
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, d)| d.morale)
                {
                    let dname = st.drivers[di].name.clone();
                    st.drivers[di].morale = (st.drivers[di].morale + p.ebb_return_morale).min(100);
                    push_platform_news(
                        st,
                        &mut events,
                        format!("{who}停补后抽成上升，「{dname}」觉得还是自家公司稳当（士气 +{}）。", p.ebb_return_morale),
                    );
                }
            }
        }
    }
    (events, narration)
}

/// 一次挖人事件：先按 `event_p` 抽中事件，再按 poach_p 抽是否真的挖走士气最低的司机。
/// `narrator` 是挖走时的白描模板（`{name}` 替换成司机名），只进夜报，不进平台新闻。
/// 返回白描行（挖走时才有）。
fn try_poach(
    st: &mut State,
    rng: &mut Rng,
    event_p: f64,
    p: &crate::config::Platform,
    who: &str,
    narrator: Option<&str>,
    events: &mut Vec<String>,
) -> Option<String> {
    if event_p <= 0.0 || rng.frac() >= event_p {
        return None;
    }
    let (di, min_morale) = st
        .drivers
        .iter()
        .enumerate()
        .min_by_key(|(_, d)| d.morale)
        .map(|(i, d)| (i, d.morale))?;
    let dname = st.drivers[di].name.clone();
    if st.drivers.len() > p.poach_min_drivers && min_morale < p.poach_morale_below && rng.frac() < p.poach_p {
        let _ = st.drivers.remove(di);
        st.stat.poached += 1; // 复盘指标 poached（历史线任务 3）
        push_platform_news(st, events, format!("{who}开出保底时薪，挖走了你的司机「{dname}」！"));
        narrator.map(|t| t.replace("{name}", &dname))
    } else {
        st.drivers[di].morale = (st.drivers[di].morale - p.wobble_morale).max(0);
        push_platform_news(st, events, format!("{who}保底时薪宣传让「{dname}」有些动摇（士气 -{}）。", p.wobble_morale));
        None
    }
}

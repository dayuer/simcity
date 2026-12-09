//! 逐 tick 推进（DS-40）：前端每帧 `tick()` 一次、玩家操作随时 `input()`，
//! 最后一 `finish()` 收夜。同样的种子和操作日志，逐 tick 跑完和一次 `run_night`
//! 的结果完全相同（scripts/determinism.mjs 有 50 组用例的比对模式）。
//!
//! 口径（与 run_night 一致）：操作在它所属 tick 的模拟步进之后生效；
//! t 到 28:00 后不再有新的模拟步进，`finish()` 做收工结算（只做一次）。

use crate::config::cfg;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::night::{end_night, step, apply_input, Night, TICKS};
use crate::types::{Input, NightCtx, NightEnd, NightResult, State};

/// 一晚的逐 tick 会话。
pub struct Stepper {
    /// 破产的存档不模拟（run_night 的口径），夜状态为 None。
    n: Option<Night>,
    base: State,
    /// 已完成的 tick 数（0..=TICKS）。
    tick_now: u32,
    applied: u32,
    ignored: u32,
    result: Option<NightResult>,
}

impl Stepper {
    pub fn new(state: &State, ctx: &NightCtx, seed: u32) -> Stepper {
        // 和 run_night_json / apply_command_json 同一口径：先把旧档迁掉（DS-284 的司管岗位），
        // 否则逐 tick 跑和一次跑完对同一份旧档会走出两种结果（determinism.mjs 的第 3 步会红）。
        let mut state = state.clone();
        state.migrate_legacy();
        // 破产或已收购结束的存档不模拟（run_night 的口径）：操作全部计入 ignored，原样返回存档
        Stepper {
            n: if state.bankrupt { None } else { Some(Night::new(state.clone(), ctx.clone(), seed)) },
            base: state,
            tick_now: 0,
            applied: 0,
            ignored: 0,
            result: None,
        }
    }

    /// 推进一个 tick。返回 true 表示到了收工点（28:00），之后 tick 是空操作。
    /// 收工结算不在这里做——留给 `finish()`，让最后一个 tick 的操作还有机会生效。
    pub fn tick(&mut self) -> bool {
        if self.result.is_some() || self.n.is_none() {
            return true;
        }
        if self.tick_now < TICKS {
            step(self.n.as_mut().expect("上面查过"));
            self.tick_now += 1;
        }
        self.n.as_ref().is_some_and(|n| n.t >= cfg().night.night_end as f64)
    }

    /// 当前游戏时间（分钟）。
    pub fn t(&self) -> f64 {
        self.n.as_ref().map_or(1080.0, |n| n.t)
    }

    /// 已完成的 tick 数。
    pub fn tick_index(&self) -> u32 {
        self.tick_now
    }

    /// 当前存档状态的哈希（十六进制，与 state_hash 一致）。
    pub fn state_hash_now(&self) -> String {
        let st = self.n.as_ref().map_or(&self.base, |n| &n.st);
        format!("{:016x}", simcore::hash::state_hash(st))
    }

    /// 应用一条操作（派单/休息/拍板），在 `tick()` 之后调用：操作必须属于刚完成的
    /// 那个 tick。超前、过期、收工后或非法的操作计入 ignored——和 run_night 的口径一致。
    pub fn input(&mut self, inp: &Input) -> bool {
        if self.n.is_none() || self.result.is_some() || inp.tick() + 1 != self.tick_now {
            self.ignored += 1;
            return false;
        }
        let ok = apply_input(self.n.as_mut().expect("上面查过"), inp, self.tick_now);
        if ok {
            self.applied += 1;
        } else {
            self.ignored += 1;
        }
        ok
    }

    /// 收夜（结算只做一次；重复调用返回同一结果）。
    pub fn finish(&mut self) -> NightResult {
        if let Some(r) = &self.result {
            return r.clone();
        }
        // 破产口径：不模拟，ignored 用实收的操作数
        if self.n.is_none() {
            let r = NightResult {
                state: self.base.clone(),
                net: 0,
                done: 0,
                lost: 0,
                applied: 0,
                ignored: self.ignored,
                slot_fares: Vec::new(),
                block_orders: Vec::new(),
                end: NightEnd::Bankrupt,
                summary: crate::types::NightSummary {
                    end: NightEnd::Bankrupt,
                    ..Default::default()
                },
            };
            self.result = Some(r.clone());
            return r;
        }
        let (end, net) = end_night(self.n.as_mut().expect("破产在上面处理过"));
        let (done, lost, slot_fares, block_orders, summary) = {
            let n = self.n.as_ref().expect("夜还在");
            (
                n.stats.done,
                n.stats.lost,
                n.stats.slot_fares.clone(),
                n.stats.block_orders.clone(),
                n.summary.clone(),
            )
        };
        let r = NightResult {
            state: self.n.as_ref().expect("夜还在").st.clone(),
            net,
            done,
            lost,
            applied: self.applied,
            ignored: self.ignored,
            slot_fares,
            block_orders,
            end,
            summary,
        };
        self.result = Some(r.clone());
        r
    }

    /// 给前端渲染的现场快照。
    pub fn snapshot(&self) -> Snapshot {
        let n = self.n.as_ref().expect("破产的存档不会开夜");
        let c = &n.city;
        // 时间窗进度：自由经营恒 1.0；章内 = 已过晚数 ÷ 窗口晚数（历史线任务 8 的时间轴用）
        let in_ch = (n.st.ch as usize) < crate::config::cfg().chapters.list.len();
        let we = if in_ch { crate::rules::chapters::window_end(n.st.ch as usize) } else { 0 };
        let wp = if in_ch {
            let ws = crate::rules::chapters::window_start(n.st.ch as usize);
            let total = (we - ws + 1) as f64;
            let done = (n.st.date.saturating_sub(ws) + 1) as f64;
            (done / total).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Snapshot {
            t: n.t,
            tick: self.tick_now,
            due_end: n.t >= cfg().night.night_end as f64,
            ended: self.result.is_some(),
            cash: n.st.cash,
            rating: n.rating_r,
            done: n.stats.done,
            lost: n.stats.lost,
            weather: format!("{}·{}", season_name(&n.info.season), city_wx_name(n.info.weather)),
            season: crate::calendar::season_key(n.info.season).into(),
            wx: n.info.weather.into(),
            // 天气把夜色加深的程度。
            dark: n.wx.dark,
            // 天气对车速的倍率。
            car: n.wx.car,
            temp: n.temp,
            // 玩家可见的日期：「江城二年 五月二日（三月三十）周一」（给 HUD）。
            date: crate::calendar::format_date(&n.info),
            ch: n.st.ch,
            window_progress: wp,
            ch_name: {
                let c = &crate::config::cfg().chapters;
                c.list.get(n.st.ch as usize).map(|d| d.n.clone()).unwrap_or_else(|| c.free_n.clone())
            },
            window_end: we,
            title: crate::rules::title::title_of(&n.st).to_string(),
            holiday: n.react.name.clone(),
            orders: n
                .orders
                .iter()
                .map(|o| SnapOrder {
                    id: o.id,
                    kind: o.kind.as_str().into(),
                    v_ent: c.lots[o.v].ent,
                    v_name: c.lots[o.v].name.clone(),
                    v_up: c.lots[o.v].up,
                    v_zone: c.lots[o.v].z.as_str().into(),
                    dest_name: o.dest_name.clone(),
                    dest_ent: o.dest_ent,
                    km: o.km,
                    fare: o.fare,
                    pat: o.pat,
                    t0: o.t0,
                    state: o.state.as_str().into(),
                    d: o.d.map(|di| n.st.drivers[n.drivers[di].idx].id),
                    car: o.car,
                })
                .collect(),
            drivers: n
                .drivers
                .iter()
                .map(|d| SnapDriver {
                    id: n.st.drivers[d.idx].id,
                    name: n.st.drivers[d.idx].name.clone(),
                    // 还没到上线时刻的司机不上图（否则会全堆在城边的入口上）
                    state: if d.wait > 0.0 { "off".into() } else { d.state.as_str().into() },
                    path: d.agent.path.clone(),
                    seg: d.agent.seg,
                    frac: d.agent.frac,
                    fat: d.fat,
                    earn: d.earn,
                    trips: d.trips,
                    rest_until: d.rest_until,
                    away_until: d.away_until,
                    order: d.order,
                })
                .collect(),
            dec: n.dec.as_ref().map(|dec| SnapDec {
                k: crate::rules::decisions::DECISIONS[dec.def_idx].k.into(),
                dr: dec.dr.map(|di| n.st.drivers[n.drivers[di].idx].id),
                ord: dec.ord,
                left_min: (dec.t0 + 15.0 - n.last_min).max(0.0),
            }),
            closed: n.paths.closed_tiles(),
            congestion: n.roads.congestion(),
            close_until: n.close_until,
            boost_until: n.boost.map(|b| b.until),
            compete: n.compete,
            accidents: n
                .stats
                .accidents
                .iter()
                .map(|a| SnapAccident {
                    t: a.t,
                    driver: n.st.drivers[n.drivers[a.di].idx].id,
                    heavy: a.heavy,
                    claim: a.claim,
                    tile: a.tile,
                    company: a.company,
                })
                .collect(),
            surge: (0..crate::night::SLOTS as usize)
                .map(|s| crate::night::surge::mult_of_slot(n, s))
                .collect(),
        }
    }
}

/// 今晚已发生的事故（地图标记/弹报用，W4/DS-216）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapAccident {
    /// 事发时刻（游戏分钟）。
    pub t: f64,
    /// 当事司机 id。
    pub driver: u32,
    /// 重事故（伤人）。
    pub heavy: bool,
    /// 定损总额（元）。
    pub claim: i64,
    /// 事发格子。
    pub tile: u32,
    /// 公司自掏（其余层收工结算页看）。
    pub company: i64,
}

/// 渲染用的订单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapOrder {
    pub id: u32,
    pub kind: String,
    /// 场所出入口格子。
    pub v_ent: u32,
    pub v_name: String,
    /// 出入口在地块北面（画气泡用）。
    pub v_up: bool,
    pub v_zone: String,
    pub dest_name: String,
    pub dest_ent: u32,
    pub km: f64,
    pub fare: i64,
    pub pat: f64,
    pub t0: f64,
    pub state: String,
    /// 接单司机 id。
    pub d: Option<u32>,
    pub car: u32,
}

/// 渲染用的司机。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapDriver {
    pub id: u32,
    pub name: String,
    pub state: String,
    /// 剩余路线（格子下标），前端按 seg+frac 插值出像素位置。
    pub path: Vec<u32>,
    pub seg: usize,
    pub frac: f64,
    pub fat: f64,
    pub earn: f64,
    pub trips: u32,
    pub rest_until: f64,
    pub away_until: f64,
    pub order: Option<u32>,
}

/// 等玩家拍板的事件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapDec {
    pub k: String,
    /// 主角司机 id。
    pub dr: Option<u32>,
    /// 当事订单 id（lateCare/breakdown）。
    pub ord: Option<u32>,
    /// 还剩几分钟走默认。
    pub left_min: f64,
}

/// 一帧的现场。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Snapshot {
    pub t: f64,
    pub tick: u32,
    /// 到了收工点（可以停止 tick，等玩家收工）。
    pub due_end: bool,
    /// 已经收工结算。
    pub ended: bool,
    pub cash: i64,
    pub rating: f64,
    pub done: u32,
    pub lost: u32,
    pub weather: String,
    /// 季节 key（画哪个季节的城）。
    pub season: String,
    /// 天气 key（雨雪粒子）。
    pub wx: String,
    pub dark: f64,
    pub car: f64,
    /// 气温区间 [低, 高]。
    pub temp: (i32, i32),
    /// 玩家可见的日期：「江城二年 五月二日（三月三十）周一」。
    pub date: String,
    /// 本章序号（0 基，时间轴用；历史线任务 7）。
    pub ch: u32,
    /// 本章章名（自由经营是 free_n）。
    pub ch_name: String,
    /// 本章窗口最后一晚的日期序号（时间轴「还剩几晚」用）。
    pub window_end: u32,
    /// 本章时间窗进度 0..1（已过晚数 ÷ 窗口晚数；自由经营恒 1.0）。
    pub window_progress: f64,
    /// 成长名号（D11，看板显示）。
    pub title: String,
    pub holiday: Option<String>,
    pub orders: Vec<SnapOrder>,
    pub drivers: Vec<SnapDriver>,
    pub dec: Option<SnapDec>,
    /// 封着的桥面格。
    pub closed: Vec<u32>,
    /// 非畅通的路格：[格子下标, 档位 1–3（缓行 / 拥堵 / 严重）, 通行成本（畅通 = 10）]，按下标升序。
    /// 路况关着时为空。客户端用成本给装饰车流减速，不另存一份数值。
    pub congestion: Vec<(u32, u8, u8)>,
    pub close_until: f64,
    pub boost_until: Option<f64>,
    pub compete: f64,
    /// 今晚已发生的事故（W4/DS-216）。
    pub accidents: Vec<SnapAccident>,
    /// 每个商圈槽当前的溢价倍数（12 项；规格 §5）。
    pub surge: Vec<f64>,
}

/// 季节的显示名（city.jsonc seasons；进程内建一次表）。
fn season_name(k: &city::calendar::Season) -> &'static str {
    static T: std::sync::OnceLock<std::collections::BTreeMap<&'static str, &'static str>> = std::sync::OnceLock::new();
    let map = T.get_or_init(|| {
        city::config::cfg()
            .seasons
            .iter()
            .map(|s| {
                let k: &'static str = Box::leak(s.k.clone().into_boxed_str());
                let v: &'static str = Box::leak(s.n.clone().into_boxed_str());
                (k, v)
            })
            .collect()
    });
    let key = crate::calendar::season_key(*k);
    map.get(key).copied().unwrap_or(key)
}

/// 天气的显示名（city.jsonc weather；进程内建一次表）。
fn city_wx_name(key: &str) -> &'static str {
    static T: std::sync::OnceLock<std::collections::BTreeMap<&'static str, &'static str>> = std::sync::OnceLock::new();
    let map = T.get_or_init(|| {
        city::config::cfg()
            .weather
            .iter()
            .map(|w| {
                let k: &'static str = Box::leak(w.key.clone().into_boxed_str());
                let v: &'static str = Box::leak(w.n.clone().into_boxed_str());
                (k, v)
            })
            .collect()
    });
    map.get(key).copied().unwrap_or("sun")
}

#[cfg(test)]
mod tests {
    use super::*;
    use simcore::hash::state_hash;
    use crate::night::run_night;
    use crate::types::new_state;

    fn ctx() -> NightCtx {
        NightCtx { owned_slots: vec![], fare_bonus_pct: 0 }
    }

    /// 和 run_night 同口径重放：先按列表顺序做同样的乱序/越界预过滤（被拒的
    /// 留到最后喂，stepper 会拒并计入 ignored），再把留下来的在各自的 tick 喂进去。
    pub(super) fn replay(state: &State, ctx: &NightCtx, seed: u32, inputs: &[Input]) -> NightResult {
        let mut accepted: Vec<&Input> = Vec::new();
        let mut rejected: Vec<&Input> = Vec::new();
        let mut last_tick = 0u32;
        for inp in inputs {
            let t = inp.tick();
            if t < last_tick || t >= TICKS {
                rejected.push(inp);
            } else {
                last_tick = t;
                accepted.push(inp);
            }
        }
        let mut sp = Stepper::new(state, ctx, seed);
        let mut cursor = 0usize;
        for t in 0..TICKS {
            sp.tick();
            while cursor < accepted.len() && accepted[cursor].tick() == t {
                sp.input(accepted[cursor]);
                cursor += 1;
            }
        }
        for r in rejected {
            sp.input(r);
        }
        sp.finish()
    }

    #[test]
    fn stepped_night_matches_run_night() {
        let s = new_state();
        // 一份杂乱的日志：休息、拍板、乱序、不存在的 id、越界 tick 都有
        let log = vec![
            Input::Rest { tick: 30, driver: 1 },
            Input::Decide { tick: 4600, choice: 9 },  // 越界 tick（被过滤）
            Input::Decide { tick: 5200, choice: 0 },  // 越界 tick（被过滤）
            Input::Rest { tick: 400, driver: 2 },
            Input::Rest { tick: 100, driver: 99 },    // 司机不存在
            Input::Decide { tick: 610, choice: 1 },
            Input::Rest { tick: 900, driver: 3 },
            Input::Rest { tick: 200, driver: 2 },     // 乱序
        ];
        for seed in [1u32, 77, 20261118] {
            let a = run_night(&s, &ctx(), seed, &log);
            let b = replay(&s, &ctx(), seed, &log);
            if state_hash(&a) != state_hash(&b) {
                panic!("种子 {seed} 两种跑法状态不同\nrun_night: done={} lost={} net={} applied={} ignored={} end={:?} day={} cash={} users={} rating={}\nstepped : done={} lost={} net={} applied={} ignored={} end={:?} day={} cash={} users={} rating={}",
                    a.done, a.lost, a.net, a.applied, a.ignored, a.end, a.state.day, a.state.cash, a.state.users, a.state.rating,
                    b.done, b.lost, b.net, b.applied, b.ignored, b.end, b.state.day, b.state.cash, b.state.users, b.state.rating);
            }
            assert_eq!(a.applied, b.applied);
            assert_eq!(a.ignored, b.ignored);
            assert_eq!(a.done, b.done);
            assert_eq!(a.net, b.net);
        }
    }

    /// 旧档（DS-284 之前的 `up.manager = true`）在逐 tick 和一次跑完两条路上必须同结果：
    /// 两条路都要先跑 `migrate_legacy`，否则 determinism.mjs 的第 3 步（逐 tick 比对）会报不一致。
    #[test]
    fn legacy_manager_save_migrates_the_same_in_both_paths() {
        let mut s = new_state();
        s.up.manager = true;
        s.staff.manager_post = false;
        s.staff.managers = 0;
        let log: Vec<Input> = Vec::new();
        let oneshot = run_night(&s, &ctx(), 42, &log);
        let stepped = replay(&s, &ctx(), 42, &log);
        assert_eq!(
            state_hash(&oneshot),
            state_hash(&stepped),
            "旧档两条路结果不同"
        );
        assert!(oneshot.state.staff.manager_post, "旧档迁移后岗位已开");
        assert_eq!(oneshot.state.staff.managers, 1, "旧档迁移后司管 1 人");
        assert!(!oneshot.state.up.manager, "迁移后不再写旧字段");
    }

    #[test]
    fn snapshot_round_trips_and_exports() {
        let s = new_state();
        let mut sp = Stepper::new(&s, &ctx(), 42);
        for _ in 0..600 {
            sp.tick();
        }
        let snap = sp.snapshot();
        assert!(snap.t >= 1230.0);
        assert!(!snap.orders.is_empty() || snap.done > 0, "快进到 20:00 应该有单或已完单");
        let json = serde_json::to_string(&snap).expect("序列化");
        let back: Snapshot = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(snap, back);
        // ts-rs 导出的类型测试由 export_bindings_* 自动生成
    }

    #[test]
    fn tick_is_noop_after_end() {
        let s = new_state();
        let mut sp = Stepper::new(&s, &ctx(), 1);
        for _ in 0..(TICKS + 10) {
            sp.tick();
        }
        let r1 = sp.finish();
        assert_eq!(r1.state.day, s.day + 1);
        let r2 = sp.finish();
        assert_eq!(r1, r2, "结算只做一次");
    }

    /// determinism.mjs 第 0 组用例的复现（脚本生成的 JSON 落在 /tmp/case40.json）。
    #[test]
    fn debug_case_0_matches() {
        let Ok(text) = std::fs::read_to_string("/tmp/case40.json") else {
            return; // 没有转储文件时跳过
        };
        let case: serde_json::Value = serde_json::from_str(&text).unwrap();
        let state: State = serde_json::from_value(case["state"].clone()).unwrap();
        let ctx: NightCtx = serde_json::from_value(case["ctx"].clone()).unwrap();
        let seed = case["seed"].as_u64().unwrap() as u32;
        let inputs: Vec<Input> = serde_json::from_value(case["inputs"].clone()).unwrap();
        let a = run_night(&state, &ctx, seed, &inputs);
        let b = replay(&state, &ctx, seed, &inputs);
        assert_eq!(a.done, b.done, "done");
        assert_eq!(a.lost, b.lost, "lost");
        if a.net != b.net {
            eprintln!("run   slot_fares: {:?}", a.slot_fares);
            eprintln!("step  slot_fares: {:?}", b.slot_fares);
            panic!("net {} != {}", a.net, b.net);
        }
        assert_eq!(a.applied, b.applied, "applied");
        assert_eq!(a.ignored, b.ignored, "ignored");
        assert_eq!(simcore::hash::state_hash(&a.state), simcore::hash::state_hash(&b.state), "state");
    }

    #[test]
    fn run_night_with_checkpoints_matches_stepper_and_run_night() {
        let s = new_state();
        let c = ctx();
        let inputs = vec![
            Input::Rest { tick: 10, driver: 1 },
            Input::Decide { tick: 600, choice: 0 },
        ];
        let expected = crate::night::run_night(&s, &c, 42, &inputs);
        let (actual, cps) = crate::night::run_night_with_checkpoints(&s, &c, 42, &inputs);
        assert_eq!(actual, expected);

        let interval = cfg().night.checkpoint_ticks;
        let mut sp = Stepper::new(&s, &c, 42);
        let mut idx = 0usize;
        let mut step_cps = Vec::new();
        for tick in 0..TICKS {
            let done = sp.tick();
            while idx < inputs.len() && inputs[idx].tick() == tick {
                sp.input(&inputs[idx]);
                idx += 1;
            }
            if sp.tick_index().is_multiple_of(interval) {
                step_cps.push(sp.state_hash_now());
            }
            if done {
                break;
            }
        }
        let step_res = sp.finish();
        assert_eq!(step_res.net, actual.net);
        assert_eq!(cps.len(), (TICKS / interval) as usize);
        assert_eq!(cps, step_cps);
    }
}


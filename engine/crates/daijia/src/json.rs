//! JSON 入口：原生小程序（sim_hash）和 WASM 导出共用这一层，两边走的是同一段代码。
//! 所有输入输出都是 JSON 文本；状态哈希对反序列化后的结构重新序列化，因此与输入文本的空白和键顺序无关。

use crate::config::cfg;
use serde::{Deserialize, Serialize};

use crate::command::{apply_command, Command, CmdError};
use simcore::hash::state_hash;
use crate::night::run_night;
use crate::types::{new_state, new_state_with_seed, Input, NightCtx, NightResult, State};
use crate::SIM_VERSION;

#[derive(Serialize, Deserialize)]
#[serde(untagged, rename_all = "camelCase")]
pub enum CmdOutcome {
    Ok { state: Box<State> },
    Err { error: CmdError },
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn render<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

pub fn sim_version() -> u32 {
    SIM_VERSION
}

/// 代驾公司总部地块在客户端显示的名字。
const HQ_LOT_NAME: &str = "夜鹰代驾总部";

/// 江城的城市数据，总部地块用代驾公司的名字。
fn daijia_city(c: &city::City) -> city::City {
    let mut c = c.clone();
    let hq = c.hq;
    c.lots[hq].name = HQ_LOT_NAME.into();
    c
}

/// 城市静态数据（格子、地块、街区、总部、场所），给前端渲染画城市用。
pub fn city_json() -> String {
    render(&daijia_city(city::city())).expect("城市序列化")
}

/// 按地图种子返回专属模块化城市的静态数据。
pub fn city_json_for_seed(seed: u32) -> String {
    render(&daijia_city(&city::city_for_seed(seed))).expect("城市序列化")
}

pub fn new_state_json() -> String {
    let mut st = new_state();
    crate::command::roll_morning_queue(&mut st);
    render(&st).expect("state serializes")
}

/// 按地图种子创建带晨间队列的新存档 JSON（天气预报是城市事实，客户端按天问）。
pub fn new_state_with_seed_json(seed: u32) -> String {
    let mut st = new_state_with_seed(seed);
    crate::command::roll_morning_queue(&mut st);
    render(&st).expect("state serializes")
}

/// 章末复盘卡的数据（历史线任务 7）：客户端不再自己算复盘指标。
pub fn review_json(state_json: &str) -> String {
    let st: State = serde_json::from_str(state_json).expect("存档 JSON 合法");
    render(&crate::rules::chapters::review(&st)).expect("review 序列化")
}

/// 白天界面要用的规则表（单一来源：客户端只渲染，不自己抄表）。
/// 第 `day` 晚的日历信息和代驾反应（白天面板、晚间 HUD、看板；预报 = `day + 1` 再问一次）。
///
/// 兼容层（历史线任务 2）：日历核心已改读 `st.date`，客户端仍按晚号 `day` 问。
/// 晚号 `day` 对应的城市日期 = `st.date + (day − st.day)`，跳年落地前 day 和 date
/// 同步 +1，两者等价。任务 7 重新生成 wasm 时把签名收紧成只看 `st.date`（客户端
/// 到时改传日期），任务 8 摘掉前端对晚号的依赖。
pub fn day_info_json(state_json: &str, day: u32) -> String {
    let mut st: State = serde_json::from_str(state_json).expect("存档 JSON 合法");
    st.date = ((st.date as i64) + (day as i64) - (st.day as i64)) as u32;
    render(&crate::calendar::day_info_value(&st)).expect("day_info 序列化")
}

/// 从第 `day + 1` 晚起往后扫，返回最近 `n` 个有 holiday_react 的日子（「下一个节日」预告）。
/// 兼容层同 [`day_info_json`]：把晚号差折算成日期偏移。
pub fn next_holidays_json(state_json: &str, day: u32, n: u32) -> String {
    let mut st: State = serde_json::from_str(state_json).expect("存档 JSON 合法");
    st.date = ((st.date as i64) + (day as i64) - (st.day as i64)) as u32;
    render(&crate::calendar::next_holidays_value(&st, n)).expect("next_holidays 序列化")
}

/// 白天界面要用的规则表（单一来源）。
pub fn tables_json() -> String {
    use serde_json::json;
    let ops: Vec<_> = crate::rules::ops::OPS
        .iter()
        .map(|(k, d)| {
            json!({"key": k, "cat": d.cat, "n": d.n, "d": d.d,
                "fixed": crate::rules::ops::op_fixed(k), "cost": d.cost,
                "minRate": crate::rules::ops::op_min_rate(k)})
        })
        .collect();
    let ups: Vec<_> = crate::rules::equipment::UPS
        .iter()
        .map(|(k, d)| json!({"key": k, "n": d.n, "cost": crate::rules::equipment::up_cost(k), "d": d.d}))
        .collect();
    let cards: Vec<_> = crate::rules::cards::CARDS
        .iter()
        .map(|c| json!({"op": c.op, "k": c.k, "minCh": c.min_ch}))
        .collect();
    let buffs: Vec<_> = crate::rules::buffs::BUFFS
        .iter()
        .map(|(k, d)| json!({"k": k, "n": d.n, "d": d.d}))
        .collect();
    let chapters: Vec<_> = cfg()
        .chapters
        .list
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let f = &c.from;
            let t = &c.to;
            json!({"n": i + 1, "key": c.key, "t": c.n, "intro": c.intro,
                "from": c.from, "to": c.to,
                "fromOrd": city::calendar::ordinal(f.y, f.m, f.d), "toOrd": city::calendar::ordinal(t.y, t.m, t.d),
                "goals": c.goals, "keys": c.keys,
                "ops": c.ops, "ups": c.ups, "suggestAfter": c.suggest_after})
        })
        .collect();
    // 显示层要用的天气名和提示（图例用）：名字是城市事实（city.jsonc），dem/zone/tip 是代驾的反应。
    // 季节和节日的名字/提示不再走 tables——客户端改读 day_info（D9）。
    let weather: serde_json::Map<String, _> = city::config::cfg()
        .weather
        .iter()
        .map(|w| {
            let r = cfg().calendar.weather_react.get(&w.key);
            let zone: serde_json::Map<String, serde_json::Value> = r
                .map(|x| x.zone.iter().map(|(z, v)| (z.clone(), json!(v))).collect())
                .unwrap_or_default();
            (
                w.key.clone(),
                json!({
                    "n": w.n,
                    "dem": r.map(|x| x.dem).unwrap_or(1.0),
                    "tip": r.map(|x| x.tip.as_str()).unwrap_or(""),
                    "zone": zone,
                }),
            )
        })
        .collect();
    const BIZ_NAMES: [&str; 5] = ["餐饮火锅", "酒吧KTV", "夜宵烧烤", "商务宴请", "酒店"];
    let venue_names: Vec<_> = city::VENUE_Z
        .iter()
        .enumerate()
        .map(|(i, z)| json!([z.as_str(), BIZ_NAMES[i]]))
        .collect();
    let metrics: serde_json::Map<String, serde_json::Value> = crate::rules::chapters::METRIC
        .iter()
        .map(|(k, d)| ((*k).to_string(), json!({"n": d.n, "d": d.d})))
        .collect();
    let fare_plans: Vec<_> = crate::config::cfg()
        .fare
        .plans
        .iter()
        .map(|p| {
            json!({"n": p.n, "base": p.base, "baseKm": p.base_km, "blockKm": p.block_km,
                "blockFee": p.block_fee, "waitFreeMin": p.wait_free_min, "waitPerMin": p.wait_per_min,
                "returnPct": p.return_pct, "dem": p.dem, "mult": p.mult, "d": p.d})
        })
        .collect();
    let tiers: Vec<_> = crate::config::cfg()
        .tiers
        .defs
        .iter()
        .map(|t| {
            json!({"tier": t.tier, "key": t.key, "name": t.name, "minStars": t.min_stars,
                "minOrders": t.min_orders, "vipLong": t.vip_long, "dispatchBonus": t.dispatch_bonus})
        })
        .collect();
    let channels: Vec<_> = crate::config::cfg()
        .alliance
        .channels
        .iter()
        .map(|c| json!({"key": c.key, "name": c.name, "desc": c.desc, "cost": c.cost}))
        .collect();
    let st = &crate::config::cfg().staff;
    let sy = &crate::config::cfg().system;
    let v = json!({
        "owlShare": crate::rules::demand::owl_share(),
        "prices": crate::config::cfg().fare.prices,
        "farePlans": fare_plans,
        "fareTierLabels": crate::config::cfg().fare.tier_labels,
        "takes": crate::config::cfg().fare.takes,
        "ops": ops, "ups": ups, "cards": cards, "buffs": buffs,
        "chapters": chapters,
        "freePlay": {"t": cfg().chapters.free_n, "intro": cfg().chapters.free_intro},
        "bankruptDays": cfg().chapters.bankrupt_days,
        "titles": cfg().title.tiers,
        "milestones": cfg().chapters.milestones,
        "hireCost": cfg().economy.hire_cost,
        "seniorHireCost": cfg().economy.senior_hire_cost,
        "hireDeposit": cfg().economy.hire_deposit,
        "trainingStarsBonus": cfg().economy.training_stars_bonus,
        "adsCost": cfg().economy.ads_cost,
        "freeDays": cfg().economy.free_days,
        "insurance": {
            "perOrder": cfg().insurance.per_order,
            "monthlyPerHead": cfg().insurance.monthly_per_head,
            "maxStrikes": cfg().insurance.max_strikes,
            "badRatio": cfg().insurance.bad_ratio,
            "badMonthsDrop": cfg().insurance.bad_months_drop,
            "excluded": cfg().insurance.excluded,
        },
        "ebikePrice": cfg().economy.ebike_price,
        "ebikeComm": cfg().economy.ebike_comm,
        "maxDrivers": cfg().economy.max_drivers,
        "weather": weather,
        "venueNames": venue_names,
        "dowMult": cfg().economy.dow_mult,
        "infoFee": cfg().economy.info_fee,
        "vipStars": cfg().night.vip_stars,
        "tiers": tiers,
        "buffMax": cfg().economy.buff_max,
        "partnerRebates": cfg().economy.partner_rebates,
        "partnerRebateMults": cfg().economy.partner_rebate_mults,
        "cashRunwayWarnNights": cfg().economy.cash_runway_warn_nights,
        "runwayMinBurn": cfg().economy.runway_min_burn,
        "runwayHorizonNights": cfg().economy.runway_horizon_nights,
        "receivableDays": cfg().economy.receivable_days,
        "shiftHours": cfg().economy.shift_hours,
        "hireCostFreeTake": cfg().economy.hire_cost_free_take,
        "fareTierFromMin": cfg().fare.tier_from_min,
        // 夜晚储备的自动补充（服务器计时，这里只给白天面板写说明用）。
        "charges": {
            "cap": cfg().refill.charge_cap,
            "intervalMin": cfg().refill.charge_interval_min,
            "dailyMax": cfg().refill.charge_daily_max,
        },
        // 人力与系统费（DS-288）：司管卡 / 客服卡 / 今晚固定开销 / 看板都读这里，客户端不留副本。
        "staff": {
            "managerSetupCost": st.manager_setup_cost,
            "managerHireCost": st.manager_hire_cost,
            "managerWage": st.manager_wage,
            "managerSpan": st.manager_span,
            "bossCases": st.boss_cases,
            "csHireCost": st.cs_hire_cost,
            "csWage": st.cs_wage,
            "csCases": st.cs_cases,
            "escalateNights": st.escalate_nights,
            "caseWeight": {
                "complaint": st.case_weight.complaint,
                "incident": st.case_weight.incident,
                "lightAccident": st.case_weight.light_accident,
                "heavyAccident": st.case_weight.heavy_accident,
            },
        },
        "system": {
            "feeWindowNights": sy.fee_window_nights,
            "feeTiers": sy.fee_tiers,
            "heatPerOrder": sy.heat_per_order,
        },
        "lawsuit": {
            "lawyerFee": cfg().lawsuit.lawyer_fee,
            "settleShare": cfg().lawsuit.settle_share,
        },
        "online": {
            "base": cfg().fare.online_base,
            "perYuan": cfg().fare.online_per_yuan,
            "cap": cfg().fare.online_cap,
            "badWxMult": cfg().fare.online_bad_wx_mult,
            "floor": cfg().fare.online_floor,
            "newcomerHourlyBase": cfg().fare.newcomer_hourly_base,
            "takeFallback": cfg().fare.take_fallback,
        },
        "channels": channels,
        // 树大招风的威胁度档位：低于 watch 为低，达到 target 为高（对手开始精准针对玩家）
        "threat": {
            "watch": cfg().rivals.share_from,
            "target": cfg().rivals.target_threat,
        },
        "alliance": {
            "fee": cfg().alliance.alliance_fee,
            "acquireCashThreshold": cfg().alliance.acquire_cash_threshold,
            "minUsers": cfg().alliance.min_users,
            "minDrivers": cfg().alliance.min_drivers,
            "channelMinUsers": cfg().alliance.channel_min_users,
            "channelMinDrivers": cfg().alliance.channel_min_drivers,
            "acquireBaseCost": cfg().alliance.acquire_base_cost,
            "acquirePerDriverCost": cfg().alliance.acquire_per_driver_cost,
            "overflowSplitRate": cfg().alliance.overflow_split_rate,
            "overflowCapPerDriver": cfg().alliance.overflow_cap_per_driver,
            "allyDoneBase": cfg().alliance.ally_done_base,
            "allyDonePerTenth": cfg().alliance.ally_done_per_tenth,
            "allyDoneMin": cfg().alliance.ally_done_min,
            "allyDoneMax": cfg().alliance.ally_done_max,
        },
        "retention": {
            "expectHourly": cfg().retention.expect_hourly,
            "idleTol": cfg().retention.idle_tol,
            "riskMorale": cfg().retention.risk_morale,
            "recruitCost": cfg().retention.recruit_cost,
            "recruitNights": cfg().retention.recruit_nights,
            "recruitMaxLeft": cfg().retention.recruit_max_left,
            "recruitTries": cfg().retention.recruit_tries,
            "recruitBaseP": cfg().retention.recruit_base_p,
            "recruitPMax": cfg().retention.recruit_p_max,
        },
        // 调度页签的选项（规格 2026-11-21 §4.2、§5.3）：客户端不留副本。
        "dispatch": {
            "strategies": [
                {"key": "nearest", "n": "就近效率", "d": "接驾总时间最短，丢单最少。"},
                {"key": "quality", "n": "高分保口碑", "d": format!("星级高的司机优先，★5.0 比 ★4.5 多优先 {} 分钟；客人平均多等一会儿。", cfg().dispatch.quality_k)},
                {"key": "idle", "n": "久未接单优先", "d": format!("空着的司机优先，最多优先 {} 分钟；单子摊得匀，防司机流失。", cfg().dispatch.idle_k * cfg().dispatch.idle_cap)},
                {"key": "global", "n": "全局均衡", "d": "同一批的司机和客人一起算，让大家的接驾时间都差不多，不会有的客人司机就在门口、有的客人干等很久；总接驾时间比就近效率略长。"},
            ],
            "surgeCapOptions": cfg().dispatch.surge_cap_options,
            "surgeCapDefault": cfg().dispatch.surge_cap_default,
            "remoteKm": cfg().dispatch.remote_km,
            "starveMinHours": cfg().dispatch.starve_min_hours,
            "starveTrips": cfg().dispatch.starve_trips,
        },
        // 指标名和一句话解释：直接取 sim 的复盘指标表（全部 11 项），前端看板和复盘卡共用
        "metrics": metrics,
    });
    serde_json::to_string(&v).expect("tables serialize")
}

/// 给前端显示层用的静态数字（收益倍率要用的夜猫子时段占比）。
pub fn rules_json() -> String {
    let mut m = serde_json::Map::new();
    m.insert("owlShare".into(), serde_json::json!(crate::rules::demand::owl_share()));
    m.insert(
        "checkpointTicks".into(),
        serde_json::json!(crate::config::cfg().night.checkpoint_ticks),
    );
    serde_json::to_string(&serde_json::Value::Object(m)).expect("rules serializes")
}

/// 应用一条白天命令。返回 `{"state": ...}` 或 `{"error": "..."}`。
pub fn apply_command_json(state: &str, cmd: &str) -> Result<String, String> {
    let mut st: State = parse(state)?;
    st.migrate_legacy();
    let c: Command = parse(cmd)?;
    let out = match apply_command(&mut st, &c) {
        Ok(()) => CmdOutcome::Ok { state: Box::new(st) },
        Err(error) => CmdOutcome::Err { error },
    };
    render(&out)
}

/// 跑一晚，返回 NightResult 的 JSON。
pub fn run_night_json(
    state: &str,
    ctx: &str,
    seed: u32,
    inputs: &str,
) -> Result<String, String> {
    let mut st: State = parse(state)?;
    st.migrate_legacy();
    let ctx: NightCtx = parse(ctx)?;
    let inputs: Vec<Input> = parse(inputs)?;
    render(&run_night(&st, &ctx, seed, &inputs))
}

/// State 的哈希，16 位十六进制。
pub fn state_hash_json(state: &str) -> Result<String, String> {
    let mut st: State = parse(state)?;
    st.migrate_legacy();
    Ok(format!("{:016x}", state_hash(&st)))
}

/// NightResult 的哈希，16 位十六进制。
pub fn night_hash_json(result: &str) -> Result<String, String> {
    let r: NightResult = parse(result)?;
    Ok(format!("{:016x}", state_hash(&r)))
}

#[cfg(test)]
mod tests {
    use crate::config::cfg;

    /// 调度页签的选项进规则表（规格 2026-11-21 §4.2、§5.3）：客户端不留副本，
    /// 策略 key 列表和 dispatch::STRATEGIES 一致。
    #[test]
    fn tables_json_exposes_dispatch_options() {
        let v: serde_json::Value = serde_json::from_str(&crate::json::tables_json()).unwrap();
        assert_eq!(v["dispatch"]["strategies"].as_array().unwrap().len(), 4);
        assert_eq!(v["dispatch"]["surgeCapOptions"][0], 1.0);
        assert_eq!(v["dispatch"]["remoteKm"], cfg().dispatch.remote_km);
        let keys: Vec<_> = v["dispatch"]["strategies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, crate::night::dispatch::STRATEGIES);
    }
}

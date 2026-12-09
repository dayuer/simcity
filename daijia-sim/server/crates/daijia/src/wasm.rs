//! wasm-bindgen 导出。只是把 json.rs 的函数包一层，错误转成 JS 异常。
//! 逐 tick 会话（DS-40）：new_night 建一个会话，tick/input/snapshot/finish 推进它，
//! 一次只能开一晚（前端本来就一晚一会话）。仅在 wasm32 目标编译。

use std::cell::RefCell;

use wasm_bindgen::prelude::*;

use crate::json;
use crate::stepper::Stepper;
use crate::types::{Input, NightCtx, State};

thread_local! {
    static STEPPER: RefCell<Option<Stepper>> = const { RefCell::new(None) };
}

/// 整晚的 tick 数（18:00–06:00，night::TICKS）。scripts 和客户端从这里读，不各自写死。
#[wasm_bindgen]
pub fn night_ticks() -> u32 {
    crate::night::TICKS
}

/// 装城市和剧本两份配置（JSON，可带 // 注释）：`city_jsonc` 是城市事实（道路物理、地图比例、
/// 交通速度），`game_jsonc` 是代驾玩法数值。内容应当是服务器 `/api/daijia/config` 下发的
/// `city.config` 和 `game.config`。浏览器端必须在调用其他 sim 函数之前先装好。
/// 返回合成配置哈希；任一份配置不合法会抛错。
#[wasm_bindgen]
pub fn install_config(city_jsonc: &str, game_jsonc: &str) -> Result<String, JsValue> {
    crate::config::install_all(Some(city_jsonc), Some(game_jsonc)).map_err(|e| JsValue::from_str(&e))
}

/// 装编译进 wasm 的两份默认配置（`config/city.jsonc` 和 `config/games/daijia.jsonc`）。小游戏用它：
/// 包里不再带一份单独的 config.js，数值在编译时就定了；开夜时客户端带上 `config_hash`，
/// 服务器核对不上返回 426（和包版本对不上一样处理）。
#[wasm_bindgen]
pub fn install_default_config() -> Result<String, JsValue> {
    crate::config::install_all(None, None).map_err(|e| JsValue::from_str(&e))
}

/// 当前配置的合成哈希（和服务器比对用）。
#[wasm_bindgen]
pub fn config_hash() -> String {
    crate::config::config_hash().to_string()
}

#[wasm_bindgen]
pub fn sim_version() -> u32 {
    json::sim_version()
}

#[wasm_bindgen]
pub fn new_state_json() -> String {
    json::new_state_json()
}

/// 按指定地图种子创建新存档 JSON。
#[wasm_bindgen]
pub fn new_state_with_seed_json(seed: u32) -> String {
    json::new_state_with_seed_json(seed)
}

/// 第 `day` 晚的日历信息和代驾反应（预报 = `day + 1` 再问一次）。
#[wasm_bindgen]
pub fn day_info_json(state: &str, day: u32) -> String {
    json::day_info_json(state, day)
}

/// 从第 `day + 1` 晚起往后扫，返回最近 `n` 个有 holiday_react 的日子。
#[wasm_bindgen]
pub fn next_holidays_json(state: &str, day: u32, n: u32) -> String {
    json::next_holidays_json(state, day, n)
}

/// 章末复盘卡的数据（历史线任务 7）：客户端不再自己算复盘指标。
#[wasm_bindgen]
pub fn review_json(state: &str) -> String {
    json::review_json(state)
}

/// 白天界面要用的规则表（单一来源）。
#[wasm_bindgen]
pub fn tables_json() -> String {
    json::tables_json()
}

/// 显示层用的静态数字。
#[wasm_bindgen]
pub fn rules_json() -> String {
    json::rules_json()
}

/// 城市静态数据（前端画地图用）。
#[wasm_bindgen]
pub fn city_json() -> String {
    json::city_json()
}

/// 按指定地图种子返回城市静态数据（前端画专属地图用）。
#[wasm_bindgen]
pub fn city_json_for_seed(seed: u32) -> String {
    json::city_json_for_seed(seed)
}

#[wasm_bindgen]
pub fn run_night_json(state: &str, ctx: &str, seed: u32, inputs: &str) -> Result<String, JsValue> {
    json::run_night_json(state, ctx, seed, inputs).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn state_hash_json(state: &str) -> Result<String, JsValue> {
    json::state_hash_json(state).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn night_hash_json(result: &str) -> Result<String, JsValue> {
    json::night_hash_json(result).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn apply_command_json(state: &str, cmd: &str) -> Result<String, JsValue> {
    json::apply_command_json(state, cmd).map_err(|e| JsValue::from_str(&e))
}

/// 开一个逐 tick 会话（同一个随机种子的 run_night 会得到相同结果）。
#[wasm_bindgen]
pub fn new_night(state: &str, ctx: &str, seed: u32) -> Result<(), JsValue> {
    let st: State = serde_json::from_str(state).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let c: NightCtx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    STEPPER.replace(Some(Stepper::new(&st, &c, seed)));
    Ok(())
}

/// 推进一个 tick；true 表示到收工点（可以停了，等玩家按收工）。
#[wasm_bindgen]
pub fn tick() -> Result<bool, JsValue> {
    with_stepper(|sp| Ok(sp.tick()))
}

/// 当前存档状态的哈希（十六进制）。
#[wasm_bindgen]
pub fn state_hash_now() -> Result<String, JsValue> {
    with_stepper(|sp| Ok(sp.state_hash_now()))
}

/// 应用一条操作（Input 的 JSON）。返回是否生效。
#[wasm_bindgen]
pub fn input_json(inp: &str) -> Result<bool, JsValue> {
    let i: Input = serde_json::from_str(inp).map_err(|e| JsValue::from_str(&e.to_string()))?;
    with_stepper(|sp| Ok(sp.input(&i)))
}

/// 现场快照（渲染用）。
#[wasm_bindgen]
pub fn snapshot_json() -> Result<String, JsValue> {
    with_stepper(|sp| Ok(serde_json::to_string(&sp.snapshot()).expect("快照序列化")))
}

/// 收夜结算，返回 NightResult 的 JSON（重复调用返回同一结果）。
#[wasm_bindgen]
pub fn finish_json() -> Result<String, JsValue> {
    with_stepper(|sp| {
        let r = sp.finish();
        Ok(serde_json::to_string(&r).expect("结果序列化"))
    })
}

fn with_stepper<T>(f: impl FnOnce(&mut Stepper) -> Result<T, JsValue>) -> Result<T, JsValue> {
    STEPPER
        .try_with(|slot| {
            let mut borrow = slot.borrow_mut();
            let sp = borrow
                .as_mut()
                .ok_or_else(|| JsValue::from_str("还没有开夜（先调 new_night）"))?;
            f(sp)
        })
        .map_err(|_| JsValue::from_str("会话初始化失败"))?
}

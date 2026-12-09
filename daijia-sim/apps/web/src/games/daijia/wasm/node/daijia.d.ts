/* tslint:disable */
/* eslint-disable */

export function apply_command_json(state: string, cmd: string): string;

/**
 * 城市静态数据（前端画地图用）。
 */
export function city_json(): string;

/**
 * 按指定地图种子返回城市静态数据（前端画专属地图用）。
 */
export function city_json_for_seed(seed: number): string;

/**
 * 当前配置的合成哈希（和服务器比对用）。
 */
export function config_hash(): string;

/**
 * 第 `day` 晚的日历信息和代驾反应（预报 = `day + 1` 再问一次）。
 */
export function day_info_json(state: string, day: number): string;

/**
 * 收夜结算，返回 NightResult 的 JSON（重复调用返回同一结果）。
 */
export function finish_json(): string;

/**
 * 应用一条操作（Input 的 JSON）。返回是否生效。
 */
export function input_json(inp: string): boolean;

/**
 * 装城市和剧本两份配置（JSON，可带 // 注释）：`city_jsonc` 是城市事实（道路物理、地图比例、
 * 交通速度），`game_jsonc` 是代驾玩法数值。内容应当是服务器 `/api/daijia/config` 下发的
 * `city.config` 和 `game.config`。浏览器端必须在调用其他 sim 函数之前先装好。
 * 返回合成配置哈希；任一份配置不合法会抛错。
 */
export function install_config(city_jsonc: string, game_jsonc: string): string;

/**
 * 装编译进 wasm 的两份默认配置（`config/city.jsonc` 和 `config/games/daijia.jsonc`）。小游戏用它：
 * 包里不再带一份单独的 config.js，数值在编译时就定了；开夜时客户端带上 `config_hash`，
 * 服务器核对不上返回 426（和包版本对不上一样处理）。
 */
export function install_default_config(): string;

/**
 * 开一个逐 tick 会话（同一个随机种子的 run_night 会得到相同结果）。
 */
export function new_night(state: string, ctx: string, seed: number): void;

export function new_state_json(): string;

/**
 * 按指定地图种子创建新存档 JSON。
 */
export function new_state_with_seed_json(seed: number): string;

/**
 * 从第 `day + 1` 晚起往后扫，返回最近 `n` 个有 holiday_react 的日子。
 */
export function next_holidays_json(state: string, day: number, n: number): string;

export function night_hash_json(result: string): string;

/**
 * 整晚的 tick 数（18:00–06:00，night::TICKS）。scripts 和客户端从这里读，不各自写死。
 */
export function night_ticks(): number;

/**
 * 章末复盘卡的数据（历史线任务 7）：客户端不再自己算复盘指标。
 */
export function review_json(state: string): string;

/**
 * 显示层用的静态数字。
 */
export function rules_json(): string;

export function run_night_json(state: string, ctx: string, seed: number, inputs: string): string;

export function sim_version(): number;

/**
 * 现场快照（渲染用）。
 */
export function snapshot_json(): string;

export function state_hash_json(state: string): string;

/**
 * 当前存档状态的哈希（十六进制）。
 */
export function state_hash_now(): string;

/**
 * 白天界面要用的规则表（单一来源）。
 */
export function tables_json(): string;

/**
 * 推进一个 tick；true 表示到收工点（可以停了，等玩家按收工）。
 */
export function tick(): boolean;

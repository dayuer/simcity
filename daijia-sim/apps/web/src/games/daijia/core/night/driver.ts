// 夜晚驱动接口：把 WASM 逐 tick 会话包起来，也留一个脚本版给面板测试用。
// 联网时这里换成一个走 API 层的实现（b9），离线单机就是 WasmDriver。

import type { Input, NightCtx, NightResult, Snapshot, State } from "../api/gen";

export interface NightDriver {
  newNight(state: State, ctx: NightCtx, seed: number): void;
  /** 推进一个 tick；返回是否到了收工点。 */
  tick(): boolean;
  input(inp: Input): boolean;
  snapshot(): Snapshot;
  finish(): NightResult;
  stateHashNow?(): string;
  checkpointTicks?(): number;
}

/** WASM 实现（浏览器和 Node 测试都能用，各自引不同的胶水文件）。 */
export class WasmDriver implements NightDriver {
  private mod: WasmSim;
  constructor(mod: WasmSim) {
    this.mod = mod;
  }
  newNight(state: State, ctx: NightCtx, seed: number): void {
    this.mod.new_night(JSON.stringify(state), JSON.stringify(ctx), seed);
  }
  tick(): boolean {
    return this.mod.tick();
  }
  input(inp: Input): boolean {
    return this.mod.input_json(JSON.stringify(inp));
  }
  snapshot(): Snapshot {
    return JSON.parse(this.mod.snapshot_json()) as Snapshot;
  }
  finish(): NightResult {
    return JSON.parse(this.mod.finish_json()) as NightResult;
  }
  stateHashNow(): string {
    return this.mod.state_hash_now();
  }
  checkpointTicks(): number {
    return (JSON.parse(this.mod.rules_json()) as { checkpointTicks: number }).checkpointTicks;
  }
}

/** wasm-bindgen 生成模块用到的导出（web/node 胶水都有这些）。 */
export interface WasmSim {
  new_night(state: string, ctx: string, seed: number): void;
  tick(): boolean;
  input_json(inp: string): boolean;
  snapshot_json(): string;
  finish_json(): string;
  new_state_json(): string;
  new_state_with_seed_json(seed: number): string;
  city_json(): string;
  city_json_for_seed(seed: number): string;
  sim_version(): number;
  run_night_json(state: string, ctx: string, seed: number, inputs: string): string;
  apply_command_json(state: string, cmd: string): string;
  tables_json(): string;
  /** 章末复盘卡数据（历史线任务 8：指标和评级由 sim 算）。 */
  review_json(state: string): string;
  rules_json(): string;
  state_hash_now(): string;
  state_hash_json(state: string): string;
  night_hash_json(result: string): string;
  install_config(cityJsonc: string, gameJsonc: string): string;
  config_hash(): string;
  /** 第 day 晚的日历信息和代驾反应（预报 = day + 1 再问一次）。 */
  day_info_json(state: string, day: number): string;
  /** 从第 day + 1 晚起往后扫，最近 n 个有节日档配置的日子。 */
  next_holidays_json(state: string, day: number, n: number): string;
}

/** 按存档专属 mapSeed 取城市 JSON（0 或缺省 = 默认标准城）。 */
export function cityJsonOf(sim: WasmSim, mapSeed?: number): string {
  return mapSeed && mapSeed > 0 ? sim.city_json_for_seed(mapSeed) : sim.city_json();
}

/** 测试用：按剧本走。每 tick 给一个快照（深拷贝可选），input 记到日志。 */
export class ScriptedDriver implements NightDriver {
  private snaps: Snapshot[];
  private i = 0;
  inputs: Input[] = [];
  finished: NightResult | null = null;
  constructor(snaps: Snapshot[], private result: NightResult) {
    // 第 0 个是开工快照，之后每 tick 前进一步（不够就重复最后一个）
    this.snaps = snaps;
  }
  newNight(): void {
    this.i = 0;
    this.inputs = [];
  }
  tick(): boolean {
    this.i = Math.min(this.i + 1, this.snaps.length - 1);
    return this.snaps[this.i].dueEnd;
  }
  input(inp: Input): boolean {
    this.inputs.push(inp);
    return true;
  }
  snapshot(): Snapshot {
    return this.snaps[this.i];
  }
  finish(): NightResult {
    this.finished ??= this.result;
    return this.finished;
  }
}

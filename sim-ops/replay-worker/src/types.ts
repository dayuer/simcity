/// 单条玩家操作输入。
export interface NightInput {
  tick: number;
  [key: string]: unknown;
}

/// 夜晚起始快照（兼容游戏侧 {state, ctx} 与协议文档 {save, ctx}）。
export interface StartSnapshot {
  state?: unknown;
  save?: unknown;
  ctx?: unknown;
  [key: string]: unknown;
}

/// 来自 GM 协议 / 任务的完整夜晚记录。
export interface NightRecord {
  id?: number;
  playerId?: number;
  status?: string;
  simVersion?: number;
  configHash?: string;
  seed: number;
  startSnapshot: StartSnapshot | Record<string, unknown>;
  inputLog?: NightInput[] | null;
  clientCheckpoints?: string[] | null;
  serverCheckpoints?: string[] | null;
  checkpointTicks?: number[] | number | null;
  clientHash?: string | null;
  serverHash?: string | null;
  hashMatch?: boolean | null;
  result?: unknown;
  startedAt?: number;
  settledAt?: number | null;
}

export interface SingleJobParams {
  buildSha: string;
  configHash?: string | null;
  configInferred?: boolean;
  night: NightRecord;
}

export interface LocateJobParams {
  buildSha: string;
  configHash?: string | null;
  configInferred?: boolean;
  night: NightRecord;
}

export interface CompareGroupSpec {
  buildSha: string;
  configHash?: string | null;
  configText?: string | null;
}

export interface CompareJobParams {
  nights: NightRecord[];
  a: CompareGroupSpec;
  b: CompareGroupSpec;
}

export type ReplayJobKind = "single" | "locate" | "compare";

export interface ReplayJobRow {
  id: number;
  game: string;
  kind: ReplayJobKind;
  params: SingleJobParams | LocateJobParams | CompareJobParams;
}

export interface ArtifactRow {
  game: string;
  build_sha: string;
  sim_version: number;
  config_hash: string;
  dir: string;
  has_install_config: boolean;
  has_state_hash_now: boolean;
}

export interface ResolvedVersion {
  buildSha: string;
  /** 归档里的 wasm 胶水 `<game>.js`。 */
  simJsPath: string;
  /** 归档里的城市配置 `city.jsonc`（install_config 的第一个参数，跟版本走）。 */
  cityConfigPath: string;
  /** 剧本数值配置（install_config 的第二个参数）；null 且没有 configText 时装 wasm 内置默认值。 */
  configPath: string | null;
  configText?: string | null;
  configHash: string;
  configInferred: boolean;
  hasInstallConfig: boolean;
  hasStateHashNow: boolean;
}

export interface SingleSummary {
  hash: string;
  serverHash: string | null;
  matchesServer: boolean | null;
  net: number | null;
  ticks: number;
  configInferred: boolean;
}

export interface LocateSummary {
  firstMismatchIndex: number | null;
  tickRange: [number, number] | null;
  clientCheckpointHash: string | null;
  replayCheckpointHash: string | null;
  hash: string;
  serverHash: string | null;
  matchesServer: boolean | null;
  checkpointsChecked: number;
  configInferred: boolean;
}

export interface NetPercentiles {
  p10: number;
  p50: number;
  p90: number;
}

export interface CompareSummary {
  count: number;
  failedCount: number;
  hashDiffers: number;
  netA: NetPercentiles;
  netB: NetPercentiles;
  bankruptA: number;
  bankruptB: number;
}

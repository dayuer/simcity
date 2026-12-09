// 当晚的种子、快照和操作日志存在本地，断网或刷新后可以续交（roadmap B9）。

import type { Input, NightStartResp } from "./gen";

export interface PendingNight extends NightStartResp {
  /** 本地记录的操作日志；提交时原样交给服务器。 */
  inputLog: Input[];
  /** 按 checkpoint_ticks 采样的状态哈希序列；切后台落盘、恢复后随 finish 提交。 */
  checkpoints?: string[];
}

export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

const KEY = "night.pending";

export function loadPending(store: KeyValueStore): PendingNight | null {
  const raw = store.getItem(KEY);
  if (raw === null) return null;
  try {
    return JSON.parse(raw) as PendingNight;
  } catch {
    // 损坏的记录没有办法续交，直接丢弃。
    store.removeItem(KEY);
    return null;
  }
}

export function savePending(store: KeyValueStore, night: PendingNight): void {
  store.setItem(KEY, JSON.stringify(night));
}

export function clearPending(store: KeyValueStore): void {
  store.removeItem(KEY);
}

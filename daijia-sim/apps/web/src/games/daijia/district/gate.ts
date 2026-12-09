import type { State } from "../core/api/gen";

/** 片区竞争（排行 / 战报 / 地盘）按天开放：原来第 3 章开放 → 第 10 天（和 UNLOCK_DAY[3] 一致）。 */
export const DISTRICT_UNLOCK_DAY = 10;
export const DISTRICT_LOCKED_TEXT = `第 ${DISTRICT_UNLOCK_DAY} 天开放`;

export function isDistrictUnlocked(state: Pick<State, "day">): boolean {
  return state.day >= DISTRICT_UNLOCK_DAY;
}

/** 更新地盘入口按钮文案与置灰状态。 */
export function applyDistrictButtonGate(btn: HTMLButtonElement, state: Pick<State, "day">): boolean {
  const unlocked = isDistrictUnlocked(state);
  btn.disabled = !unlocked;
  btn.textContent = unlocked ? "地盘" : `地盘（${DISTRICT_LOCKED_TEXT}）`;
  btn.title = unlocked ? "" : DISTRICT_LOCKED_TEXT;
  return unlocked;
}

/** 按天数门禁决定是否拉取 /api/district 与建立 WebSocket 连接。 */
export function syncDistrictGate(opts: {
  btn: HTMLButtonElement;
  state: Pick<State, "day">;
  hasWs: boolean;
  onUnlock: () => void;
}): boolean {
  const unlocked = applyDistrictButtonGate(opts.btn, opts.state);
  if (unlocked && !opts.hasWs) {
    opts.onUnlock();
  }
  return unlocked;
}

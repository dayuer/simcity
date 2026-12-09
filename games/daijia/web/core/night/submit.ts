// 收工后台提交：玩家先看本地算出的结算，操作日志在后台交给服务器重跑核对。
// 断网或服务器 5xx 时按退避重试；维护中和其他 4xx 不重试，交给调用方处理。
// 重试用完还没交上去时，本地的夜晚记录保留，下次开工碰到 409 night_running 会自动补交。

import { ApiError } from "../api/client";
import type { NightFinishResp } from "../api/gen";

export type SubmitOutcome = { ok: true; fin: NightFinishResp } | { ok: false; error: unknown };

/** 每次失败后等多久再交（毫秒）；用完就放弃，等下次开工补交。 */
export const SUBMIT_RETRY_MS = [1000, 2000, 5000, 10_000, 20_000, 30_000];

/** 这次失败值不值得再试：断网（不是 ApiError）和 5xx 值得，维护中和 4xx 不值得。 */
export function retryable(e: unknown): boolean {
  if (!(e instanceof ApiError)) return true;
  if (e.status === 503 && e.code === "maintenance") return false;
  return e.status >= 500;
}

export function isMaintenance(e: unknown): e is ApiError {
  return e instanceof ApiError && e.status === 503 && e.code === "maintenance";
}

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

export async function submitNight(
  submit: () => Promise<NightFinishResp>,
  sleep: (ms: number) => Promise<void> = wait,
): Promise<SubmitOutcome> {
  for (let i = 0; ; i++) {
    try {
      return { ok: true, fin: await submit() };
    } catch (e) {
      const delay = SUBMIT_RETRY_MS[i];
      if (!retryable(e) || delay === undefined) return { ok: false, error: e };
      await sleep(delay);
    }
  }
}

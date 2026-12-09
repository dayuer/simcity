// 片区、抢地盘与战报的 HTTP 接口。

import type { ChallengeOutcome, DistrictResp } from "./types";
import { platformFetch } from "../../../../../platform/web/src/platform";

export type ChallengeApiResult =
  | { ok: true; data: ChallengeOutcome }
  | { ok: false; status: number; code: string; message: string };

const ERROR_TEXT: Record<string, string> = {
  no_tokens: "出车令不足，请等待恢复",
  turf_shielded: "该商圈正在保护期内，暂不可挑战",
  turf_cooldown: "你刚挑战过该商圈，请等待冷却结束",
  turf_limit: "每人最多同时占领 3 个商圈",
  offseason: "周日 22:00–24:00 休赛期暂停挑战",
  bad_body: "无效的商圈",
};

export async function fetchDistrict(
  fetchImpl: typeof fetch = platformFetch,
): Promise<DistrictResp> {
  const res = await fetchImpl("/api/district", { credentials: "same-origin" });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status}`);
  }
  return (await res.json()) as DistrictResp;
}

export async function challengeTurf(
  slot: number,
  fetchImpl: typeof fetch = platformFetch,
): Promise<ChallengeApiResult> {
  try {
    const res = await fetchImpl("/api/turf/challenge", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ slot }),
    });
    const body = (await res.json().catch(() => ({}))) as Record<string, unknown>;
    if (res.ok) {
      return { ok: true, data: body as unknown as ChallengeOutcome };
    }
    const code =
      typeof body.error === "string"
        ? body.error
        : typeof body.code === "string"
          ? body.code
          : `http_${res.status}`;
    const message =
      (typeof body.message === "string" && body.message) ||
      ERROR_TEXT[code] ||
      `挑战失败 (${code})`;
    return { ok: false, status: res.status, code, message };
  } catch (e) {
    return {
      ok: false,
      status: 0,
      code: "network_error",
      message: e instanceof Error ? e.message : "网络失败",
    };
  }
}

export async function markReportsRead(
  upTo: number,
  fetchImpl: typeof fetch = platformFetch,
): Promise<void> {
  await fetchImpl("/api/reports/read", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify({ upTo }),
  });
}

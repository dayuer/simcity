import type { NameChangeSource } from "../gen/NameChangeSource";
import type { NameVerdict } from "../gen/NameVerdict";
import { requestJson } from "./hub";

export type ModerationStatus = "pending" | "approved" | "renamed" | "banned" | "logged";

export interface ModerationItem {
  id: number;
  game: string;
  sourceId: number;
  playerId: number;
  oldName: string | null;
  newName: string;
  source: NameChangeSource;
  verdict: NameVerdict;
  status: ModerationStatus;
  auditId: number | null;
  createdAt: number;
}

export function fetchModerationItems(
  gameId: string,
  filter?: { status?: ModerationStatus; verdict?: NameVerdict; limit?: number },
): Promise<ModerationItem[]> {
  const params = new URLSearchParams();
  if (filter?.status) params.set("status", filter.status);
  if (filter?.verdict) params.set("verdict", filter.verdict);
  if (filter?.limit !== undefined) params.set("limit", String(filter.limit));
  const qs = params.toString();
  const base = `/api/games/${encodeURIComponent(gameId)}/moderation`;
  return requestJson<ModerationItem[]>(qs ? `${base}?${qs}` : base);
}

export function approveModerationItem(gameId: string, id: number): Promise<ModerationItem> {
  return requestJson<ModerationItem>(
    `/api/games/${encodeURIComponent(gameId)}/moderation/${id}/approve`,
    { method: "POST" },
  );
}

export function resolveModerationItem(
  gameId: string,
  id: number,
  body: { status: "renamed" | "banned"; auditId: number },
): Promise<ModerationItem> {
  return requestJson<ModerationItem>(
    `/api/games/${encodeURIComponent(gameId)}/moderation/${id}/resolve`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

import { requestJson } from "./hub";

export interface ChapterStatsItem {
  n: number;
  title: string;
  currentPlayers: number;
  reachedRuns: number;
  passRate: number | null;
  avgNightsToPass: number | null;
  medianNightsToPass: number | null;
  stuckPlayers: number;
  bankruptRuns: number;
}

export interface ChaptersResponse {
  from: number;
  to: number;
  stuckDays: number;
  totalRuns: number;
  totalPlayers: number;
  chapters: ChapterStatsItem[];
}

export interface ChaptersQuery {
  from?: number;
  to?: number;
  stuckDays?: number;
}

export function fetchChapters(
  gameId: string,
  query: ChaptersQuery = {},
): Promise<ChaptersResponse> {
  const params = new URLSearchParams();
  if (query.from !== undefined) params.set("from", String(query.from));
  if (query.to !== undefined) params.set("to", String(query.to));
  if (query.stuckDays !== undefined) params.set("stuckDays", String(query.stuckDays));
  const qs = params.toString();
  const url = `/api/games/${encodeURIComponent(gameId)}/chapters${qs ? `?${qs}` : ""}`;
  return requestJson<ChaptersResponse>(url);
}

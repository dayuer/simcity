import { requestJson } from "./hub";

export interface HourlyPoint {
  at: number;
  value: number;
}

export interface DauPoint {
  date: string;
  activePlayers: number;
}

export interface OnlineResponse {
  now: number | null;
  hourly: HourlyPoint[] | null;
  prometheusUnavailable: boolean;
  prometheusError: string | null;
  dau: DauPoint[];
}

export function fetchOnline(gameId: string): Promise<OnlineResponse> {
  return requestJson<OnlineResponse>(`/api/games/${encodeURIComponent(gameId)}/online`);
}

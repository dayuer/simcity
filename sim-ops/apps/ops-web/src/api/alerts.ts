import { requestJson } from "./hub";

export interface AlertEvent {
  id: number;
  fingerprint: string;
  alertname: string;
  severity: string;
  summary: string;
  labels: Record<string, string>;
  value: string;
  startedAt: number;
  resolvedAt: number | null;
}

export interface AlertsResponse {
  active: AlertEvent[];
  history: AlertEvent[];
  monitorDown: boolean;
}

export function fetchAlerts(): Promise<AlertsResponse> {
  return requestJson<AlertsResponse>("/api/alerts");
}

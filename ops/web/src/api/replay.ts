import type { JsonValue } from "../gen/serde_json/JsonValue";
import { requestJson } from "./hub";

export interface ArtifactItem {
  game: string;
  buildSha: string;
  simVersion: number;
  configHash: string;
  dir: string;
  hasInstallConfig: boolean;
  hasStateHashNow: boolean;
  createdAt: number;
}

export interface ConfigItem {
  game: string;
  configHash: string;
  path: string;
}

export type InvestigationConclusion = "open" | "code_bug" | "client_env" | "compensated";

export interface InvestigationItem {
  id: number;
  game: string;
  nightId: number;
  playerId: number;
  simVersion: number;
  jobId: number | null;
  jobStatus: string | null;
  jobError: string | null;
  configInferred: boolean;
  buildSha: string | null;
  configHash: string | null;
  divergence: Record<string, JsonValue> | null;
  conclusion: InvestigationConclusion;
  link: string | null;
  note: string | null;
  auditId: number | null;
  createdAt: number;
}

export interface ReplayJobDetail {
  id: number;
  game: string;
  kind: "single" | "locate" | "compare";
  status: "queued" | "running" | "done" | "failed";
  summary: Record<string, JsonValue> | null;
  error: string | null;
  resultPath: string | null;
  configInferred: boolean;
  nightId: number | null;
  createdAt: number;
  startedAt: number | null;
  finishedAt: number | null;
}

export interface ReplayLine {
  tick?: number;
  tickDone?: number;
  inputs?: JsonValue[];
  summary?: Record<string, JsonValue>;
  snapshot?: JsonValue;
  nightId?: number | null;
  playerId?: number | null;
  hashA?: string;
  hashB?: string;
  hashDiff?: boolean;
  netA?: number;
  netB?: number;
  netDiff?: number;
  bankruptA?: boolean;
  bankruptB?: boolean;
  error?: string;
}

export interface ReplayLinesResponse {
  total: number;
  from: number;
  limit: number;
  lines: ReplayLine[];
}

export interface CreateReplayBody {
  kind: "single" | "locate" | "compare";
  nightId?: number;
  buildSha?: string;
  configHash?: string;
  nightIds?: number[];
  a?: { buildSha: string; configHash?: string };
  b?: { buildSha: string; configHash?: string };
}

export function fetchArtifacts(gameId: string): Promise<ArtifactItem[]> {
  return requestJson<ArtifactItem[]>(`/api/games/${encodeURIComponent(gameId)}/artifacts`);
}

export function fetchConfigs(gameId: string): Promise<ConfigItem[]> {
  return requestJson<ConfigItem[]>(`/api/games/${encodeURIComponent(gameId)}/configs`);
}

export function fetchInvestigations(
  gameId: string,
  status?: string,
): Promise<InvestigationItem[]> {
  const qs = status ? `?status=${encodeURIComponent(status)}` : "";
  return requestJson<InvestigationItem[]>(
    `/api/games/${encodeURIComponent(gameId)}/investigations${qs}`,
  );
}

export function updateInvestigation(
  gameId: string,
  id: number,
  body: { conclusion: InvestigationConclusion; link?: string | null; note?: string | null },
): Promise<InvestigationItem> {
  return requestJson<InvestigationItem>(
    `/api/games/${encodeURIComponent(gameId)}/investigations/${id}`,
    {
      method: "PATCH",
      body: JSON.stringify(body),
    },
  );
}

export function createReplayJob(
  gameId: string,
  body: CreateReplayBody,
): Promise<ReplayJobDetail> {
  return requestJson<ReplayJobDetail>(
    `/api/games/${encodeURIComponent(gameId)}/replays`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function fetchReplayJob(jobId: number): Promise<ReplayJobDetail> {
  return requestJson<ReplayJobDetail>(`/api/replays/${jobId}`);
}

export function fetchReplayLines(
  jobId: number,
  from = 0,
  limit = 100,
): Promise<ReplayLinesResponse> {
  return requestJson<ReplayLinesResponse>(
    `/api/replays/${jobId}/lines?from=${from}&limit=${limit}`,
  );
}

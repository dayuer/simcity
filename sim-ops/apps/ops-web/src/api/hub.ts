import type { ActionResult } from "../gen/ActionResult";
import type { BanRequest } from "../gen/BanRequest";
import type { CommandEntry } from "../gen/CommandEntry";
import type { GmError } from "../gen/GmError";
import type { GrantItem } from "../gen/GrantItem";
import type { GrantKind } from "../gen/GrantKind";
import type { GrantOutcome } from "../gen/GrantOutcome";
import type { GrantRequest } from "../gen/GrantRequest";
import type { GrantStatus } from "../gen/GrantStatus";
import type { LedgerEntry } from "../gen/LedgerEntry";
import type { Manifest } from "../gen/Manifest";
import type { NightBrief } from "../gen/NightBrief";
import type { NightRecord } from "../gen/NightRecord";
import type { OpsConfigEntry } from "../gen/OpsConfigEntry";
import type { OpsConfigSpec } from "../gen/OpsConfigSpec";
import type { PlayerBrief } from "../gen/PlayerBrief";
import type { PlayerDetail } from "../gen/PlayerDetail";
import type { PutOpsConfigRequest } from "../gen/PutOpsConfigRequest";
import type { PutOpsConfigResponse } from "../gen/PutOpsConfigResponse";
import type { RenameRequest } from "../gen/RenameRequest";
import type { SummaryField } from "../gen/SummaryField";
import type { SummaryFieldType } from "../gen/SummaryFieldType";
import type { UnbanRequest } from "../gen/UnbanRequest";
import type { JsonValue } from "../gen/serde_json/JsonValue";

export type {
  ActionResult,
  BanRequest,
  CommandEntry,
  GmError,
  GrantItem,
  GrantKind,
  GrantOutcome,
  GrantRequest,
  GrantStatus,
  JsonValue,
  LedgerEntry,
  Manifest,
  NightBrief,
  NightRecord,
  OpsConfigEntry,
  OpsConfigSpec,
  PlayerBrief,
  PlayerDetail,
  PutOpsConfigRequest,
  PutOpsConfigResponse,
  RenameRequest,
  SummaryField,
  SummaryFieldType,
  UnbanRequest,
};

export interface MeResponse {
  username: string;
}

export interface LoginRequest {
  username: string;
  password: string;
  totp: string;
}

export interface GameItem {
  id: string;
  name: string;
}

export type AuditStatus = "pending" | "ok" | "failed";

export interface AuditEntry {
  id: number;
  at: number;
  operator: string;
  game: string;
  action: string;
  target: string;
  requestId: string;
  request: JsonValue;
  before: JsonValue | null;
  after: JsonValue | null;
  status: AuditStatus;
  error: string | null;
}

export interface AuditQuery {
  game?: string;
  target?: string;
  action?: string;
  before?: number;
  limit?: number;
}

export class ApiError extends Error {
  readonly status: number;
  readonly code?: string;
  readonly auditId?: number;

  constructor(status: number, message: string, code?: string, auditId?: number) {
    super(message);
    this.status = status;
    this.code = code;
    this.auditId = auditId;
  }
}

let unauthorizedHandler: (() => void) | null = null;

/// 注册全局 401 未登录处理回调（跳过登录接口本身）。
export function setUnauthorizedHandler(handler: (() => void) | null): void {
  unauthorizedHandler = handler;
}

export async function requestJson<T>(
  url: string,
  init?: RequestInit,
  options?: { handleUnauthorized?: boolean },
): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const resp = await fetch(url, {
    ...init,
    headers,
    credentials: "include",
  });

  if (resp.status === 401 && options?.handleUnauthorized !== false) {
    unauthorizedHandler?.();
  }

  if (!resp.ok) {
    let message = `请求失败 (${resp.status})`;
    let code: string | undefined;
    let auditId: number | undefined;
    try {
      const data = (await resp.json()) as {
        error?: string;
        message?: string;
        code?: string;
        auditId?: number;
      };
      if (data.error) {
        message = data.error;
      } else if (data.message) {
        message = data.message;
      }
      if (typeof data.code === "string") {
        code = data.code;
      }
      if (typeof data.auditId === "number") {
        auditId = data.auditId;
      }
    } catch {
      // 响应体非 JSON 时保留默认状态码文案
    }
    throw new ApiError(resp.status, message, code, auditId);
  }

  return (await resp.json()) as T;
}

export function login(body: LoginRequest): Promise<MeResponse> {
  return requestJson<MeResponse>(
    "/api/login",
    {
      method: "POST",
      body: JSON.stringify(body),
    },
    { handleUnauthorized: false },
  );
}

export function logout(): Promise<{ ok: boolean }> {
  return requestJson<{ ok: boolean }>(
    "/api/logout",
    { method: "POST" },
    { handleUnauthorized: false },
  );
}

export function fetchMe(): Promise<MeResponse> {
  return requestJson<MeResponse>("/api/me");
}

export function fetchGames(): Promise<GameItem[]> {
  return requestJson<GameItem[]>("/api/games");
}

export function fetchManifest(gameId: string): Promise<Manifest> {
  return requestJson<Manifest>(`/api/games/${encodeURIComponent(gameId)}/manifest`);
}

export function fetchAudit(query: AuditQuery): Promise<AuditEntry[]> {
  const params = new URLSearchParams();
  if (query.game) params.set("game", query.game);
  if (query.target) params.set("target", query.target);
  if (query.action) params.set("action", query.action);
  if (query.before !== undefined) params.set("before", String(query.before));
  if (query.limit !== undefined) params.set("limit", String(query.limit));
  const qs = params.toString();
  return requestJson<AuditEntry[]>(qs ? `/api/audit?${qs}` : "/api/audit");
}

export function retryAudit(auditId: number): Promise<AuditEntry> {
  return requestJson<AuditEntry>(`/api/audit/${auditId}/retry`, {
    method: "POST",
  });
}

export function searchPlayers(gameId: string, q: string): Promise<PlayerBrief[]> {
  const params = new URLSearchParams();
  params.set("q", q);
  return requestJson<PlayerBrief[]>(
    `/api/games/${encodeURIComponent(gameId)}/players?${params.toString()}`,
  );
}

export function fetchPlayerDetail(gameId: string, playerId: number): Promise<PlayerDetail> {
  return requestJson<PlayerDetail>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}`,
  );
}

export function fetchPlayerNights(
  gameId: string,
  playerId: number,
  query?: { before?: number; limit?: number },
): Promise<NightBrief[]> {
  const params = new URLSearchParams();
  if (query?.before !== undefined) params.set("before", String(query.before));
  if (query?.limit !== undefined) params.set("limit", String(query.limit));
  const qs = params.toString();
  const base = `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/nights`;
  return requestJson<NightBrief[]>(qs ? `${base}?${qs}` : base);
}

export function fetchNightRecord(gameId: string, nightId: number): Promise<NightRecord> {
  return requestJson<NightRecord>(
    `/api/games/${encodeURIComponent(gameId)}/nights/${nightId}`,
  );
}

export function fetchPlayerCommands(
  gameId: string,
  playerId: number,
  query?: { after?: number; limit?: number },
): Promise<CommandEntry[]> {
  const params = new URLSearchParams();
  if (query?.after !== undefined) params.set("after", String(query.after));
  if (query?.limit !== undefined) params.set("limit", String(query.limit));
  const qs = params.toString();
  const base = `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/commands`;
  return requestJson<CommandEntry[]>(qs ? `${base}?${qs}` : base);
}

export type PlayerActionResponse = ActionResult & { auditId?: number };

export function banPlayer(
  gameId: string,
  playerId: number,
  body: BanRequest,
): Promise<PlayerActionResponse> {
  return requestJson<PlayerActionResponse>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/ban`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function unbanPlayer(
  gameId: string,
  playerId: number,
  body: UnbanRequest,
): Promise<PlayerActionResponse> {
  return requestJson<PlayerActionResponse>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/unban`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function renamePlayer(
  gameId: string,
  playerId: number,
  body: RenameRequest,
): Promise<PlayerActionResponse> {
  return requestJson<PlayerActionResponse>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/rename`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function fetchGrantCaps(): Promise<Record<string, number>> {
  return requestJson<Record<string, number>>("/api/grant-caps");
}

export function submitGrants(
  gameId: string,
  body: GrantRequest,
): Promise<GrantOutcome[]> {
  return requestJson<GrantOutcome[]>(
    `/api/games/${encodeURIComponent(gameId)}/grants`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function fetchConfirmWords(): Promise<Record<string, string>> {
  return requestJson<Record<string, string>>("/api/confirm-words");
}

export function fetchOpsConfig(
  gameId: string,
): Promise<Record<string, OpsConfigEntry>> {
  return requestJson<Record<string, OpsConfigEntry>>(
    `/api/games/${encodeURIComponent(gameId)}/ops-config`,
  );
}

export function putOpsConfig(
  gameId: string,
  key: string,
  body: PutOpsConfigRequest,
): Promise<PutOpsConfigResponse> {
  return requestJson<PutOpsConfigResponse>(
    `/api/games/${encodeURIComponent(gameId)}/ops-config/${encodeURIComponent(key)}`,
    {
      method: "PUT",
      body: JSON.stringify(body),
    },
  );
}

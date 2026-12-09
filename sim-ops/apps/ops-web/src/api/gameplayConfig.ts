import type { JsonValue } from "../gen/serde_json/JsonValue";
import type { ValidateGameplayConfigResponse } from "../gen/ValidateGameplayConfigResponse";
import { requestJson } from "./hub";
import type { ReplayJobDetail } from "./replay";

export type { ValidateGameplayConfigResponse };

export interface GameplayConfigPayload {
  repo: string;
  path: string;
  baseSha: string;
  fileSha: string;
  text: string;
  schema: JsonValue;
}

export interface ConfigChangeItem {
  path: string;
  oldValue: JsonValue;
  newValue: JsonValue;
}

export interface ConfigProposalItem {
  id: number;
  game: string;
  baseSha: string;
  branch: string;
  prUrl: string;
  impactJobId: number | null;
  auditId: number | null;
  createdAt: number;
}

export interface CreateProposalPayload {
  baseSha: string;
  fileSha?: string;
  text: string;
  title: string;
  impactJobId?: number | null;
  changes: ConfigChangeItem[];
}

export function fetchGameplayConfig(gameId: string): Promise<GameplayConfigPayload> {
  return requestJson<GameplayConfigPayload>(
    `/api/games/${encodeURIComponent(gameId)}/gameplay-config`,
  );
}

export function validateGameplayConfig(
  gameId: string,
  text: string,
): Promise<ValidateGameplayConfigResponse> {
  return requestJson<ValidateGameplayConfigResponse>(
    `/api/games/${encodeURIComponent(gameId)}/gameplay-config/validate`,
    {
      method: "POST",
      body: JSON.stringify({ text }),
    },
  );
}

export function startGameplayConfigImpact(
  gameId: string,
  text: string,
): Promise<ReplayJobDetail> {
  return requestJson<ReplayJobDetail>(
    `/api/games/${encodeURIComponent(gameId)}/gameplay-config/impact`,
    {
      method: "POST",
      body: JSON.stringify({ text }),
    },
  );
}

export function createGameplayConfigProposal(
  gameId: string,
  body: CreateProposalPayload,
): Promise<ConfigProposalItem> {
  return requestJson<ConfigProposalItem>(
    `/api/games/${encodeURIComponent(gameId)}/gameplay-config/proposals`,
    {
      method: "POST",
      body: JSON.stringify(body),
    },
  );
}

export function fetchGameplayConfigProposals(gameId: string): Promise<ConfigProposalItem[]> {
  return requestJson<ConfigProposalItem[]>(
    `/api/games/${encodeURIComponent(gameId)}/gameplay-config/proposals`,
  );
}

import type { RestorePreview } from "../gen/RestorePreview";
import type { RestoreResult } from "../gen/RestoreResult";
import { requestJson } from "./hub";

export type { RestorePreview, RestoreResult };

export function previewPlayerRestore(
  gameId: string,
  playerId: number,
  nightId: number,
): Promise<RestorePreview> {
  return requestJson<RestorePreview>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/restore/preview`,
    {
      method: "POST",
      body: JSON.stringify({ nightId }),
    },
  );
}

export function executePlayerRestore(
  gameId: string,
  playerId: number,
  nightId: number,
): Promise<RestoreResult> {
  return requestJson<RestoreResult>(
    `/api/games/${encodeURIComponent(gameId)}/players/${playerId}/restore`,
    {
      method: "POST",
      body: JSON.stringify({ nightId }),
    },
  );
}

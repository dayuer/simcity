import { useState } from "react";
import { Button } from "antd";
import type { SummaryField } from "../../../gen/SummaryField";
import type { RestoreResult } from "../../../api/restore";
import { useOptionalGameContext } from "../../../context/GameContext";
import { RestoreModal } from "./RestoreModal";

export interface RestoreNightButtonProps {
  gameId: string;
  playerId: number;
  nightId: number;
  capabilities?: string[];
  summaryFields?: SummaryField[];
  size?: "small" | "middle" | "large";
  onRestored?: (result: RestoreResult) => void;
}

const RESTORE_CAPABILITY = "player.restoreSnapshot";

/// 玩家详情夜晚列表每行的「回档到这一晚开始」按钮；清单不含 `player.restoreSnapshot` 时不渲染。
export function RestoreNightButton({
  gameId,
  playerId,
  nightId,
  capabilities,
  summaryFields,
  size = "small",
  onRestored,
}: RestoreNightButtonProps) {
  const ctx = useOptionalGameContext();
  const [open, setOpen] = useState(false);

  const caps = capabilities ?? ctx?.manifest?.capabilities ?? [];
  if (!caps.includes(RESTORE_CAPABILITY)) {
    return null;
  }

  const fields = summaryFields ?? ctx?.manifest?.playerSummary;

  return (
    <>
      <Button size={size} danger onClick={() => setOpen(true)}>
        回档到这一晚开始
      </Button>
      <RestoreModal
        open={open}
        gameId={gameId}
        playerId={playerId}
        nightId={nightId}
        summaryFields={fields}
        onClose={() => setOpen(false)}
        onSuccess={onRestored}
      />
    </>
  );
}

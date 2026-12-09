import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Button, Space } from "antd";
import type { PlayerDetail } from "../../../api/hub";
import { PlayerActionModal, type PlayerActionKind } from "./PlayerActionModal";

export function PlayerActionButtons({
  gameId,
  player,
  capabilities,
}: {
  gameId: string;
  player: PlayerDetail;
  capabilities: string[];
}) {
  const navigate = useNavigate();
  const [activeKind, setActiveKind] = useState<PlayerActionKind | null>(null);
  const capSet = new Set(capabilities);
  const canBan = capSet.has("player.ban");
  const canRename = capSet.has("player.rename");
  const canGrant = capSet.has("player.grant");

  return (
    <>
      <Space wrap>
        {canGrant && (
          <Button onClick={() => navigate(`/grants?playerId=${player.id}`)}>
            补偿
          </Button>
        )}
        {canBan && (
          <>
            <Button
              danger
              disabled={player.banned}
              onClick={() => setActiveKind("ban")}
            >
              封号
            </Button>
            <Button
              disabled={!player.banned}
              onClick={() => setActiveKind("unban")}
            >
              解封
            </Button>
          </>
        )}
        {canRename && (
          <Button onClick={() => setActiveKind("rename")}>强制改名</Button>
        )}
      </Space>

      <PlayerActionModal
        kind={activeKind}
        gameId={gameId}
        playerId={player.id}
        onClose={() => setActiveKind(null)}
      />
    </>
  );
}

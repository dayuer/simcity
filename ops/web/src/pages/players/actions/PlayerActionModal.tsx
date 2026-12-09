import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Input, Modal, Space, Typography, message } from "antd";
import {
  banPlayer,
  renamePlayer,
  unbanPlayer,
  type PlayerActionResponse,
} from "../../../api/hub";

export type PlayerActionKind = "ban" | "unban" | "rename";

const ACTION_META: Record<
  PlayerActionKind,
  { title: string; submitLabel: string; danger?: boolean; successText: string }
> = {
  ban: {
    title: "封号确认",
    submitLabel: "确认封号",
    danger: true,
    successText: "玩家已封号",
  },
  unban: {
    title: "解封确认",
    submitLabel: "确认解封",
    successText: "玩家已解封",
  },
  rename: {
    title: "强制改名",
    submitLabel: "确认改名",
    danger: true,
    successText: "强制改名成功",
  },
};

export function PlayerActionModal({
  kind,
  gameId,
  playerId,
  onClose,
  afterAction,
  onCompleted,
}: {
  kind: PlayerActionKind | null;
  gameId: string;
  playerId: number;
  onClose: () => void;
  afterAction?: (res: PlayerActionResponse) => Promise<void>;
  onCompleted?: () => void;
}) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [reason, setReason] = useState("");
  const [confirmId, setConfirmId] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setName("");
    setReason("");
    setConfirmId("");
    setErrorMsg(null);
  }, [kind, playerId]);

  const mutation = useMutation({
    mutationFn: async () => {
      if (!kind) {
        throw new Error("未知操作类型");
      }
      const trimmedReason = reason.trim();
      let res: PlayerActionResponse;
      if (kind === "ban") {
        res = await banPlayer(gameId, playerId, { reason: trimmedReason });
      } else if (kind === "unban") {
        res = await unbanPlayer(gameId, playerId, { reason: trimmedReason });
      } else {
        res = await renamePlayer(gameId, playerId, {
          name: name.trim(),
          reason: trimmedReason,
        });
      }
      if (afterAction) {
        await afterAction(res);
      }
      return res;
    },
    onSuccess: () => {
      if (kind) {
        message.success(ACTION_META[kind].successText);
      }
      queryClient.invalidateQueries({
        queryKey: ["player", gameId, String(playerId)],
      });
      queryClient.invalidateQueries({ queryKey: ["audit"] });
      onCompleted?.();
      onClose();
    },
    onError: (err) => {
      setErrorMsg(err instanceof Error ? err.message : "操作失败");
    },
  });

  const meta = kind ? ACTION_META[kind] : null;
  const isRename = kind === "rename";
  const canSubmit =
    Boolean(kind) &&
    reason.trim().length > 0 &&
    (!isRename || name.trim().length > 0) &&
    confirmId.trim() === String(playerId) &&
    !mutation.isPending;

  return (
    <Modal
      open={kind !== null}
      title={meta ? `${meta.title}（玩家 #${playerId}）` : ""}
      onCancel={onClose}
      destroyOnClose
      footer={[
        <Button key="cancel" onClick={onClose}>
          取消
        </Button>,
        <Button
          key="submit"
          type="primary"
          danger={meta?.danger}
          disabled={!canSubmit}
          loading={mutation.isPending}
          data-testid="player-action-submit"
          onClick={() => mutation.mutate()}
        >
          {meta?.submitLabel ?? "提交"}
        </Button>,
      ]}
    >
      <Space direction="vertical" size="middle" style={{ width: "100%" }}>
        {errorMsg && <Alert type="error" showIcon message={errorMsg} />}

        {isRename && (
          <div>
            <Typography.Text strong>新名称（必填，手动填写）</Typography.Text>
            <Input
              style={{ marginTop: 6 }}
              placeholder="请输入合规新名称"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </div>
        )}

        <div>
          <Typography.Text strong>操作原因（必填）</Typography.Text>
          <Input.TextArea
            style={{ marginTop: 6 }}
            rows={2}
            placeholder="请输入操作原因"
            value={reason}
            onChange={(e) => setReason(e.target.value)}
          />
        </div>

        <div>
          <Typography.Text strong>
            输入玩家编号确认（请输入 {playerId}）
          </Typography.Text>
          <Input
            style={{ marginTop: 6 }}
            placeholder={`请输入玩家编号 ${playerId}`}
            value={confirmId}
            onChange={(e) => setConfirmId(e.target.value)}
          />
        </div>
      </Space>
    </Modal>
  );
}

import { useNavigate } from "react-router-dom";
import { useMutation } from "@tanstack/react-query";
import { Button, message } from "antd";
import { createReplayJob } from "../../../api/replay";

export interface ReplayNightButtonProps {
  gameId: string;
  nightId: number;
  size?: "small" | "middle" | "large";
}

/// 玩家详情夜晚列表每行的「复现」按钮：发起 single 回放并跳转到时间线页。
export function ReplayNightButton({
  gameId,
  nightId,
  size = "small",
}: ReplayNightButtonProps) {
  const navigate = useNavigate();

  const mutation = useMutation({
    mutationFn: () => createReplayJob(gameId, { kind: "single", nightId }),
    onSuccess: (job) => {
      navigate(`/nights/replays/${job.id}`);
    },
    onError: (err) => {
      message.error(err instanceof Error ? err.message : "发起复现失败");
    },
  });

  return (
    <Button
      size={size}
      loading={mutation.isPending}
      onClick={() => mutation.mutate()}
    >
      复现
    </Button>
  );
}

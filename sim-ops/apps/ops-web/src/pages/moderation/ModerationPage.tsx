import { useState } from "react";
import { Link } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Card, Space, Table, Tabs, Tag, Typography, message } from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  approveModerationItem,
  fetchModerationItems,
  resolveModerationItem,
  type ModerationItem,
  type ModerationStatus,
} from "../../api/moderation";
import { useGameContext } from "../../context/GameContext";
import type { NameChangeSource } from "../../gen/NameChangeSource";
import type { NameVerdict } from "../../gen/NameVerdict";
import { PlayerActionModal } from "../players/actions/PlayerActionModal";

type ModerationTab = "pending" | "rejected" | "all";

const STATUS_META: Record<ModerationStatus, { color: string; label: string }> = {
  pending: { color: "warning", label: "待审" },
  approved: { color: "success", label: "已通过" },
  renamed: { color: "blue", label: "已改名" },
  banned: { color: "error", label: "已封号" },
  logged: { color: "default", label: "已留痕" },
};

const VERDICT_META: Record<NameVerdict, { color: string; label: string }> = {
  pass: { color: "success", label: "机审通过" },
  risky: { color: "error", label: "机审拒绝" },
  unchecked: { color: "warning", label: "未过机审" },
};

const SOURCE_LABEL: Record<NameChangeSource, string> = {
  player: "玩家",
  gm: "GM",
};

export function ModerationPage() {
  const queryClient = useQueryClient();
  const { selectedGameId } = useGameContext();

  const [activeTab, setActiveTab] = useState<ModerationTab>("pending");
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionTarget, setActionTarget] = useState<{
    kind: "rename" | "ban";
    item: ModerationItem;
  } | null>(null);

  const filter =
    activeTab === "pending"
      ? { status: "pending" as const }
      : activeTab === "rejected"
        ? { verdict: "risky" as const }
        : undefined;

  const { data: items = [], isLoading, error } = useQuery({
    queryKey: ["moderation", selectedGameId ?? "", activeTab],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchModerationItems(selectedGameId!, filter),
  });

  const approveMutation = useMutation({
    mutationFn: (id: number) => approveModerationItem(selectedGameId!, id),
    onSuccess: () => {
      setActionError(null);
      message.success("已标记审核通过");
      queryClient.invalidateQueries({ queryKey: ["moderation"] });
      queryClient.invalidateQueries({ queryKey: ["audit"] });
    },
    onError: (err) => {
      setActionError(err instanceof Error ? err.message : "审核通过操作失败");
    },
  });

  const columns: ColumnsType<ModerationItem> = [
    {
      title: "玩家",
      dataIndex: "playerId",
      key: "playerId",
      width: 100,
      render: (playerId: number) => <Link to={`/players/${playerId}`}>#{playerId}</Link>,
    },
    {
      title: "原名",
      dataIndex: "oldName",
      key: "oldName",
      render: (oldName: string | null) => oldName ?? "-",
    },
    {
      title: "新名",
      dataIndex: "newName",
      key: "newName",
      render: (newName: string) => <Typography.Text strong>{newName}</Typography.Text>,
    },
    {
      title: "来源",
      dataIndex: "source",
      key: "source",
      width: 80,
      render: (source: NameChangeSource) => SOURCE_LABEL[source] ?? source,
    },
    {
      title: "机审结果",
      dataIndex: "verdict",
      key: "verdict",
      width: 110,
      render: (verdict: NameVerdict) => {
        const meta = VERDICT_META[verdict] ?? { color: "default", label: verdict };
        return <Tag color={meta.color}>{meta.label}</Tag>;
      },
    },
    {
      title: "状态",
      dataIndex: "status",
      key: "status",
      width: 100,
      render: (st: ModerationStatus) => {
        const meta = STATUS_META[st] ?? { color: "default", label: st };
        return <Tag color={meta.color}>{meta.label}</Tag>;
      },
    },
    {
      title: "审计编号",
      dataIndex: "auditId",
      key: "auditId",
      width: 110,
      render: (auditId: number | null) => (auditId !== null ? `#${auditId}` : "-"),
    },
    {
      title: "时间",
      dataIndex: "createdAt",
      key: "createdAt",
      width: 180,
      render: (ts: number) => new Date(ts).toLocaleString("zh-CN"),
    },
    {
      title: "操作",
      key: "actions",
      width: 210,
      render: (_val, rec) =>
        rec.status === "pending" ? (
          <Space size="small">
            <Button
              size="small"
              type="primary"
              loading={approveMutation.isPending && approveMutation.variables === rec.id}
              onClick={() => approveMutation.mutate(rec.id)}
            >
              通过
            </Button>
            <Button
              size="small"
              onClick={() => {
                setActionError(null);
                setActionTarget({ kind: "rename", item: rec });
              }}
            >
              改名
            </Button>
            <Button
              size="small"
              danger
              onClick={() => {
                setActionError(null);
                setActionTarget({ kind: "ban", item: rec });
              }}
            >
              封号
            </Button>
          </Space>
        ) : (
          "-"
        ),
    },
  ];

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <Card title="公司名审核队列">
        {error && (
          <Alert
            type="error"
            showIcon
            message={error instanceof Error ? error.message : "加载审核队列失败"}
            style={{ marginBottom: 16 }}
          />
        )}
        {actionError && (
          <Alert
            type="error"
            showIcon
            closable
            onClose={() => setActionError(null)}
            message={actionError}
            style={{ marginBottom: 16 }}
          />
        )}

        <Tabs
          activeKey={activeTab}
          onChange={(key) => setActiveTab(key as ModerationTab)}
          items={[
            { key: "pending", label: "待审" },
            { key: "rejected", label: "被拒记录" },
            { key: "all", label: "全部" },
          ]}
        />

        {!selectedGameId ? (
          <Alert type="info" message="请先在左侧选择游戏" />
        ) : (
          <Table<ModerationItem>
            rowKey="id"
            loading={isLoading}
            columns={columns}
            dataSource={items}
            pagination={{ pageSize: 20 }}
          />
        )}
      </Card>

      <PlayerActionModal
        kind={actionTarget?.kind ?? null}
        gameId={selectedGameId ?? ""}
        playerId={actionTarget?.item.playerId ?? 0}
        onClose={() => setActionTarget(null)}
        afterAction={async (res) => {
          if (!actionTarget || !selectedGameId) return;
          if (typeof res.auditId !== "number") {
            throw new Error("未返回审计编号，无法关联审核记录");
          }
          await resolveModerationItem(selectedGameId, actionTarget.item.id, {
            status: actionTarget.kind === "rename" ? "renamed" : "banned",
            auditId: res.auditId,
          });
        }}
        onCompleted={() => {
          queryClient.invalidateQueries({ queryKey: ["moderation"] });
        }}
      />
    </Space>
  );
}

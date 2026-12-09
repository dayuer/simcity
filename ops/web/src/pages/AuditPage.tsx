import { useState } from "react";
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Card, Input, Space, Table, Tag, Typography } from "antd";
import type { ColumnsType } from "antd/es/table";
import { fetchAudit, retryAudit, type AuditEntry, type AuditStatus } from "../api/hub";
import { JsonDiffView } from "../components/JsonDiffView";
import { useGameContext } from "../context/GameContext";

const PAGE_LIMIT = 50;

const STATUS_META: Record<AuditStatus, { color: string; text: string }> = {
  ok: { color: "success", text: "成功" },
  failed: { color: "error", text: "失败" },
  pending: { color: "warning", text: "待确认" },
};

export function AuditPage() {
  const queryClient = useQueryClient();
  const { selectedGameId, gamesLoading } = useGameContext();

  const [targetInput, setTargetInput] = useState("");
  const [actionInput, setActionInput] = useState("");
  const [filters, setFilters] = useState<{ target?: string; action?: string; before?: number }>({});
  const [retryError, setRetryError] = useState<string | null>(null);

  const queryKey = [
    "audit",
    selectedGameId ?? "",
    filters.target ?? "",
    filters.action ?? "",
    filters.before ?? null,
  ];

  const { data: entries = [], isLoading, error } = useQuery({
    queryKey,
    enabled: !gamesLoading,
    placeholderData: keepPreviousData,
    queryFn: () =>
      fetchAudit({
        game: selectedGameId ?? undefined,
        target: filters.target,
        action: filters.action,
        before: filters.before,
        limit: PAGE_LIMIT,
      }),
  });

  const retryMutation = useMutation({
    mutationFn: (id: number) => retryAudit(id),
    onSuccess: () => {
      setRetryError(null);
      queryClient.invalidateQueries({ queryKey: ["audit"] });
    },
    onError: (err) => {
      setRetryError(err instanceof Error ? err.message : "重试失败");
    },
  });

  const applyFilters = () => {
    setFilters({
      target: targetInput.trim() || undefined,
      action: actionInput.trim() || undefined,
      before: undefined,
    });
  };

  const resetFilters = () => {
    setTargetInput("");
    setActionInput("");
    setFilters({});
  };

  const columns: ColumnsType<AuditEntry> = [
    {
      title: "时间",
      dataIndex: "at",
      key: "at",
      width: 190,
      render: (at: number) => new Date(at).toLocaleString("zh-CN"),
    },
    {
      title: "操作人",
      dataIndex: "operator",
      key: "operator",
      width: 120,
    },
    {
      title: "动作",
      dataIndex: "action",
      key: "action",
      width: 180,
    },
    {
      title: "目标",
      dataIndex: "target",
      key: "target",
      width: 160,
    },
    {
      title: "状态",
      dataIndex: "status",
      key: "status",
      width: 100,
      render: (status: AuditStatus) => {
        const meta = STATUS_META[status] ?? { color: "default", text: status };
        return <Tag color={meta.color}>{meta.text}</Tag>;
      },
    },
    {
      title: "操作",
      key: "ops",
      width: 110,
      render: (_val, record) =>
        record.status === "pending" ? (
          <Button
            size="small"
            type="link"
            loading={retryMutation.isPending && retryMutation.variables === record.id}
            onClick={() => retryMutation.mutate(record.id)}
          >
            重试
          </Button>
        ) : null,
    },
  ];

  const lastEntry = entries.length >= PAGE_LIMIT ? entries[entries.length - 1] : undefined;

  return (
    <Card title="审计日志">
      <Space wrap style={{ marginBottom: 16 }}>
        <Input
          placeholder="目标"
          aria-label="目标"
          value={targetInput}
          onChange={(e) => setTargetInput(e.target.value)}
          onPressEnter={applyFilters}
          style={{ width: 200 }}
        />
        <Input
          placeholder="动作"
          aria-label="动作"
          value={actionInput}
          onChange={(e) => setActionInput(e.target.value)}
          onPressEnter={applyFilters}
          style={{ width: 200 }}
        />
        <Button type="primary" onClick={applyFilters}>
          筛选
        </Button>
        <Button onClick={resetFilters}>重置</Button>
      </Space>

      {error && (
        <Alert
          type="error"
          showIcon
          message={error instanceof Error ? error.message : "加载审计日志失败"}
          style={{ marginBottom: 16 }}
        />
      )}

      {retryError && (
        <Alert
          type="error"
          showIcon
          closable
          onClose={() => setRetryError(null)}
          message={`重试失败：${retryError}`}
          style={{ marginBottom: 16 }}
        />
      )}

      <Table<AuditEntry>
        rowKey="id"
        loading={gamesLoading || isLoading}
        columns={columns}
        dataSource={entries}
        pagination={false}
        expandable={{
          expandedRowRender: (record) => (
            <Space direction="vertical" size="small" style={{ width: "100%" }}>
              <Typography.Text type="secondary">
                幂等键（requestId）：<code>{record.requestId}</code>
              </Typography.Text>
              {record.error && (
                <Alert type="error" showIcon message={`错误信息：${record.error}`} />
              )}
              <JsonDiffView
                request={record.request}
                before={record.before}
                after={record.after}
              />
            </Space>
          ),
        }}
      />

      {lastEntry && (
        <div style={{ marginTop: 16, textAlign: "center" }}>
          <Button
            onClick={() =>
              setFilters((prev) => ({
                ...prev,
                before: lastEntry.id,
              }))
            }
          >
            加载更早记录
          </Button>
        </div>
      )}
    </Card>
  );
}

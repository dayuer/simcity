import { useEffect, useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { Alert, Card, Collapse, Empty, Space, Table, Tag, Typography } from "antd";
import type { ColumnsType } from "antd/es/table";
import { fetchAlerts, type AlertEvent } from "../../api/alerts";

const BASE_DOCUMENT_TITLE = "运营中台";
const REFRESH_INTERVAL_MS = 30_000;

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

export function formatAbsoluteTime(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(
    d.getHours(),
  )}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}

export function formatRelativeTime(ms: number, nowMs = Date.now()): string {
  const diffSec = Math.max(0, Math.floor((nowMs - ms) / 1000));
  if (diffSec < 60) {
    return `${diffSec} 秒前`;
  }
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) {
    return `${diffMin} 分钟前`;
  }
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) {
    return `${diffHours} 小时前`;
  }
  const diffDays = Math.floor(diffHours / 24);
  return `${diffDays} 天前`;
}

export function formatDuration(startMs: number, endMs: number): string {
  const totalSec = Math.max(0, Math.floor((endMs - startMs) / 1000));
  if (totalSec < 60) {
    return `${totalSec} 秒`;
  }
  const days = Math.floor(totalSec / 86_400);
  const hours = Math.floor((totalSec % 86_400) / 3_600);
  const minutes = Math.floor((totalSec % 3_600) / 60);
  const seconds = totalSec % 60;
  const parts: string[] = [];
  if (days > 0) parts.push(`${days} 天`);
  if (hours > 0) parts.push(`${hours} 小时`);
  if (minutes > 0) parts.push(`${minutes} 分钟`);
  if (seconds > 0 && days === 0) parts.push(`${seconds} 秒`);
  return parts.join(" ");
}

function severityRank(severity: string): number {
  const s = severity.toLowerCase();
  if (s === "critical") return 0;
  if (s === "warning") return 1;
  return 2;
}

function isCriticalSeverity(severity: string): boolean {
  return severity.toLowerCase() === "critical";
}

interface DisplayActiveAlert {
  key: string;
  alertname: string;
  severity: string;
  summary: string;
  value: string;
  startedAt: number | null;
  isMonitorDown?: boolean;
}

export function AlertsSection() {
  const { data, isLoading, isError, error } = useQuery({
    queryKey: ["alerts"],
    queryFn: fetchAlerts,
    refetchInterval: REFRESH_INTERVAL_MS,
  });

  const activeAlerts = useMemo<DisplayActiveAlert[]>(() => {
    const items: DisplayActiveAlert[] = [];
    if (data?.monitorDown) {
      items.push({
        key: "__monitor_down__",
        alertname: "MonitorDown",
        severity: "critical",
        summary: "监控本身不可用：无法连接 Prometheus，以下状态可能已过期",
        value: "unreachable",
        startedAt: null,
        isMonitorDown: true,
      });
    }
    const sorted = [...(data?.active ?? [])].sort((a, b) => {
      const rankDiff = severityRank(a.severity) - severityRank(b.severity);
      if (rankDiff !== 0) return rankDiff;
      return b.startedAt - a.startedAt || b.id - a.id;
    });
    for (const item of sorted) {
      items.push({
        key: String(item.id),
        alertname: item.alertname,
        severity: item.severity,
        summary: item.summary,
        value: item.value,
        startedAt: item.startedAt,
      });
    }
    return items;
  }, [data]);

  const hasCritical = activeAlerts.some((item) => isCriticalSeverity(item.severity));

  useEffect(() => {
    document.title = hasCritical ? `(!) ${BASE_DOCUMENT_TITLE}` : BASE_DOCUMENT_TITLE;
    return () => {
      document.title = BASE_DOCUMENT_TITLE;
    };
  }, [hasCritical]);

  const history = data?.history ?? [];

  const historyColumns: ColumnsType<AlertEvent> = [
    {
      title: "级别",
      dataIndex: "severity",
      key: "severity",
      width: 100,
      render: (severity: string) => (
        <Tag color={isCriticalSeverity(severity) ? "red" : "orange"}>
          {severity.toUpperCase()}
        </Tag>
      ),
    },
    {
      title: "告警内容",
      dataIndex: "summary",
      key: "summary",
      render: (summary: string, record) => (
        <Space size={6} wrap>
          <Typography.Text strong>{record.alertname}</Typography.Text>
          <Typography.Text>{summary}</Typography.Text>
        </Space>
      ),
    },
    {
      title: "开始时间",
      dataIndex: "startedAt",
      key: "startedAt",
      width: 180,
      render: (startedAt: number) => formatAbsoluteTime(startedAt),
    },
    {
      title: "恢复时间",
      dataIndex: "resolvedAt",
      key: "resolvedAt",
      width: 180,
      render: (resolvedAt: number | null) =>
        resolvedAt !== null ? formatAbsoluteTime(resolvedAt) : "-",
    },
    {
      title: "持续时长",
      key: "duration",
      width: 140,
      render: (_, record) =>
        record.resolvedAt !== null ? formatDuration(record.startedAt, record.resolvedAt) : "-",
    },
  ];

  return (
    <Card
      title="异常告警"
      loading={isLoading}
      extra={
        activeAlerts.length > 0 ? (
          <Tag color={hasCritical ? "red" : "orange"}>当前触发 {activeAlerts.length} 条</Tag>
        ) : (
          <Tag color="green">运行正常</Tag>
        )
      }
    >
      <Space direction="vertical" size={12} style={{ width: "100%" }}>
        {isError && (
          <Alert
            type="warning"
            showIcon
            message={`加载告警状态失败：${error instanceof Error ? error.message : "未知错误"}`}
          />
        )}

        {!isError && activeAlerts.length === 0 && <Empty description="暂无正在触发的告警" />}

        {activeAlerts.length > 0 && (
          <Space direction="vertical" size={8} style={{ width: "100%" }} data-testid="active-alerts-list">
            {activeAlerts.map((item) => {
              const critical = isCriticalSeverity(item.severity);
              return (
                <div
                  key={item.key}
                  data-testid="active-alert-item"
                  data-severity={item.severity}
                  style={{
                    border: `1px solid ${critical ? "#ffccc7" : "#ffd591"}`,
                    backgroundColor: critical ? "#fff2f0" : "#fffbe6",
                    borderRadius: 6,
                    padding: "10px 14px",
                  }}
                >
                  <Space direction="vertical" size={4} style={{ width: "100%" }}>
                    <Space size={8} wrap>
                      <Tag color={critical ? "red" : "orange"}>{item.severity.toUpperCase()}</Tag>
                      <Typography.Text strong style={{ color: critical ? "#cf1322" : "#d46b08" }}>
                        {item.alertname}
                      </Typography.Text>
                      <Typography.Text>{item.summary}</Typography.Text>
                    </Space>
                    <Space size={16} wrap>
                      <Typography.Text type="secondary">
                        开始时间：
                        {item.startedAt !== null
                          ? `${formatRelativeTime(item.startedAt)}（${formatAbsoluteTime(item.startedAt)}）`
                          : "刚刚检测到"}
                      </Typography.Text>
                      {!item.isMonitorDown && (
                        <Typography.Text type="secondary">
                          当前值：{item.value || "-"}
                        </Typography.Text>
                      )}
                    </Space>
                  </Space>
                </div>
              );
            })}
          </Space>
        )}

        <Collapse
          size="small"
          items={[
            {
              key: "history",
              label: `最近 7 天告警历史（${history.length} 条）`,
              children: (
                <Table
                  rowKey="id"
                  size="small"
                  pagination={false}
                  columns={historyColumns}
                  dataSource={history}
                  locale={{ emptyText: "最近 7 天暂无已恢复告警" }}
                />
              ),
            },
          ]}
        />
      </Space>
    </Card>
  );
}

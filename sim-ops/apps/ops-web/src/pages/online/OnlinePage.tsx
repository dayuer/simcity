import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { Alert, Card, Empty, Space, Statistic, Typography } from "antd";
import type { EChartsOption } from "echarts";
import { fetchOnline } from "../../api/online";
import { EChart } from "../../components/EChart";
import { useGameContext } from "../../context/GameContext";

const REFRESH_INTERVAL_MS = 30_000;

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function formatHourLabel(ms: number): string {
  const d = new Date(ms);
  return `${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(
    d.getMinutes(),
  )}`;
}

export function OnlinePage() {
  const { selectedGameId } = useGameContext();

  const { data, isLoading, isError, error } = useQuery({
    queryKey: ["online", selectedGameId],
    queryFn: () => fetchOnline(selectedGameId!),
    enabled: Boolean(selectedGameId),
    refetchInterval: REFRESH_INTERVAL_MS,
  });

  const hourlyOption = useMemo<EChartsOption>(() => {
    const points = data?.hourly ?? [];
    return {
      tooltip: { trigger: "axis" },
      grid: { left: 48, right: 20, top: 20, bottom: 32 },
      xAxis: {
        type: "category",
        data: points.map((p) => formatHourLabel(p.at)),
      },
      yAxis: {
        type: "value",
        name: "连接数",
        minInterval: 1,
      },
      series: [
        {
          name: "在线连接数",
          type: "line",
          smooth: true,
          showSymbol: false,
          data: points.map((p) => p.value),
        },
      ],
    };
  }, [data?.hourly]);

  const dauOption = useMemo<EChartsOption>(() => {
    const points = data?.dau ?? [];
    return {
      tooltip: { trigger: "axis" },
      grid: { left: 48, right: 20, top: 20, bottom: 32 },
      xAxis: {
        type: "category",
        data: points.map((p) => p.date),
      },
      yAxis: {
        type: "value",
        name: "活跃玩家数",
        minInterval: 1,
      },
      series: [
        {
          name: "每日活跃玩家数（DAU）",
          type: "bar",
          data: points.map((p) => p.activePlayers),
        },
      ],
    };
  }, [data?.dau]);

  if (!selectedGameId) {
    return <Empty description="请先在左侧选择游戏" />;
  }

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      {isError && (
        <Alert
          type="error"
          showIcon
          message={`加载在线数据失败：${error instanceof Error ? error.message : "未知错误"}`}
        />
      )}

      {data?.prometheusUnavailable && (
        <Alert
          type="warning"
          showIcon
          message="监控不可用"
          description={
            data.prometheusError ||
            "Prometheus 当前不可达，实时连接数与 7 天趋势暂不可用；DAU 数据仍正常展示。"
          }
        />
      )}

      <Card loading={isLoading}>
        <Space direction="vertical" size={6}>
          <Statistic
            title="当前在线（WebSocket 连接数）"
            value={data?.now !== null && data?.now !== undefined ? data.now : "-"}
            suffix={data?.now !== null && data?.now !== undefined ? "连接" : undefined}
          />
          <Typography.Text type="secondary">
            口径：Prometheus 实时指标 ws_connections
            合计（统计对象为 WebSocket 连接数，单个玩家可能同时保持多个连接；每 30 秒自动刷新）。
          </Typography.Text>
        </Space>
      </Card>

      <Card title="最近 7 天按小时在线趋势" loading={isLoading}>
        <Space direction="vertical" size={8} style={{ width: "100%" }}>
          {data?.hourly === null || data?.hourly === undefined ? (
            <Empty description="监控不可用，暂无最近 7 天在线趋势数据" />
          ) : data.hourly.length === 0 ? (
            <Empty description="最近 7 天暂无在线趋势采样点" />
          ) : (
            <EChart option={hourlyOption} testId="online-hourly-chart" />
          )}
          <Typography.Text type="secondary">
            口径：最近 7 天按 1 小时步长查询 max_over_time(ws_connections[1h])，反映每小时峰值连接数。
          </Typography.Text>
        </Space>
      </Card>

      <Card title="最近 30 天每日活跃玩家数（DAU）" loading={isLoading}>
        <Space direction="vertical" size={8} style={{ width: "100%" }}>
          {(data?.dau ?? []).length > 0 ? (
            <EChart option={dauOption} testId="online-dau-chart" />
          ) : (
            <Empty description="暂无每日活跃玩家数数据" />
          )}
          <Typography.Text type="secondary">
            口径：基于已同步的业务事件 game_events 按自然日（UTC+8）统计去重玩家数 COUNT(DISTINCT
            player_id)，不依赖 Prometheus。
          </Typography.Text>
        </Space>
      </Card>
    </Space>
  );
}

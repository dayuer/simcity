import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  Alert,
  Card,
  Collapse,
  DatePicker,
  Empty,
  InputNumber,
  Radio,
  Space,
  Statistic,
  Table,
  Tag,
  Typography,
} from "antd";
import type { RangePickerProps } from "antd/es/date-picker";
import type { ColumnsType } from "antd/es/table";
import type { EChartsOption } from "echarts";
import { fetchChapters, type ChapterStatsItem } from "../../api/chapters";
import { EChart } from "../../components/EChart";
import { useGameContext } from "../../context/GameContext";

type RangePreset = "7d" | "30d" | "90d" | "custom";

const PRESET_DAYS: Record<Exclude<RangePreset, "custom">, number> = {
  "7d": 7,
  "30d": 30,
  "90d": 90,
};

const MS_PER_DAY = 86_400_000;

export function ChaptersPage() {
  const { selectedGameId, manifest } = useGameContext();
  const [preset, setPreset] = useState<RangePreset>("30d");
  const [anchorMs, setAnchorMs] = useState<number>(() => Date.now());
  const [customRange, setCustomRange] = useState<RangePickerProps["value"]>(null);
  const [stuckDays, setStuckDays] = useState<number>(3);

  const { fromMs, toMs } = useMemo(() => {
    if (preset === "custom" && customRange && customRange[0] && customRange[1]) {
      return {
        fromMs: customRange[0].startOf("day").valueOf(),
        toMs: customRange[1].endOf("day").valueOf(),
      };
    }
    const days = PRESET_DAYS[preset === "custom" ? "30d" : preset];
    return {
      fromMs: anchorMs - days * MS_PER_DAY,
      toMs: anchorMs,
    };
  }, [preset, anchorMs, customRange]);

  const { data, isLoading, isError, error } = useQuery({
    queryKey: ["chapters", selectedGameId, fromMs, toMs, stuckDays],
    queryFn: () =>
      fetchChapters(selectedGameId!, {
        from: fromMs,
        to: toMs,
        stuckDays,
      }),
    enabled: Boolean(selectedGameId),
  });

  // 章节标题严格取自清单（优先当前 manifest，其次后端返回的清单标题或「第 n 章」）
  const manifestChapterMap = useMemo(() => {
    const map = new Map<number, string>();
    for (const ch of manifest?.chapters ?? []) {
      const title = ch.title.trim();
      if (title) {
        map.set(ch.n, title);
      }
    }
    return map;
  }, [manifest]);

  const rows = useMemo(() => {
    return (data?.chapters ?? []).map((item) => {
      const manifestTitle = manifestChapterMap.get(item.n);
      const displayTitle = manifestTitle || item.title || `第 ${item.n} 章`;
      return {
        ...item,
        displayTitle,
        hasManifestTitle: Boolean(manifestTitle),
      };
    });
  }, [data, manifestChapterMap]);

  const funnelOption = useMemo<EChartsOption>(() => {
    return {
      tooltip: {
        trigger: "item",
        formatter: (params: unknown) => {
          const p = params as { name?: string; value?: number; data?: { passRateText?: string } };
          const rate = p.data?.passRateText ? `<br/>过章率：${p.data.passRateText}` : "";
          return `${p.name ?? ""}<br/>到达局数：${p.value ?? 0}${rate}`;
        },
      },
      series: [
        {
          name: "关卡漏斗",
          type: "funnel",
          left: "10%",
          top: 20,
          bottom: 20,
          width: "80%",
          sort: "none",
          gap: 4,
          label: {
            show: true,
            position: "inside",
            formatter: "{b}: {c} 局",
          },
          data: rows.map((r) => ({
            name: r.displayTitle,
            value: r.reachedRuns,
            passRateText:
              r.passRate !== null ? `${(r.passRate * 100).toFixed(1)}%` : undefined,
          })),
        },
      ],
    };
  }, [rows]);

  type ChapterTableRow = ChapterStatsItem & {
    displayTitle: string;
    hasManifestTitle: boolean;
  };

  const activeStuckDays = data?.stuckDays ?? stuckDays;

  const columns: ColumnsType<ChapterTableRow> = [
    {
      title: "章节",
      dataIndex: "displayTitle",
      key: "displayTitle",
      render: (title: string, record) => (
        <Space size={8}>
          <Typography.Text strong>{title}</Typography.Text>
          {record.hasManifestTitle && <Tag>第 {record.n} 章</Tag>}
        </Space>
      ),
    },
    {
      title: "当前人数",
      dataIndex: "currentPlayers",
      key: "currentPlayers",
      align: "right",
    },
    {
      title: "到达局数",
      dataIndex: "reachedRuns",
      key: "reachedRuns",
      align: "right",
    },
    {
      title: "过章率",
      dataIndex: "passRate",
      key: "passRate",
      align: "right",
      render: (v: number | null) => (v !== null ? `${(v * 100).toFixed(1)}%` : "-"),
    },
    {
      title: "过章平均晚数",
      dataIndex: "avgNightsToPass",
      key: "avgNightsToPass",
      align: "right",
      render: (v: number | null) => (v !== null ? v.toFixed(1) : "-"),
    },
    {
      title: "过章中位数晚数",
      dataIndex: "medianNightsToPass",
      key: "medianNightsToPass",
      align: "right",
      render: (v: number | null) => (v !== null ? v.toFixed(1) : "-"),
    },
    {
      title: `卡关流失（${activeStuckDays} 天未活跃）`,
      dataIndex: "stuckPlayers",
      key: "stuckPlayers",
      align: "right",
    },
    {
      title: "破产局数",
      dataIndex: "bankruptRuns",
      key: "bankruptRuns",
      align: "right",
    },
  ];

  const handlePresetChange = (nextPreset: Exclude<RangePreset, "custom">) => {
    setPreset(nextPreset);
    setCustomRange(null);
    setAnchorMs(Date.now());
  };

  const handleRangeChange: RangePickerProps["onChange"] = (dates) => {
    if (dates && dates[0] && dates[1]) {
      setCustomRange(dates);
      setPreset("custom");
    } else {
      setCustomRange(null);
      setPreset("30d");
      setAnchorMs(Date.now());
    }
  };

  if (!selectedGameId) {
    return <Empty description="请先在左侧选择游戏" />;
  }

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <Card>
        <Space wrap size={16} style={{ width: "100%", justifyContent: "space-between" }}>
          <Space wrap size={16}>
            <Space size={8}>
              <Typography.Text>开局时间范围：</Typography.Text>
              <Radio.Group
                optionType="button"
                value={preset === "custom" ? undefined : preset}
                onChange={(e) =>
                  handlePresetChange(e.target.value as Exclude<RangePreset, "custom">)
                }
                options={[
                  { label: "最近 7 天", value: "7d" },
                  { label: "最近 30 天", value: "30d" },
                  { label: "最近 90 天", value: "90d" },
                ]}
              />
              <DatePicker.RangePicker
                value={customRange}
                onChange={handleRangeChange}
                placeholder={["开始日期", "结束日期"]}
              />
            </Space>

            <Space size={8}>
              <Typography.Text>卡关阈值（天）：</Typography.Text>
              <InputNumber
                aria-label="卡关天数"
                min={1}
                max={365}
                precision={0}
                value={stuckDays}
                onChange={(v) => {
                  if (typeof v === "number" && Number.isFinite(v) && v >= 1 && v <= 365) {
                    setStuckDays(Math.round(v));
                  }
                }}
              />
            </Space>
          </Space>

          <Space size={24}>
            <Statistic title="统计局数" value={data?.totalRuns ?? 0} />
            <Statistic title="活跃玩家总数" value={data?.totalPlayers ?? 0} />
          </Space>
        </Space>
      </Card>

      {isError && (
        <Alert
          type="error"
          showIcon
          message={`加载关卡数据失败：${error instanceof Error ? error.message : "未知错误"}`}
        />
      )}

      <Card title="章节漏斗" loading={isLoading}>
        {rows.length > 0 ? (
          <EChart option={funnelOption} testId="chapters-funnel-chart" />
        ) : (
          <Empty description="暂无章节事件数据" />
        )}
      </Card>

      <Card title="各章节明细" loading={isLoading}>
        <Table
          rowKey="n"
          pagination={false}
          columns={columns}
          dataSource={rows}
          locale={{ emptyText: "暂无章节数据" }}
        />
      </Card>

      <Collapse
        items={[
          {
            key: "definitions",
            label: "口径说明",
            children: (
              <Space direction="vertical" size={6}>
                <Typography.Text>
                  <strong>一局</strong>：同一个玩家从 <code>run_started</code> 或{" "}
                  <code>run_reset</code> 开始，到下一次 <code>run_reset</code>{" "}
                  为止。漏斗、过章晚数与破产分布按「局」统计，并按开局时间落在所选时间范围内筛选（默认最近 30 天）。
                </Typography.Text>
                <Typography.Text>
                  <strong>当前人数</strong>：每个玩家最新一局里最后一条携带 <code>ch</code>{" "}
                  字段的事件所在章节（反映实时玩家分布，不受开局时间窗截断）。
                </Typography.Text>
                <Typography.Text>
                  <strong>到达人数（到达局数）</strong>：所选时间范围内开局的局中，出现过{" "}
                  <code>ch ≥ n</code> 事件的局数；<strong>过章率</strong> = 到达第 n+1 章局数 /
                  到达第 n 章局数。
                </Typography.Text>
                <Typography.Text>
                  <strong>过章平均 / 中位数晚数</strong>：仅统计已通过第 n 章（出现{" "}
                  <code>chapter_completed</code> 或后续到达更高章节）的局，在第 n 章期间{" "}
                  <code>night_settled</code> 事件条数的平均值与中位数。
                </Typography.Text>
                <Typography.Text>
                  <strong>卡关流失</strong>：玩家最新一局停在第 n 章，且该局最后一条事件早于{" "}
                  N 天前（N 可在页面上方调整，默认 3 天）。
                </Typography.Text>
                <Typography.Text>
                  <strong>破产分布</strong>：所选时间范围内开局的局中，出现{" "}
                  <code>night_settled.bankrupt = true</code> 的局数按当时所在 <code>ch</code>{" "}
                  分组统计。
                </Typography.Text>
              </Space>
            ),
          },
        ]}
      />
    </Space>
  );
}

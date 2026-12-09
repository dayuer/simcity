import { useEffect, useState, type HTMLAttributes } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import JsonView from "@uiw/react-json-view";
import {
  Alert,
  Button,
  Card,
  Drawer,
  Empty,
  Space,
  Spin,
  Table,
  Tabs,
  Tag,
  Typography,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  fetchNightRecord,
  fetchPlayerCommands,
  fetchPlayerDetail,
  fetchPlayerNights,
  type CommandEntry,
  type JsonValue,
  type LedgerEntry,
  type NightBrief,
} from "../../api/hub";
import { useGameContext } from "../../context/GameContext";
import { PlayerActionButtons } from "./actions/PlayerActionButtons";
import { ReplayNightButton } from "./nights";
import { PlayerSummaryCards } from "./PlayerSummaryCards";
import { RestoreNightButton } from "./restore";

const NIGHTS_PAGE_SIZE = 20;
const COMMANDS_PAGE_SIZE = 50;

function formatTime(ts: number | null): string {
  if (ts === null) return "-";
  return new Date(ts).toLocaleString("zh-CN");
}

function ReadOnlyJson({ value }: { value: JsonValue | object | null | undefined }) {
  if (value !== null && typeof value === "object") {
    return (
      <JsonView
        value={value as object}
        collapsed={2}
        displayDataTypes={false}
        enableClipboard={false}
      />
    );
  }
  return (
    <pre style={{ margin: 0, whiteSpace: "pre-wrap" }}>
      {JSON.stringify(value ?? null, null, 2)}
    </pre>
  );
}

const LEDGER_COLUMNS: ColumnsType<LedgerEntry> = [
  { title: "流水 ID", dataIndex: "id", key: "id", width: 100 },
  { title: "类型", dataIndex: "kind", key: "kind", width: 140 },
  { title: "数量", dataIndex: "amount", key: "amount", width: 120 },
  {
    title: "夜晚 ID",
    dataIndex: "nightId",
    key: "nightId",
    width: 110,
    render: (v: number | null) => v ?? "-",
  },
  {
    title: "去重单号",
    dataIndex: "dedupKey",
    key: "dedupKey",
    render: (v: string | null) => v ?? "-",
  },
  {
    title: "创建时间",
    dataIndex: "createdAt",
    key: "createdAt",
    width: 190,
    render: (v: number) => formatTime(v),
  },
  {
    title: "入账时间",
    dataIndex: "appliedAt",
    key: "appliedAt",
    width: 190,
    render: (v: number | null) => formatTime(v),
  },
  {
    title: "回档作废",
    dataIndex: "voidedByRestore",
    key: "voidedByRestore",
    width: 100,
    render: (v: boolean) => (v ? <Tag color="warning">已作废</Tag> : "有效"),
  },
];

export function PlayerDetailPage() {
  const { playerId } = useParams<{ playerId: string }>();
  const navigate = useNavigate();
  const { selectedGameId, manifest } = useGameContext();

  const numericPlayerId = Number(playerId);
  const validPlayerId = Number.isInteger(numericPlayerId) && numericPlayerId > 0;

  const [beforeStack, setBeforeStack] = useState<Array<number | undefined>>([undefined]);
  const [afterStack, setAfterStack] = useState<Array<number | undefined>>([undefined]);
  const [selectedNightId, setSelectedNightId] = useState<number | null>(null);

  useEffect(() => {
    setBeforeStack([undefined]);
    setAfterStack([undefined]);
    setSelectedNightId(null);
  }, [selectedGameId, playerId]);

  const currentBefore = beforeStack[beforeStack.length - 1];
  const currentAfter = afterStack[afterStack.length - 1];

  const {
    data: player,
    isLoading,
    error,
  } = useQuery({
    queryKey: ["player", selectedGameId, String(numericPlayerId)],
    enabled: Boolean(selectedGameId) && validPlayerId,
    queryFn: () => fetchPlayerDetail(selectedGameId!, numericPlayerId),
  });

  const {
    data: nights = [],
    isLoading: nightsLoading,
    error: nightsError,
  } = useQuery({
    queryKey: ["player-nights", selectedGameId, String(numericPlayerId), currentBefore ?? null],
    enabled: Boolean(selectedGameId) && validPlayerId && Boolean(player),
    queryFn: () =>
      fetchPlayerNights(selectedGameId!, numericPlayerId, {
        before: currentBefore,
        limit: NIGHTS_PAGE_SIZE,
      }),
  });

  const {
    data: commands = [],
    isLoading: commandsLoading,
    error: commandsError,
  } = useQuery({
    queryKey: ["player-commands", selectedGameId, String(numericPlayerId), currentAfter ?? null],
    enabled: Boolean(selectedGameId) && validPlayerId && Boolean(player),
    queryFn: () =>
      fetchPlayerCommands(selectedGameId!, numericPlayerId, {
        after: currentAfter,
        limit: COMMANDS_PAGE_SIZE,
      }),
  });

  const {
    data: nightRecord,
    isLoading: nightRecordLoading,
    error: nightRecordError,
  } = useQuery({
    queryKey: ["night-record", selectedGameId, selectedNightId],
    enabled: Boolean(selectedGameId) && selectedNightId !== null,
    queryFn: () => fetchNightRecord(selectedGameId!, selectedNightId!),
  });

  if (!validPlayerId) {
    return <Alert type="error" showIcon message={`非法的玩家编号: ${playerId ?? ""}`} />;
  }

  if (isLoading) {
    return (
      <div style={{ display: "grid", placeItems: "center", padding: 48 }}>
        <Spin size="large" />
      </div>
    );
  }

  if (error || !player) {
    return (
      <Space direction="vertical" size="middle" style={{ width: "100%" }}>
        <Button onClick={() => navigate("/players")}>返回搜索</Button>
        <Alert
          type="error"
          showIcon
          message={error instanceof Error ? error.message : "加载玩家详情失败"}
        />
      </Space>
    );
  }

  const capabilities = new Set(manifest?.capabilities ?? []);

  const nightColumns: ColumnsType<NightBrief> = [
    { title: "夜晚 ID", dataIndex: "id", key: "id", width: 100 },
    { title: "状态", dataIndex: "status", key: "status", width: 100 },
    { title: "模拟版本", dataIndex: "simVersion", key: "simVersion", width: 100 },
    {
      title: "配置哈希",
      dataIndex: "configHash",
      key: "configHash",
      ellipsis: true,
    },
    {
      title: "净收益",
      dataIndex: "net",
      key: "net",
      width: 110,
      render: (net: number | null) => (net === null ? "-" : net),
    },
    {
      title: "哈希校验",
      dataIndex: "hashMatch",
      key: "hashMatch",
      width: 110,
      render: (match: boolean | null) => {
        if (match === false) return <Tag color="error">不一致</Tag>;
        if (match === true) return <Tag color="success">一致</Tag>;
        return <Tag>未校验</Tag>;
      },
    },
    {
      title: "开始时间",
      dataIndex: "startedAt",
      key: "startedAt",
      width: 185,
      render: (v: number) => formatTime(v),
    },
    {
      title: "结算时间",
      dataIndex: "settledAt",
      key: "settledAt",
      width: 185,
      render: (v: number | null) => formatTime(v),
    },
    {
      title: "操作",
      key: "action",
      width: 280,
      render: (_, record) => (
        <Space size="small">
          <Button type="link" size="small" onClick={() => setSelectedNightId(record.id)}>
            查看整晚
          </Button>
          {selectedGameId && (
            <ReplayNightButton gameId={selectedGameId} nightId={record.id} />
          )}
          {selectedGameId && (
            <RestoreNightButton
              gameId={selectedGameId}
              playerId={numericPlayerId}
              nightId={record.id}
              capabilities={manifest?.capabilities}
              summaryFields={manifest?.playerSummary}
            />
          )}
        </Space>
      ),
    },
  ];

  const commandColumns: ColumnsType<CommandEntry> = [
    { title: "指令 ID", dataIndex: "cmdId", key: "cmdId", width: 180 },
    { title: "基准版本", dataIndex: "baseVersion", key: "baseVersion", width: 100 },
    {
      title: "创建时间",
      dataIndex: "createdAt",
      key: "createdAt",
      width: 190,
      render: (v: number) => formatTime(v),
    },
    {
      title: "指令内容",
      dataIndex: "cmd",
      key: "cmd",
      render: (v: JsonValue) => <code>{JSON.stringify(v)}</code>,
    },
    {
      title: "响应结果",
      dataIndex: "response",
      key: "response",
      render: (v: JsonValue) => <code>{JSON.stringify(v)}</code>,
    },
  ];

  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <Card size="small">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 12,
          }}
        >
          <Space wrap>
            <Button onClick={() => navigate("/players")}>返回搜索</Button>
            <Typography.Title level={4} style={{ margin: 0 }}>
              玩家 #{player.id}
            </Typography.Title>
            {player.banned ? (
              <Tag color="error">已封禁</Tag>
            ) : (
              <Tag color="success">正常</Tag>
            )}
            <Typography.Text type="secondary">
              存档版本：{player.saveVersion}
            </Typography.Text>
            <Typography.Text type="secondary">
              注册时间：{formatTime(player.createdAt)}
            </Typography.Text>
            {capabilities.has("moderation.names") && (
              <Link to={`/moderation?playerId=${player.id}`}>
                <Button size="small">改名记录</Button>
              </Link>
            )}
          </Space>
          <div data-testid="player-actions-slot">
            <PlayerActionButtons
              gameId={selectedGameId!}
              player={player}
              capabilities={manifest?.capabilities ?? []}
            />
          </div>
        </div>
      </Card>

      <PlayerSummaryCards
        fields={manifest?.playerSummary ?? []}
        summary={player.summary}
      />

      <Card size="small">
        <Tabs
          defaultActiveKey="save"
          items={[
            {
              key: "save",
              label: "存档",
              children: <ReadOnlyJson value={player.save} />,
            },
            {
              key: "ledger",
              label: "流水",
              children: (
                <Space direction="vertical" size="middle" style={{ width: "100%" }}>
                  <div>
                    <Typography.Title level={5} style={{ marginTop: 0 }}>
                      待入账流水（{player.pendingLedger.length}）
                    </Typography.Title>
                    <Table<LedgerEntry>
                      rowKey="id"
                      size="small"
                      columns={LEDGER_COLUMNS}
                      dataSource={player.pendingLedger}
                      pagination={false}
                      locale={{ emptyText: "无待入账流水" }}
                    />
                  </div>
                  <div>
                    <Typography.Title level={5} style={{ marginTop: 0 }}>
                      最近 50 条流水（{player.recentLedger.length}）
                    </Typography.Title>
                    <Table<LedgerEntry>
                      rowKey="id"
                      size="small"
                      columns={LEDGER_COLUMNS}
                      dataSource={player.recentLedger}
                      pagination={false}
                      locale={{ emptyText: "无历史流水" }}
                    />
                  </div>
                </Space>
              ),
            },
            {
              key: "nights",
              label: "夜晚",
              children: (
                <Space direction="vertical" size="middle" style={{ width: "100%" }}>
                  {nightsError && (
                    <Alert
                      type="error"
                      showIcon
                      message={
                        nightsError instanceof Error
                          ? nightsError.message
                          : "加载夜晚列表失败"
                      }
                    />
                  )}
                  <Table<NightBrief>
                    rowKey="id"
                    size="small"
                    loading={nightsLoading}
                    columns={nightColumns}
                    dataSource={nights}
                    pagination={false}
                    rowClassName={(record) =>
                      record.hashMatch === false ? "night-row-mismatch" : ""
                    }
                    onRow={(record) =>
                      ({
                        "data-hash-mismatch":
                          record.hashMatch === false ? "true" : undefined,
                        style:
                          record.hashMatch === false
                            ? { backgroundColor: "#fff1f0", color: "#cf1322" }
                            : undefined,
                      }) as HTMLAttributes<HTMLTableRowElement>
                    }
                    locale={{ emptyText: "暂无夜晚记录" }}
                  />
                  <Space>
                    <Button
                      disabled={beforeStack.length <= 1}
                      onClick={() => setBeforeStack((prev) => prev.slice(0, -1))}
                    >
                      上一页
                    </Button>
                    <Button
                      disabled={nights.length < NIGHTS_PAGE_SIZE}
                      onClick={() => {
                        const last = nights[nights.length - 1];
                        if (last) {
                          setBeforeStack((prev) => [...prev, last.id]);
                        }
                      }}
                    >
                      下一页
                    </Button>
                  </Space>
                </Space>
              ),
            },
            {
              key: "commands",
              label: "白天命令",
              children: (
                <Space direction="vertical" size="middle" style={{ width: "100%" }}>
                  {commandsError && (
                    <Alert
                      type="error"
                      showIcon
                      message={
                        commandsError instanceof Error
                          ? commandsError.message
                          : "加载白天命令失败"
                      }
                    />
                  )}
                  <Table<CommandEntry>
                    rowKey="cmdId"
                    size="small"
                    loading={commandsLoading}
                    columns={commandColumns}
                    dataSource={commands}
                    pagination={false}
                    expandable={{
                      expandedRowRender: (record) => (
                        <ReadOnlyJson value={record as unknown as object} />
                      ),
                    }}
                    locale={{ emptyText: "暂无白天命令" }}
                  />
                  <Space>
                    <Button
                      disabled={afterStack.length <= 1}
                      onClick={() => setAfterStack((prev) => prev.slice(0, -1))}
                    >
                      上一页
                    </Button>
                    <Button
                      disabled={commands.length < COMMANDS_PAGE_SIZE}
                      onClick={() => {
                        const last = commands[commands.length - 1];
                        if (last) {
                          setAfterStack((prev) => [...prev, last.createdAt]);
                        }
                      }}
                    >
                      下一页
                    </Button>
                  </Space>
                </Space>
              ),
            },
          ]}
        />
      </Card>

      <Drawer
        title={selectedNightId !== null ? `夜晚 #${selectedNightId} 详情` : "夜晚详情"}
        open={selectedNightId !== null}
        onClose={() => setSelectedNightId(null)}
        width={760}
      >
        {nightRecordLoading && (
          <div style={{ display: "grid", placeItems: "center", padding: 32 }}>
            <Spin />
          </div>
        )}
        {nightRecordError && (
          <Alert
            type="error"
            showIcon
            message={
              nightRecordError instanceof Error
                ? nightRecordError.message
                : "加载夜晚详情失败"
            }
          />
        )}
        {nightRecord ? (
          <ReadOnlyJson value={nightRecord as unknown as object} />
        ) : (
          !nightRecordLoading &&
          !nightRecordError && <Empty description="暂无夜晚数据" />
        )}
      </Drawer>
    </Space>
  );
}

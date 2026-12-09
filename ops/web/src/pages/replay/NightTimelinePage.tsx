import { useEffect, useMemo, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  InputNumber,
  Row,
  Select,
  Slider,
  Space,
  Spin,
  Tag,
  Typography,
} from "antd";
import { fetchReplayJob, fetchReplayLines, type ReplayLine } from "../../api/replay";

const PAGE_LIMIT = 500;
const MAX_CLIENT_LINES = 10_000;
const EMPTY_LINES: ReplayLine[] = [];

async function fetchAllLines(jobId: number): Promise<ReplayLine[]> {
  const all: ReplayLine[] = [];
  let from = 0;
  let total = Infinity;
  while (from < total && from < MAX_CLIENT_LINES) {
    const page = await fetchReplayLines(jobId, from, PAGE_LIMIT);
    total = page.total;
    if (page.lines.length === 0) break;
    all.push(...page.lines);
    from += page.lines.length;
  }
  return all;
}

export function NightTimelinePage() {
  const navigate = useNavigate();
  const { jobId: jobIdParam } = useParams<{ jobId: string }>();
  const jobId = Number(jobIdParam);
  const validJobId = Number.isInteger(jobId) && jobId > 0;

  const {
    data: job,
    isLoading: jobLoading,
    error: jobError,
  } = useQuery({
    queryKey: ["replay-job", jobId],
    enabled: validJobId,
    queryFn: () => fetchReplayJob(jobId),
    refetchInterval: (q) => {
      const st = q.state.data?.status;
      return st === "queued" || st === "running" ? 1000 : false;
    },
  });

  const {
    data: lines = EMPTY_LINES,
    isLoading: linesLoading,
    error: linesError,
  } = useQuery({
    queryKey: ["replay-lines", jobId, job?.status],
    enabled: validJobId && job?.status === "done",
    queryFn: () => fetchAllLines(jobId),
  });

  const minTick = lines[0]?.tick ?? 0;
  const maxTick = lines[lines.length - 1]?.tick ?? 0;
  const [selectedTick, setSelectedTick] = useState<number>(0);

  useEffect(() => {
    if (lines.length > 0) {
      setSelectedTick(lines[0].tick ?? 0);
    }
  }, [lines]);

  const currentIndex = useMemo(() => {
    if (lines.length === 0) return -1;
    const exact = lines.findIndex((l) => l.tick === selectedTick);
    if (exact >= 0) return exact;
    return 0;
  }, [lines, selectedTick]);

  const currentLine = currentIndex >= 0 ? lines[currentIndex] : null;

  const nearestSnapshot = useMemo(() => {
    if (currentIndex < 0) return null;
    if (currentLine?.snapshot !== undefined) return null;
    for (let i = currentIndex; i >= 0; i--) {
      if (lines[i].snapshot !== undefined) {
        return { tick: lines[i].tick ?? i, snapshot: lines[i].snapshot };
      }
    }
    return null;
  }, [lines, currentIndex, currentLine]);

  const inputTicks = useMemo(
    () =>
      lines
        .filter((l) => Array.isArray(l.inputs) && l.inputs.length > 0 && typeof l.tick === "number")
        .map((l) => ({
          value: l.tick as number,
          label: `tick ${l.tick}（${l.inputs!.length} 条输入）`,
        })),
    [lines],
  );

  if (!validJobId) {
    return <Alert type="error" message="非法的回放任务 ID" />;
  }

  const summary = (job?.summary ?? {}) as Record<string, unknown>;

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <Card
        title={`单晚回放时间线 #${jobId}`}
        extra={
          <Space>
            {job?.configInferred && <Tag color="gold">配置是推断的</Tag>}
            <Button onClick={() => navigate("/nights")}>返回排查队列</Button>
          </Space>
        }
      >
        {jobLoading && <Spin />}
        {jobError && (
          <Alert
            type="error"
            showIcon
            message={jobError instanceof Error ? jobError.message : "加载任务失败"}
          />
        )}
        {job && (
          <>
            {(job.status === "queued" || job.status === "running") && (
              <Alert
                type="info"
                showIcon
                message={`任务执行中（${job.status}），正在自动刷新...`}
                style={{ marginBottom: 12 }}
              />
            )}
            {job.status === "failed" && (
              <Alert
                type="error"
                showIcon
                message={`回放失败：${job.error ?? "未知错误"}`}
                style={{ marginBottom: 12 }}
              />
            )}
            <Descriptions size="small" bordered column={3}>
              <Descriptions.Item label="类型">{job.kind}</Descriptions.Item>
              <Descriptions.Item label="状态">{job.status}</Descriptions.Item>
              <Descriptions.Item label="夜晚">{job.nightId ?? "-"}</Descriptions.Item>
              {summary.hash !== undefined && (
                <Descriptions.Item label="复现哈希">
                  <code>{String(summary.hash)}</code>
                </Descriptions.Item>
              )}
              {summary.matchesServer !== undefined && (
                <Descriptions.Item label="匹配 serverHash">
                  {summary.matchesServer === true ? (
                    <Tag color="success">一致</Tag>
                  ) : summary.matchesServer === false ? (
                    <Tag color="error">不一致</Tag>
                  ) : (
                    "-"
                  )}
                </Descriptions.Item>
              )}
              {summary.firstMismatchIndex !== undefined && summary.firstMismatchIndex !== null && (
                <Descriptions.Item label="首个分歧检查点">
                  #{String(summary.firstMismatchIndex)}（tick{" "}
                  {Array.isArray(summary.tickRange)
                    ? `${summary.tickRange[0]}~${summary.tickRange[1]}`
                    : "-"}
                  ）
                </Descriptions.Item>
              )}
            </Descriptions>
          </>
        )}
      </Card>

      {job?.status === "done" && (
        <Card title="逐 tick 控制">
          {linesLoading && <Spin />}
          {linesError && (
            <Alert
              type="error"
              showIcon
              message={linesError instanceof Error ? linesError.message : "加载时间线失败"}
            />
          )}
          {!linesLoading && lines.length === 0 && (
            <Typography.Text type="secondary">该任务没有输出逐 tick 快照行。</Typography.Text>
          )}
          {lines.length > 0 && currentLine && (
            <Space direction="vertical" size={16} style={{ width: "100%" }}>
              <Row gutter={16} align="middle">
                <Col flex="auto">
                  <Slider
                    min={minTick}
                    max={maxTick}
                    value={selectedTick}
                    onChange={(v) => setSelectedTick(v)}
                    tooltip={{ formatter: (v) => `tick ${v}` }}
                  />
                </Col>
                <Col>
                  <Space>
                    <Typography.Text>tick：</Typography.Text>
                    <InputNumber
                      aria-label="当前 tick"
                      min={minTick}
                      max={maxTick}
                      value={selectedTick}
                      onChange={(v) => {
                        if (typeof v === "number") setSelectedTick(v);
                      }}
                    />
                    <Button
                      disabled={currentIndex <= 0}
                      onClick={() => {
                        if (currentIndex > 0) {
                          setSelectedTick(lines[currentIndex - 1].tick ?? currentIndex - 1);
                        }
                      }}
                    >
                      上一 tick
                    </Button>
                    <Button
                      disabled={currentIndex >= lines.length - 1}
                      onClick={() => {
                        if (currentIndex < lines.length - 1) {
                          setSelectedTick(lines[currentIndex + 1].tick ?? currentIndex + 1);
                        }
                      }}
                    >
                      下一 tick
                    </Button>
                    {inputTicks.length > 0 && (
                      <Select
                        aria-label="跳转到有输入的 tick"
                        placeholder="跳到输入 tick"
                        style={{ width: 190 }}
                        options={inputTicks}
                        onChange={(v) => setSelectedTick(v)}
                      />
                    )}
                  </Space>
                </Col>
              </Row>

              <Row gutter={16}>
                <Col xs={24} md={10}>
                  <Card size="small" title={`Tick ${currentLine.tick} 输入`}>
                    <pre
                      data-testid="tick-inputs-json"
                      style={{
                        margin: 0,
                        maxHeight: 420,
                        overflow: "auto",
                        fontSize: 12,
                      }}
                    >
                      {JSON.stringify(currentLine.inputs ?? [], null, 2)}
                    </pre>
                  </Card>
                </Col>
                <Col xs={24} md={14}>
                  <Card
                    size="small"
                    title={
                      currentLine.snapshot !== undefined
                        ? `Tick ${currentLine.tick} 完整快照`
                        : `Tick ${currentLine.tick} 摘要（完整快照每 60 tick 采样）`
                    }
                  >
                    <pre
                      data-testid="tick-snapshot-json"
                      style={{
                        margin: 0,
                        maxHeight: 420,
                        overflow: "auto",
                        fontSize: 12,
                      }}
                    >
                      {JSON.stringify(
                        currentLine.snapshot !== undefined
                          ? currentLine.snapshot
                          : {
                              summary: currentLine.summary ?? {},
                              nearestFullSnapshot: nearestSnapshot,
                            },
                        null,
                        2,
                      )}
                    </pre>
                  </Card>
                </Col>
              </Row>
            </Space>
          )}
        </Card>
      )}
    </Space>
  );
}

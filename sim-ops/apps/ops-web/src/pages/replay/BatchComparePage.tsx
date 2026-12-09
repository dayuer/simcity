import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Col,
  Input,
  Row,
  Select,
  Space,
  Statistic,
  Table,
  Tag,
  Typography,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  createReplayJob,
  fetchArtifacts,
  fetchConfigs,
  fetchReplayJob,
  fetchReplayLines,
  type ReplayLine,
} from "../../api/replay";
import { useGameContext } from "../../context/GameContext";

interface NetPercentiles {
  p10: number;
  p50: number;
  p90: number;
}

interface CompareSummaryShape {
  count: number;
  failedCount?: number;
  hashDiffers: number;
  netA: NetPercentiles;
  netB: NetPercentiles;
  bankruptA: number;
  bankruptB: number;
}

export function parseNightIds(raw: string): number[] {
  const tokens = raw
    .split(/[\s,，;；]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const out: number[] = [];
  const seen = new Set<number>();
  for (const tok of tokens) {
    if (!/^\d+$/.test(tok)) {
      throw new Error(`非法 nightId: ${tok}`);
    }
    const id = Number(tok);
    if (!Number.isSafeInteger(id) || id <= 0) {
      throw new Error(`nightId 必须为正整数: ${tok}`);
    }
    if (!seen.has(id)) {
      seen.add(id);
      out.push(id);
    }
  }
  return out;
}

export function BatchComparePage() {
  const navigate = useNavigate();
  const { selectedGameId } = useGameContext();

  const [nightIdsText, setNightIdsText] = useState("");
  const [aBuildSha, setABuildSha] = useState<string | undefined>();
  const [aConfigHash, setAConfigHash] = useState<string | undefined>();
  const [bBuildSha, setBBuildSha] = useState<string | undefined>();
  const [bConfigHash, setBConfigHash] = useState<string | undefined>();
  const [formError, setFormError] = useState<string | null>(null);
  const [activeJobId, setActiveJobId] = useState<number | null>(null);

  const { data: artifacts = [] } = useQuery({
    queryKey: ["artifacts", selectedGameId ?? ""],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchArtifacts(selectedGameId!),
  });

  const { data: configs = [] } = useQuery({
    queryKey: ["configs", selectedGameId ?? ""],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchConfigs(selectedGameId!),
  });

  const { data: job } = useQuery({
    queryKey: ["replay-job", activeJobId],
    enabled: activeJobId !== null,
    queryFn: () => fetchReplayJob(activeJobId!),
    refetchInterval: (q) => {
      const st = q.state.data?.status;
      return st === "queued" || st === "running" ? 1000 : false;
    },
  });

  const { data: linesResp } = useQuery({
    queryKey: ["replay-compare-lines", activeJobId, job?.status],
    enabled: activeJobId !== null && job?.status === "done",
    queryFn: () => fetchReplayLines(activeJobId!, 0, 500),
  });

  const submitMutation = useMutation({
    mutationFn: async () => {
      if (!selectedGameId) throw new Error("请先选择游戏");
      const nightIds = parseNightIds(nightIdsText);
      if (nightIds.length === 0) throw new Error("请至少输入一个 nightId");
      if (!aBuildSha || !bBuildSha) throw new Error("请同时选择 A 组与 B 组的归档版本");
      return createReplayJob(selectedGameId, {
        kind: "compare",
        nightIds,
        a: { buildSha: aBuildSha, configHash: aConfigHash },
        b: { buildSha: bBuildSha, configHash: bConfigHash },
      });
    },
    onSuccess: (created) => {
      setFormError(null);
      setActiveJobId(created.id);
    },
    onError: (err) => {
      setFormError(err instanceof Error ? err.message : "提交对比任务失败");
    },
  });

  const artifactOptions = artifacts.map((a) => ({
    value: a.buildSha,
    label: `v${a.simVersion} · ${a.buildSha.slice(0, 10)} (${a.configHash.slice(0, 8)})`,
  }));

  const configOptions = configs.map((c) => ({
    value: c.configHash,
    label: c.configHash,
  }));

  const summary =
    job?.status === "done" && job.summary
      ? (job.summary as unknown as CompareSummaryShape)
      : null;

  const columns: ColumnsType<ReplayLine> = [
    { title: "夜晚", dataIndex: "nightId", key: "nightId", width: 100 },
    { title: "玩家", dataIndex: "playerId", key: "playerId", width: 100 },
    { title: "A 净收入", dataIndex: "netA", key: "netA", width: 110 },
    { title: "B 净收入", dataIndex: "netB", key: "netB", width: 110 },
    { title: "差值 (B-A)", dataIndex: "netDiff", key: "netDiff", width: 110 },
    {
      title: "哈希是否一致",
      dataIndex: "hashDiff",
      key: "hashDiff",
      width: 130,
      render: (diff: boolean) =>
        diff ? <Tag color="warning">哈希不同</Tag> : <Tag color="success">一致</Tag>,
    },
    {
      title: "备注",
      dataIndex: "error",
      key: "error",
      render: (e?: string) => (e ? <Typography.Text type="danger">{e}</Typography.Text> : "-"),
    },
  ];

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <Card
        title="批量回放对比"
        extra={<Button onClick={() => navigate("/nights")}>返回排查队列</Button>}
      >
        {formError && (
          <Alert type="error" showIcon message={formError} style={{ marginBottom: 16 }} />
        )}
        <Space direction="vertical" size={12} style={{ width: "100%" }}>
          <div>
            <Typography.Text strong>夜晚编号列表（每行或逗号分隔）</Typography.Text>
            <Input.TextArea
              aria-label="夜晚编号列表"
              rows={3}
              style={{ marginTop: 6 }}
              placeholder="例如：101, 102, 103"
              value={nightIdsText}
              onChange={(e) => setNightIdsText(e.target.value)}
            />
          </div>

          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Card size="small" title="对照组 A">
                <Space direction="vertical" style={{ width: "100%" }}>
                  <Select
                    aria-label="A 组构建版本"
                    placeholder="选择 A 组构建版本"
                    style={{ width: "100%" }}
                    options={artifactOptions}
                    value={aBuildSha}
                    onChange={(v) => setABuildSha(v)}
                  />
                  <Select
                    aria-label="A 组配置"
                    allowClear
                    placeholder="可选：覆盖配置哈希（默认用该版本自带配置）"
                    style={{ width: "100%" }}
                    options={configOptions}
                    value={aConfigHash}
                    onChange={(v) => setAConfigHash(v)}
                  />
                </Space>
              </Card>
            </Col>
            <Col xs={24} md={12}>
              <Card size="small" title="实验组 B">
                <Space direction="vertical" style={{ width: "100%" }}>
                  <Select
                    aria-label="B 组构建版本"
                    placeholder="选择 B 组构建版本"
                    style={{ width: "100%" }}
                    options={artifactOptions}
                    value={bBuildSha}
                    onChange={(v) => setBBuildSha(v)}
                  />
                  <Select
                    aria-label="B 组配置"
                    allowClear
                    placeholder="可选：覆盖配置哈希（默认用该版本自带配置）"
                    style={{ width: "100%" }}
                    options={configOptions}
                    value={bConfigHash}
                    onChange={(v) => setBConfigHash(v)}
                  />
                </Space>
              </Card>
            </Col>
          </Row>

          <Button
            type="primary"
            loading={submitMutation.isPending}
            onClick={() => submitMutation.mutate()}
          >
            开始批量对比
          </Button>
        </Space>
      </Card>

      {job && (
        <Card title={`对比任务 #${job.id}（${job.status}）`}>
          {(job.status === "queued" || job.status === "running") && (
            <Alert type="info" showIcon message="正在执行批量对比，请稍候..." />
          )}
          {job.status === "failed" && (
            <Alert type="error" showIcon message={job.error ?? "对比任务失败"} />
          )}
          {summary && (
            <Space direction="vertical" size={16} style={{ width: "100%" }}>
              <Row gutter={16}>
                <Col span={6}>
                  <Statistic title="对比晚数" value={summary.count} />
                </Col>
                <Col span={6}>
                  <Statistic title="哈希不同的晚数" value={summary.hashDiffers} />
                </Col>
                <Col span={6}>
                  <Statistic title="A 组破产晚数" value={summary.bankruptA} />
                </Col>
                <Col span={6}>
                  <Statistic title="B 组破产晚数" value={summary.bankruptB} />
                </Col>
              </Row>

              <Row gutter={16}>
                <Col span={12}>
                  <Card size="small" title="A 组净收入分位数">
                    <Typography.Text data-testid="compare-net-a">
                      p10={summary.netA.p10} / p50={summary.netA.p50} / p90={summary.netA.p90}
                    </Typography.Text>
                  </Card>
                </Col>
                <Col span={12}>
                  <Card size="small" title="B 组净收入分位数">
                    <Typography.Text data-testid="compare-net-b">
                      p10={summary.netB.p10} / p50={summary.netB.p50} / p90={summary.netB.p90}
                    </Typography.Text>
                  </Card>
                </Col>
              </Row>

              <Table<ReplayLine>
                rowKey={(r, idx) => `${r.nightId ?? idx}`}
                columns={columns}
                dataSource={linesResp?.lines ?? []}
                pagination={{ pageSize: 20 }}
              />
            </Space>
          )}
        </Card>
      )}
    </Space>
  );
}

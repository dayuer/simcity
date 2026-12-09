import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import Form from "@rjsf/antd";
import type { RJSFSchema } from "@rjsf/utils";
import validator from "@rjsf/validator-ajv8";
import {
  Alert,
  Badge,
  Button,
  Card,
  Col,
  Collapse,
  Empty,
  Input,
  Row,
  Space,
  Spin,
  Statistic,
  Table,
  Tag,
  Typography,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  createGameplayConfigProposal,
  fetchGameplayConfig,
  fetchGameplayConfigProposals,
  startGameplayConfigImpact,
  validateGameplayConfig,
  type ConfigProposalItem,
  type ValidateGameplayConfigResponse,
} from "../../api/gameplayConfig";
import { fetchReplayJob } from "../../api/replay";
import { useGameContext } from "../../context/GameContext";
import {
  applyJsoncChanges,
  buildUnifiedDiff,
  diffConfigValues,
  parseJsonc,
  toChangeItems,
  type ConfigChangeRecord,
} from "./jsoncPatch";

interface SchemaGroup {
  key: string;
  title: string;
  schema: Record<string, unknown>;
  isGeneral?: boolean;
}

interface NetPercentiles {
  p10: number;
  p50: number;
  p90: number;
}

interface CompareImpactShape {
  count: number;
  failedCount?: number;
  hashDiffers: number;
  netA: NetPercentiles;
  netB: NetPercentiles;
  bankruptA: number;
  bankruptB: number;
}

function asObject(val: unknown): Record<string, unknown> | null {
  return val !== null && typeof val === "object" && !Array.isArray(val)
    ? (val as Record<string, unknown>)
    : null;
}

function buildSchemaGroups(rawSchema: unknown): SchemaGroup[] {
  const root = asObject(rawSchema);
  if (!root) return [];

  const defs: Record<string, unknown> = {};
  if (root.$defs !== undefined) defs.$defs = root.$defs;
  if (root.definitions !== undefined) defs.definitions = root.definitions;

  const props = asObject(root.properties);
  if (!props || Object.keys(props).length === 0) {
    return [
      {
        key: "__root__",
        title: typeof root.title === "string" && root.title ? root.title : "全部数值配置",
        schema: root,
        isGeneral: true,
      },
    ];
  }

  const groups: SchemaGroup[] = [];
  const generalProps: Record<string, unknown> = {};

  for (const [propKey, propVal] of Object.entries(props)) {
    const propObj = asObject(propVal);
    if (propObj && (propObj.type === "object" || asObject(propObj.properties))) {
      groups.push({
        key: propKey,
        title:
          typeof propObj.title === "string" && propObj.title.trim().length > 0
            ? propObj.title
            : propKey,
        schema: {
          ...defs,
          ...propObj,
        },
      });
    } else {
      generalProps[propKey] = propVal;
    }
  }

  if (Object.keys(generalProps).length > 0) {
    groups.unshift({
      key: "__general__",
      title: "基础参数",
      schema: {
        ...defs,
        type: "object",
        properties: generalProps,
      },
      isGeneral: true,
    });
  }

  return groups;
}

function formatPct(part: number, total: number): string {
  if (total <= 0) return "0.0%";
  return `${((part / total) * 100).toFixed(1)}%`;
}

export function GameplayConfigPage() {
  const queryClient = useQueryClient();
  const { selectedGameId } = useGameContext();

  const [editedData, setEditedData] = useState<Record<string, unknown>>({});
  const [activeGroups, setActiveGroups] = useState<string[]>([]);
  const [validation, setValidation] = useState<ValidateGameplayConfigResponse | null>(null);
  const [impactJobId, setImpactJobId] = useState<number | null>(null);
  const [prTitle, setPrTitle] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [createdProposal, setCreatedProposal] = useState<ConfigProposalItem | null>(null);

  const {
    data: configData,
    isLoading,
    error,
    refetch,
  } = useQuery({
    queryKey: ["gameplay-config", selectedGameId ?? ""],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchGameplayConfig(selectedGameId!),
  });

  const { data: proposals = [] } = useQuery({
    queryKey: ["gameplay-config-proposals", selectedGameId ?? ""],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchGameplayConfigProposals(selectedGameId!),
  });

  const parsedOriginal = useMemo(() => {
    if (!configData) return { data: null, error: null as string | null };
    try {
      return { data: parseJsonc(configData.text), error: null as string | null };
    } catch (err) {
      return {
        data: null,
        error: err instanceof Error ? err.message : "JSONC 解析失败",
      };
    }
  }, [configData]);

  const groups = useMemo(
    () => (configData ? buildSchemaGroups(configData.schema) : []),
    [configData],
  );

  useEffect(() => {
    if (parsedOriginal.data) {
      setEditedData(structuredClone(parsedOriginal.data));
      setValidation(null);
      setImpactJobId(null);
      setActionError(null);
      setCreatedProposal(null);
    }
  }, [parsedOriginal.data]);

  useEffect(() => {
    if (groups.length > 0) {
      setActiveGroups([groups[0].key]);
    } else {
      setActiveGroups([]);
    }
  }, [groups]);

  const patched = useMemo(() => {
    if (!configData || !parsedOriginal.data) {
      return { text: configData?.text ?? "", changes: [] as ConfigChangeRecord[] };
    }
    return applyJsoncChanges(configData.text, parsedOriginal.data, editedData);
  }, [configData, parsedOriginal.data, editedData]);

  const unifiedDiff = useMemo(() => {
    if (!configData) return "";
    return buildUnifiedDiff(configData.text, patched.text, configData.path);
  }, [configData, patched.text]);

  const { data: impactJob } = useQuery({
    queryKey: ["replay-job", impactJobId],
    enabled: impactJobId !== null,
    queryFn: () => fetchReplayJob(impactJobId!),
    refetchInterval: (q) => {
      const st = q.state.data?.status;
      return st === "queued" || st === "running" ? 1000 : false;
    },
  });

  const validateMutation = useMutation({
    mutationFn: () => validateGameplayConfig(selectedGameId!, patched.text),
    onSuccess: (res) => {
      setActionError(null);
      setValidation(res);
      if (res.ok) {
        message.success("配置校验通过");
      }
    },
    onError: (err) => {
      setActionError(err instanceof Error ? err.message : "校验配置失败");
    },
  });

  const impactMutation = useMutation({
    mutationFn: () => startGameplayConfigImpact(selectedGameId!, patched.text),
    onSuccess: (job) => {
      setActionError(null);
      setImpactJobId(job.id);
      message.info(`影响预估任务 #${job.id} 已入队`);
    },
    onError: (err) => {
      setActionError(err instanceof Error ? err.message : "启动影响预估失败");
    },
  });

  const proposeMutation = useMutation({
    mutationFn: () => {
      if (!configData) {
        throw new Error("配置尚未加载");
      }
      return createGameplayConfigProposal(selectedGameId!, {
        baseSha: configData.baseSha,
        fileSha: configData.fileSha,
        text: patched.text,
        title: prTitle.trim(),
        impactJobId: impactJob?.status === "done" ? impactJob.id : null,
        changes: toChangeItems(patched.changes),
      });
    },
    onSuccess: (created) => {
      setActionError(null);
      setCreatedProposal(created);
      message.success("已成功创建玩法数值 PR");
      queryClient.invalidateQueries({
        queryKey: ["gameplay-config-proposals", selectedGameId ?? ""],
      });
      queryClient.invalidateQueries({ queryKey: ["audit"] });
    },
    onError: (err) => {
      setActionError(err instanceof Error ? err.message : "创建 PR 失败");
    },
  });

  const handleGroupChange = (group: SchemaGroup, nextGroupVal: unknown) => {
    if (group.isGeneral) {
      const nextObj = asObject(nextGroupVal) ?? {};
      if (diffConfigValues(editedData, { ...editedData, ...nextObj }).length === 0) {
        return;
      }
      setEditedData((prev) => ({ ...prev, ...nextObj }));
    } else {
      const prevSlice = editedData[group.key];
      if (diffConfigValues(prevSlice, nextGroupVal).length === 0) {
        return;
      }
      setEditedData((prev) => ({ ...prev, [group.key]: nextGroupVal }));
    }
    setValidation(null);
    setImpactJobId(null);
    setCreatedProposal(null);
  };

  const resetEdits = () => {
    if (parsedOriginal.data) {
      setEditedData(structuredClone(parsedOriginal.data));
      setValidation(null);
      setImpactJobId(null);
      setActionError(null);
      setCreatedProposal(null);
    }
  };

  const impactSummary =
    impactJob?.status === "done" && impactJob.summary
      ? (impactJob.summary as unknown as CompareImpactShape)
      : null;

  const canCreatePr =
    patched.changes.length > 0 &&
    prTitle.trim().length > 0 &&
    validation?.ok === true &&
    !proposeMutation.isPending;

  const changeColumns: ColumnsType<ConfigChangeRecord> = [
    {
      title: "配置路径",
      dataIndex: "path",
      key: "path",
      render: (p: string) => <code>{p}</code>,
    },
    {
      title: "旧值",
      dataIndex: "oldValue",
      key: "oldValue",
      render: (v: unknown) => <code>{JSON.stringify(v)}</code>,
    },
    {
      title: "新值",
      dataIndex: "newValue",
      key: "newValue",
      render: (v: unknown) => <code>{JSON.stringify(v)}</code>,
    },
  ];

  const proposalColumns: ColumnsType<ConfigProposalItem> = [
    { title: "ID", dataIndex: "id", key: "id", width: 70 },
    {
      title: "分支",
      dataIndex: "branch",
      key: "branch",
      render: (b: string) => <code>{b}</code>,
    },
    {
      title: "PR 链接",
      dataIndex: "prUrl",
      key: "prUrl",
      render: (url: string) => (
        <Typography.Link href={url} target="_blank" rel="noreferrer">
          {url}
        </Typography.Link>
      ),
    },
    {
      title: "影响任务",
      dataIndex: "impactJobId",
      key: "impactJobId",
      width: 100,
      render: (jid: number | null) => (jid !== null ? `#${jid}` : "-"),
    },
    {
      title: "审计",
      dataIndex: "auditId",
      key: "auditId",
      width: 90,
      render: (aid: number | null) => (aid !== null ? `#${aid}` : "-"),
    },
    {
      title: "创建时间",
      dataIndex: "createdAt",
      key: "createdAt",
      width: 180,
      render: (ts: number) => new Date(ts).toLocaleString("zh-CN"),
    },
  ];

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <Space>
          <Typography.Title level={4} style={{ margin: 0 }}>
            玩法数值配置
          </Typography.Title>
          {configData && (
            <>
              <Tag>{configData.repo}</Tag>
              <Tag color="blue">{configData.path}</Tag>
              <Tag>main @ {configData.baseSha.slice(0, 7)}</Tag>
            </>
          )}
        </Space>
        <Space>
          <Button onClick={resetEdits} disabled={patched.changes.length === 0}>
            重置修改
          </Button>
          <Button onClick={() => refetch()}>重新拉取 main</Button>
        </Space>
      </div>

      {!selectedGameId && <Alert type="info" message="请先在左侧选择游戏" />}

      {error && (
        <Alert
          type="error"
          showIcon
          message={error instanceof Error ? error.message : "加载玩法数值配置失败"}
        />
      )}

      {parsedOriginal.error && (
        <Alert type="error" showIcon message={parsedOriginal.error} />
      )}

      {actionError && (
        <Alert
          type="error"
          showIcon
          closable
          onClose={() => setActionError(null)}
          message={actionError}
        />
      )}

      {createdProposal && (
        <Alert
          type="success"
          showIcon
          message={
            <Space wrap>
              <span>已创建 PR：</span>
              <Typography.Link href={createdProposal.prUrl} target="_blank" rel="noreferrer">
                {createdProposal.prUrl}
              </Typography.Link>
              <Tag>{createdProposal.branch}</Tag>
              {createdProposal.auditId !== null && <Tag>审计 #{createdProposal.auditId}</Tag>}
            </Space>
          }
        />
      )}

      {isLoading ? (
        <div style={{ display: "grid", placeItems: "center", padding: 48 }}>
          <Spin size="large" />
        </div>
      ) : configData && parsedOriginal.data ? (
        <>
          <Row gutter={16} align="top">
            <Col xs={24} lg={13}>
              <Card size="small" title={`参数分组表单（共 ${groups.length} 组）`}>
                {groups.length === 0 ? (
                  <Empty description="清单未提供可渲染的配置 Schema" />
                ) : (
                  <Collapse
                    activeKey={activeGroups}
                    onChange={(keys) =>
                      setActiveGroups(Array.isArray(keys) ? keys : [keys])
                    }
                    items={groups.map((group) => {
                      const groupFormData = group.isGeneral
                        ? editedData
                        : editedData[group.key];
                      const origSlice = group.isGeneral
                        ? parsedOriginal.data
                        : parsedOriginal.data?.[group.key];
                      const groupChangeCount = diffConfigValues(
                        origSlice,
                        groupFormData,
                      ).length;

                      return {
                        key: group.key,
                        label: (
                          <Space>
                            <Typography.Text strong>{group.title}</Typography.Text>
                            {!group.isGeneral && <Tag>{group.key}</Tag>}
                            {groupChangeCount > 0 && (
                              <Badge count={groupChangeCount} color="blue" />
                            )}
                          </Space>
                        ),
                        children: (
                          <Form
                            schema={group.schema as RJSFSchema}
                            validator={validator}
                            formData={groupFormData}
                            onChange={(evt) => handleGroupChange(group, evt.formData)}
                          >
                            <></>
                          </Form>
                        ),
                      };
                    })}
                  />
                )}
              </Card>
            </Col>

            <Col xs={24} lg={11}>
              <Space direction="vertical" size={16} style={{ width: "100%" }}>
                <Card
                  size="small"
                  title={`实时变更（${patched.changes.length} 处）`}
                >
                  {patched.changes.length === 0 ? (
                    <Empty
                      image={Empty.PRESENTED_IMAGE_SIMPLE}
                      description="尚未修改任何数值"
                    />
                  ) : (
                    <Space direction="vertical" size={12} style={{ width: "100%" }}>
                      <Table<ConfigChangeRecord>
                        size="small"
                        rowKey="path"
                        pagination={false}
                        columns={changeColumns}
                        dataSource={patched.changes}
                      />
                      <pre
                        data-testid="gameplay-config-diff"
                        style={{
                          margin: 0,
                          padding: 12,
                          background: "#fafafa",
                          border: "1px solid #f0f0f0",
                          borderRadius: 6,
                          overflow: "auto",
                          maxHeight: 340,
                          fontSize: 12,
                          lineHeight: 1.5,
                        }}
                      >
                        {unifiedDiff.split("\n").map((line, idx) => {
                          let bg = "transparent";
                          let color = "inherit";
                          if (line.startsWith("+") && !line.startsWith("+++")) {
                            bg = "#f6ffed";
                            color = "#237804";
                          } else if (line.startsWith("-") && !line.startsWith("---")) {
                            bg = "#fff2f0";
                            color = "#cf1322";
                          }
                          return (
                            <div key={idx} style={{ background: bg, color }}>
                              {line || " "}
                            </div>
                          );
                        })}
                      </pre>
                    </Space>
                  )}
                </Card>

                <Card size="small" title="校验、影响预估与开 PR">
                  <Space direction="vertical" size={12} style={{ width: "100%" }}>
                    <Space wrap>
                      <Button
                        data-testid="validate-config-btn"
                        loading={validateMutation.isPending}
                        onClick={() => validateMutation.mutate()}
                      >
                        校验配置
                      </Button>
                      <Button
                        data-testid="run-impact-btn"
                        loading={impactMutation.isPending}
                        onClick={() => impactMutation.mutate()}
                      >
                        运行影响预估
                      </Button>
                    </Space>

                    {validation && (
                      <Alert
                        type={validation.ok ? "success" : "error"}
                        showIcon
                        message={
                          validation.ok
                            ? `校验通过（哈希：${validation.hash ?? "-"}）`
                            : "配置校验未通过"
                        }
                        description={
                          !validation.ok && validation.errors.length > 0 ? (
                            <ul style={{ margin: 0, paddingLeft: 18 }}>
                              {validation.errors.map((e, i) => (
                                <li key={i}>{e}</li>
                              ))}
                            </ul>
                          ) : undefined
                        }
                      />
                    )}

                    {impactJob && (
                      <Card
                        size="small"
                        title={`影响预估任务 #${impactJob.id}（${impactJob.status}）`}
                      >
                        {(impactJob.status === "queued" || impactJob.status === "running") && (
                          <Alert
                            type="info"
                            showIcon
                            message="正在回放对比最近夜晚，请稍候..."
                          />
                        )}
                        {impactJob.status === "failed" && (
                          <Alert
                            type="error"
                            showIcon
                            message={impactJob.error ?? "影响预估任务失败"}
                          />
                        )}
                        {impactSummary && (
                          <Space direction="vertical" size={12} style={{ width: "100%" }}>
                            <Row gutter={12}>
                              <Col span={8}>
                                <Statistic title="样本晚数" value={impactSummary.count} />
                              </Col>
                              <Col span={8}>
                                <Statistic
                                  title="哈希不同"
                                  value={impactSummary.hashDiffers}
                                />
                              </Col>
                              <Col span={8}>
                                <Statistic
                                  title="破产率变化"
                                  value={`${formatPct(impactSummary.bankruptA, impactSummary.count)} → ${formatPct(impactSummary.bankruptB, impactSummary.count)}`}
                                />
                              </Col>
                            </Row>
                            <Typography.Text type="secondary">
                              净收入分位数（旧 → 新）：p10 {impactSummary.netA.p10} →{" "}
                              {impactSummary.netB.p10} / p50 {impactSummary.netA.p50} →{" "}
                              {impactSummary.netB.p50} / p90 {impactSummary.netA.p90} →{" "}
                              {impactSummary.netB.p90}
                            </Typography.Text>
                          </Space>
                        )}
                      </Card>
                    )}

                    <Space.Compact style={{ width: "100%" }}>
                      <Input
                        aria-label="PR 标题"
                        placeholder="请输入 PR 标题，例如：调整招聘费用为 650"
                        value={prTitle}
                        onChange={(e) => setPrTitle(e.target.value)}
                      />
                      <Button
                        type="primary"
                        data-testid="create-pr-btn"
                        disabled={!canCreatePr}
                        loading={proposeMutation.isPending}
                        onClick={() => proposeMutation.mutate()}
                      >
                        创建 PR
                      </Button>
                    </Space.Compact>
                    <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                      只在中台发起 PR，合并操作需在 GitHub 仓库由人工审核并完成。
                    </Typography.Text>
                  </Space>
                </Card>
              </Space>
            </Col>
          </Row>

          <Card size="small" title="最近数值配置 PR 记录">
            <Table<ConfigProposalItem>
              size="small"
              rowKey="id"
              columns={proposalColumns}
              dataSource={proposals}
              pagination={{ pageSize: 10 }}
            />
          </Card>
        </>
      ) : null}
    </Space>
  );
}

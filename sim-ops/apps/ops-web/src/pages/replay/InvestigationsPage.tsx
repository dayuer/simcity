import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Form,
  Input,
  Modal,
  Select,
  Space,
  Table,
  Tag,
  Typography,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  fetchInvestigations,
  updateInvestigation,
  type InvestigationConclusion,
  type InvestigationItem,
} from "../../api/replay";
import { useGameContext } from "../../context/GameContext";

const CONCLUSION_META: Record<
  InvestigationConclusion,
  { color: string; label: string }
> = {
  open: { color: "warning", label: "待排查" },
  code_bug: { color: "error", label: "代码 bug" },
  client_env: { color: "orange", label: "客户端环境" },
  compensated: { color: "success", label: "已补偿" },
};

const CONCLUSION_OPTIONS = [
  { value: "open", label: "待排查" },
  { value: "code_bug", label: "代码 bug" },
  { value: "client_env", label: "客户端环境" },
  { value: "compensated", label: "已补偿" },
];

export function InvestigationsPage() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { selectedGameId } = useGameContext();

  const [statusFilter, setStatusFilter] = useState<string>("");
  const [editing, setEditing] = useState<InvestigationItem | null>(null);
  const [form] = Form.useForm<{
    conclusion: InvestigationConclusion;
    link?: string;
    note?: string;
  }>();
  const [saveError, setSaveError] = useState<string | null>(null);

  const { data: items = [], isLoading, error } = useQuery({
    queryKey: ["investigations", selectedGameId ?? "", statusFilter],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchInvestigations(selectedGameId!, statusFilter || undefined),
  });

  const updateMutation = useMutation({
    mutationFn: async (vals: {
      id: number;
      conclusion: InvestigationConclusion;
      link?: string;
      note?: string;
    }) =>
      updateInvestigation(selectedGameId!, vals.id, {
        conclusion: vals.conclusion,
        link: vals.link ?? null,
        note: vals.note ?? null,
      }),
    onSuccess: () => {
      setSaveError(null);
      setEditing(null);
      queryClient.invalidateQueries({ queryKey: ["investigations"] });
    },
    onError: (err) => {
      setSaveError(err instanceof Error ? err.message : "保存失败");
    },
  });

  const openEditModal = (record: InvestigationItem) => {
    setSaveError(null);
    setEditing(record);
  };

  useEffect(() => {
    if (editing) {
      form.setFieldsValue({
        conclusion: editing.conclusion,
        link: editing.link ?? "",
        note: editing.note ?? "",
      });
    }
  }, [editing, form]);

  const columns: ColumnsType<InvestigationItem> = [
    {
      title: "玩家",
      dataIndex: "playerId",
      key: "playerId",
      width: 100,
    },
    {
      title: "夜晚",
      dataIndex: "nightId",
      key: "nightId",
      width: 100,
    },
    {
      title: "版本",
      key: "simVersion",
      width: 140,
      render: (_val, rec) => (
        <Space size={4}>
          <span>v{rec.simVersion}</span>
          {rec.configInferred && <Tag color="gold">配置是推断的</Tag>}
        </Space>
      ),
    },
    {
      title: "分歧位置 / 状态",
      key: "divergence",
      width: 250,
      render: (_val, rec) => {
        const div = rec.divergence as Record<string, unknown> | null;
        if (div?.unreplayable) {
          return (
            <Space direction="vertical" size={2}>
              <Tag color="error">无法精确回放</Tag>
              <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                {String(div.reason ?? rec.note ?? "")}
              </Typography.Text>
            </Space>
          );
        }
        if (rec.jobStatus === "failed") {
          return (
            <Space direction="vertical" size={2}>
              <Tag color="error">定位失败</Tag>
              <Typography.Text type="danger" style={{ fontSize: 12 }}>
                {rec.jobError ?? ""}
              </Typography.Text>
            </Space>
          );
        }
        if (rec.jobStatus === "queued" || rec.jobStatus === "running") {
          return <Tag color="processing">{rec.jobStatus === "running" ? "回放中" : "排队中"}</Tag>;
        }
        if (div && div.firstMismatchIndex !== undefined && div.firstMismatchIndex !== null) {
          const range = Array.isArray(div.tickRange)
            ? `${div.tickRange[0]}~${div.tickRange[1]}`
            : "-";
          return (
            <Typography.Text>
              检查点 #{String(div.firstMismatchIndex)}（tick {range}）
            </Typography.Text>
          );
        }
        if (rec.jobStatus === "done") {
          return <Tag color="success">检查点均一致</Tag>;
        }
        return "-";
      },
    },
    {
      title: "结论",
      dataIndex: "conclusion",
      key: "conclusion",
      width: 120,
      render: (conclusion: InvestigationConclusion) => {
        const meta = CONCLUSION_META[conclusion] ?? { color: "default", label: conclusion };
        return <Tag color={meta.color}>{meta.label}</Tag>;
      },
    },
    {
      title: "链接 / 备注",
      key: "linkNote",
      render: (_val, rec) => (
        <Space direction="vertical" size={2}>
          {rec.link && (
            <Typography.Link href={rec.link} target="_blank" rel="noreferrer">
              {rec.link}
            </Typography.Link>
          )}
          {rec.note && <Typography.Text type="secondary">{rec.note}</Typography.Text>}
        </Space>
      ),
    },
    {
      title: "操作",
      key: "actions",
      width: 190,
      render: (_val, rec) => (
        <Space>
          {rec.jobId !== null && (
            <Button
              size="small"
              type="link"
              onClick={() => navigate(`/nights/replays/${rec.jobId}`)}
            >
              查看时间线
            </Button>
          )}
          <Button size="small" onClick={() => openEditModal(rec)}>
            改结论
          </Button>
        </Space>
      ),
    },
  ];

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <Card
        title="哈希不一致排查队列"
        extra={
          <Space>
            <Select
              aria-label="结论筛选"
              style={{ width: 160 }}
              value={statusFilter}
              onChange={(v) => setStatusFilter(v)}
              options={[{ value: "", label: "全部结论" }, ...CONCLUSION_OPTIONS]}
            />
            <Button type="primary" onClick={() => navigate("/nights/compare")}>
              批量对比
            </Button>
          </Space>
        }
      >
        {error && (
          <Alert
            type="error"
            showIcon
            message={error instanceof Error ? error.message : "加载排查队列失败"}
            style={{ marginBottom: 16 }}
          />
        )}
        {!selectedGameId ? (
          <Alert type="info" message="请先在左侧选择游戏" />
        ) : (
          <Table<InvestigationItem>
            rowKey="id"
            loading={isLoading}
            columns={columns}
            dataSource={items}
            pagination={{ pageSize: 20 }}
          />
        )}
      </Card>

      <Modal
        title={editing ? `更新排查结论（夜晚 #${editing.nightId}）` : "更新排查结论"}
        open={editing !== null}
        onCancel={() => setEditing(null)}
        onOk={async () => {
          if (!editing) return;
          const values = await form.validateFields();
          updateMutation.mutate({
            id: editing.id,
            conclusion: values.conclusion,
            link: values.link,
            note: values.note,
          });
        }}
        confirmLoading={updateMutation.isPending}
        okText="保存"
        cancelText="取消"
        destroyOnClose
      >
        {saveError && (
          <Alert type="error" showIcon message={saveError} style={{ marginBottom: 12 }} />
        )}
        <Form form={form} layout="vertical">
          <Form.Item
            label="处理结论"
            name="conclusion"
            rules={[{ required: true, message: "请选择结论" }]}
          >
            <Select options={CONCLUSION_OPTIONS} />
          </Form.Item>
          <Form.Item label="关联 Issue / PR 链接" name="link">
            <Input placeholder="https://github.com/..." />
          </Form.Item>
          <Form.Item label="排查备注" name="note">
            <Input.TextArea rows={3} placeholder="记录根因分析或补偿单号" />
          </Form.Item>
        </Form>
      </Modal>
    </Space>
  );
}

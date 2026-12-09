import { useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Input,
  InputNumber,
  Modal,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  fetchGrantCaps,
  submitGrants,
  type GrantItem,
  type GrantOutcome,
  type GrantStatus,
} from "../../api/hub";
import { useGameContext } from "../../context/GameContext";

const STATUS_META: Record<GrantStatus, { color: string; label: string }> = {
  granted: { color: "success", label: "发放成功" },
  alreadyGranted: { color: "warning", label: "已发过" },
  refused: { color: "error", label: "已拒绝" },
};

function parsePlayerIds(raw: string): { ids: number[]; invalidTokens: string[] } {
  const tokens = raw
    .split(/[\s,，]+/)
    .map((t) => t.trim())
    .filter((t) => t.length > 0);

  const ids: number[] = [];
  const seen = new Set<number>();
  const invalidTokens: string[] = [];

  for (const tok of tokens) {
    if (!/^\d+$/.test(tok)) {
      invalidTokens.push(tok);
      continue;
    }
    const n = Number(tok);
    if (!Number.isSafeInteger(n) || n <= 0) {
      invalidTokens.push(tok);
      continue;
    }
    if (!seen.has(n)) {
      seen.add(n);
      ids.push(n);
    }
  }
  return { ids, invalidTokens };
}

interface PreviewRow {
  playerId: number;
  kind: string;
  kindLabel: string;
  amount: number;
  unit: string;
}

export function BatchGrantPage() {
  const queryClient = useQueryClient();
  const [searchParams] = useSearchParams();
  const { selectedGameId, manifest } = useGameContext();

  const initialPlayerId = searchParams.get("playerId") ?? "";
  const [playerIdsText, setPlayerIdsText] = useState(initialPlayerId);
  const [selectedKind, setSelectedKind] = useState<string | undefined>(undefined);
  const [amount, setAmount] = useState<number | null>(1);
  const [grantKey, setGrantKey] = useState("");
  const [note, setNote] = useState("");

  const [previewOpen, setPreviewOpen] = useState(false);
  const [confirmKey, setConfirmKey] = useState("");
  const [validationError, setValidationError] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [outcomes, setOutcomes] = useState<GrantOutcome[] | null>(null);

  useEffect(() => {
    const paramId = searchParams.get("playerId");
    if (paramId) {
      setPlayerIdsText(paramId);
    }
  }, [searchParams]);

  const grants = useMemo(() => manifest?.grants ?? [], [manifest]);

  useEffect(() => {
    if (grants.length === 0) {
      setSelectedKind(undefined);
      return;
    }
    if (!selectedKind || !grants.some((g) => g.kind === selectedKind)) {
      setSelectedKind(grants[0].kind);
    }
  }, [grants, selectedKind]);

  const { data: grantCaps = {} } = useQuery({
    queryKey: ["grant-caps"],
    queryFn: fetchGrantCaps,
  });

  const activeGrantMeta = useMemo(
    () => grants.find((g) => g.kind === selectedKind) ?? null,
    [grants, selectedKind],
  );

  const parsedPlayers = useMemo(() => parsePlayerIds(playerIdsText), [playerIdsText]);
  const trimmedKey = grantKey.trim();
  const numericAmount = amount ?? 0;

  const previewRows: PreviewRow[] = useMemo(() => {
    if (!activeGrantMeta || numericAmount <= 0) return [];
    return parsedPlayers.ids.map((playerId) => ({
      playerId,
      kind: activeGrantMeta.kind,
      kindLabel: activeGrantMeta.label,
      amount: numericAmount,
      unit: activeGrantMeta.unit,
    }));
  }, [activeGrantMeta, numericAmount, parsedPlayers.ids]);

  const mutation = useMutation({
    mutationFn: () => {
      if (!selectedGameId || !activeGrantMeta) {
        throw new Error("未选择游戏或补偿种类");
      }
      const items: GrantItem[] = parsedPlayers.ids.map((playerId) => ({
        playerId,
        kind: activeGrantMeta.kind,
        amount: numericAmount,
      }));
      return submitGrants(selectedGameId, {
        items,
        key: trimmedKey,
        note: note.trim(),
      });
    },
    onSuccess: (res) => {
      setOutcomes(res);
      setSubmitError(null);
      setPreviewOpen(false);
      setConfirmKey("");
      message.success("批量补偿已提交");
      queryClient.invalidateQueries({ queryKey: ["audit"] });
    },
    onError: (err) => {
      setSubmitError(err instanceof Error ? err.message : "批量补偿提交失败");
    },
  });

  const handlePreview = () => {
    setValidationError(null);
    setSubmitError(null);
    if (!selectedGameId) {
      setValidationError("请先选择游戏");
      return;
    }
    if (parsedPlayers.invalidTokens.length > 0) {
      setValidationError(
        `存在非法的玩家编号：${parsedPlayers.invalidTokens.join(", ")}`,
      );
      return;
    }
    if (parsedPlayers.ids.length === 0) {
      setValidationError("请至少输入一个玩家编号");
      return;
    }
    if (!activeGrantMeta) {
      setValidationError("请选择补偿种类");
      return;
    }
    if (!Number.isInteger(numericAmount) || numericAmount <= 0) {
      setValidationError("每人数量必须为正整数");
      return;
    }
    if (!trimmedKey) {
      setValidationError("请填写补偿单号（建议格式：incident-YYYYMMDD-简述）");
      return;
    }
    setConfirmKey("");
    setPreviewOpen(true);
  };

  const configuredCap = selectedKind ? grantCaps[selectedKind] : undefined;

  const previewColumns: ColumnsType<PreviewRow> = [
    { title: "玩家编号", dataIndex: "playerId", key: "playerId", width: 120 },
    { title: "补偿种类", dataIndex: "kindLabel", key: "kindLabel" },
    {
      title: "发放数量",
      key: "amount",
      render: (_, r) => `${r.amount} ${r.unit}`,
    },
  ];

  const outcomeColumns: ColumnsType<GrantOutcome> = [
    { title: "玩家编号", dataIndex: "playerId", key: "playerId", width: 120 },
    {
      title: "结果",
      dataIndex: "status",
      key: "status",
      width: 140,
      render: (status: GrantStatus) => {
        const meta = STATUS_META[status] ?? { color: "default", label: status };
        return <Tag color={meta.color}>{meta.label}</Tag>;
      },
    },
    {
      title: "说明",
      dataIndex: "reason",
      key: "reason",
      render: (reason: string | null) => reason ?? "-",
    },
  ];

  const canConfirmSubmit =
    Boolean(trimmedKey) &&
    confirmKey.trim() === trimmedKey &&
    !mutation.isPending;

  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <Typography.Title level={4} style={{ margin: 0 }}>
        批量补偿
      </Typography.Title>

      {validationError && (
        <Alert type="error" showIcon message={validationError} />
      )}

      <Card size="small">
        <Space direction="vertical" size="middle" style={{ width: "100%", maxWidth: 640 }}>
          <div>
            <Typography.Text strong>
              玩家编号（每行一个或逗号分隔，自动去重）
            </Typography.Text>
            <Input.TextArea
              style={{ marginTop: 6 }}
              rows={4}
              placeholder="每行一个或逗号分隔，例如：7, 8"
              value={playerIdsText}
              onChange={(e) => setPlayerIdsText(e.target.value)}
            />
          </div>

          <Space wrap align="start" size="large">
            <div>
              <Typography.Text strong>补偿种类</Typography.Text>
              <div>
                <Select
                  style={{ width: 220, marginTop: 6 }}
                  aria-label="补偿种类"
                  data-testid="grant-kind-select"
                  placeholder="选择补偿种类"
                  value={selectedKind}
                  onChange={(val) => setSelectedKind(val)}
                  options={grants.map((g) => ({
                    value: g.kind,
                    label: `${g.label}（${g.unit}）`,
                  }))}
                />
              </div>
              {selectedKind && (
                <Typography.Text
                  type={configuredCap !== undefined ? "secondary" : "danger"}
                  style={{ fontSize: 12 }}
                >
                  {configuredCap !== undefined
                    ? `单人单次上限：${configuredCap}`
                    : "该种类未在服务端配置上限"}
                </Typography.Text>
              )}
            </div>

            <div>
              <Typography.Text strong>每人数量</Typography.Text>
              <div>
                <InputNumber
                  style={{ width: 160, marginTop: 6 }}
                  aria-label="每人数量"
                  placeholder="请输入正整数"
                  min={1}
                  precision={0}
                  value={amount}
                  onChange={(v) => setAmount(v)}
                />
              </div>
            </div>
          </Space>

          <div>
            <Typography.Text strong>
              补偿单号（必填，建议格式 incident-YYYYMMDD-简述）
            </Typography.Text>
            <Input
              style={{ marginTop: 6 }}
              placeholder="例如：incident-20261129-停服补偿"
              value={grantKey}
              onChange={(e) => setGrantKey(e.target.value)}
            />
          </div>

          <div>
            <Typography.Text strong>备注</Typography.Text>
            <Input
              style={{ marginTop: 6 }}
              placeholder="请输入补偿说明"
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </div>

          <div>
            <Button type="primary" onClick={handlePreview}>
              预览
            </Button>
          </div>
        </Space>
      </Card>

      {outcomes && (
        <Card size="small" title="发放结果">
          <Table<GrantOutcome>
            rowKey="playerId"
            size="small"
            columns={outcomeColumns}
            dataSource={outcomes}
            pagination={false}
          />
        </Card>
      )}

      <Modal
        open={previewOpen}
        title="补偿预览与确认"
        onCancel={() => setPreviewOpen(false)}
        width={640}
        destroyOnClose
        footer={[
          <Button key="cancel" onClick={() => setPreviewOpen(false)}>
            取消
          </Button>,
          <Button
            key="confirm"
            type="primary"
            danger
            disabled={!canConfirmSubmit}
            loading={mutation.isPending}
            data-testid="grant-confirm-submit"
            onClick={() => mutation.mutate()}
          >
            确认发放
          </Button>,
        ]}
      >
        <Space direction="vertical" size="middle" style={{ width: "100%" }}>
          {submitError && <Alert type="error" showIcon message={submitError} />}

          <Alert
            type="info"
            showIcon
            message={`单号：${trimmedKey} ｜ 合计：${parsedPlayers.ids.length} 人，共 ${
              parsedPlayers.ids.length * numericAmount
            } ${activeGrantMeta?.unit ?? ""}`}
            description={note.trim() ? `备注：${note.trim()}` : undefined}
          />

          <Table<PreviewRow>
            rowKey="playerId"
            size="small"
            columns={previewColumns}
            dataSource={previewRows}
            pagination={false}
          />

          <div>
            <Typography.Text strong>
              输入补偿单号确认（请输入 {trimmedKey}）
            </Typography.Text>
            <Input
              style={{ marginTop: 6 }}
              placeholder={`请输入补偿单号 ${trimmedKey}`}
              value={confirmKey}
              onChange={(e) => setConfirmKey(e.target.value)}
            />
          </div>
        </Space>
      </Modal>
    </Space>
  );
}

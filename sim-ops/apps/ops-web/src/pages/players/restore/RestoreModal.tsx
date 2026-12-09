import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Descriptions,
  Input,
  Modal,
  Space,
  Spin,
  Table,
  Typography,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import type { SummaryField } from "../../../gen/SummaryField";
import type { JsonValue } from "../../../gen/serde_json/JsonValue";
import {
  executePlayerRestore,
  previewPlayerRestore,
  type RestoreResult,
} from "../../../api/restore";

export interface RestoreModalProps {
  open: boolean;
  gameId: string;
  playerId: number;
  nightId: number;
  summaryFields?: SummaryField[];
  onClose: () => void;
  onSuccess?: (result: RestoreResult) => void;
}

interface SummaryCompareRow {
  key: string;
  label: string;
  before: string;
  after: string;
}

function formatSummaryValue(val: JsonValue | undefined, field?: SummaryField): string {
  if (val === undefined || val === null) return "-";
  if (field?.type === "money" && typeof val === "number") {
    return `¥${val.toLocaleString("en-US")}`;
  }
  if (typeof val === "object") {
    return JSON.stringify(val);
  }
  return String(val);
}

export function RestoreModal({
  open,
  gameId,
  playerId,
  nightId,
  summaryFields,
  onClose,
  onSuccess,
}: RestoreModalProps) {
  const queryClient = useQueryClient();
  const [confirmText, setConfirmText] = useState("");
  const [execError, setExecError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setConfirmText("");
      setExecError(null);
    }
  }, [open, nightId, playerId]);

  const {
    data: preview,
    isLoading: previewLoading,
    error: previewError,
  } = useQuery({
    queryKey: ["restore-preview", gameId, playerId, nightId],
    enabled: open,
    gcTime: 0,
    queryFn: () => previewPlayerRestore(gameId, playerId, nightId),
  });

  const executeMutation = useMutation({
    mutationFn: () => executePlayerRestore(gameId, playerId, nightId),
    onSuccess: (res) => {
      setExecError(null);
      queryClient.invalidateQueries({ queryKey: ["player", gameId] });
      queryClient.invalidateQueries({ queryKey: ["player-nights"] });
      queryClient.invalidateQueries({ queryKey: ["player-commands", gameId] });
      queryClient.invalidateQueries({ queryKey: ["audit"] });
      onSuccess?.(res);
      onClose();
    },
    onError: (err) => {
      setExecError(err instanceof Error ? err.message : "执行回档失败");
    },
  });

  const fieldMap = useMemo(() => {
    const m = new Map<string, SummaryField>();
    for (const f of summaryFields ?? []) {
      m.set(f.key, f);
    }
    return m;
  }, [summaryFields]);

  const summaryRows: SummaryCompareRow[] = useMemo(() => {
    if (!preview) return [];
    const keys = new Set([
      ...Object.keys(preview.saveSummaryBefore ?? {}),
      ...Object.keys(preview.saveSummaryAfter ?? {}),
    ]);
    return Array.from(keys).map((key) => {
      const spec = fieldMap.get(key);
      return {
        key,
        label: spec?.label ?? key,
        before: formatSummaryValue(preview.saveSummaryBefore?.[key], spec),
        after: formatSummaryValue(preview.saveSummaryAfter?.[key], spec),
      };
    });
  }, [preview, fieldMap]);

  const summaryColumns: ColumnsType<SummaryCompareRow> = [
    { title: "字段", dataIndex: "label", key: "label", width: 150 },
    { title: "回档前", dataIndex: "before", key: "before" },
    { title: "回档后", dataIndex: "after", key: "after" },
  ];

  const confirmed = confirmText.trim() === String(playerId);
  const canExecute =
    Boolean(preview) && !previewError && confirmed && !executeMutation.isPending;

  return (
    <Modal
      title={`回档到夜晚 #${nightId} 开始（玩家 ${playerId}）`}
      open={open}
      onCancel={onClose}
      width={680}
      destroyOnClose
      footer={[
        <Button key="cancel" onClick={onClose}>
          取消
        </Button>,
        <Button
          key="submit"
          type="primary"
          danger
          disabled={!canExecute}
          loading={executeMutation.isPending}
          onClick={() => executeMutation.mutate()}
        >
          确认回档
        </Button>,
      ]}
    >
      <Space direction="vertical" size={14} style={{ width: "100%" }}>
        {previewLoading && (
          <div style={{ textAlign: "center", padding: 24 }}>
            <Spin />
          </div>
        )}

        {previewError && (
          <Alert
            type="error"
            showIcon
            message={
              previewError instanceof Error ? previewError.message : "加载回档预览失败"
            }
          />
        )}

        {execError && <Alert type="error" showIcon message={execError} />}

        {preview && (
          <>
            <Table<SummaryCompareRow>
              size="small"
              rowKey="key"
              pagination={false}
              columns={summaryColumns}
              dataSource={summaryRows}
            />

            <Descriptions size="small" bordered column={2}>
              <Descriptions.Item label="作废的夜晚">{preview.voidedNights} 晚</Descriptions.Item>
              <Descriptions.Item label="受影响的流水">{preview.ledgerAffected} 条</Descriptions.Item>
            </Descriptions>

            <Alert
              type="warning"
              showIcon
              data-testid="gm-grants-affected"
              message={`受影响的 GM 补偿：${preview.gmGrantsAffected} 条`}
              description="涉及的补偿流水会随回档标记为作废，需要的话用新单号重发。"
            />

            <div
              data-testid="not-rolled-back"
              style={{
                background: "#fff2f0",
                border: "1px solid #ffccc7",
                borderRadius: 6,
                padding: 12,
                color: "#cf1322",
              }}
            >
              <Typography.Text strong style={{ color: "#cf1322" }}>
                以下项目不会回滚（不可逆）：
              </Typography.Text>
              {preview.notRolledBack.length > 0 ? (
                <ul style={{ margin: "6px 0 0 18px", padding: 0 }}>
                  {preview.notRolledBack.map((item) => (
                    <li key={item}>{item}</li>
                  ))}
                </ul>
              ) : (
                <div style={{ marginTop: 4 }}>无</div>
              )}
            </div>

            <div>
              <Typography.Text strong>
                请输入玩家编号 {playerId} 确认执行回档：
              </Typography.Text>
              <Input
                aria-label="确认玩家编号"
                style={{ marginTop: 6 }}
                placeholder={`请输入 ${playerId}`}
                value={confirmText}
                onChange={(e) => setConfirmText(e.target.value)}
              />
            </div>
          </>
        )}
      </Space>
    </Modal>
  );
}

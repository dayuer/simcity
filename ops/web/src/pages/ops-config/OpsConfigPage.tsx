import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import Form from "@rjsf/antd";
import type { RJSFSchema } from "@rjsf/utils";
import validator from "@rjsf/validator-ajv8";
import {
  Alert,
  Button,
  Card,
  Col,
  Empty,
  Input,
  Modal,
  Row,
  Space,
  Spin,
  Tag,
  Typography,
  message,
} from "antd";
import {
  ApiError,
  fetchConfirmWords,
  fetchOpsConfig,
  putOpsConfig,
  type JsonValue,
} from "../../api/hub";
import { ValueDiffTable } from "../../components/JsonDiffView";
import { useGameContext } from "../../context/GameContext";

function formatTime(ts: number | undefined): string {
  if (ts === undefined) return "-";
  return new Date(ts).toLocaleString("zh-CN");
}

function getSchemaTitle(schema: JsonValue, fallback: string): string {
  if (schema !== null && typeof schema === "object" && !Array.isArray(schema)) {
    const t = (schema as Record<string, unknown>).title;
    if (typeof t === "string" && t.trim().length > 0) {
      return t;
    }
  }
  return fallback;
}

/**
 * 依据后端 `/api/confirm-words` 配置决定当前变更是否需要输入确认词。
 * 对含开关布尔字段 `on` 的配置对象，仅在 `on === true` 时要求输入确认词；其余键无条件要求。
 */
function getRequiredConfirmWord(
  key: string,
  nextValue: unknown,
  confirmWords: Record<string, string>,
): string | null {
  const word = confirmWords[key];
  if (!word) return null;
  if (
    nextValue !== null &&
    typeof nextValue === "object" &&
    !Array.isArray(nextValue) &&
    "on" in nextValue
  ) {
    return (nextValue as Record<string, unknown>).on === true ? word : null;
  }
  return word;
}

export function OpsConfigPage() {
  const queryClient = useQueryClient();
  const { selectedGameId, manifest } = useGameContext();

  const [editingKey, setEditingKey] = useState<string | null>(null);
  const [step, setStep] = useState<"form" | "confirm">("form");
  const [draftValue, setDraftValue] = useState<unknown>(undefined);
  const [pendingValue, setPendingValue] = useState<unknown>(undefined);
  const [confirmInput, setConfirmInput] = useState("");
  const [saveError, setSaveError] = useState<{ status?: number; message: string } | null>(
    null,
  );

  const {
    data: configValues = {},
    isLoading,
    error,
    refetch,
  } = useQuery({
    queryKey: ["ops-config", selectedGameId],
    enabled: Boolean(selectedGameId),
    queryFn: () => fetchOpsConfig(selectedGameId!),
  });

  const { data: confirmWords = {} } = useQuery({
    queryKey: ["confirm-words"],
    queryFn: fetchConfirmWords,
  });

  const mutation = useMutation({
    mutationFn: () => {
      if (!selectedGameId || !editingKey) {
        throw new Error("未选择游戏或配置键");
      }
      const currentEntry = configValues[editingKey];
      return putOpsConfig(selectedGameId, editingKey, {
        value: (pendingValue ?? null) as JsonValue,
        expectVersion: currentEntry?.version ?? 0,
      });
    },
    onSuccess: () => {
      message.success("运营配置已保存");
      queryClient.invalidateQueries({ queryKey: ["ops-config", selectedGameId] });
      queryClient.invalidateQueries({ queryKey: ["audit"] });
      closeModal();
    },
    onError: (err) => {
      if (err instanceof ApiError && err.status === 409) {
        setSaveError({ status: 409, message: "已被改过，刷新后重试" });
        return;
      }
      setSaveError({
        status: err instanceof ApiError ? err.status : undefined,
        message: err instanceof Error ? err.message : "保存运营配置失败",
      });
    },
  });

  const openEditor = (key: string) => {
    const entry = configValues[key];
    setEditingKey(key);
    setStep("form");
    setDraftValue(entry ? structuredClone(entry.value) : {});
    setPendingValue(undefined);
    setConfirmInput("");
    setSaveError(null);
  };

  const closeModal = () => {
    setEditingKey(null);
    setStep("form");
    setDraftValue(undefined);
    setPendingValue(undefined);
    setConfirmInput("");
    setSaveError(null);
  };

  const specEntries = Object.entries(manifest?.opsConfig ?? {});
  const editingSpec = editingKey ? manifest?.opsConfig?.[editingKey] : undefined;
  const editingEntry = editingKey ? configValues[editingKey] : undefined;

  const requiredWord =
    editingKey && step === "confirm"
      ? getRequiredConfirmWord(editingKey, pendingValue, confirmWords)
      : null;

  const canConfirmSave =
    step === "confirm" &&
    (requiredWord === null || confirmInput.trim() === requiredWord) &&
    !mutation.isPending;

  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <Typography.Title level={4} style={{ margin: 0 }}>
          运营配置
        </Typography.Title>
        <Button onClick={() => refetch()}>刷新配置</Button>
      </div>

      {error && (
        <Alert
          type="error"
          showIcon
          message={error instanceof Error ? error.message : "加载运营配置失败"}
        />
      )}

      {isLoading ? (
        <div style={{ display: "grid", placeItems: "center", padding: 48 }}>
          <Spin size="large" />
        </div>
      ) : specEntries.length === 0 ? (
        <Card size="small">
          <Empty description="当前游戏清单未声明任何运营配置项" />
        </Card>
      ) : (
        <Row gutter={[16, 16]}>
          {specEntries.map(([key, spec]) => {
            const entry = configValues[key];
            const title = getSchemaTitle(spec.schema, key);
            return (
              <Col key={key} xs={24} md={12} xl={8}>
                <Card
                  size="small"
                  data-testid={`ops-config-card-${key}`}
                  title={
                    <Space>
                      <span>{title}</span>
                      <Tag>{key}</Tag>
                    </Space>
                  }
                  extra={
                    <Button
                      size="small"
                      type="primary"
                      data-testid={`ops-config-edit-${key}`}
                      onClick={() => openEditor(key)}
                    >
                      编辑
                    </Button>
                  }
                >
                  <Space direction="vertical" size="small" style={{ width: "100%" }}>
                    <Space>
                      <Tag color="blue">
                        {entry ? `版本 v${entry.version}` : "未配置"}
                      </Tag>
                      <Typography.Text type="secondary">
                        更新时间：{formatTime(entry?.updatedAt)}
                      </Typography.Text>
                    </Space>
                    <pre
                      style={{
                        margin: 0,
                        padding: 8,
                        background: "#fafafa",
                        border: "1px solid #f0f0f0",
                        borderRadius: 4,
                        overflow: "auto",
                        maxHeight: 220,
                      }}
                    >
                      {JSON.stringify(entry?.value ?? null, null, 2)}
                    </pre>
                  </Space>
                </Card>
              </Col>
            );
          })}
        </Row>
      )}

      <Modal
        open={editingKey !== null && Boolean(editingSpec)}
        title={
          editingKey && editingSpec
            ? `编辑配置：${getSchemaTitle(editingSpec.schema, editingKey)}（${editingKey}）`
            : "编辑配置"
        }
        onCancel={closeModal}
        width={680}
        destroyOnClose
        footer={
          step === "form"
            ? null
            : [
                <Button
                  key="back"
                  onClick={() => {
                    setStep("form");
                    setSaveError(null);
                  }}
                >
                  返回修改
                </Button>,
                <Button key="cancel" onClick={closeModal}>
                  取消
                </Button>,
                <Button
                  key="save"
                  type="primary"
                  danger={requiredWord !== null}
                  disabled={!canConfirmSave}
                  loading={mutation.isPending}
                  data-testid="ops-config-confirm-save"
                  onClick={() => mutation.mutate()}
                >
                  确认保存
                </Button>,
              ]
        }
      >
        {editingKey && editingSpec && step === "form" && (
          <Form
            schema={editingSpec.schema as RJSFSchema}
            validator={validator}
            formData={draftValue}
            onChange={(evt) => setDraftValue(evt.formData)}
            onSubmit={(evt) => {
              setPendingValue(evt.formData);
              setStep("confirm");
              setConfirmInput("");
              setSaveError(null);
            }}
          >
            <Space style={{ marginTop: 16 }}>
              <Button onClick={closeModal}>取消</Button>
              <Button
                type="primary"
                htmlType="submit"
                data-testid="ops-config-preview-btn"
              >
                预览变更
              </Button>
            </Space>
          </Form>
        )}

        {editingKey && step === "confirm" && (
          <Space direction="vertical" size="middle" style={{ width: "100%" }}>
            {saveError && (
              <Alert
                type="error"
                showIcon
                message={saveError.message}
                action={
                  saveError.status === 409 ? (
                    <Button
                      size="small"
                      onClick={() => {
                        queryClient.invalidateQueries({
                          queryKey: ["ops-config", selectedGameId],
                        });
                        closeModal();
                      }}
                    >
                      刷新配置
                    </Button>
                  ) : undefined
                }
              />
            )}

            <Typography.Text type="secondary">
              当前版本：v{editingEntry?.version ?? 0}（提交将携带 expectVersion 校验）
            </Typography.Text>

            <ValueDiffTable
              before={editingEntry?.value ?? null}
              after={(pendingValue ?? null) as JsonValue}
              title="变更预览（当前值 → 新值）"
            />

            {requiredWord !== null && (
              <Space direction="vertical" size="small" style={{ width: "100%" }}>
                <Alert
                  type="warning"
                  showIcon
                  message={`此操作需输入确认词「${requiredWord}」方可执行`}
                />
                <Input
                  placeholder={`请输入确认词 ${requiredWord}`}
                  value={confirmInput}
                  onChange={(e) => setConfirmInput(e.target.value)}
                />
              </Space>
            )}
          </Space>
        )}
      </Modal>
    </Space>
  );
}

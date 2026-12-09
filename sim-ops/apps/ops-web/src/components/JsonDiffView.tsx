import { useMemo } from "react";
import { create, type Delta } from "jsondiffpatch";
import { Descriptions, Empty, Space, Tag, Typography } from "antd";
import type { JsonValue } from "../api/hub";

interface DiffRow {
  path: string;
  kind: "新增" | "删除" | "变更";
  before?: unknown;
  after?: unknown;
}

const diffPatcher = create();

function formatJson(val: unknown): string {
  if (val === undefined) return "undefined";
  return JSON.stringify(val, null, 2);
}

function collectDeltaRows(delta: Delta, prefix: string, out: DiffRow[]): void {
  if (delta === undefined || delta === null) {
    return;
  }
  if (Array.isArray(delta)) {
    if (delta.length === 1) {
      out.push({ path: prefix || "(根)", kind: "新增", after: delta[0] });
    } else if (delta.length === 2) {
      out.push({
        path: prefix || "(根)",
        kind: "变更",
        before: delta[0],
        after: delta[1],
      });
    } else if (delta.length === 3 && delta[2] === 0) {
      out.push({ path: prefix || "(根)", kind: "删除", before: delta[0] });
    } else {
      out.push({ path: prefix || "(根)", kind: "变更", after: delta });
    }
    return;
  }

  if (typeof delta === "object") {
    const record = delta as Record<string, Delta>;
    for (const key of Object.keys(record)) {
      if (key === "_t") continue;
      const cleanKey = key.startsWith("_") ? key.slice(1) : key;
      const nextPath = prefix ? `${prefix}.${cleanKey}` : cleanKey;
      collectDeltaRows(record[key], nextPath, out);
    }
  }
}

export function ValueDiffTable({
  before,
  after,
  title = "状态变更（before / after diff）",
  emptyText = "无字段差异",
}: {
  before: JsonValue | null;
  after: JsonValue | null;
  title?: string;
  emptyText?: string;
}) {
  const rows = useMemo(() => {
    const out: DiffRow[] = [];
    if (before !== null || after !== null) {
      const delta = diffPatcher.diff(before ?? {}, after ?? {});
      collectDeltaRows(delta, "", out);
    }
    return out;
  }, [before, after]);

  return (
    <div>
      <Typography.Text strong>{title}</Typography.Text>
      {rows.length === 0 ? (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={emptyText}
          style={{ margin: "8px 0" }}
        />
      ) : (
        <Descriptions
          bordered
          size="small"
          column={1}
          style={{ marginTop: 8, background: "#fff" }}
        >
          {rows.map((r) => (
            <Descriptions.Item
              key={`${r.kind}:${r.path}`}
              label={
                <Space>
                  <Tag
                    color={
                      r.kind === "新增" ? "green" : r.kind === "删除" ? "red" : "blue"
                    }
                  >
                    {r.kind}
                  </Tag>
                  <code>{r.path}</code>
                </Space>
              }
            >
              {r.kind === "新增" && <code>{JSON.stringify(r.after)}</code>}
              {r.kind === "删除" && <code>{JSON.stringify(r.before)}</code>}
              {r.kind === "变更" && (
                <span>
                  <code>{JSON.stringify(r.before)}</code> →{" "}
                  <code>{JSON.stringify(r.after)}</code>
                </span>
              )}
            </Descriptions.Item>
          ))}
        </Descriptions>
      )}
    </div>
  );
}

export function JsonDiffView({
  request,
  before,
  after,
}: {
  request: JsonValue;
  before: JsonValue | null;
  after: JsonValue | null;
}) {
  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <ValueDiffTable before={before} after={after} />

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))",
          gap: 12,
        }}
      >
        <div>
          <Typography.Text type="secondary">请求参数（request）</Typography.Text>
          <pre
            style={{
              margin: "4px 0 0",
              padding: 8,
              background: "#fff",
              border: "1px solid #f0f0f0",
              overflow: "auto",
            }}
          >
            {formatJson(request)}
          </pre>
        </div>
        <div>
          <Typography.Text type="secondary">操作前（before）</Typography.Text>
          <pre
            style={{
              margin: "4px 0 0",
              padding: 8,
              background: "#fff",
              border: "1px solid #f0f0f0",
              overflow: "auto",
            }}
          >
            {formatJson(before)}
          </pre>
        </div>
        <div>
          <Typography.Text type="secondary">操作后（after）</Typography.Text>
          <pre
            style={{
              margin: "4px 0 0",
              padding: 8,
              background: "#fff",
              border: "1px solid #f0f0f0",
              overflow: "auto",
            }}
          >
            {formatJson(after)}
          </pre>
        </div>
      </div>
    </Space>
  );
}

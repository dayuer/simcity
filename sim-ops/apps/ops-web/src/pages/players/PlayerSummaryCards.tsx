import { Card, Col, Empty, Row, Statistic } from "antd";
import type { JsonValue, SummaryField, SummaryFieldType } from "../../api/hub";

/**
 * 按清单声明的字段类型格式化玩家摘要值：
 * - `money`: `¥` 前缀 + 千分位
 * - `int`: 原始整数展示
 * - `text`: 原始文本展示
 */
export function formatSummaryValue(
  type: SummaryFieldType,
  value: JsonValue | undefined,
): string {
  if (value === null || value === undefined) {
    return "-";
  }
  if (type === "money") {
    if (
      typeof value === "number" ||
      (typeof value === "string" && value.trim() !== "")
    ) {
      const num = typeof value === "number" ? value : Number(value);
      if (Number.isFinite(num)) {
        const absFormatted = Math.abs(num).toLocaleString("en-US");
        return num < 0 ? `-¥${absFormatted}` : `¥${absFormatted}`;
      }
    }
    return String(value);
  }
  if (type === "int") {
    return typeof value === "object" ? JSON.stringify(value) : String(value);
  }
  return typeof value === "object" ? JSON.stringify(value) : String(value);
}

export function PlayerSummaryCards({
  fields,
  summary,
}: {
  fields: SummaryField[];
  summary: { [key in string]?: JsonValue };
}) {
  if (fields.length === 0) {
    return (
      <Card size="small">
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="清单未声明玩家摘要字段"
        />
      </Card>
    );
  }

  return (
    <Row gutter={[12, 12]}>
      {fields.map((field) => {
        const formatted = formatSummaryValue(field.type, summary[field.key]);
        return (
          <Col key={field.key} xs={12} sm={8} md={6} lg={4}>
            <Card size="small" data-testid={`summary-card-${field.key}`}>
              <Statistic
                title={field.label}
                value={formatted}
                formatter={(val) => <span>{String(val)}</span>}
              />
            </Card>
          </Col>
        );
      })}
    </Row>
  );
}

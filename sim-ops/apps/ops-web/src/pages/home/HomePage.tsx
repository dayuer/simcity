import { Card, Space, Typography } from "antd";
import { useGameContext } from "../../context/GameContext";
import { AlertsSection } from "./AlertsSection";

export function HomePage() {
  const { manifest, manifestLoading } = useGameContext();

  return (
    <Space direction="vertical" size={16} style={{ width: "100%" }}>
      <AlertsSection />
      <Card title="运行概览" loading={manifestLoading}>
        {manifest ? (
          <Typography.Paragraph style={{ marginBottom: 0 }}>
            当前游戏：{manifest.game.name}（协议 v{manifest.protocol}，已启用{" "}
            {manifest.capabilities.length} 项能力）。请从左侧菜单进入对应运营模块。
          </Typography.Paragraph>
        ) : (
          <Typography.Text type="secondary">
            请先选择已接入的游戏，或进入审计日志查看历史操作。
          </Typography.Text>
        )}
      </Card>
    </Space>
  );
}

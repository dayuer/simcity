import type { ReactNode } from "react";
import { Outlet, useLocation, useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Layout, Menu, Select, Space, Tag, Typography } from "antd";
import type { ItemType } from "antd/es/menu/interface";
import {
  AuditOutlined,
  FileSearchOutlined,
  FunnelPlotOutlined,
  GiftOutlined,
  HomeOutlined,
  LineChartOutlined,
  LogoutOutlined,
  SearchOutlined,
  SettingOutlined,
  SlidersOutlined,
  UserOutlined,
} from "@ant-design/icons";
import { logout } from "../api/hub";
import { useGameContext } from "../context/GameContext";

interface CapabilityMenuDef {
  capability: string;
  path: string;
  label: string;
  icon: ReactNode;
}

const CAPABILITY_MENUS: CapabilityMenuDef[] = [
  { capability: "player.search", path: "/players", label: "玩家", icon: <UserOutlined /> },
  { capability: "player.grant", path: "/grants", label: "批量补偿", icon: <GiftOutlined /> },
  { capability: "opsConfig", path: "/ops-config", label: "运营配置", icon: <SettingOutlined /> },
  { capability: "night.read", path: "/nights", label: "排查", icon: <SearchOutlined /> },
  { capability: "moderation.names", path: "/moderation", label: "审核", icon: <AuditOutlined /> },
  {
    capability: "gameplayConfig.validate",
    path: "/gameplay-config",
    label: "数值",
    icon: <SlidersOutlined />,
  },
  {
    capability: "events.read",
    path: "/chapters",
    label: "关卡",
    icon: <FunnelPlotOutlined />,
  },
];

export function HubLayout({ username }: { username: string }) {
  const navigate = useNavigate();
  const location = useLocation();
  const queryClient = useQueryClient();
  const {
    games,
    gamesLoading,
    selectedGameId,
    setSelectedGameId,
    manifest,
    manifestError,
  } = useGameContext();

  const capabilities = new Set(manifest?.capabilities ?? []);

  const menuItems: ItemType[] = [
    { key: "/", icon: <HomeOutlined />, label: "首页" },
    { key: "/online", icon: <LineChartOutlined />, label: "在线" },
    ...CAPABILITY_MENUS.filter((m) => capabilities.has(m.capability)).map((m) => ({
      key: m.path,
      icon: m.icon,
      label: m.label,
    })),
    { key: "/audit", icon: <FileSearchOutlined />, label: "审计日志" },
  ];

  const selectedMenuKey =
    location.pathname === "/"
      ? "/"
      : location.pathname === "/online" || location.pathname.startsWith("/online/")
        ? "/online"
        : (CAPABILITY_MENUS.find(
            (m) =>
              location.pathname === m.path || location.pathname.startsWith(`${m.path}/`),
          )?.path ?? location.pathname);

  const handleLogout = async () => {
    try {
      await logout();
    } finally {
      queryClient.setQueryData(["me"], null);
      queryClient.removeQueries();
      navigate("/login", { replace: true });
    }
  };

  return (
    <Layout style={{ minHeight: "100vh" }}>
      <Layout.Sider theme="light" width={220} style={{ borderRight: "1px solid #f0f0f0" }}>
        <div style={{ padding: 16 }}>
          <Typography.Title level={5} style={{ margin: "0 0 12px 0" }}>
            运营中台
          </Typography.Title>
          <Select
            style={{ width: "100%" }}
            placeholder="选择游戏"
            loading={gamesLoading}
            value={selectedGameId ?? undefined}
            onChange={(val) => setSelectedGameId(val)}
            options={games.map((g) => ({ value: g.id, label: g.name }))}
            aria-label="选择游戏"
          />
        </div>
        <Menu
          mode="inline"
          selectedKeys={[selectedMenuKey]}
          items={menuItems}
          onClick={({ key }) => navigate(key)}
        />
      </Layout.Sider>
      <Layout>
        <Layout.Header
          style={{
            background: "#fff",
            borderBottom: "1px solid #f0f0f0",
            padding: "0 24px",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <Space>
            {manifest && (
              <>
                <Typography.Text strong>{manifest.game.name}</Typography.Text>
                <Tag>版本 {manifest.game.simVersion}</Tag>
                <Tag>构建 {manifest.game.build}</Tag>
              </>
            )}
          </Space>
          <Space>
            <Typography.Text type="secondary">管理员：{username}</Typography.Text>
            <Button icon={<LogoutOutlined />} onClick={handleLogout}>
              退出登录
            </Button>
          </Space>
        </Layout.Header>
        <Layout.Content style={{ padding: 24, background: "#f5f5f5" }}>
          {manifestError && (
            <Alert
              type="warning"
              showIcon
              message={`拉取游戏清单失败：${manifestError.message}`}
              style={{ marginBottom: 16 }}
            />
          )}
          <Outlet />
        </Layout.Content>
      </Layout>
    </Layout>
  );
}

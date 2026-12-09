import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Alert, Card, Input, Space, Table, Tag, Typography } from "antd";
import type { ColumnsType } from "antd/es/table";
import { searchPlayers, type PlayerBrief } from "../../api/hub";
import { useGameContext } from "../../context/GameContext";

export function PlayerSearchPage() {
  const { selectedGameId, gamesLoading } = useGameContext();
  const [searchParams, setSearchParams] = useSearchParams();
  const submittedQ = searchParams.get("q");
  const [inputValue, setInputValue] = useState(submittedQ ?? "");

  useEffect(() => {
    setInputValue(submittedQ ?? "");
  }, [submittedQ]);

  const {
    data: players = [],
    isLoading,
    error,
  } = useQuery({
    queryKey: ["players", selectedGameId, submittedQ ?? ""],
    enabled: Boolean(selectedGameId) && !gamesLoading && submittedQ !== null,
    queryFn: () => searchPlayers(selectedGameId!, submittedQ ?? ""),
  });

  const handleSearch = (value: string) => {
    setSearchParams({ q: value.trim() });
  };

  const columns: ColumnsType<PlayerBrief> = [
    {
      title: "玩家编号",
      dataIndex: "id",
      key: "id",
      width: 120,
      render: (id: number) => <Link to={`/players/${id}`}>{id}</Link>,
    },
    {
      title: "公司名",
      dataIndex: "companyName",
      key: "companyName",
      render: (name: string | null) => name ?? "-",
    },
    {
      title: "状态",
      dataIndex: "banned",
      key: "banned",
      width: 110,
      render: (banned: boolean) =>
        banned ? <Tag color="error">已封禁</Tag> : <Tag color="success">正常</Tag>,
    },
    {
      title: "创建时间",
      dataIndex: "createdAt",
      key: "createdAt",
      width: 200,
      render: (ts: number) => new Date(ts).toLocaleString("zh-CN"),
    },
    {
      title: "操作",
      key: "action",
      width: 120,
      render: (_, record) => <Link to={`/players/${record.id}`}>查看详情</Link>,
    },
  ];

  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <Typography.Title level={4} style={{ margin: 0 }}>
        玩家搜索
      </Typography.Title>

      <Card size="small">
        <Input.Search
          style={{ maxWidth: 460 }}
          placeholder="输入玩家编号 / 公司名 / openid"
          enterButton="搜索"
          allowClear
          value={inputValue}
          onChange={(e) => setInputValue(e.target.value)}
          onSearch={handleSearch}
        />
      </Card>

      {error && (
        <Alert
          type="error"
          showIcon
          message={error instanceof Error ? error.message : "搜索玩家失败"}
        />
      )}

      <Table<PlayerBrief>
        rowKey="id"
        loading={isLoading}
        columns={columns}
        dataSource={players}
        pagination={false}
        locale={{
          emptyText:
            submittedQ === null
              ? "请输入玩家编号、公司名或 openid 进行搜索"
              : "未找到匹配的玩家",
        }}
      />
    </Space>
  );
}

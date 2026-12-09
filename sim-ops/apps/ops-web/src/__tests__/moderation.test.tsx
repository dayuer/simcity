import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { ModerationItem } from "../api/moderation";
import type { Manifest } from "../gen/Manifest";

function makeManifest(): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 10,
      configHash: "hash1",
    },
    capabilities: ["moderation.names", "player.rename", "player.ban"],
    playerSummary: [],
    grants: [],
    opsConfig: {},
    gameplayConfig: null,
    chapters: [],
  };
}

function renderModerationPage() {
  const items: ModerationItem[] = [
    {
      id: 1,
      game: "daijia",
      sourceId: 10,
      playerId: 101,
      oldName: "原公司1",
      newName: "待审名字1",
      source: "player",
      verdict: "unchecked",
      status: "pending",
      auditId: null,
      createdAt: 1_700_000_001_000,
    },
    {
      id: 2,
      game: "daijia",
      sourceId: 11,
      playerId: 102,
      oldName: "原公司2",
      newName: "待审名字2",
      source: "player",
      verdict: "unchecked",
      status: "pending",
      auditId: null,
      createdAt: 1_700_000_002_000,
    },
    {
      id: 3,
      game: "daijia",
      sourceId: 12,
      playerId: 103,
      oldName: "原公司3",
      newName: "待审名字3",
      source: "player",
      verdict: "unchecked",
      status: "pending",
      auditId: null,
      createdAt: 1_700_000_003_000,
    },
    {
      id: 4,
      game: "daijia",
      sourceId: 13,
      playerId: 104,
      oldName: "原公司4",
      newName: "被机审拒掉的词",
      source: "player",
      verdict: "risky",
      status: "logged",
      auditId: null,
      createdAt: 1_700_000_004_000,
    },
    {
      id: 5,
      game: "daijia",
      sourceId: 14,
      playerId: 105,
      oldName: "原公司5",
      newName: "正常过审名字",
      source: "player",
      verdict: "pass",
      status: "logged",
      auditId: null,
      createdAt: 1_700_000_005_000,
    },
  ];

  const resolveCalls: Array<{ id: number; status: string; auditId: number }> = [];

  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";

    if (url === "/api/me") {
      return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
    }
    if (url === "/api/games") {
      return new Response(JSON.stringify([{ id: "daijia", name: "超级代驾" }]), { status: 200 });
    }
    if (url === "/api/games/daijia/manifest") {
      return new Response(JSON.stringify(makeManifest()), { status: 200 });
    }
    if (url.startsWith("/api/games/daijia/moderation") && method === "GET") {
      const parsed = new URL(url, "http://localhost");
      const st = parsed.searchParams.get("status");
      const vd = parsed.searchParams.get("verdict");
      const filtered = items.filter((item) => {
        if (st && item.status !== st) return false;
        if (vd && item.verdict !== vd) return false;
        return true;
      });
      return new Response(JSON.stringify(filtered), { status: 200 });
    }
    const approveMatch = url.match(/\/api\/games\/daijia\/moderation\/(\d+)\/approve$/);
    if (approveMatch && method === "POST") {
      const id = Number(approveMatch[1]);
      const found = items.find((i) => i.id === id)!;
      found.status = "approved";
      found.auditId = 9001;
      return new Response(JSON.stringify(found), { status: 200 });
    }
    const renameMatch = url.match(/\/api\/games\/daijia\/players\/(\d+)\/rename$/);
    if (renameMatch && method === "POST") {
      return new Response(JSON.stringify({ ok: true, message: "已改名", auditId: 9002 }), {
        status: 200,
      });
    }
    const banMatch = url.match(/\/api\/games\/daijia\/players\/(\d+)\/ban$/);
    if (banMatch && method === "POST") {
      return new Response(JSON.stringify({ ok: true, message: "已封禁", auditId: 9003 }), {
        status: 200,
      });
    }
    const resolveMatch = url.match(/\/api\/games\/daijia\/moderation\/(\d+)\/resolve$/);
    if (resolveMatch && method === "POST") {
      const id = Number(resolveMatch[1]);
      const body = JSON.parse(String(init?.body ?? "{}")) as {
        status: "renamed" | "banned";
        auditId: number;
      };
      resolveCalls.push({ id, status: body.status, auditId: body.auditId });
      const found = items.find((i) => i.id === id)!;
      found.status = body.status;
      found.auditId = body.auditId;
      return new Response(JSON.stringify(found), { status: 200 });
    }
    return new Response("{}", { status: 404 });
  });

  vi.stubGlobal("fetch", fetchMock);
  const qc = createAppQueryClient();
  render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/moderation"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return { fetchMock, resolveCalls };
}

describe("公司名审核队列页面", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("支持三个标签切换并通过审核条目关联审计", async () => {
    const user = userEvent.setup();
    renderModerationPage();

    // 默认在「待审」标签，展示 3 条待审记录
    expect(await screen.findByText("待审名字1")).toBeInTheDocument();
    expect(screen.queryByText("被机审拒掉的词")).not.toBeInTheDocument();

    // 点击「通过」
    const row1 = screen.getByText("待审名字1").closest("tr")!;
    await user.click(within(row1).getByRole("button", { name: /通\s*过/ }));
    await vi.waitFor(() => {
      expect(screen.queryByText("待审名字1")).not.toBeInTheDocument();
    });

    // 切换到「被拒记录」标签
    await user.click(screen.getByRole("tab", { name: "被拒记录" }));
    expect(await screen.findByText("被机审拒掉的词")).toBeInTheDocument();
    expect(screen.queryByText("正常过审名字")).not.toBeInTheDocument();

    // 切换到「全部」标签，包含已通过记录与审计编号
    await user.click(screen.getByRole("tab", { name: "全部" }));
    expect(await screen.findByText("正常过审名字")).toBeInTheDocument();
    expect(screen.getByText("#9001")).toBeInTheDocument();
  });

  it("支持在待审队列发起强制改名与封号并关联对应审计", async () => {
    const user = userEvent.setup();
    const { resolveCalls } = renderModerationPage();

    expect(await screen.findByText("待审名字2")).toBeInTheDocument();

    // 强制改名（弹出改名弹窗，新名字手工填写）
    const row2 = screen.getByText("待审名字2").closest("tr")!;
    await user.click(within(row2).getByRole("button", { name: /改\s*名/ }));
    const renameDialog = await screen.findByRole("dialog");
    await user.type(within(renameDialog).getByPlaceholderText("请输入合规新名称"), "合规公司二");
    await user.type(within(renameDialog).getByPlaceholderText("请输入操作原因"), "违规整改");
    await user.type(within(renameDialog).getByPlaceholderText("请输入玩家编号 102"), "102");
    await user.click(within(renameDialog).getByTestId("player-action-submit"));

    await vi.waitFor(() => {
      expect(screen.queryByText("待审名字2")).not.toBeInTheDocument();
    });
    expect(resolveCalls).toContainEqual({ id: 2, status: "renamed", auditId: 9002 });

    // 封号
    const row3 = screen.getByText("待审名字3").closest("tr")!;
    await user.click(within(row3).getByRole("button", { name: /封\s*号/ }));
    const banDialog = await screen.findByRole("dialog");
    await user.type(within(banDialog).getByPlaceholderText("请输入操作原因"), "恶意名称");
    await user.type(within(banDialog).getByPlaceholderText("请输入玩家编号 103"), "103");
    await user.click(within(banDialog).getByTestId("player-action-submit"));

    await vi.waitFor(() => {
      expect(screen.queryByText("待审名字3")).not.toBeInTheDocument();
    });
    expect(resolveCalls).toContainEqual({ id: 3, status: "banned", auditId: 9003 });
  });
});

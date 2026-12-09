import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { AuditEntry } from "../api/hub";

describe("审计日志页面", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("支持筛选、行展开查看 JSON diff 及重试 pending 记录", async () => {
    const user = userEvent.setup();

    let entries: AuditEntry[] = [
      {
        id: 102,
        at: 1700000002000,
        operator: "admin",
        game: "game-x",
        action: "player.grant",
        target: "player-99",
        requestId: "req-pending-102",
        request: { amount: 500 },
        before: { cash: 100 },
        after: null,
        status: "pending",
        error: null,
      },
      {
        id: 101,
        at: 1700000001000,
        operator: "admin",
        game: "game-x",
        action: "player.ban",
        target: "player-42",
        requestId: "req-ok-101",
        request: { reason: "作弊" },
        before: { banned: false },
        after: { banned: true },
        status: "ok",
        error: null,
      },
    ];

    const auditQueries: string[] = [];

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url === "/api/me") {
          return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
        }
        if (url === "/api/games") {
          return new Response(
            JSON.stringify([{ id: "game-x", name: "测试游戏X" }]),
            { status: 200 },
          );
        }
        if (url === "/api/games/game-x/manifest") {
          return new Response(
            JSON.stringify({
              protocol: 1,
              game: {
                id: "game-x",
                name: "测试游戏X",
                build: "1",
                simVersion: 1,
                configHash: "h",
              },
              capabilities: [],
              playerSummary: [],
              grants: [],
              opsConfig: {},
              gameplayConfig: null,
              chapters: [],
            }),
            { status: 200 },
          );
        }
        if (url.startsWith("/api/audit?") || url === "/api/audit") {
          auditQueries.push(url);
          const parsed = new URL(url, "http://localhost");
          const target = parsed.searchParams.get("target") ?? "";
          const action = parsed.searchParams.get("action") ?? "";
          const filtered = entries.filter(
            (e) =>
              (!target || e.target.includes(target)) &&
              (!action || e.action === action),
          );
          return new Response(JSON.stringify(filtered), { status: 200 });
        }
        if (url === "/api/audit/102/retry" && init?.method === "POST") {
          entries = entries.map((e) =>
            e.id === 102
              ? { ...e, status: "ok", after: { cash: 600 } }
              : e,
          );
          return new Response(JSON.stringify(entries[0]), { status: 200 });
        }
        return new Response("{}", { status: 404 });
      }),
    );

    const qc = createAppQueryClient();
    render(
      <ConfigProvider locale={zhCN}>
        <QueryClientProvider client={qc}>
          <MemoryRouter initialEntries={["/audit"]}>
            <AppRoutes />
          </MemoryRouter>
        </QueryClientProvider>
      </ConfigProvider>,
    );

    // 1. 初始渲染两行，只有 pending 行有「重试」按钮
    expect(await screen.findByText("player-99")).toBeInTheDocument();
    expect(screen.getByText("player-42")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /重\s*试/ })).toHaveLength(1);

    // 2. 展开第二行（player.ban）验证 jsondiffpatch diff 内容
    const expandButtons = screen.getAllByRole("button", { name: "展开行" });
    await user.click(expandButtons[1]);
    expect(await screen.findByText("req-ok-101")).toBeInTheDocument();
    expect(screen.getByText("banned")).toBeInTheDocument();
    expect(screen.getByText("变更")).toBeInTheDocument();

    // 3. 按目标与动作筛选
    await user.type(screen.getByLabelText("目标"), "42");
    await user.type(screen.getByLabelText("动作"), "player.ban");
    await user.click(screen.getByRole("button", { name: /筛\s*选/ }));

    await waitFor(() => {
      expect(screen.queryByText("player-99")).not.toBeInTheDocument();
    });
    expect(screen.getByText("player-42")).toBeInTheDocument();
    expect(
      auditQueries.some((q) => q.includes("target=42") && q.includes("action=player.ban")),
    ).toBe(true);

    // 4. 重置后点击 pending 行的「重试」按钮，状态变为成功
    await user.click(screen.getByRole("button", { name: /重\s*置/ }));
    expect(await screen.findByText("player-99")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /重\s*试/ }));
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: /重\s*试/ })).not.toBeInTheDocument();
    });
    expect(screen.getAllByText("成功")).toHaveLength(2);
  });
});

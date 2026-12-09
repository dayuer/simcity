import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { Manifest } from "../gen/Manifest";

function makeManifest(capabilities: string[]): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 3,
      configHash: "hash1",
    },
    capabilities,
    playerSummary: [{ key: "companyName", label: "公司名", type: "text" }],
    grants: [],
    opsConfig: {},
    gameplayConfig: null,
    chapters: [],
  };
}

function renderPlayerDetail(
  capabilities: string[],
  options?: { renameFails?: boolean },
) {
  let banned = false;
  let companyName = "夜鹰代驾";

  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";

    if (url === "/api/me") {
      return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
    }
    if (url === "/api/games") {
      return new Response(JSON.stringify([{ id: "daijia", name: "超级代驾" }]), {
        status: 200,
      });
    }
    if (url === "/api/games/daijia/manifest") {
      return new Response(JSON.stringify(makeManifest(capabilities)), { status: 200 });
    }
    if (url === "/api/games/daijia/players/7" && method === "GET") {
      return new Response(
        JSON.stringify({
          id: 7,
          summary: { companyName },
          banned,
          createdAt: 1_700_000_000_000,
          district: null,
          charges: 3,
          tokens: 1,
          saveVersion: 11,
          save: {},
          pendingLedger: [],
          recentLedger: [],
        }),
        { status: 200 },
      );
    }
    if (url.startsWith("/api/games/daijia/players/7/nights")) {
      return new Response("[]", { status: 200 });
    }
    if (url.startsWith("/api/games/daijia/players/7/commands")) {
      return new Response("[]", { status: 200 });
    }
    if (url === "/api/games/daijia/players/7/ban" && method === "POST") {
      banned = true;
      return new Response(JSON.stringify({ ok: true, message: "已封禁" }), { status: 200 });
    }
    if (url === "/api/games/daijia/players/7/unban" && method === "POST") {
      banned = false;
      return new Response(JSON.stringify({ ok: true, message: "已解封" }), { status: 200 });
    }
    if (url === "/api/games/daijia/players/7/rename" && method === "POST") {
      if (options?.renameFails) {
        return new Response(
          JSON.stringify({ code: "FORBIDDEN_NAME", message: "公司名含违禁词" }),
          { status: 400 },
        );
      }
      const body = JSON.parse(String(init?.body ?? "{}")) as { name: string };
      companyName = body.name;
      return new Response(JSON.stringify({ ok: true, message: "已改名" }), { status: 200 });
    }
    return new Response("{}", { status: 404 });
  });

  vi.stubGlobal("fetch", fetchMock);
  const qc = createAppQueryClient();
  render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/players/7"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return fetchMock;
}

describe("玩家封号、解封与强制改名", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("未输入或输错玩家编号时提交按钮禁用，输入正确后可完成封号并刷新详情", async () => {
    const user = userEvent.setup();
    renderPlayerDetail(["player.search", "player.ban", "player.rename"]);

    const slot = await screen.findByTestId("player-actions-slot");
    const banBtn = await within(slot).findByRole("button", { name: /封\s*号/ });
    await user.click(banBtn);

    const dialog = await screen.findByRole("dialog");
    const submitBtn = within(dialog).getByTestId("player-action-submit");
    expect(submitBtn).toBeDisabled();

    await user.type(within(dialog).getByPlaceholderText("请输入操作原因"), "作弊刷单");
    expect(submitBtn).toBeDisabled();

    const confirmInput = within(dialog).getByPlaceholderText("请输入玩家编号 7");
    await user.type(confirmInput, "8");
    expect(submitBtn).toBeDisabled();

    await user.clear(confirmInput);
    await user.type(confirmInput, "7");
    expect(submitBtn).toBeEnabled();

    await user.click(submitBtn);
    expect(await screen.findByText("已封禁")).toBeInTheDocument();

    // 封号后解封按钮启用
    const unbanBtn = within(slot).getByRole("button", { name: /解\s*封/ });
    expect(unbanBtn).toBeEnabled();
    await user.click(unbanBtn);
    const unbanDialog = await screen.findByRole("dialog");
    await user.type(within(unbanDialog).getByPlaceholderText("请输入操作原因"), "申诉通过");
    await user.type(within(unbanDialog).getByPlaceholderText("请输入玩家编号 7"), "7");
    await user.click(within(unbanDialog).getByTestId("player-action-submit"));

    expect(await screen.findByText("正常")).toBeInTheDocument();
  });

  it("GM 返回错误时在弹窗内展示失败原因", async () => {
    const user = userEvent.setup();
    renderPlayerDetail(["player.search", "player.ban", "player.rename"], {
      renameFails: true,
    });

    const slot = await screen.findByTestId("player-actions-slot");
    const renameBtn = await within(slot).findByRole("button", { name: "强制改名" });
    await user.click(renameBtn);

    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByPlaceholderText("请输入合规新名称"), "违规名字");
    await user.type(within(dialog).getByPlaceholderText("请输入操作原因"), "名称合规");
    await user.type(within(dialog).getByPlaceholderText("请输入玩家编号 7"), "7");
    await user.click(within(dialog).getByTestId("player-action-submit"));

    expect(await within(dialog).findByText("公司名含违禁词")).toBeInTheDocument();
  });

  it("清单未声明 player.ban 时不显示封号与解封按钮", async () => {
    renderPlayerDetail(["player.search", "player.rename"]);

    const slot = await screen.findByTestId("player-actions-slot");
    expect(await within(slot).findByRole("button", { name: "强制改名" })).toBeInTheDocument();
    expect(within(slot).queryByRole("button", { name: /封\s*号/ })).not.toBeInTheDocument();
    expect(within(slot).queryByRole("button", { name: /解\s*封/ })).not.toBeInTheDocument();
  });
});

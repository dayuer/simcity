import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { Manifest } from "../gen/Manifest";
import type { SummaryField } from "../gen/SummaryField";

function makeManifest(playerSummary: SummaryField[], capabilities?: string[]): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 3,
      configHash: "hash1",
    },
    capabilities: capabilities ?? ["player.search", "moderation.names"],
    playerSummary,
    grants: [],
    opsConfig: {},
    gameplayConfig: null,
    chapters: [],
  };
}

function installFetchMock(manifest: Manifest, summaryValues: Record<string, unknown>) {
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url === "/api/me") {
      return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
    }
    if (url === "/api/games") {
      return new Response(JSON.stringify([{ id: "daijia", name: "超级代驾" }]), {
        status: 200,
      });
    }
    if (url === "/api/games/daijia/manifest") {
      return new Response(JSON.stringify(manifest), { status: 200 });
    }
    if (url.startsWith("/api/games/daijia/players?q=")) {
      return new Response(
        JSON.stringify([
          {
            id: 7,
            companyName: "夜鹰代驾",
            banned: false,
            createdAt: 1_700_000_000_000,
          },
        ]),
        { status: 200 },
      );
    }
    if (url === "/api/games/daijia/players/7") {
      return new Response(
        JSON.stringify({
          id: 7,
          summary: summaryValues,
          banned: false,
          createdAt: 1_700_000_000_000,
          district: "江汉区",
          charges: 5,
          tokens: 2,
          saveVersion: 11,
          save: {
            profile: { level: 3, active: true },
            inventory: ["itemA"],
          },
          pendingLedger: [
            {
              id: 101,
              amount: 500,
              kind: "gm_grant",
              nightId: null,
              dedupKey: "k-pending",
              createdAt: 1_700_000_010_000,
              appliedAt: null,
              voidedByRestore: false,
            },
          ],
          recentLedger: [
            {
              id: 102,
              amount: 800,
              kind: "night_settle",
              nightId: 99,
              dedupKey: null,
              createdAt: 1_700_000_020_000,
              appliedAt: 1_700_000_021_000,
              voidedByRestore: false,
            },
          ],
        }),
        { status: 200 },
      );
    }
    if (url.startsWith("/api/games/daijia/players/7/nights")) {
      return new Response(
        JSON.stringify([
          {
            id: 99,
            status: "finished",
            startedAt: 1_700_000_001_000,
            settledAt: 1_700_000_002_000,
            simVersion: 3,
            configHash: "cfg-1",
            hashMatch: false,
            net: -200,
          },
          {
            id: 98,
            status: "finished",
            startedAt: 1_700_000_000_000,
            settledAt: 1_700_000_000_500,
            simVersion: 3,
            configHash: "cfg-1",
            hashMatch: true,
            net: 400,
          },
        ]),
        { status: 200 },
      );
    }
    if (url === "/api/games/daijia/nights/99") {
      return new Response(
        JSON.stringify({
          id: 99,
          playerId: 7,
          status: "finished",
          simVersion: 3,
          configHash: "cfg-1",
          seed: 424242,
          startSnapshot: { cash: 1000 },
          inputLog: [{ tick: 1 }],
          clientCheckpoints: ["c1"],
          serverCheckpoints: ["s1"],
          checkpointTicks: [10],
          clientHash: "client-hash-99",
          serverHash: "server-hash-99",
          hashMatch: false,
          result: { net: -200 },
          startedAt: 1_700_000_001_000,
          settledAt: 1_700_000_002_000,
        }),
        { status: 200 },
      );
    }
    if (url.startsWith("/api/games/daijia/players/7/commands")) {
      return new Response(
        JSON.stringify([
          {
            cmdId: "cmd-alpha",
            cmd: { type: "hire", count: 1 },
            baseVersion: 10,
            response: { ok: true },
            createdAt: 1_700_000_030_000,
          },
        ]),
        { status: 200 },
      );
    }
    return new Response("{}", { status: 404 });
  });

  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function renderAt(path: string) {
  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={[path]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

describe("玩家搜索与玩家详情页", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("支持搜索玩家并在表格中展示结果", async () => {
    const user = userEvent.setup();
    const fetchMock = installFetchMock(makeManifest([]), {});
    renderAt("/players");

    const input = await screen.findByPlaceholderText("输入玩家编号 / 公司名 / openid");
    await user.type(input, "夜鹰");
    await user.click(screen.getByRole("button", { name: /搜\s*索/ }));

    expect(await screen.findByText("夜鹰代驾")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "查看详情" })).toHaveAttribute(
      "href",
      "/players/7",
    );
    expect(fetchMock).toHaveBeenCalledWith(
      expect.stringContaining("/api/games/daijia/players?q="),
      expect.anything(),
    );
  });

  it("详情页顶部卡片随清单 playerSummary 动态变化", async () => {
    const manifestA = makeManifest([
      { key: "cash", label: "现金余额", type: "money" },
      { key: "drivers", label: "司机数", type: "int" },
      { key: "tier", label: "评级", type: "text" },
    ]);
    installFetchMock(manifestA, {
      cash: 123456,
      drivers: 1200,
      tier: "A+",
    });

    const { unmount } = renderAt("/players/7");
    const cashCard = await screen.findByTestId("summary-card-cash");
    expect(within(cashCard).getByText("现金余额")).toBeInTheDocument();
    expect(cashCard.textContent).toContain("¥123,456");

    const driversCard = screen.getByTestId("summary-card-drivers");
    expect(within(driversCard).getByText("司机数")).toBeInTheDocument();
    expect(driversCard.textContent).toContain("1200");
    expect(driversCard.textContent).not.toContain("1,200");

    const tierCard = screen.getByTestId("summary-card-tier");
    expect(within(tierCard).getByText("评级")).toBeInTheDocument();
    expect(tierCard.textContent).toContain("A+");
    unmount();

    // 切换成另一份完全不同字段与类型的清单
    const manifestB = makeManifest([
      { key: "gold", label: "储备金币", type: "money" },
      { key: "guild", label: "所属公会", type: "text" },
    ]);
    installFetchMock(manifestB, {
      gold: -9800,
      guild: "星辰联盟",
    });

    renderAt("/players/7");
    const goldCard = await screen.findByTestId("summary-card-gold");
    expect(within(goldCard).getByText("储备金币")).toBeInTheDocument();
    expect(goldCard.textContent).toContain("-¥9,800");
    const guildCard = screen.getByTestId("summary-card-guild");
    expect(within(guildCard).getByText("所属公会")).toBeInTheDocument();
    expect(guildCard.textContent).toContain("星辰联盟");
    expect(screen.queryByTestId("summary-card-cash")).not.toBeInTheDocument();
  });

  it("夜晚列表对 hashMatch=false 标红并可点击查看整晚 JSON，同时展示存档、流水与命令", async () => {
    const user = userEvent.setup();
    installFetchMock(
      makeManifest(
        [{ key: "cash", label: "现金", type: "money" }],
        ["player.search", "moderation.names", "player.restoreSnapshot"],
      ),
      { cash: 5000 },
    );

    renderAt("/players/7");

    // 顶部保留改名记录入口和空操作按钮插槽
    expect(await screen.findByRole("button", { name: "改名记录" })).toBeInTheDocument();
    expect(screen.getByTestId("player-actions-slot")).toBeInTheDocument();

    // 存档 JSON 树可见
    expect(screen.getByText("profile")).toBeInTheDocument();

    // 流水标签页
    await user.click(screen.getByRole("tab", { name: "流水" }));
    expect(await screen.findByText("k-pending")).toBeInTheDocument();
    expect(screen.getByText("night_settle")).toBeInTheDocument();

    // 夜晚标签页：hashMatch=false 的行标红
    await user.click(screen.getByRole("tab", { name: "夜晚" }));
    expect(await screen.findByText("不一致")).toBeInTheDocument();
    const mismatchRow = document.querySelector("tr.night-row-mismatch") as HTMLElement | null;
    expect(mismatchRow).not.toBeNull();
    expect(mismatchRow?.getAttribute("data-hash-mismatch")).toBe("true");
    expect(mismatchRow?.style.backgroundColor).toBe("rgb(255, 241, 240)");

    // 夜晚行操作列同时挂载查看整晚、复现与回档入口
    expect(within(mismatchRow!).getByRole("button", { name: /复\s*现/ })).toBeInTheDocument();
    expect(
      within(mismatchRow!).getByRole("button", { name: "回档到这一晚开始" }),
    ).toBeInTheDocument();

    // 点击查看整晚 JSON
    const detailBtns = within(mismatchRow!).getByRole("button", { name: "查看整晚" });
    await user.click(detailBtns);
    const drawer = await screen.findByRole("dialog");
    expect(await within(drawer).findByText(/client-hash-99/)).toBeInTheDocument();
    expect(within(drawer).getByText(/424242/)).toBeInTheDocument();

    // 白天命令标签页
    await user.click(screen.getByRole("tab", { name: "白天命令" }));
    expect(await screen.findByText("cmd-alpha")).toBeInTheDocument();
  });
});

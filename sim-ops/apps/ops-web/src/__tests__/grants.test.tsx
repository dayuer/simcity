import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { GrantKind } from "../gen/GrantKind";
import type { Manifest } from "../gen/Manifest";

function makeManifest(grants: GrantKind[], capabilities?: string[]): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 3,
      configHash: "hash1",
    },
    capabilities: capabilities ?? ["player.search", "player.grant"],
    playerSummary: [],
    grants,
    opsConfig: {},
    gameplayConfig: null,
    chapters: [],
  };
}

function installGrantFetchMock(manifest: Manifest) {
  const seenKeys = new Set<string>();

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
      return new Response(JSON.stringify(manifest), { status: 200 });
    }
    if (url === "/api/grant-caps") {
      return new Response(JSON.stringify({ cash: 50000, charges: 8, tokens: 5 }), {
        status: 200,
      });
    }
    if (url === "/api/games/daijia/players/42") {
      return new Response(
        JSON.stringify({
          id: 42,
          summary: {},
          banned: false,
          createdAt: 1_700_000_000_000,
          district: null,
          charges: 1,
          tokens: 1,
          saveVersion: 1,
          save: {},
          pendingLedger: [],
          recentLedger: [],
        }),
        { status: 200 },
      );
    }
    if (url.startsWith("/api/games/daijia/players/42/")) {
      return new Response("[]", { status: 200 });
    }
    if (url === "/api/games/daijia/grants" && method === "POST") {
      const body = JSON.parse(String(init?.body ?? "{}")) as {
        key: string;
        items: Array<{ playerId: number }>;
      };
      const outcomes = body.items.map((item) => {
        const dedup = `${body.key}:${item.playerId}`;
        const already = seenKeys.has(dedup);
        seenKeys.add(dedup);
        return {
          playerId: item.playerId,
          status: already ? "alreadyGranted" : "granted",
          reason: already ? "重复单号" : null,
        };
      });
      return new Response(JSON.stringify(outcomes), { status: 200 });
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

describe("批量补偿页与详情补偿入口", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("种类下拉选项随清单 grants 动态变化", async () => {
    const user = userEvent.setup();
    installGrantFetchMock(
      makeManifest([
        { kind: "cash", label: "现金", unit: "元" },
        { kind: "charges", label: "电量", unit: "次" },
      ]),
    );
    const { unmount } = renderAt("/grants");

    const selectA = await screen.findByTestId("grant-kind-select");
    await user.click(within(selectA).getByRole("combobox"));
    expect((await screen.findAllByText("现金（元）")).length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText("电量（次）").length).toBeGreaterThanOrEqual(1);
    unmount();

    installGrantFetchMock(
      makeManifest([{ kind: "tokens", label: "代币", unit: "枚" }]),
    );
    renderAt("/grants");

    const selectB = await screen.findByTestId("grant-kind-select");
    await user.click(within(selectB).getByRole("combobox"));
    expect((await screen.findAllByText("代币（枚）")).length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText("现金（元）")).not.toBeInTheDocument();
  });

  it("预览列出每人明细和合计，确认框不输入单号不能提交，同单号二次提交显示已发过", async () => {
    const user = userEvent.setup();
    installGrantFetchMock(
      makeManifest([{ kind: "cash", label: "现金", unit: "元" }]),
    );
    renderAt("/grants");

    const idsInput = await screen.findByPlaceholderText(
      "每行一个或逗号分隔，例如：7, 8",
    );
    await user.type(idsInput, "7\n8, 7");

    const amountInput = screen.getByPlaceholderText("请输入正整数");
    await user.clear(amountInput);
    await user.type(amountInput, "1500");

    const keyInput = screen.getByPlaceholderText("例如：incident-20261129-停服补偿");
    await user.type(keyInput, "incident-20261129-fix");

    await user.type(screen.getByPlaceholderText("请输入补偿说明"), "停服补偿");

    await user.click(screen.getByRole("button", { name: /预\s*览/ }));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/合计：2 人，共 3000 元/)).toBeInTheDocument();

    const submitBtn = within(dialog).getByTestId("grant-confirm-submit");
    expect(submitBtn).toBeDisabled();

    const confirmInput = within(dialog).getByPlaceholderText(
      "请输入补偿单号 incident-20261129-fix",
    );
    await user.type(confirmInput, "wrong-key");
    expect(submitBtn).toBeDisabled();

    await user.clear(confirmInput);
    await user.type(confirmInput, "incident-20261129-fix");
    expect(submitBtn).toBeEnabled();

    // 第一次提交：全部发放成功
    await user.click(submitBtn);
    const firstGranted = await screen.findAllByText("发放成功");
    expect(firstGranted).toHaveLength(2);

    // 同一单号再提交一次：全部显示「已发过」
    await user.click(screen.getByRole("button", { name: /预\s*览/ }));
    const dialog2 = await screen.findByRole("dialog");
    await user.type(
      within(dialog2).getByPlaceholderText("请输入补偿单号 incident-20261129-fix"),
      "incident-20261129-fix",
    );
    await user.click(within(dialog2).getByTestId("grant-confirm-submit"));

    const alreadyGranted = await screen.findAllByText("已发过");
    expect(alreadyGranted).toHaveLength(2);
  });

  it("URL 携带 playerId 时预填编号，且玩家详情页提供补偿跳转按钮", async () => {
    const user = userEvent.setup();
    installGrantFetchMock(
      makeManifest([{ kind: "cash", label: "现金", unit: "元" }]),
    );
    renderAt("/players/42");

    const slot = await screen.findByTestId("player-actions-slot");
    const grantBtn = await within(slot).findByRole("button", { name: /补\s*偿/ });
    await user.click(grantBtn);

    const textarea = await screen.findByPlaceholderText(
      "每行一个或逗号分隔，例如：7, 8",
    );
    expect(textarea).toHaveValue("42");
  });
});

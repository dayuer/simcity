import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { ChaptersResponse } from "../api/chapters";
import type { Manifest } from "../gen/Manifest";

vi.mock("echarts-for-react", () => ({
  default: ({ option }: { option: unknown }) => (
    <div data-testid="echarts-mock" data-option={JSON.stringify(option)} />
  ),
}));

const MANIFEST: Manifest = {
  protocol: 1,
  game: {
    id: "daijia",
    name: "超级代驾",
    build: "abc123",
    simVersion: 10,
    configHash: "cfg-1",
  },
  capabilities: ["events.read"],
  playerSummary: [],
  grants: [],
  opsConfig: {},
  gameplayConfig: null,
  chapters: [
    { n: 1, title: "江城初夜" },
    { n: 2, title: "霓虹路口" },
  ],
};

function makeChaptersResponse(
  overrides: Partial<ChaptersResponse> = {},
): ChaptersResponse {
  return {
    from: 1_700_000_000_000,
    to: 1_702_592_000_000,
    stuckDays: 3,
    totalRuns: 4,
    totalPlayers: 4,
    chapters: [
      {
        n: 1,
        title: "江城初夜",
        currentPlayers: 1,
        reachedRuns: 4,
        passRate: 0.75,
        avgNightsToPass: 3.0,
        medianNightsToPass: 3.0,
        stuckPlayers: 0,
        bankruptRuns: 0,
      },
      {
        n: 2,
        title: "霓虹路口",
        currentPlayers: 2,
        reachedRuns: 3,
        passRate: 0.3333,
        avgNightsToPass: 3.0,
        medianNightsToPass: 3.0,
        stuckPlayers: 2,
        bankruptRuns: 2,
      },
      {
        n: 4,
        title: "第 4 章",
        currentPlayers: 1,
        reachedRuns: 1,
        passRate: null,
        avgNightsToPass: null,
        medianNightsToPass: null,
        stuckPlayers: 1,
        bankruptRuns: 0,
      },
    ],
    ...overrides,
  };
}

function renderChaptersPage(
  onChaptersRequest: (url: URL) => ChaptersResponse,
) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const raw = String(input);
      if (raw === "/api/me") {
        return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
      }
      if (raw === "/api/games") {
        return new Response(JSON.stringify([{ id: "daijia", name: "超级代驾" }]), {
          status: 200,
        });
      }
      if (raw === "/api/games/daijia/manifest") {
        return new Response(JSON.stringify(MANIFEST), { status: 200 });
      }
      if (raw.startsWith("/api/games/daijia/chapters")) {
        const url = new URL(raw, "http://localhost");
        return new Response(JSON.stringify(onChaptersRequest(url)), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    }),
  );

  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/chapters"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

describe("关卡（章节）监控页", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("展示清单章节名、未配置章节回退、漏斗图、明细表及可展开的口径说明", async () => {
    const user = userEvent.setup();
    renderChaptersPage(() => makeChaptersResponse());

    expect(await screen.findByText("江城初夜")).toBeInTheDocument();
    expect(screen.getByText("霓虹路口")).toBeInTheDocument();
    expect(screen.getByText("第 4 章")).toBeInTheDocument();
    expect(screen.getByText("75.0%")).toBeInTheDocument();
    expect(screen.getByText("33.3%")).toBeInTheDocument();

    const chart = screen.getByTestId("chapters-funnel-chart");
    const chartMock = within(chart).getByTestId("echarts-mock");
    const option = JSON.parse(chartMock.getAttribute("data-option") ?? "{}");
    expect(option.series[0].type).toBe("funnel");
    expect(option.series[0].data.map((d: { name: string }) => d.name)).toEqual([
      "江城初夜",
      "霓虹路口",
      "第 4 章",
    ]);

    expect(screen.queryByText(/一局.*从/)).not.toBeInTheDocument();
    await user.click(screen.getByText("口径说明"));
    expect(await screen.findByText(/run_started/)).toBeInTheDocument();
    expect(screen.getByText(/night_settled.bankrupt = true/)).toBeInTheDocument();
  });

  it("切换时间范围与卡关天数后带新参数重新请求并刷新数字", async () => {
    const user = userEvent.setup();
    const seenUrls: URL[] = [];

    renderChaptersPage((url) => {
      seenUrls.push(url);
      const stuckDays = Number(url.searchParams.get("stuckDays") ?? "3");
      const from = Number(url.searchParams.get("from") ?? "0");
      const to = Number(url.searchParams.get("to") ?? "0");
      const spanDays = Math.round((to - from) / 86_400_000);

      if (stuckDays === 7 && spanDays === 7) {
        return makeChaptersResponse({
          stuckDays: 7,
          totalRuns: 2,
          chapters: [
            {
              n: 1,
              title: "江城初夜",
              currentPlayers: 1,
              reachedRuns: 2,
              passRate: 0.5,
              avgNightsToPass: 2.0,
              medianNightsToPass: 2.0,
              stuckPlayers: 0,
              bankruptRuns: 0,
            },
            {
              n: 2,
              title: "霓虹路口",
              currentPlayers: 2,
              reachedRuns: 1,
              passRate: null,
              avgNightsToPass: null,
              medianNightsToPass: null,
              stuckPlayers: 1,
              bankruptRuns: 1,
            },
          ],
        });
      }

      return makeChaptersResponse({ stuckDays });
    });

    expect(await screen.findByText("江城初夜")).toBeInTheDocument();
    expect(screen.getByText("卡关流失（3 天未活跃）")).toBeInTheDocument();

    // 切换时间范围为最近 7 天
    await user.click(screen.getByText("最近 7 天"));

    // 修改卡关天数为 7
    const stuckInput = screen.getByLabelText("卡关天数");
    fireEvent.change(stuckInput, { target: { value: "7" } });
    fireEvent.blur(stuckInput);

    await waitFor(() => {
      expect(screen.getByText("卡关流失（7 天未活跃）")).toBeInTheDocument();
      expect(screen.getByText("50.0%")).toBeInTheDocument();
    });

    const lastUrl = seenUrls[seenUrls.length - 1];
    expect(lastUrl.searchParams.get("stuckDays")).toBe("7");
    const from = Number(lastUrl.searchParams.get("from"));
    const to = Number(lastUrl.searchParams.get("to"));
    expect(Math.round((to - from) / 86_400_000)).toBe(7);
  });
});

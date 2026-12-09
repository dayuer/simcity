import { render, screen, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { OnlineResponse } from "../api/online";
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
  chapters: [],
};

function renderOnlinePage(onOnlineRequest: () => OnlineResponse) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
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
        return new Response(JSON.stringify(MANIFEST), { status: 200 });
      }
      if (url === "/api/games/daijia/online") {
        return new Response(JSON.stringify(onOnlineRequest()), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    }),
  );

  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/online"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

describe("在线监控页", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("正常展示当前 WebSocket 连接数、连接数口径、7 天按小时折线图与 30 天 DAU 柱状图", async () => {
    renderOnlinePage(() => ({
      now: 42,
      hourly: [
        { at: 1_732_870_800_000, value: 18 },
        { at: 1_732_874_400_000, value: 45 },
      ],
      prometheusUnavailable: false,
      prometheusError: null,
      dau: [
        { date: "2026-11-28", activePlayers: 12 },
        { date: "2026-11-29", activePlayers: 25 },
      ],
    }));

    expect(await screen.findByText("42")).toBeInTheDocument();
    expect(screen.getByText(/当前在线（WebSocket 连接数）/)).toBeInTheDocument();
    expect(screen.getByText(/统计对象为 WebSocket 连接数/)).toBeInTheDocument();

    const hourlyCard = screen.getByTestId("online-hourly-chart");
    const hourlyOpt = JSON.parse(
      within(hourlyCard).getByTestId("echarts-mock").getAttribute("data-option") ?? "{}",
    );
    expect(hourlyOpt.series[0].type).toBe("line");
    expect(hourlyOpt.series[0].data).toEqual([18, 45]);

    const dauCard = screen.getByTestId("online-dau-chart");
    const dauOpt = JSON.parse(
      within(dauCard).getByTestId("echarts-mock").getAttribute("data-option") ?? "{}",
    );
    expect(dauOpt.series[0].type).toBe("bar");
    expect(dauOpt.xAxis.data).toEqual(["2026-11-28", "2026-11-29"]);
    expect(dauOpt.series[0].data).toEqual([12, 25]);
  });

  it("Prometheus 不可达时提示监控不可用，同时照常显示 DAU 柱状图", async () => {
    renderOnlinePage(() => ({
      now: null,
      hourly: null,
      prometheusUnavailable: true,
      prometheusError: "监控不可用：无法从 Prometheus 获取在线连接数",
      dau: [
        { date: "2026-11-28", activePlayers: 9 },
        { date: "2026-11-29", activePlayers: 14 },
      ],
    }));

    expect(await screen.findByText("监控不可用")).toBeInTheDocument();
    expect(screen.getByText("监控不可用：无法从 Prometheus 获取在线连接数")).toBeInTheDocument();
    expect(screen.getByText("监控不可用，暂无最近 7 天在线趋势数据")).toBeInTheDocument();
    expect(screen.queryByTestId("online-hourly-chart")).not.toBeInTheDocument();

    const dauCard = screen.getByTestId("online-dau-chart");
    const dauOpt = JSON.parse(
      within(dauCard).getByTestId("echarts-mock").getAttribute("data-option") ?? "{}",
    );
    expect(dauOpt.series[0].type).toBe("bar");
    expect(dauOpt.series[0].data).toEqual([9, 14]);
  });

  it("每 30 秒自动刷新一次当前连接数", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let count = 0;

    renderOnlinePage(() => {
      count += 1;
      return {
        now: count === 1 ? 42 : 56,
        hourly: [{ at: 1_732_874_400_000, value: count === 1 ? 42 : 56 }],
        prometheusUnavailable: false,
        prometheusError: null,
        dau: [{ date: "2026-11-29", activePlayers: 20 }],
      };
    });

    expect(await screen.findByText("42")).toBeInTheDocument();
    expect(count).toBe(1);

    await vi.advanceTimersByTimeAsync(30_100);
    expect(await screen.findByText("56")).toBeInTheDocument();
    expect(count).toBeGreaterThanOrEqual(2);
  });
});

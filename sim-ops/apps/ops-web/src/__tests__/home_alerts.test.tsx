import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { AlertsResponse } from "../api/alerts";

function renderHomeWithAlerts(alertsPayload: AlertsResponse) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === "/api/me") {
        return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
      }
      if (url === "/api/games") {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (url === "/api/alerts") {
        return new Response(JSON.stringify(alertsPayload), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    }),
  );

  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

describe("首页告警与 7 天历史", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    document.title = "运营中台";
  });

  it("按严重程度排序展示（critical 红色在前、warning 橙色在后），显示摘要/时间/当前值，并可展开 7 天历史", async () => {
    const user = userEvent.setup();
    const now = Date.now();
    const startedCritical = now - 5 * 60 * 1000;
    const startedWarning = now - 2 * 60 * 1000;
    const histStart = now - 3600 * 1000;
    const histEnd = now - 3300 * 1000;

    renderHomeWithAlerts({
      monitorDown: false,
      active: [
        {
          id: 10,
          fingerprint: "fp-warn",
          alertname: "DiskLow",
          severity: "warning",
          summary: "主机根分区剩余空间不足 15%",
          labels: { severity: "warning" },
          value: "0.12",
          startedAt: startedWarning,
          resolvedAt: null,
        },
        {
          id: 11,
          fingerprint: "fp-crit",
          alertname: "GameDown",
          severity: "critical",
          summary: "游戏服务 sim-server 不可达",
          labels: { severity: "critical" },
          value: "0",
          startedAt: startedCritical,
          resolvedAt: null,
        },
      ],
      history: [
        {
          id: 9,
          fingerprint: "fp-hist",
          alertname: "SettleFailures",
          severity: "warning",
          summary: "近 10 分钟出现夜晚结算失败",
          labels: { severity: "warning" },
          value: "2",
          startedAt: histStart,
          resolvedAt: histEnd,
        },
      ],
    });

    const items = await screen.findAllByTestId("active-alert-item");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveAttribute("data-severity", "critical");
    expect(items[1]).toHaveAttribute("data-severity", "warning");

    expect(within(items[0]).getByText("游戏服务 sim-server 不可达")).toBeInTheDocument();
    expect(within(items[0]).getByText(/当前值：0/)).toBeInTheDocument();
    expect(within(items[0]).getByText(/5 分钟前/)).toBeInTheDocument();

    expect(within(items[1]).getByText("主机根分区剩余空间不足 15%")).toBeInTheDocument();
    expect(within(items[1]).getByText(/当前值：0\.12/)).toBeInTheDocument();

    expect(document.title).toBe("(!) 运营中台");

    // 7 天历史默认收起
    expect(screen.queryByText("近 10 分钟出现夜晚结算失败")).not.toBeInTheDocument();

    await user.click(screen.getByText(/最近 7 天告警历史（1 条）/));
    expect(await screen.findByText("近 10 分钟出现夜晚结算失败")).toBeInTheDocument();
    expect(screen.getByText("5 分钟")).toBeInTheDocument();
  });

  it("仅有 warning 且 monitorDown=false 时标题不加 (!) 前缀", async () => {
    renderHomeWithAlerts({
      monitorDown: false,
      active: [
        {
          id: 1,
          fingerprint: "fp-w",
          alertname: "DiskLow",
          severity: "warning",
          summary: "磁盘空间低于 15%",
          labels: { severity: "warning" },
          value: "0.14",
          startedAt: Date.now() - 60_000,
          resolvedAt: null,
        },
      ],
      history: [],
    });

    expect(await screen.findByText("磁盘空间低于 15%")).toBeInTheDocument();
    expect(document.title).toBe("运营中台");
  });

  it("monitorDown=true 时以 critical 显示监控本身不可用并加 (!) 标题前缀", async () => {
    renderHomeWithAlerts({
      monitorDown: true,
      active: [],
      history: [],
    });

    const item = await screen.findByTestId("active-alert-item");
    expect(item).toHaveAttribute("data-severity", "critical");
    expect(within(item).getByText(/监控本身不可用/)).toBeInTheDocument();
    expect(document.title).toBe("(!) 运营中台");
  });
});

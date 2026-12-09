import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { InvestigationConclusion, InvestigationItem } from "../api/replay";
import { ReplayNightButton } from "../pages/players/nights";

function renderApp(initialEntries: string[]) {
  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={initialEntries}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

function makeCommonResponses(url: string): Response | null {
  if (url === "/api/me") {
    return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
  }
  if (url === "/api/games") {
    return new Response(JSON.stringify([{ id: "daijia", name: "超级代驾" }]), { status: 200 });
  }
  if (url === "/api/games/daijia/manifest") {
    return new Response(
      JSON.stringify({
        protocol: 1,
        game: { id: "daijia", name: "超级代驾", build: "b1", simVersion: 58, configHash: "c1" },
        capabilities: ["night.read"],
        playerSummary: [],
        grants: [],
        opsConfig: {},
        gameplayConfig: null,
        chapters: [],
      }),
      { status: 200 },
    );
  }
  return null;
}

describe("排查队列、单晚时间线与批量对比", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("排查队列展示分歧位置与无法精确回放，并支持修改结论", async () => {
    const user = userEvent.setup();
    let patchBody: Record<string, unknown> | null = null;
    let items: InvestigationItem[] = [
      {
        id: 1,
        game: "daijia",
        nightId: 101,
        playerId: 7,
        simVersion: 58,
        jobId: 11,
        jobStatus: "done",
        jobError: null,
        configInferred: true,
        buildSha: "sha58",
        configHash: "cfg58",
        divergence: { firstMismatchIndex: 2, tickRange: [120, 180] },
        conclusion: "open",
        link: null,
        note: null,
        auditId: null,
        createdAt: 1700000000000,
      },
      {
        id: 2,
        game: "daijia",
        nightId: 102,
        playerId: 8,
        simVersion: 12,
        jobId: null,
        jobStatus: null,
        jobError: null,
        configInferred: false,
        buildSha: null,
        configHash: null,
        divergence: { unreplayable: true, reason: "无法精确回放：缺少版本 12 的归档" },
        conclusion: "open",
        link: null,
        note: "无法精确回放：缺少版本 12 的归档",
        auditId: null,
        createdAt: 1700000001000,
      },
    ];

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const common = makeCommonResponses(url);
        if (common) return common;
        if (url === "/api/games/daijia/investigations/1" && init?.method === "PATCH") {
          patchBody = JSON.parse(String(init.body));
          items = items.map((it) =>
            it.id === 1
              ? {
                  ...it,
                  conclusion: patchBody!.conclusion as InvestigationConclusion,
                  link: (patchBody!.link as string | null) ?? null,
                  note: (patchBody!.note as string | null) ?? null,
                  auditId: 500,
                }
              : it,
          );
          return new Response(JSON.stringify(items[0]), { status: 200 });
        }
        if (url.startsWith("/api/games/daijia/investigations")) {
          return new Response(JSON.stringify(items), { status: 200 });
        }
        return new Response("{}", { status: 404 });
      }),
    );

    renderApp(["/nights"]);

    expect(await screen.findByText("检查点 #2（tick 120~180）")).toBeInTheDocument();
    expect(screen.getByText("无法精确回放")).toBeInTheDocument();
    expect(screen.getByText("配置是推断的")).toBeInTheDocument();

    const editBtns = screen.getAllByRole("button", { name: "改结论" });
    await user.click(editBtns[0]);

    // 选择代码 bug 并填写链接和备注
    const select = await screen.findByRole("combobox", { name: "处理结论" });
    await user.click(select);
    await user.click(await screen.findByText("代码 bug"));

    await user.type(screen.getByPlaceholderText("https://github.com/..."), "https://github.com/org/repo/issues/9");
    await user.type(screen.getByPlaceholderText("记录根因分析或补偿单号"), "已定位浮点误差");
    await user.click(screen.getByRole("button", { name: /保\s*存/ }));

    await waitFor(() => {
      expect(patchBody).toEqual({
        conclusion: "code_bug",
        link: "https://github.com/org/repo/issues/9",
        note: "已定位浮点误差",
      });
    });
    expect(await screen.findByText("https://github.com/org/repo/issues/9")).toBeInTheDocument();
  });

  it("单晚时间线页可拖动到任意 tick 查看输入与快照", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input);
        const common = makeCommonResponses(url);
        if (common) return common;
        if (url === "/api/replays/11") {
          return new Response(
            JSON.stringify({
              id: 11,
              game: "daijia",
              kind: "locate",
              status: "done",
              summary: { firstMismatchIndex: 1, tickRange: [60, 62] },
              error: null,
              resultPath: "/data/replays/11.jsonl",
              configInferred: false,
              nightId: 101,
              createdAt: 1700000000000,
              startedAt: 1700000001000,
              finishedAt: 1700000002000,
            }),
            { status: 200 },
          );
        }
        if (url.startsWith("/api/replays/11/lines")) {
          return new Response(
            JSON.stringify({
              total: 3,
              from: 0,
              limit: 500,
              lines: [
                { tick: 60, inputs: [], summary: { cash: 100 }, snapshot: { cash: 100, step: "a" } },
                {
                  tick: 61,
                  inputs: [{ type: "rest", tick: 61, driver: 2 }],
                  summary: { cash: 250 },
                  snapshot: { cash: 250, step: "b" },
                },
                { tick: 62, inputs: [], summary: { cash: 300 }, snapshot: { cash: 300, step: "c" } },
              ],
            }),
            { status: 200 },
          );
        }
        return new Response("{}", { status: 404 });
      }),
    );

    renderApp(["/nights/replays/11"]);

    expect(await screen.findByText("Tick 60 输入")).toBeInTheDocument();
    expect(screen.getByTestId("tick-snapshot-json")).toHaveTextContent('"cash": 100');

    // 通过 tick 数字输入框切到 tick 61，验证左右输入与快照同步更新
    const tickInput = screen.getByRole("spinbutton", { name: "当前 tick" });
    fireEvent.change(tickInput, { target: { value: "61" } });

    await waitFor(() => {
      expect(screen.getByText("Tick 61 输入")).toBeInTheDocument();
    });
    expect(screen.getByTestId("tick-inputs-json")).toHaveTextContent('"driver": 2');
    expect(screen.getByTestId("tick-snapshot-json")).toHaveTextContent('"cash": 250');

    // 再切到 tick 62
    fireEvent.change(tickInput, { target: { value: "62" } });
    await waitFor(() => {
      expect(screen.getByText("Tick 62 输入")).toBeInTheDocument();
    });
    expect(screen.getByTestId("tick-snapshot-json")).toHaveTextContent('"step": "c"');
  });

  it("批量对比页能提交 A/B 对比并展示净收入分布和哈希不同晚数", async () => {
    const user = userEvent.setup();
    let createdPayload: Record<string, unknown> | null = null;

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const common = makeCommonResponses(url);
        if (common) return common;
        if (url === "/api/games/daijia/artifacts") {
          return new Response(
            JSON.stringify([
              {
                game: "daijia",
                buildSha: "sha-v58-aaaaaa",
                simVersion: 58,
                configHash: "cfg-a",
                dir: "/data/artifacts/daijia/sha-v58-aaaaaa",
                hasInstallConfig: true,
                hasStateHashNow: true,
                createdAt: 1,
              },
              {
                game: "daijia",
                buildSha: "sha-v59-bbbbbb",
                simVersion: 59,
                configHash: "cfg-b",
                dir: "/data/artifacts/daijia/sha-v59-bbbbbb",
                hasInstallConfig: true,
                hasStateHashNow: true,
                createdAt: 2,
              },
            ]),
            { status: 200 },
          );
        }
        if (url === "/api/games/daijia/configs") {
          return new Response(
            JSON.stringify([
              { game: "daijia", configHash: "cfg-a", path: "/data/artifacts/daijia/configs/cfg-a.jsonc" },
              { game: "daijia", configHash: "cfg-b", path: "/data/artifacts/daijia/configs/cfg-b.jsonc" },
            ]),
            { status: 200 },
          );
        }
        if (url === "/api/games/daijia/replays" && init?.method === "POST") {
          createdPayload = JSON.parse(String(init.body));
          return new Response(
            JSON.stringify({
              id: 77,
              game: "daijia",
              kind: "compare",
              status: "done",
              summary: {
                count: 2,
                failedCount: 0,
                hashDiffers: 1,
                netA: { p10: 110, p50: 200, p90: 290 },
                netB: { p10: 150, p50: 250, p90: 350 },
                bankruptA: 0,
                bankruptB: 1,
              },
              error: null,
              resultPath: "/data/replays/77.jsonl",
              configInferred: false,
              nightId: null,
              createdAt: 1,
              startedAt: 2,
              finishedAt: 3,
            }),
            { status: 201 },
          );
        }
        if (url === "/api/replays/77") {
          return new Response(
            JSON.stringify({
              id: 77,
              game: "daijia",
              kind: "compare",
              status: "done",
              summary: {
                count: 2,
                failedCount: 0,
                hashDiffers: 1,
                netA: { p10: 110, p50: 200, p90: 290 },
                netB: { p10: 150, p50: 250, p90: 350 },
                bankruptA: 0,
                bankruptB: 1,
              },
              error: null,
              resultPath: "/data/replays/77.jsonl",
              configInferred: false,
              nightId: null,
              createdAt: 1,
              startedAt: 2,
              finishedAt: 3,
            }),
            { status: 200 },
          );
        }
        if (url.startsWith("/api/replays/77/lines")) {
          return new Response(
            JSON.stringify({
              total: 2,
              from: 0,
              limit: 500,
              lines: [
                {
                  nightId: 101,
                  playerId: 7,
                  netA: 200,
                  netB: 250,
                  netDiff: 50,
                  hashDiff: true,
                  bankruptA: false,
                  bankruptB: false,
                },
                {
                  nightId: 102,
                  playerId: 8,
                  netA: 100,
                  netB: 100,
                  netDiff: 0,
                  hashDiff: false,
                  bankruptA: false,
                  bankruptB: true,
                },
              ],
            }),
            { status: 200 },
          );
        }
        return new Response("{}", { status: 404 });
      }),
    );

    renderApp(["/nights/compare"]);

    const textarea = await screen.findByLabelText("夜晚编号列表");
    await user.type(textarea, "101, 102");

    const buildA = screen.getByRole("combobox", { name: "A 组构建版本" });
    await user.click(buildA);
    await user.click(await screen.findByText(/v58 · sha-v58-aa/));

    const buildB = screen.getByRole("combobox", { name: "B 组构建版本" });
    await user.click(buildB);
    const buildBOpts = await screen.findAllByText(/v59 · sha-v59-bb/);
    await user.click(buildBOpts[buildBOpts.length - 1]);

    await user.click(screen.getByRole("button", { name: "开始批量对比" }));

    await waitFor(() => {
      expect(createdPayload).toEqual({
        kind: "compare",
        nightIds: [101, 102],
        a: { buildSha: "sha-v58-aaaaaa" },
        b: { buildSha: "sha-v59-bbbbbb" },
      });
    });

    expect(await screen.findByTestId("compare-net-a")).toHaveTextContent(
      "p10=110 / p50=200 / p90=290",
    );
    expect(screen.getByTestId("compare-net-b")).toHaveTextContent(
      "p10=150 / p50=250 / p90=350",
    );
    expect(screen.getByText("哈希不同的晚数")).toBeInTheDocument();
  });

  it("玩家夜晚列表复现按钮能发起 single 任务并跳转时间线页", async () => {
    const user = userEvent.setup();
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        if (String(input) === "/api/games/daijia/replays" && init?.method === "POST") {
          return new Response(
            JSON.stringify({
              id: 88,
              game: "daijia",
              kind: "single",
              status: "queued",
              summary: null,
              error: null,
              resultPath: null,
              configInferred: false,
              nightId: 303,
              createdAt: 1,
              startedAt: null,
              finishedAt: null,
            }),
            { status: 201 },
          );
        }
        return new Response("{}", { status: 404 });
      }),
    );

    const qc = createAppQueryClient();
    render(
      <ConfigProvider locale={zhCN}>
        <QueryClientProvider client={qc}>
          <MemoryRouter initialEntries={["/players/7"]}>
            <Routes>
              <Route path="/players/:id" element={<ReplayNightButton gameId="daijia" nightId={303} />} />
              <Route path="/nights/replays/:jobId" element={<div>时间线目标页</div>} />
            </Routes>
          </MemoryRouter>
        </QueryClientProvider>
      </ConfigProvider>,
    );

    await user.click(screen.getByRole("button", { name: /复\s*现/ }));
    expect(await screen.findByText("时间线目标页")).toBeInTheDocument();
  });
});

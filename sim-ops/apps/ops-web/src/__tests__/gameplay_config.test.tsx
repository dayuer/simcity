/// <reference types="vite/client" />
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { Manifest } from "../gen/Manifest";
import { applyJsoncChanges, parseJsonc } from "../pages/gameplay-config/jsoncPatch";
import realGameplayJsonc from "./fixtures/gameplay.jsonc?raw";

const SMALL_JSONC = `// 顶部说明注释
{
  "economy": {
    // 招一个司机的价格
    "hire_cost": 600,
    // 保留小数点格式
    "cash_runway_warn_nights": 7.0
  }
}
`;

const SMALL_SCHEMA = {
  type: "object",
  properties: {
    economy: {
      type: "object",
      title: "经济参数",
      properties: {
        hire_cost: {
          type: "integer",
          title: "招聘费用",
        },
        cash_runway_warn_nights: {
          type: "number",
          title: "预警天数",
        },
      },
    },
  },
};

function makeManifest(): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 10,
      configHash: "cfg-1",
    },
    capabilities: ["gameplayConfig.validate"],
    playerSummary: [],
    grants: [],
    opsConfig: {},
    gameplayConfig: {
      repo: "dayuer/sim-daijia",
      path: "config/gameplay.jsonc",
      schema: SMALL_SCHEMA,
    },
    chapters: [],
  };
}

function renderGameplayConfigPage(options?: { validateOk?: boolean }) {
  const proposals: Array<{
    id: number;
    game: string;
    baseSha: string;
    branch: string;
    prUrl: string;
    impactJobId: number | null;
    auditId: number | null;
    createdAt: number;
  }> = [];

  const capturedProposalBodies: Array<Record<string, unknown>> = [];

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
    if (url === "/api/games/daijia/gameplay-config" && method === "GET") {
      return new Response(
        JSON.stringify({
          repo: "dayuer/sim-daijia",
          path: "config/gameplay.jsonc",
          baseSha: "base-sha-111",
          fileSha: "file-sha-222",
          text: SMALL_JSONC,
          schema: SMALL_SCHEMA,
        }),
        { status: 200 },
      );
    }
    if (url === "/api/games/daijia/gameplay-config/proposals" && method === "GET") {
      return new Response(JSON.stringify(proposals), { status: 200 });
    }
    if (url === "/api/games/daijia/gameplay-config/validate" && method === "POST") {
      if (options?.validateOk === false) {
        return new Response(
          JSON.stringify({ ok: false, hash: null, errors: ["hire_cost 必须大于 0"] }),
          { status: 200 },
        );
      }
      return new Response(
        JSON.stringify({ ok: true, hash: "hash-new-888", errors: [] }),
        { status: 200 },
      );
    }
    if (url === "/api/games/daijia/gameplay-config/impact" && method === "POST") {
      return new Response(
        JSON.stringify({
          id: 77,
          game: "daijia",
          kind: "compare",
          status: "queued",
          summary: null,
          error: null,
          resultPath: null,
          configInferred: false,
          nightId: null,
          createdAt: 1_700_000_000_000,
          startedAt: null,
          finishedAt: null,
        }),
        { status: 201 },
      );
    }
    if (url === "/api/replays/77" && method === "GET") {
      return new Response(
        JSON.stringify({
          id: 77,
          game: "daijia",
          kind: "compare",
          status: "done",
          summary: {
            count: 50,
            failedCount: 0,
            hashDiffers: 8,
            netA: { p10: 100, p50: 250, p90: 500 },
            netB: { p10: 120, p50: 290, p90: 540 },
            bankruptA: 2,
            bankruptB: 1,
          },
          error: null,
          resultPath: null,
          configInferred: false,
          nightId: null,
          createdAt: 1_700_000_000_000,
          startedAt: 1_700_000_001_000,
          finishedAt: 1_700_000_002_000,
        }),
        { status: 200 },
      );
    }
    if (url === "/api/games/daijia/gameplay-config/proposals" && method === "POST") {
      const body = JSON.parse(String(init?.body ?? "{}")) as Record<string, unknown>;
      capturedProposalBodies.push(body);
      const item = {
        id: 1,
        game: "daijia",
        baseSha: "base-sha-111",
        branch: "ops/config-20261129-1",
        prUrl: "https://github.com/dayuer/sim-daijia/pull/42",
        impactJobId: (body.impactJobId as number | null) ?? null,
        auditId: 501,
        createdAt: 1_700_000_010_000,
      };
      proposals.unshift(item);
      return new Response(JSON.stringify(item), { status: 201 });
    }
    return new Response("{}", { status: 404 });
  });

  vi.stubGlobal("fetch", fetchMock);
  const qc = createAppQueryClient();
  render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/gameplay-config"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return { fetchMock, capturedProposalBodies };
}

describe("玩法数值 JSONC 局部修改与 PR 流程", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("真实 config/gameplay.jsonc 改一个数值后 diff 只有那一行且全部注释保留", () => {
    const origText = realGameplayJsonc;
    const origData = parseJsonc(origText);
    const editedData = structuredClone(origData);
    (editedData.economy as Record<string, unknown>).hire_cost = 650;

    const { text: nextText, changes } = applyJsoncChanges(origText, origData, editedData);

    expect(changes).toEqual([
      {
        path: "economy.hire_cost",
        segments: ["economy", "hire_cost"],
        oldValue: 600,
        newValue: 650,
      },
    ]);

    const origLines = origText.split("\n");
    const nextLines = nextText.split("\n");
    expect(nextLines).toHaveLength(origLines.length);

    const changedIndices: number[] = [];
    for (let i = 0; i < origLines.length; i++) {
      if (origLines[i] !== nextLines[i]) {
        changedIndices.push(i);
      }
    }
    expect(changedIndices).toHaveLength(1);
    expect(origLines[changedIndices[0]]).toBe('    "hire_cost": 600,');
    expect(nextLines[changedIndices[0]]).toBe('    "hire_cost": 650,');

    // 原文中的每一行注释与未修改浮点格式都原样保留
    const origCommentLines = origLines.filter((l) => l.includes("//"));
    const nextCommentLines = nextLines.filter((l) => l.includes("//"));
    expect(origCommentLines.length).toBeGreaterThan(20);
    expect(nextCommentLines).toEqual(origCommentLines);
    expect(nextText).toContain('"cash_runway_warn_nights": 7.0');
    expect(nextText).toContain('"ebike_buy_base": 0.10');
  });

  it("validate 不通过时禁止创建 PR", async () => {
    const user = userEvent.setup();
    renderGameplayConfigPage({ validateOk: false });

    const hireInput = await screen.findByLabelText("招聘费用");
    await user.clear(hireInput);
    await user.type(hireInput, "0");

    await user.type(screen.getByLabelText("PR 标题"), "测试非法数值");
    expect(screen.getByTestId("create-pr-btn")).toBeDisabled();

    await user.click(screen.getByTestId("validate-config-btn"));
    expect(await screen.findByText("配置校验未通过")).toBeInTheDocument();
    expect(screen.getByText("hire_cost 必须大于 0")).toBeInTheDocument();
    expect(screen.getByTestId("create-pr-btn")).toBeDisabled();
  });

  it("编辑数值后实时展示 diff，校验通过并跑完影响预估后可创建 PR", async () => {
    const user = userEvent.setup();
    const { capturedProposalBodies } = renderGameplayConfigPage({ validateOk: true });

    const hireInput = await screen.findByLabelText("招聘费用");
    await user.clear(hireInput);
    await user.type(hireInput, "650");

    const diffEl = await screen.findByTestId("gameplay-config-diff");
    expect(diffEl.textContent).toContain('-    "hire_cost": 600,');
    expect(diffEl.textContent).toContain('+    "hire_cost": 650,');

    await user.click(screen.getByTestId("validate-config-btn"));
    expect(await screen.findByText(/校验通过/)).toBeInTheDocument();

    await user.click(screen.getByTestId("run-impact-btn"));
    expect(await screen.findByText(/影响预估任务 #77（done）/)).toBeInTheDocument();
    expect(screen.getByText(/净收入分位数（旧 → 新）：p10 100 → 120/)).toBeInTheDocument();

    await user.type(screen.getByLabelText("PR 标题"), "调整招聘费用至 650");
    const createBtn = screen.getByTestId("create-pr-btn");
    expect(createBtn).toBeEnabled();
    await user.click(createBtn);

    const successAlert = await screen.findByText(/已创建 PR/);
    expect(within(successAlert.closest(".ant-alert")!).getByText("https://github.com/dayuer/sim-daijia/pull/42")).toBeInTheDocument();
    expect(capturedProposalBodies).toHaveLength(1);
    expect(capturedProposalBodies[0].impactJobId).toBe(77);
    expect(capturedProposalBodies[0].changes).toEqual([
      { path: "economy.hire_cost", oldValue: 600, newValue: 650 },
    ]);
    expect(String(capturedProposalBodies[0].text)).toContain("// 招一个司机的价格");
  });
});

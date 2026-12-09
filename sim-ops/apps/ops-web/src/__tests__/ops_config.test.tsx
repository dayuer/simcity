import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { Manifest } from "../gen/Manifest";
import type { OpsConfigEntry } from "../gen/OpsConfigEntry";

function makeManifest(): Manifest {
  return {
    protocol: 1,
    game: {
      id: "daijia",
      name: "超级代驾",
      build: "abc123",
      simVersion: 3,
      configHash: "hash1",
    },
    capabilities: ["opsConfig"],
    playerSummary: [],
    grants: [],
    opsConfig: {
      serviceSwitch: {
        schema: {
          type: "object",
          title: "服务开关",
          properties: {
            on: { type: "boolean", title: "开启开关" },
            until: { type: "string", title: "截止时间" },
            text: { type: "string", title: "提示文案" },
          },
        },
      },
      bannerInfo: {
        schema: {
          type: "object",
          title: "横幅公告",
          properties: {
            id: { type: "string", title: "公告编号" },
            text: { type: "string", title: "公告内容" },
            until: { type: "string", title: "有效期" },
          },
        },
      },
      wordFilter: {
        schema: {
          type: "object",
          title: "敏感词过滤",
          properties: {
            words: {
              type: "array",
              title: "词条列表",
              items: { type: "string", title: "词条" },
            },
          },
        },
      },
    },
    gameplayConfig: null,
    chapters: [],
  };
}

function installOpsConfigFetchMock(options?: { conflictKeys?: string[] }) {
  const store: Record<string, OpsConfigEntry> = {
    serviceSwitch: {
      value: { on: false, until: "", text: "" },
      version: 1,
      updatedAt: 1_700_000_000_000,
    },
    bannerInfo: {
      value: { id: "b1", text: "旧公告", until: "2026-12-01" },
      version: 3,
      updatedAt: 1_700_000_000_000,
    },
    wordFilter: {
      value: { words: ["测试违禁"] },
      version: 2,
      updatedAt: 1_700_000_000_000,
    },
  };
  const putPayloads: Array<{ key: string; body: { value: unknown; expectVersion: number } }> = [];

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
      return new Response(JSON.stringify(makeManifest()), { status: 200 });
    }
    if (url === "/api/confirm-words") {
      return new Response(JSON.stringify({ serviceSwitch: "维护" }), { status: 200 });
    }
    if (url === "/api/games/daijia/ops-config" && method === "GET") {
      return new Response(JSON.stringify(store), { status: 200 });
    }
    if (url.startsWith("/api/games/daijia/ops-config/") && method === "PUT") {
      const key = decodeURIComponent(
        url.replace("/api/games/daijia/ops-config/", ""),
      );
      const body = JSON.parse(String(init?.body ?? "{}")) as {
        value: OpsConfigEntry["value"];
        expectVersion: number;
      };
      putPayloads.push({ key, body });
      if (options?.conflictKeys?.includes(key)) {
        return new Response(
          JSON.stringify({ code: "VERSION_CONFLICT", message: "已被改过，刷新后重试" }),
          { status: 409 },
        );
      }
      const nextVersion = (store[key]?.version ?? 0) + 1;
      store[key] = {
        value: body.value,
        version: nextVersion,
        updatedAt: Date.now(),
      };
      return new Response(JSON.stringify({ version: nextVersion }), { status: 200 });
    }
    return new Response("{}", { status: 404 });
  });

  vi.stubGlobal("fetch", fetchMock);
  return { fetchMock, putPayloads };
}

function renderOpsConfig() {
  const qc = createAppQueryClient();
  return render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/ops-config"]}>
          <AppRoutes />
        </MemoryRouter>
      </QueryClientProvider>
    </ConfigProvider>,
  );
}

describe("运营配置页（Schema 表单、版本号冲突与确认词）", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("按清单中三个键的 JSON Schema 各自渲染可编辑表单", async () => {
    const user = userEvent.setup();
    installOpsConfigFetchMock();
    renderOpsConfig();

    expect(await screen.findByTestId("ops-config-card-serviceSwitch")).toBeInTheDocument();
    expect(screen.getByTestId("ops-config-card-bannerInfo")).toBeInTheDocument();
    expect(screen.getByTestId("ops-config-card-wordFilter")).toBeInTheDocument();

    // 键 1：布尔开关 + 字符串字段
    await user.click(screen.getByTestId("ops-config-edit-serviceSwitch"));
    const dialog1 = await screen.findByRole("dialog");
    expect(within(dialog1).getByText("开启开关")).toBeInTheDocument();
    await user.click(within(dialog1).getByRole("button", { name: /取\s*消/ }));

    // 键 2：公告字段
    await user.click(screen.getByTestId("ops-config-edit-bannerInfo"));
    const dialog2 = await screen.findByRole("dialog");
    expect(within(dialog2).getByText("公告内容")).toBeInTheDocument();
    await user.click(within(dialog2).getByRole("button", { name: /取\s*消/ }));

    // 键 3：字符串数组字段
    await user.click(screen.getByTestId("ops-config-edit-wordFilter"));
    const dialog3 = await screen.findByRole("dialog");
    expect(within(dialog3).getByText("词条列表")).toBeInTheDocument();
    expect(within(dialog3).getByDisplayValue("测试违禁")).toBeInTheDocument();
  });

  it("保存时携带 expectVersion，遇到 409 显示冲突提示", async () => {
    const user = userEvent.setup();
    const { putPayloads } = installOpsConfigFetchMock({
      conflictKeys: ["bannerInfo"],
    });
    renderOpsConfig();

    await user.click(await screen.findByTestId("ops-config-edit-bannerInfo"));
    const dialog = await screen.findByRole("dialog");
    const textInput = within(dialog).getByDisplayValue("旧公告");
    await user.clear(textInput);
    await user.type(textInput, "新公告");

    await user.click(within(dialog).getByTestId("ops-config-preview-btn"));
    await user.click(await within(dialog).findByTestId("ops-config-confirm-save"));

    expect(await within(dialog).findByText("已被改过，刷新后重试")).toBeInTheDocument();
    expect(putPayloads[0]).toMatchObject({
      key: "bannerInfo",
      body: {
        expectVersion: 3,
      },
    });
  });

  it("启用敏感开关时未输入确认词不能提交，输入确认词后成功保存；关闭时无需确认词", async () => {
    const user = userEvent.setup();
    const { putPayloads } = installOpsConfigFetchMock();
    renderOpsConfig();

    // 开启：必须输入「维护」
    await user.click(await screen.findByTestId("ops-config-edit-serviceSwitch"));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByTestId("ops-config-preview-btn"));

    const confirmSave = await within(dialog).findByTestId("ops-config-confirm-save");
    expect(confirmSave).toBeDisabled();

    const confirmInput = within(dialog).getByPlaceholderText("请输入确认词 维护");
    await user.type(confirmInput, "错词");
    expect(confirmSave).toBeDisabled();

    await user.clear(confirmInput);
    await user.type(confirmInput, "维护");
    expect(confirmSave).toBeEnabled();

    await user.click(confirmSave);
    const switchCard = screen.getByTestId("ops-config-card-serviceSwitch");
    expect(await within(switchCard).findByText("版本 v2")).toBeInTheDocument();
    expect(putPayloads[0]).toMatchObject({
      key: "serviceSwitch",
      body: { expectVersion: 1, value: { on: true } },
    });

    // 关闭开关：无需输入确认词即可提交
    await user.click(screen.getByTestId("ops-config-edit-serviceSwitch"));
    const dialogClose = await screen.findByRole("dialog");
    await user.click(within(dialogClose).getByRole("checkbox"));
    await user.click(within(dialogClose).getByTestId("ops-config-preview-btn"));
    expect(within(dialogClose).queryByPlaceholderText("请输入确认词 维护")).not.toBeInTheDocument();

    const saveOff = within(dialogClose).getByTestId("ops-config-confirm-save");
    expect(saveOff).toBeEnabled();
    await user.click(saveOff);
    expect(await within(switchCard).findByText("版本 v3")).toBeInTheDocument();
  });
});

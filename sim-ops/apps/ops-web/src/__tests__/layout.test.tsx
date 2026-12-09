import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";
import type { Manifest } from "../gen/Manifest";

function makeManifest(id: string, name: string, capabilities: string[]): Manifest {
  return {
    protocol: 1,
    game: {
      id,
      name,
      build: "abc123",
      simVersion: 2,
      configHash: "hash1",
    },
    capabilities,
    playerSummary: [],
    grants: [],
    opsConfig: {},
    gameplayConfig: null,
    chapters: [],
  };
}

function renderWithManifest(manifest: Manifest) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === "/api/me") {
        return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
      }
      if (url === "/api/games") {
        return new Response(
          JSON.stringify([{ id: manifest.game.id, name: manifest.game.name }]),
          { status: 200 },
        );
      }
      if (url === `/api/games/${manifest.game.id}/manifest`) {
        return new Response(JSON.stringify(manifest), { status: 200 });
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

describe("能力驱动的侧边栏菜单", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("仅展示清单声明的 player.search 与 night.read 菜单项", async () => {
    renderWithManifest(
      makeManifest("game-a", "测试游戏A", ["player.search", "night.read"]),
    );

    expect(await screen.findByText("玩家")).toBeInTheDocument();
    expect(screen.getByText("排查")).toBeInTheDocument();
    expect(screen.getByText("首页")).toBeInTheDocument();
    expect(screen.getByText("在线")).toBeInTheDocument();
    expect(screen.getByText("审计日志")).toBeInTheDocument();

    expect(screen.queryByText("运营配置")).not.toBeInTheDocument();
    expect(screen.queryByText("审核")).not.toBeInTheDocument();
    expect(screen.queryByText("数值")).not.toBeInTheDocument();
    expect(screen.queryByText("关卡")).not.toBeInTheDocument();
  });

  it("切换不同能力清单后显示运营配置、审核、数值与关卡菜单", async () => {
    renderWithManifest(
      makeManifest("game-b", "测试游戏B", [
        "opsConfig",
        "moderation.names",
        "gameplayConfig.validate",
        "events.read",
      ]),
    );

    expect(await screen.findByText("运营配置")).toBeInTheDocument();
    expect(screen.getByText("审核")).toBeInTheDocument();
    expect(screen.getByText("数值")).toBeInTheDocument();
    expect(screen.getByText("关卡")).toBeInTheDocument();

    expect(screen.queryByText("玩家")).not.toBeInTheDocument();
    expect(screen.queryByText("排查")).not.toBeInTheDocument();
  });
});

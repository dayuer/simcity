import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes, createAppQueryClient } from "../App";

function renderAppAt(initialEntries: string[]) {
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

describe("登录与鉴权路由守卫", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("未登录访问受保护路由会跳转到登录页", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input);
        if (url === "/api/me") {
          return new Response(JSON.stringify({ error: "未登录" }), { status: 401 });
        }
        return new Response("{}", { status: 404 });
      }),
    );

    renderAppAt(["/audit"]);
    expect(await screen.findByText("运营中台登录")).toBeInTheDocument();
  });

  it("输入账号密码与 6 位 TOTP 登录后进入首页，退出后回到登录页", async () => {
    const user = userEvent.setup();
    let authed = false;

    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url === "/api/me") {
        return authed
          ? new Response(JSON.stringify({ username: "admin" }), { status: 200 })
          : new Response(JSON.stringify({ error: "未登录" }), { status: 401 });
      }
      if (url === "/api/login" && init?.method === "POST") {
        const body = JSON.parse(String(init.body));
        expect(body).toEqual({
          username: "admin",
          password: "secret",
          totp: "123456",
        });
        authed = true;
        return new Response(JSON.stringify({ username: "admin" }), { status: 200 });
      }
      if (url === "/api/logout" && init?.method === "POST") {
        authed = false;
        return new Response(JSON.stringify({ ok: true }), { status: 200 });
      }
      if (url === "/api/games") {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    });
    vi.stubGlobal("fetch", fetchMock);

    renderAppAt(["/"]);
    expect(await screen.findByText("运营中台登录")).toBeInTheDocument();

    await user.type(screen.getByPlaceholderText("管理员用户名"), "admin");
    await user.type(screen.getByPlaceholderText("登录密码"), "secret");
    await user.type(screen.getByPlaceholderText("6 位数字"), "123456");
    await user.click(screen.getByRole("button", { name: /登\s*录/ }));

    expect(await screen.findByText("运行概览")).toBeInTheDocument();
    expect(screen.getByText("异常告警")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /退出登录/ }));
    await waitFor(() => {
      expect(screen.getByText("运营中台登录")).toBeInTheDocument();
    });
  });
});

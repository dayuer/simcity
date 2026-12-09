import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import zhCN from "antd/locale/zh_CN";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createAppQueryClient } from "../App";
import { RestoreNightButton } from "../pages/players/restore";

function renderButton(props: {
  capabilities?: string[];
  onRestored?: () => void;
}) {
  const qc = createAppQueryClient();
  const res = render(
    <ConfigProvider locale={zhCN}>
      <QueryClientProvider client={qc}>
        <RestoreNightButton
          gameId="daijia"
          playerId={7}
          nightId={99}
          capabilities={props.capabilities}
          summaryFields={[{ key: "cash", label: "现金", type: "money" }]}
          onRestored={props.onRestored}
        />
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return { qc, ...res };
}

describe("玩家回档预览与确认执行", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("清单不含 player.restoreSnapshot 时按钮不显示", () => {
    renderButton({ capabilities: ["player.search", "night.read"] });
    expect(screen.queryByRole("button", { name: "回档到这一晚开始" })).not.toBeInTheDocument();
  });

  it("展示预览对比、不回滚项目与 GM 补偿提示，并校验必须输入玩家编号才能执行", async () => {
    const user = userEvent.setup();
    let executed = false;
    const onRestored = vi.fn();

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url === "/api/games/daijia/players/7/restore/preview" && init?.method === "POST") {
          return new Response(
            JSON.stringify({
              saveSummaryBefore: { cash: 5000, day: 12 },
              saveSummaryAfter: { cash: 3200, day: 10 },
              voidedNights: 2,
              ledgerAffected: 3,
              gmGrantsAffected: 1,
              notRolledBack: ["地区排行榜分数", "已发送公告"],
            }),
            { status: 200 },
          );
        }
        if (url === "/api/games/daijia/players/7/restore" && init?.method === "POST") {
          executed = true;
          return new Response(
            JSON.stringify({
              applied: true,
              saveVersion: 41,
              saveSummaryBefore: { cash: 5000, day: 12 },
              saveSummaryAfter: { cash: 3200, day: 10 },
              voidedNights: 2,
              ledgerAffected: 3,
              gmGrantsAffected: 1,
              notRolledBack: ["地区排行榜分数", "已发送公告"],
            }),
            { status: 200 },
          );
        }
        return new Response("{}", { status: 404 });
      }),
    );

    const { qc } = renderButton({ capabilities: ["player.restoreSnapshot"], onRestored });
    const invalidateSpy = vi.spyOn(qc, "invalidateQueries");

    await user.click(screen.getByRole("button", { name: "回档到这一晚开始" }));

    expect(await screen.findByText("¥5,000")).toBeInTheDocument();
    expect(screen.getByText("¥3,200")).toBeInTheDocument();
    expect(screen.getByText("2 晚")).toBeInTheDocument();
    expect(screen.getByText("3 条")).toBeInTheDocument();
    expect(screen.getByTestId("gm-grants-affected")).toHaveTextContent("需要的话用新单号重发");
    expect(screen.getByTestId("not-rolled-back")).toHaveTextContent("地区排行榜分数");
    expect(screen.getByTestId("not-rolled-back")).toHaveTextContent("已发送公告");

    const submitBtn = screen.getByRole("button", { name: /确认回档/ });
    expect(submitBtn).toBeDisabled();

    // 输错编号仍禁用
    const input = screen.getByLabelText("确认玩家编号");
    await user.type(input, "999");
    expect(submitBtn).toBeDisabled();

    // 改为正确的玩家编号 7 后可提交
    await user.clear(input);
    await user.type(input, "7");
    expect(submitBtn).toBeEnabled();

    await user.click(submitBtn);
    await waitFor(() => {
      expect(executed).toBe(true);
    });
    expect(onRestored).toHaveBeenCalledTimes(1);
    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ["player", "daijia"] });
    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ["player-commands", "daijia"] });
  });

  it("GM 返回有进行中的夜晚等错误时在弹窗显示具体原因", async () => {
    const user = userEvent.setup();

    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input);
        if (url === "/api/games/daijia/players/7/restore/preview") {
          return new Response(
            JSON.stringify({
              code: "NIGHT_RUNNING",
              message: "有进行中的夜晚，无法回档",
              error: "有进行中的夜晚，无法回档",
            }),
            { status: 409 },
          );
        }
        return new Response("{}", { status: 404 });
      }),
    );

    renderButton({ capabilities: ["player.restoreSnapshot"] });
    await user.click(screen.getByRole("button", { name: "回档到这一晚开始" }));

    expect(await screen.findByText("有进行中的夜晚，无法回档")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /确认回档/ })).toBeDisabled();
  });
});

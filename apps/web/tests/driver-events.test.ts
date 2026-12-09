import { describe, expect, it, vi } from "vitest";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { buildDriverDialogItems } from "../../../games/daijia/web/core/day/driverEvents";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

function makeState(): State {
  return JSON.parse(wasm.new_state_json()) as State;
}

describe("DS-208 调度员对话框司机事件", () => {
  it("被夸、集体停工、抱怨、挖角、老带新、请假事件均走调度员对话框且点名", () => {
    const st = makeState();
    st.day = 12; // 12 % 6 === 0 (挖角), 12 % 5 === 2 (老带新)
    st.pendingPraiseDriver = st.drivers[0]!.id;
    st.drivers[0]!.lowOrderStreak = 3;
    st.drivers[0]!.discontent = 1;
    st.drivers[0]!.complainedDay = 12; // DS-251：sim 标记今天该弹这个抱怨
    st.drivers[1]!.discontent = 1;
    st.drivers[2]!.discontent = 1;
    st.drivers[3]!.orders = 30;
    st.drivers[0]!.orders = 2;

    const onResolve = vi.fn();
    const items = buildDriverDialogItems(st, onResolve);
    const ids = items.map((x) => x.id);

    expect(ids.some((id) => id.startsWith("drv-praise-"))).toBe(true);
    expect(ids.some((id) => id.startsWith("drv-strike-"))).toBe(true);
    expect(ids.some((id) => id.startsWith("drv-complain-"))).toBe(true);
    expect(ids.some((id) => id.startsWith("drv-poach-"))).toBe(true);
    expect(ids.some((id) => id.startsWith("drv-mentor-"))).toBe(true);

    // 验证停工事件有谈/硬/分化三个选项
    const strikeItem = items.find((x) => x.id.startsWith("drv-strike-"))!;
    expect(strikeItem.primaryLabel).toContain("谈");
    expect(strikeItem.secondaryLabel).toContain("硬");
    expect(strikeItem.tertiaryLabel).toContain("分化");
    strikeItem.onPrimary();
    strikeItem.onSecondary?.();
    strikeItem.onTertiary?.();
    expect(onResolve).toHaveBeenCalledWith("strike", 0);
    expect(onResolve).toHaveBeenCalledWith("strike", 1);
    expect(onResolve).toHaveBeenCalledWith("strike", 2);
  });

  it("第 4n+3 天触发司机请假事件", () => {
    const st = makeState();
    st.day = 7; // 7 % 4 === 3
    const onResolve = vi.fn();
    const items = buildDriverDialogItems(st, onResolve);
    const leaveItem = items.find((x) => x.id.startsWith("drv-leave-"));
    expect(leaveItem).toBeDefined();
    leaveItem!.onPrimary();
    expect(onResolve).toHaveBeenCalledWith("driver_leave", 0, expect.any(Number));
  });

  it("当天处理过一次的司机事件（如 poach_high）立即从待拍板移除，不会再次生成导致 bad_event", () => {
    const st = makeState();
    st.day = 6; // 6 >= 5 && 6 % 6 === 0
    st.cash = 5000;
    const before = buildDriverDialogItems(st, vi.fn());
    const poach = before.find((x) => x.id.startsWith("drv-poach-"));
    expect(poach).toBeDefined();

    // 通过真实 wasm 解决一次 poach_high（choice=1 配车/补贴 ¥100）
    let resolvedCmd: { kind: string; choice: number; driverId?: number } | null = null;
    buildDriverDialogItems(st, (kind, choice, driverId) => {
      if (kind === "poach_high" && !resolvedCmd) resolvedCmd = { kind, choice, driverId };
    })
      .find((x) => x.id.startsWith("drv-poach-"))!
      .onSecondary?.();

    const out = JSON.parse(
      wasm.apply_command_json(
        JSON.stringify(st),
        JSON.stringify({
          type: "resolveDriverEvent",
          kind: resolvedCmd!.kind,
          choice: 1,
          driver_id: resolvedCmd!.driverId ?? null,
        }),
      ),
    ) as { state?: State; error?: string };
    expect(out.error).toBeUndefined();
    expect(out.state!.driverEventsDay?.poach_high).toBe(6);

    // 同一天再次构建事件列表：poach_high 必须已消失
    const after = buildDriverDialogItems(out.state!, vi.fn());
    expect(after.find((x) => x.id.startsWith("drv-poach-"))).toBeUndefined();
  });
});

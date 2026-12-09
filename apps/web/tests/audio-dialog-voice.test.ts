import { describe, expect, it } from "vitest";
import { planDialogVoice } from "../../../games/daijia/web/audio/dialogVoice";

const item = (over: Record<string, unknown>) => ({ kind: "incident" as const, ...over });

describe("planDialogVoice", () => {
  it("地盘被抢：真人语音 stolen，没加载好时用紧急小周的拟声", () => {
    expect(planDialogVoice(item({ kind: "stolen" }))).toEqual({ line: "stolen", speaker: "xiaozhou_urgent" });
  });

  it("现金流预警：真人语音 cash_warn", () => {
    expect(planDialogVoice(item({ kind: "cashWarning", urgent: true }))).toEqual({
      line: "cash_warn",
      speaker: "xiaozhou_urgent",
    });
  });

  it("受伤、车祸：小周一句接司机一句；拟声用该司机的音色", () => {
    for (const k of ["hurt", "accident"]) {
      expect(planDialogVoice(item({ kind: "decision", decKind: k, driverId: 4 }))).toEqual({
        line: "hurt_zhou",
        then: "hurt_driver",
        speaker: "driver_b",
      });
    }
  });

  it("客人粗鲁：客人音色；车坏了：司机音色；其他拍板：紧急小周", () => {
    expect(planDialogVoice(item({ kind: "decision", decKind: "rude", driverId: 1 })).speaker).toBe("customer");
    expect(planDialogVoice(item({ kind: "decision", decKind: "breakdown", driverId: 2 })).speaker).toBe("driver_c");
    expect(planDialogVoice(item({ kind: "decision", decKind: "leave" })).speaker).toBe("xiaozhou_urgent");
  });

  it("其他对话框：紧急的用紧急小周，平常的用小周；没有真人语音", () => {
    expect(planDialogVoice(item({}))).toEqual({ speaker: "xiaozhou" });
    expect(planDialogVoice(item({ urgent: true }))).toEqual({ speaker: "xiaozhou_urgent" });
    expect(planDialogVoice(item({ kind: "morningCard" }))).toEqual({ speaker: "xiaozhou" });
  });
});

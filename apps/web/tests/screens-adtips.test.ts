import { describe, expect, it } from "vitest";
import { AD_SECONDS, AD_TIP_COUNT, adTipsRoot, tipIndex } from "../../../games/daijia/web/screens/adTips";
import { pickAdTips } from "../../../games/daijia/web/day/adTips";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined => (n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean));
const tips = pickAdTips(AD_TIP_COUNT, Math.random);
const calls: string[] = [];
const act = { onStart: () => calls.push("start"), onCancel: () => calls.push("cancel") };
const mk = (phase: "ready" | "running", secs = 0) => {
  const root = adTipsRoot({ top: 40, bottom: 20, phase, tips, secs }, act);
  layout(root, 0, 0, 375, 812, m);
  calls.length = 0;
  return root;
};
const tap = (root: UiNode, id: string) => {
  const n = find(root, id)!;
  expect(n, id).toBeDefined();
  hitTest(root, n.x! + 3, n.y! + 3)?.onTap?.();
};

describe("补一晚页（经营小知识）", () => {
  it("30 秒、每 6 秒一条、共 5 条；第几秒显示第几条，最后一条停到结束", () => {
    expect(AD_SECONDS).toBe(30);
    expect(AD_TIP_COUNT).toBe(5);
    expect([0, 5.9, 6, 12, 29.9, 30, 99].map((s) => tipIndex(s, 5))).toEqual([0, 0, 1, 2, 4, 4, 4]);
  });
  it("ready：有「开始」和「不看了」，点了各自回调；没有进度", () => {
    const root = mk("ready");
    expect(find(root, "ad-bar-fill")!.w).toBe(0);
    tap(root, "ad-start");
    tap(root, "ad-cancel");
    expect(calls).toEqual(["start", "cancel"]);
  });
  it("running：显示当前这条小知识、进度条按秒增长、倒计时；没有「开始」，只能「不看了」", () => {
    const r1 = mk("running", 7);
    expect(find(r1, "ad-tip")!.text).toBe(tips[1]);
    expect(find(r1, "ad-left")!.text).toBe("23 秒后可领取");
    expect(find(r1, "ad-bar-fill")!.w).toBe(Math.round(320 * (7 / 30)));
    expect(find(r1, "ad-start")).toBeUndefined();
    const r2 = mk("running", 30);
    expect(find(r2, "ad-left")!.text).toBe("正在领取…");
    expect(find(r2, "ad-bar-fill")!.w).toBe(320);
    tap(r2, "ad-cancel");
    expect(calls).toEqual(["cancel"]);
  });
});

import { describe, expect, it } from "vitest";
import { blankDayScreen, loginScreen } from "../../../games/daijia/web/screens/login";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | undefined =>
  n.id === id ? n : n.children?.map((c) => find(c, id)).find(Boolean);

describe("登录页", () => {
  it("加载中没有按钮；出错有重试按钮，点它触发回调，且按钮在屏幕内", () => {
    const busy = loginScreen({ kind: "busy", text: "正在登录…" });
    layout(busy, 0, 0, 375, 667, m);
    expect(find(busy, "retry")).toBeUndefined();

    let n = 0;
    const err = loginScreen({ kind: "error", text: "网络不通，检查网络后重试", onRetry: () => (n += 1) });
    layout(err, 0, 0, 375, 667, m);
    const b = find(err, "retry")!;
    expect(b.x! >= 0 && b.x! + b.rw! <= 375 && b.y! + b.rh! <= 667).toBe(true);
    hitTest(err, b.x! + 5, b.y! + 5)?.onTap?.();
    expect(n).toBe(1);
  });
});

describe("空白白天界面", () => {
  it("显示公司名和天数，调试按钮贴底，顶部让出刘海", () => {
    const me = { companyName: "夜猫代驾", cityName: "江城", state: { day: 3, cash: 1200 } } as never;
    let go = 0;
    const s = blankDayScreen(me, 40, { onNight: () => (go += 1) });
    layout(s, 0, 0, 375, 667, m);
    const texts: string[] = [];
    const walk = (n: UiNode) => { if (n.text) texts.push(n.text); n.children?.forEach(walk); };
    walk(s);
    expect(texts).toContain("夜猫代驾");
    expect(texts.some((t) => t.includes("第 3 天"))).toBe(true);
    const btn = find(s, "to-night")!;
    expect(btn.y! + btn.rh!).toBeGreaterThan(600);
    expect(s.children![1]!.y).toBeGreaterThanOrEqual(40);
    hitTest(s, btn.x! + 5, btn.y! + 5)?.onTap?.();
    expect(go).toBe(1);
  });
});

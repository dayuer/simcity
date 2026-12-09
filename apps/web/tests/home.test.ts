// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { mountHome } from "../src/home/dom";
import { GAMES, gameFromQuery } from "../src/home/games";
import { homeScreen, subpackageProgressPct } from "../src/home/screen";
import { hitTest, layout, type Measure, type UiNode } from "../../../platform/web/src/ui/layout";

const m: Measure = (t, s) => [...t].length * s * 0.6;
const find = (n: UiNode, id: string): UiNode | null => {
  if (n.id === id) return n;
  for (const k of n.children ?? []) {
    const hit = find(k, id);
    if (hit) return hit;
  }
  return null;
};

describe("首页", () => {
  it("剧本登记表里有代驾", () => {
    expect(GAMES.map((g) => g.id)).toContain("daijia");
  });

  it("?game=<id> 只认登记过的剧本", () => {
    expect(gameFromQuery("?game=daijia&day")).toBe("daijia");
    expect(gameFromQuery("?game=nope")).toBeNull();
    expect(gameFromQuery("?day")).toBeNull();
  });

  it("网页版：点卡片拆掉首页并回调剧本 id", () => {
    document.body.innerHTML = "";
    const onPick = vi.fn();
    mountHome(document.body, onPick);
    const card = document.querySelector<HTMLButtonElement>('#home [data-game="daijia"]');
    expect(card?.textContent).toContain("代驾");
    card!.click();
    expect(onPick).toHaveBeenCalledWith("daijia");
    expect(document.getElementById("home")).toBeNull();
  });

  it("画布版：点卡片回调剧本 id；加载中卡片不可点并显示进度", () => {
    const onPick = vi.fn();
    const root = homeScreen({ onPick });
    layout(root, 0, 0, 375, 667, m);
    const card = find(root, "home-game-daijia")!;
    const hit = hitTest(root, card.x! + 5, card.y! + 5);
    expect(hit?.id).toBe("home-game-daijia");
    hit!.onTap!();
    expect(onPick).toHaveBeenCalledWith("daijia");

    const busy = homeScreen({ onPick, loading: { id: "daijia", text: "下载中 40%" } });
    expect(find(busy, "home-game-daijia")!.onTap).toBeUndefined();
    expect(JSON.stringify(busy)).toContain("下载中 40%");
  });

  it("分包下载进度：真机解压体积大于压缩包导致超过 100% 时夹紧到 100%，且单调不退", () => {
    let pct = 0;
    pct = subpackageProgressPct(pct, { progress: -5 });
    expect(pct).toBe(0);
    pct = subpackageProgressPct(pct, { progress: 42.4 });
    expect(pct).toBe(42);
    pct = subpackageProgressPct(pct, { progress: 38 });
    expect(pct).toBe(42);
    pct = subpackageProgressPct(pct, { progress: 268.7, totalBytesWritten: 936435, totalBytesExpectedToWrite: 348000 });
    expect(pct).toBe(100);
    pct = subpackageProgressPct(pct, { progress: Number.NaN });
    expect(pct).toBe(100);
  });
});

// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { keepScroll } from "../../../platform/web/src/ui/sheet";

describe("keepScroll", () => {
  it("整块重画面板后，面板和列表都回到原来的滚动位置（活动页点开关不跳回开头）", () => {
    const root = document.createElement("div");
    const build = () => {
      const body = document.createElement("div");
      body.className = "hud-panel-body";
      root.replaceChildren(body);
    };
    build();
    root.scrollTop = 40;
    (root.querySelector(".hud-panel-body") as HTMLElement).scrollTop = 320;

    keepScroll(root, build);

    expect(root.scrollTop).toBe(40);
    expect((root.querySelector(".hud-panel-body") as HTMLElement).scrollTop).toBe(320);
  });

  it("重画后没有列表也不出错", () => {
    const root = document.createElement("div");
    root.append(Object.assign(document.createElement("div"), { className: "hud-panel-body" }));
    expect(() => keepScroll(root, () => root.replaceChildren())).not.toThrow();
  });
});

import { upgradeOfflineSave } from "../../../games/daijia/web/core/save";

describe("旧离线存档升级", () => {
  it("公司电动车改成每位司机一台，price 映射成 farePlan，司机补齐等级单数", () => {
    const st: Record<string, unknown> = {
      price: 2,
      up: { heat: true, ebike: true },
      drivers: [{ id: 1, stars: 4.8 }, { id: 2, stars: 4.6 }],
    };
    upgradeOfflineSave(st);
    expect(st.farePlan).toBe(2);
    expect((st.up as Record<string, unknown>).ebike).toBeUndefined();
    const ds = st.drivers as Record<string, unknown>[];
    expect(ds.every((d) => d.ebike === true && d.orders === 22 && d.lastEarn === 0)).toBe(true);
  });
});

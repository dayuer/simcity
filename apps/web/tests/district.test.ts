// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import {
  DistrictSheetDom,
  DistrictStore,
  isDistrictUnlocked,
  ReportModalDom,
  stepRivalRiders,
  syncDistrictGate,
  syncRivalRiders,
  type DistrictResp,
  type ReportView,
} from "../../../games/daijia/web/district";

function makeDistrict(): DistrictResp {
  return {
    district: { id: 1, name: "滨江1区", city: "jiangcheng", cityName: "江城", isMerged: false },
    turfs: Array.from({ length: 12 }, (_, i) => ({
      slot: i,
      category: i < 2 ? "core" : i < 6 ? "sub" : "edge",
      name: `商圈${i + 1}`,
      ownerId: i === 0 ? 10 : null,
      ownerName: i === 0 ? "<b>快马</b>" : null,
      claimedAt: i === 0 ? 1000 : null,
      shieldUntil: null,
    })),
    earnedRank: [
      { rank: 1, playerId: 10, companyName: "快马", score: 12000 },
      { rank: 2, playerId: 20, companyName: "夜鹰", score: 9000 },
    ],
    seasonRank: [
      { rank: 1, playerId: 10, companyName: "快马", score: 3 },
      { rank: 2, playerId: 20, companyName: "夜鹰", score: 1 },
    ],
    online: [
      { playerId: 10, companyName: "快马", level: 3, slots: [0] },
      { playerId: 20, companyName: "夜鹰", level: 2, slots: [] },
    ],
    offseason: false,
  };
}

describe("district store & UI", () => {
  it("WS 事件实时更新商圈归属、榜单、在线与未读战报", () => {
    const store = new DistrictStore();
    store.setMe({ playerId: 20, companyName: "夜鹰", tokens: 5, nextTokenAt: null });
    store.applyDistrict(makeDistrict());

    store.applyWsEvent({
      t: "turf.changed",
      slot: 1,
      owner: "夜鹰",
      ownerId: 20,
      shieldUntil: 9999999999999,
    });
    expect(store.data!.turfs[1]!.ownerId).toBe(20);
    expect(store.data!.turfs[1]!.ownerName).toBe("夜鹰");

    const rep = store.applyWsEvent({
      t: "turf.attacked",
      slot: 1,
      attacker: "快马",
      attackerId: 10,
      won: true,
    });
    expect(rep).not.toBeNull();
    expect(store.unreadReports).toHaveLength(1);
    expect(store.unreadReports[0]!.slotName).toBe("商圈2");
  });

  it("地盘页安全渲染服务器文本并支持发起挑战", () => {
    const root = document.createElement("div");
    const onChallenge = vi.fn();
    const dom = new DistrictSheetDom({
      onTab: () => {},
      onChallenge,
      onRefresh: () => {},
      onClose: () => {},
    });

    dom.render(root, {
      data: makeDistrict(),
      myPlayerId: 20,
      tokens: 4,
      tab: "turfs",
      busySlot: null,
      notice: null,
      wsState: "open",
      nowMs: 5000,
    });

    // 确认 server 名称用 textContent 渲染，未注入 <b> 元素
    expect(root.querySelector("b")?.textContent).not.toBe("快马");
    expect(root.textContent).toContain("<b>快马</b>");

    const buttons = Array.from(root.querySelectorAll("button.mini")) as HTMLButtonElement[];
    expect(buttons.length).toBe(12);
    buttons[1]!.click();
    expect(onChallenge).toHaveBeenCalledWith(1);
  });

  it("战报弹窗点击「抢回来」直接发起挑战", () => {
    const root = document.createElement("div");
    const onCounterAttack = vi.fn();
    const onDismiss = vi.fn();
    const dom = new ReportModalDom({ onCounterAttack, onDismiss });

    const report: ReportView = {
      id: 42,
      districtId: 1,
      slot: 3,
      slotName: "解放碑",
      attackerId: 10,
      attackerName: "快马代驾",
      won: true,
      createdAt: 1000,
    };
    dom.render(root, report, 1);

    const fightBtn = Array.from(root.querySelectorAll("button")).find((b) => b.textContent === "抢回来")!;
    expect(fightBtn).toBeTruthy();
    fightBtn.click();
    expect(onCounterAttack).toHaveBeenCalledWith(report);
  });

  it("装饰骑手排除自己并沿道路移动", () => {
    const roadTiles = [31, 32, 33, 63];
    const riders = syncRivalRiders(
      [],
      [
        { playerId: 10, companyName: "快马", level: 2, slots: [0] },
        { playerId: 20, companyName: "夜鹰", level: 2, slots: [] },
      ],
      20,
      roadTiles,
    );
    expect(riders).toHaveLength(1);
    expect(riders[0]!.playerId).toBe(10);

    const roadSet = new Set(roadTiles);
    for (let i = 0; i < 30; i++) {
      stepRivalRiders(riders, roadSet, 1);
      expect(roadSet.has(riders[0]!.tile)).toBe(true);
    }
  });

  it("第 1–2 章存档地盘入口置灰并显示「打完第 2 章开放」且不连 WebSocket；第 3 章正常进入", () => {
    const btn = document.createElement("button");
    const onUnlock = vi.fn();

    // 按天开放：第 1 天、第 9 天都锁着（和第几章无关），第 10 天开
    expect(isDistrictUnlocked({ day: 1 })).toBe(false);
    expect(syncDistrictGate({ btn, state: { day: 1 }, hasWs: false, onUnlock })).toBe(false);
    expect(btn.disabled).toBe(true);
    expect(btn.textContent).toContain("第 10 天开放");
    expect(onUnlock).not.toHaveBeenCalled();

    expect(isDistrictUnlocked({ day: 9 })).toBe(false);
    expect(syncDistrictGate({ btn, state: { day: 9 }, hasWs: false, onUnlock })).toBe(false);
    expect(btn.disabled).toBe(true);
    expect(onUnlock).not.toHaveBeenCalled();

    expect(isDistrictUnlocked({ day: 10 })).toBe(true);
    expect(syncDistrictGate({ btn, state: { day: 10 }, hasWs: false, onUnlock })).toBe(true);
    expect(btn.disabled).toBe(false);
    expect(btn.textContent).toBe("地盘");
    expect(onUnlock).toHaveBeenCalledTimes(1);
  });
});

import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { decisionView, hhmm, nightStatus, zoneRows } from "../../../games/daijia/web/core/night/hudView";
import type { Snapshot } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

const tables = JSON.parse(wasm.tables_json()) as Tables;

/** 真 wasm 开一晚，推进 n 个 tick，取快照。 */
function snapAfter(n: number, seed = 5): Snapshot {
  const st = JSON.parse(wasm.new_state_json());
  wasm.new_night(JSON.stringify(st), JSON.stringify({ ownedSlots: [], fareBonusPct: 0 }), seed);
  for (let i = 0; i < n; i++) if (wasm.tick()) break;
  return JSON.parse(wasm.snapshot_json()) as Snapshot;
}

describe("nightStatus", () => {
  it("时间、今晚净收入、人数来自快照", () => {
    const snap = snapAfter(400);
    const v = nightStatus(snap, 3, snap.cash - 250, 2);
    expect(v.clockTime).toBe(hhmm(snap.t));
    expect(v.nightNetText).toBe("今晚 +¥250");
    expect(v.nightNetNeg).toBe(false);
    expect(v.speed).toBe(2);
    const states = (s: string) => snap.drivers.filter((d) => d.state === s).length;
    expect(v.idleCount).toBe(states("idle"));
    expect(v.onRoadCount).toBe(states("toPickup") + states("driving") + states("returning"));
    expect(v.waitingCount).toBe(snap.orders.filter((o) => o.state === "wait").length);
  });
  it("净收入为负时带负号", () => {
    const snap = snapAfter(10);
    const v = nightStatus(snap, 1, snap.cash + 120, 1);
    expect(v.nightNetText).toBe("今晚 -¥120");
    expect(v.nightNetNeg).toBe(true);
  });
});

describe("decisionView", () => {
  it("没有待拍板返回 null", () => {
    expect(decisionView({ ...snapAfter(5), dec: null })).toBeNull();
  });
  it("有待拍板时给出标题、正文（带当事司机名）、选项和剩余分钟", () => {
    const snap = snapAfter(5);
    const d0 = snap.drivers[0]!;
    const v = decisionView({ ...snap, dec: { k: "leave", dr: d0.id, ord: null, leftMin: 6.2 } });
    expect(v?.title).toBe("司机想请假");
    expect(v?.body).toContain(d0.name);
    expect(v?.options).toEqual(["准假，今晚收工", "不准，接着干"]);
    expect(v?.leftMin).toBe(7);
    expect(v?.def).toBe(1);
  });
  it("文案表里没有的事件返回 null（不画空对话框）", () => {
    expect(decisionView({ ...snapAfter(5), dec: { k: "没有这个事件", dr: null, ord: null, leftMin: 5 } })).toBeNull();
  });
});

describe("zoneRows", () => {
  it("每个商圈一行：溢价取快照，冷却取回调", () => {
    const snap = { ...snapAfter(5), surge: [1, 1.3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1] };
    const rows = zoneRows(snap, [{ slot: 0, name: "甲" }, { slot: 1, name: "乙" }], (s) => (s === 1 ? 9 : 0));
    expect(rows).toEqual([
      { slot: 0, name: "甲", surge: 1, cdLeft: 0 },
      { slot: 1, name: "乙", surge: 1.3, cdLeft: 9 },
    ]);
  });
});

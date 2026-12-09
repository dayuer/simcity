import { describe, expect, it } from "vitest";
import type { Snapshot, SnapOrder } from "../../../games/daijia/web/core/api/gen";
import { diffSnapshots } from "../../../games/daijia/web/audio/nightEvents";

function order(id: number, kind = "std"): SnapOrder {
  return {
    id, kind, vEnt: 0, vName: "x", vUp: true, vZone: "bar", destName: "y", destEnt: 0,
    km: 3, fare: 60, pat: 10, t0: 0, state: "waiting", d: null, car: 0,
  };
}

function snap(over: Partial<Snapshot> = {}): Snapshot {
  return {
    t: 1200, tick: 1, dueEnd: false, ended: false, cash: 1000, rating: 4.7, done: 0, lost: 0,
    weather: "晴", season: "spring", wx: "clear", date: "江城二年 五月十六日（四月十四）周一", dark: 1, car: 0, temp: [20, 26] as [number, number], holiday: null,ch: 0, chName: "电话代驾", windowEnd: 91, windowProgress: 0.1, title: "个体户",
    orders: [], drivers: [], dec: null, closed: [], congestion: [], closeUntil: 0, boostUntil: null, compete: 0, accidents: [], surge: [],
    ...over,
  };
}

const ids = (ev: ReturnType<typeof diffSnapshots>) =>
  ev.filter((e) => e.type === "sfx").map((e) => (e as { id: string }).id);

describe("diffSnapshots", () => {
  it("第一帧只给天气", () => {
    expect(diffSnapshots(null, snap({ wx: "rain" }))).toEqual([{ type: "weather", wx: "rain" }]);
  });

  it("天气没变就不发", () => {
    expect(diffSnapshots(snap(), snap({ tick: 2 }))).toEqual([]);
  });

  it("新订单：普通 / VIP / 长途各用各的音", () => {
    const prev = snap({ orders: [order(1)] });
    const cur = snap({ tick: 2, orders: [order(1), order(2), order(3, "vip"), order(4, "long")] });
    expect(ids(diffSnapshots(prev, cur))).toEqual(["orderNew", "orderNewVip", "orderNewLong"]);
  });

  it("完单：只发一个，level 随单均进账变大且夹在 0..1", () => {
    const prev = snap({ done: 3, cash: 1000 });
    const small = diffSnapshots(prev, snap({ tick: 2, done: 4, cash: 1030 }));
    const big = diffSnapshots(prev, snap({ tick: 2, done: 5, cash: 1600 }));
    expect(ids(small)).toEqual(["orderDone"]);
    expect(ids(big)).toEqual(["orderDone"]);
    const lv = (ev: typeof small) => (ev[0] as { level: number }).level;
    expect(lv(small)).toBe(0);
    expect(lv(big)).toBe(1);
  });

  it("丢单", () => {
    expect(ids(diffSnapshots(snap({ lost: 1 }), snap({ tick: 2, lost: 2 })))).toEqual(["orderLost"]);
  });

  it("拍板出现：普通拍板 / 车祸警报 / 警示", () => {
    const dec = (k: string) => ({ k, dr: 1, ord: null, leftMin: 15 });
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("lateCare") })))).toEqual(["decision", "warn"]);
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("accident") })))).toEqual(["decision", "alarm"]);
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("hurt") })))).toEqual(["decision", "alarm"]);
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("breakdown") })))).toEqual(["decision", "warn"]);
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("rude") })))).toEqual(["decision", "warn"]);
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dec: dec("other") })))).toEqual(["decision"]);
  });

  it("拍板倒计时：剩 5 分钟内每跨过一游戏分钟滴答一声", () => {
    const d = (m: number) => ({ k: "lateCare", dr: 1, ord: null, leftMin: m });
    expect(ids(diffSnapshots(snap({ dec: d(6) }), snap({ tick: 2, dec: d(5.9) })))).toEqual([]);
    expect(ids(diffSnapshots(snap({ dec: d(5.2) }), snap({ tick: 2, dec: d(4.9) })))).toEqual(["decisionTick"]);
    expect(ids(diffSnapshots(snap({ dec: d(4.9) }), snap({ tick: 2, dec: d(4.7) })))).toEqual([]);
  });

  it("到收工点只响一次", () => {
    expect(ids(diffSnapshots(snap(), snap({ tick: 2, dueEnd: true })))).toEqual(["dueEnd"]);
    expect(ids(diffSnapshots(snap({ dueEnd: true }), snap({ tick: 2, dueEnd: true })))).toEqual([]);
  });
});

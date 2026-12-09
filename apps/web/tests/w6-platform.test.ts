// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import { buildPlatformDialogItems } from "../../../games/daijia/web/core/day/platform";
import { dashboardView } from "../../../games/daijia/web/hud/dashboard";
import { renderPlatformPanel } from "../../../games/daijia/web/hud/platformPanel";
import { GAMEPLAY } from "./gameplay";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json());

/** 补齐司机人数（联盟解锁看司机规模）。 */
function withDrivers(st: State, n: number): State {
  const tmpl = st.drivers[0]!;
  st.drivers = st.drivers.slice(0, n);
  while (st.drivers.length < n) st.drivers.push({ ...tmpl, id: 1000 + st.drivers.length });
  return st;
}

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return { ...base, ...over };
}

describe("W6 平台与联盟面板与对话（DS-227）", () => {
  it("联盟与渠道合作按规模解锁：未达标时按钮禁用并写明还差多少", () => {
    const render = (st: State) => {
      const sh = document.createElement("div");
      renderPlatformPanel(sh, st, GAMEPLAY, {
        onSignChannel: vi.fn(),
        onFormAlliance: vi.fn(),
        onBreakAlliance: vi.fn(),
        onAcquireRival: vi.fn(),
        onClose: vi.fn(),
      });
      return sh;
    };
    const btn = (sh: HTMLElement, a: string) => sh.querySelector(`[data-action='${a}']`) as HTMLButtonElement;
    const a = GAMEPLAY.alliance;

    // 进城了但规模不够：都锁住，提示写出差距
    const small = withDrivers(makeState({ day: 55, cash: 99_000, platformPhase: "subsidy", users: 1_000 }), 3);
    let sh = render(small);
    expect(btn(sh, "sign-channel-bank").disabled).toBe(true);
    expect(btn(sh, "form-alliance-jisu").disabled).toBe(true);
    expect(sh.querySelector("[data-gate='alliance']")?.textContent).toContain(`用户 ${a.minUsers}（当前 1000）`);
    expect(sh.querySelector("[data-gate='channels']")?.textContent).toContain(`司机 ${a.channelMinDrivers} 人（当前 3）`);

    // 到结盟门槛：能结盟，渠道合作仍锁
    const mid = withDrivers(makeState({ day: 55, cash: 99_000, platformPhase: "subsidy", users: a.minUsers }), a.minDrivers);
    sh = render(mid);
    expect(btn(sh, "form-alliance-jisu").disabled).toBe(false);
    expect(sh.querySelector("[data-gate='alliance']")).toBeNull();
    expect(btn(sh, "sign-channel-bank").disabled).toBe(true);

    // 和 sim 一致：sim 同样拒绝 / 放行
    const cmd = (st: State, c: object) => JSON.parse(sim.apply_command_json(JSON.stringify(st), JSON.stringify(c)));
    expect(JSON.stringify(cmd(small, { type: "formAlliance", rival_id: "jisu" }))).toContain("alliance_locked");
    expect(JSON.stringify(cmd(mid, { type: "signChannel", channel: "bank" }))).toContain("alliance_locked");
  });

  it("renderPlatformPanel 渲染万象阶段、连横渠道与合纵/收购按钮并触发回调", () => {
    const st = makeState({
      day: 55,
      cash: 10_000,
      platformPhase: "subsidy",
      platformNews: ["第50天：【全城新闻】万象出行正式进军江城代驾！"],
      channelPartners: ["insurance"],
      users: GAMEPLAY.alliance.channelMinUsers,
    });
    withDrivers(st, GAMEPLAY.alliance.channelMinDrivers);
    st.rivals[0]!.allied = true;
    st.rivals[1]!.cash = 800; // 现金流断裂，可收购

    const sh = document.createElement("div");
    const onToggleAggregator = vi.fn();
    const onSignChannel = vi.fn();
    const onFormAlliance = vi.fn();
    const onBreakAlliance = vi.fn();
    const onAcquireRival = vi.fn();

    renderPlatformPanel(sh, st, GAMEPLAY, {
      onSignChannel,
      onFormAlliance,
      onBreakAlliance,
      onAcquireRival,
      onClose: vi.fn(),
    });

    expect(sh.textContent).toContain("万象出行 · 补贴期");
    expect(sh.textContent).toContain("保险公司合作");
    expect(sh.textContent).toContain("银行信用卡权益");
    expect(sh.textContent).toContain("4S 店保养取送车");
    expect(sh.textContent).toContain("酒企宴席套餐合作");

    (sh.querySelector("[data-action='sign-channel-bank']") as HTMLButtonElement).click();
    expect(onSignChannel).toHaveBeenCalledWith("bank");

    (sh.querySelector("[data-action='break-alliance-jbkp']") as HTMLButtonElement).click();
    expect(onBreakAlliance).toHaveBeenCalledWith("jbkp");

    (sh.querySelector("[data-action='form-alliance-jisu']") as HTMLButtonElement).click();
    expect(onFormAlliance).toHaveBeenCalledWith("jisu");

    (sh.querySelector("[data-action='acquire-rival-jisu']") as HTMLButtonElement).click();
    expect(onAcquireRival).toHaveBeenCalledWith("jisu");
  });

  it("buildPlatformDialogItems 在补贴期和退潮期生成对应小周对话", () => {
    const onOpen = vi.fn();
    const subItems = buildPlatformDialogItems(
      makeState({ platformPhase: "subsidy", day: 50 }),
      onOpen,
    );
    expect(subItems).toHaveLength(1);
    expect(subItems[0]!.text).toContain("万象出行");
    subItems[0]!.onPrimary();
    expect(onOpen).toHaveBeenCalledTimes(1);

    const ebbItems = buildPlatformDialogItems(
      makeState({ platformPhase: "ebb", day: 78 }),
      onOpen,
    );
    expect(ebbItems).toHaveLength(1);
    expect(ebbItems[0]!.text).toContain("退潮");
  });

  it("dashboardView 展示大平台动向与新闻", () => {
    const st = makeState({
      day: 52,
      platformPhase: "subsidy",
      platformNews: ["第50天：【全城新闻】万象出行正式进军江城代驾！"],
    });
    const dv = dashboardView(st, tables);
    const platSec = dv.sections.find((s) => s.title === "大平台动向");
    expect(platSec).toBeDefined();
    expect(platSec!.items[0]!.value).toContain("补贴期");
  });

  it("渠道签约费、结盟费、收购价都读 sim 配置，不在界面里留副本", () => {
    const st = makeState({ day: 55, cash: 99_000, platformPhase: "subsidy" });
    st.rivals[1]!.cash = 800;
    const noop = { onToggleAggregator() {}, onSignChannel() {}, onFormAlliance() {}, onBreakAlliance() {}, onAcquireRival() {}, onClose() {} };
    const sh = document.createElement("div");
    renderPlatformPanel(sh, st, GAMEPLAY, noop);
    // 默认配置：四个渠道签约费 ¥5000，结盟费 ¥2500
    expect(sh.textContent).toContain("签约 ¥5000");
    expect(sh.textContent).toContain("结盟 ¥2500");
    // 把配置里的数改掉，面板跟着变
    const changed = {
      ...GAMEPLAY,
      channels: GAMEPLAY.channels.map((c, i) => (i === 0 ? { ...c, cost: 4321 } : c)),
      alliance: { ...GAMEPLAY.alliance, fee: 1111, acquireBaseCost: 2000, acquirePerDriverCost: 100 },
    };
    const sh2 = document.createElement("div");
    renderPlatformPanel(sh2, st, changed, noop);
    expect(sh2.textContent).toContain("签约 ¥4321");
    expect(sh2.textContent).toContain("结盟 ¥1111");
    expect(sh2.textContent).toContain(`¥${2000 + st.rivals[1]!.drivers * 100}`);
  });
});

describe("经营面板「盟友」页签（v44）", () => {
  it("结过盟才算盟友信息；展示合作状态、转单完单、投诉与分账净额", async () => {
    const { allyPanelView, allyPartners, renderAllyPanel } = await import("../../../games/daijia/web/hud/allyPanel");
    const st = makeState({ day: 60, platformPhase: "subsidy" });
    expect(allyPartners(st)).toHaveLength(0);

    // 通过 sim 真的结一次盟：结盟费和结盟日记进合作账
    const grown = withDrivers({ ...st, ch: 1, users: GAMEPLAY.alliance.minUsers, cash: 20_000 }, GAMEPLAY.alliance.minDrivers); // 结盟按章解锁（待确认 #7），进第 2 章
    const out = JSON.parse(sim.apply_command_json(JSON.stringify(grown), JSON.stringify({ type: "formAlliance", rival_id: "jbkp" })));
    const allied = out.state as State;
    expect(allyPartners(allied).map((r) => r.id)).toEqual(["jbkp"]);
    expect(allied.rivals[0]!.ally.fees).toBe(GAMEPLAY.alliance.fee);
    expect(allied.rivals[0]!.ally.since).toBe(60);

    // 跑了几晚之后的账
    Object.assign(allied.rivals[0]!.ally, { sent: 20, done: 16, failed: 4, complaints: 1, income: 3200, lastDay: 62, lastSent: 5, lastDone: 4, lastIncome: 800 });
    // 一家解约过的
    allied.rivals[1]!.ally.since = 55;
    allied.rivals[1]!.ally.fees = GAMEPLAY.alliance.fee;
    const v = allyPanelView(allied, GAMEPLAY);
    expect(v.rows.map((r) => r.status)).toEqual(["盟友中 · 第 60 天结盟", "已解约"]);
    expect(v.rows[0]!.totals).toBe("累计转单 20 · 跑成 16（80%） · 失约 4 · 投诉 1");
    expect(v.rows[0]!.money).toBe(`分账进账 ¥3,200 · 结盟费 ¥2,500 · 净 ¥700`);
    expect(v.rows[0]!.last).toBe("第 62 晚：转 5 单，跑成 4 单，分账 ¥800");
    expect(v.rows[1]!.money).toContain("净 -¥2,500");
    expect(v.summary).toContain("当前盟友 1 家");

    const body = document.createElement("div");
    const onOpen = vi.fn();
    renderAllyPanel(body, v, onOpen);
    expect(body.querySelectorAll("[data-ally='jbkp'], [data-ally='jisu']")).toHaveLength(2);
    (body.querySelector("[data-action='open-alliance']") as HTMLButtonElement).click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });
});

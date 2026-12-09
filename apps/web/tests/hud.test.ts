// @vitest-environment jsdom
import { describe, expect, it, vi, beforeEach } from "vitest";
import { setTestDayBundle } from "./helpers-calendar";
import * as sim from "../../../games/daijia/web/wasm/node/daijia.js";
import type { State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";
const reviewOf = (st: State) => JSON.parse(sim.review_json(JSON.stringify(st))) as never;

import {
  clampMapOffset,
  dashboardView,
  renderDashboardPanel,
  computeMapFit,
  MAP_VIEWS,
  computeMapCover,
  DialogQueue,
  mapToScreen,
  preNightHudView,
  renderDispatcherDialog,
  renderPreNightHud,
  screenToMap,
  screenToTile,
} from "../../../games/daijia/web/hud";

beforeEach(() => setTestDayBundle());

const tables = JSON.parse(sim.tables_json()) as Tables;

function makeState(over: Partial<State> = {}): State {
  const base = JSON.parse(sim.new_state_json()) as State;
  return {
    ...base,
    day: 5,
    cash: 4200,
    earned: 3000,
    rating: 46,
    ch: 2,
    chSeen: 3,
    opened: true,
    up: { heat: false, station: false, manager: false, dashcam: false },
    ops: { coupon: true },
    ...over,
  };
}

describe("DS-141 地图 cover 缩放与平移换算", () => {
  it.each([
    [390, 844],
    [430, 932],
    [768, 1024],
    [1440, 900],
  ])("视口 %dx%d 下缩放为整数倍且四边完全覆盖无空白", (vw, vh) => {
    const layout = computeMapCover(vw, vh, 240, 320);
    expect(Number.isInteger(layout.scale)).toBe(true);
    expect(layout.scale).toBeGreaterThanOrEqual(1);
    expect(layout.displayW).toBeGreaterThanOrEqual(vw);
    expect(layout.displayH).toBeGreaterThanOrEqual(vh);
    expect(layout.offsetX).toBeLessThanOrEqual(0);
    expect(layout.offsetY).toBeLessThanOrEqual(0);
    expect(layout.offsetX + layout.displayW).toBeGreaterThanOrEqual(vw);
    expect(layout.offsetY + layout.displayH).toBeGreaterThanOrEqual(vh);
  });

  it("平移后屏幕坐标与地图格子互换正确，且平移不超出地图边界", () => {
    const vw = 390;
    const vh = 844;
    const layout = computeMapCover(vw, vh, 240, 320);

    // 尝试向右/向下拖出正偏移，和向左/向上拖过头
    const overRight = clampMapOffset(120, 90, vw, vh, layout.displayW, layout.displayH);
    expect(overRight.offsetX).toBe(0);
    expect(overRight.offsetY).toBe(0);

    const overLeft = clampMapOffset(-9999, -9999, vw, vh, layout.displayW, layout.displayH);
    expect(overLeft.offsetX).toBe(vw - layout.displayW);
    expect(overLeft.offsetY).toBe(vh - layout.displayH);

    // 合法平移后，mapToScreen <-> screenToMap <-> screenToTile 互逆
    const pan = clampMapOffset(-150, -40, vw, vh, layout.displayW, layout.displayH);
    const mapPt = { x: 100, y: 120 }; // 第 (12, 15) 格内 (12*8=96..104, 15*8=120..128)
    const scr = mapToScreen(mapPt.x, mapPt.y, pan.offsetX, pan.offsetY, layout.scale);
    const back = screenToMap(scr.x, scr.y, pan.offsetX, pan.offsetY, layout.scale);
    expect(back.x).toBeCloseTo(mapPt.x, 5);
    expect(back.y).toBeCloseTo(mapPt.y, 5);

    const tile = screenToTile(scr.x, scr.y, pan.offsetX, pan.offsetY, layout.scale, 8);
    expect(tile).toEqual({ tx: 12, ty: 15 });
  });
});

describe("DS-141 调度员对话框队列", () => {
  it("按入队顺序展示、处理完自动换下一件、关掉不答不阻塞开始今晚", () => {
    const q = new DialogQueue();
    const order: string[] = [];

    q.enqueue({
      id: "stolen-1",
      kind: "stolen",
      text: "东段被抢了",
      primaryLabel: "抢回来",
      secondaryLabel: "先记着",
      onPrimary: () => order.push("stolen"),
    });
    q.enqueue({
      id: "card-1",
      kind: "morningCard",
      text: "客人迟到投诉",
      primaryLabel: "送券 ¥15",
      secondaryLabel: "不管它",
      onPrimary: () => order.push("card-p"),
      onSecondary: () => order.push("card-s"),
    });
    q.enqueue({
      id: "staff-1",
      kind: "understaffed",
      text: "明晚单多，要去招人吗？",
      primaryLabel: "去招人",
      onPrimary: () => order.push("staff"),
    });

    expect(q.isOpen()).toBe(true);
    expect(q.current()?.id).toBe("stolen-1");
    expect(q.progressLabel()).toBe("1/3");

    // 处理第一件 -> 自动换第二件
    q.resolve("primary");
    expect(q.current()?.id).toBe("card-1");
    expect(q.progressLabel()).toBe("2/3");

    // 关掉不答 -> 对话框收起，但仍可开始今晚
    q.dismiss();
    expect(q.isOpen()).toBe(false);
    expect(q.canStartNight(6)).toBe(true);
    expect(q.canStartNight(0)).toBe(false);

    // 重新打开并处理剩余两件
    q.reopen();
    expect(q.current()?.id).toBe("card-1");
    q.resolve("secondary");
    expect(q.current()?.id).toBe("staff-1");
    expect(q.progressLabel()).toBe("3/3");

    q.resolve("primary");
    expect(q.isOpen()).toBe(false);
    expect(q.length()).toBe(0);
    expect(order).toEqual(["stolen", "card-s", "staff"]);
  });

  it("渲染对话框使用 textContent 防止 XSS", () => {
    const q = new DialogQueue();
    q.enqueue({
      id: "xss",
      kind: "stolen",
      text: "<img src=x onerror=alert(1)>",
      primaryLabel: "确定",
      onPrimary: () => {},
    });
    const host = document.createElement("div");
    renderDispatcherDialog(host, q, () => {});
    expect(host.querySelector("img")).toBeNull();
    expect(host.querySelector(".hud-dialog-text")?.textContent).toBe("<img src=x onerror=alert(1)>");
  });
});

describe("DS-141 开工前 HUD 视图与渲染", () => {
  it("渲染顶部资源栏、天气胶囊、任务追踪、右侧4按钮与底部开始区（跑完×N不依赖智能派单）", () => {
    const st = makeState({ ch: 1, up: { heat: false, station: false, manager: false, dashcam: false } });
    const v = preNightHudView(st, tables, {
      companyName: "<script>alert(1)</script>夜鹰",
      charges: 6,
      unreadReportsCount: 2,
    });
    expect(v.canBatch).toBe(true);
    expect(v.batchCount).toBe(6);
    expect(v.districtUnlocked).toBe(false);

    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bot = document.createElement("div");
    const cbs = {
      onOpenCompany: vi.fn(),
      onOpenChapter: vi.fn(),
      onOpenShop: vi.fn(),
      onOpenReports: vi.fn(),
      onStartNight: vi.fn(),
      onBatchNight: vi.fn(),
    };
    renderPreNightHud(top, mid, bot, v, cbs);

    expect(top.querySelector("script")).toBeNull();
    expect(top.querySelector(".hud-company-name")?.textContent).toBe("<script>alert(1)</script>夜鹰");
    // 公司名卡片不可点；「设置」按钮单独存在，并打开公司/设置面板
    expect(top.querySelector(".hud-company-btn")?.tagName).toBe("DIV");
    const settings = top.querySelector('[data-hud-btn="settings"]') as HTMLButtonElement;
    expect(settings.textContent).toContain("设置");
    settings.click();
    expect(cbs.onOpenCompany).toHaveBeenCalledTimes(1);
    (top.querySelector(".hud-company-btn") as HTMLElement).click();
    expect(cbs.onOpenCompany).toHaveBeenCalledTimes(1);
    // 上部看板只有任务追踪；4 个图标按钮在下部操作台
    expect(mid.querySelector(".hud-tracker")).not.toBeNull();
    expect(mid.querySelectorAll(".hud-rail-item")).toHaveLength(0);
    // 万象进城前底部只有 3 个按钮：经营 / 采购 / 战报（没有「联盟」）
    expect(v.platformArrived).toBe(false);
    expect([...bot.querySelectorAll(".hud-rail-label")].map((e) => e.textContent)).toEqual(["经营", "采购", "战报"]);
    expect(bot.querySelector('[data-hud-btn="platform"]')).toBeNull();
    // 进城后 4 个按钮：经营 / 采购 / 联盟 / 战报（活动和价格方案在经营里，排行在战报里）
    renderPreNightHud(top, mid, bot, { ...v, platformArrived: true }, cbs);
    expect([...bot.querySelectorAll(".hud-rail-label")].map((e) => e.textContent)).toEqual(["经营", "采购", "联盟", "战报"]);
    expect(bot.querySelector('[data-hud-btn="ops"]')).toBeNull();
    expect(bot.querySelector('[data-hud-btn="rank"]')).toBeNull();
    expect(bot.querySelector('[data-hud-btn="dash"]')?.textContent).toContain("经营");
    expect(bot.querySelector('[data-hud-btn="platform"]')?.textContent).toContain("联盟");
    expect(bot.querySelector('[data-hud-btn="reports"]')?.classList.contains("locked")).toBe(true);
    expect(bot.querySelector('[data-action="batch-night"]')?.textContent).toContain("×6");
    expect(bot.querySelector('[data-action="start-night"]')?.textContent).toContain("开始今晚");
  });

  it("储备为 0 时开始按钮变灰并显示倒计时", () => {
    const st = makeState();
    const v = preNightHudView(st, tables, {
      companyName: "夜鹰",
      charges: 0,
      nextChargeMin: 18,
      unreadReportsCount: 0,
    });
    expect(v.canStart).toBe(false);
    expect(v.canBatch).toBe(false);
    expect(v.startBtnText).toContain("18 分钟");
  });

  it("储备为 0 且能看广告：开始按钮变成「看 30 秒广告 · 开下一晚」，点了走看广告", () => {
    const st = makeState();
    const v = preNightHudView(st, tables, { companyName: "夜鹰", charges: 0, nextChargeMin: 18, unreadReportsCount: 0 });
    const top = document.createElement("div");
    const mid = document.createElement("div");
    const bot = document.createElement("div");
    const onWatchAd = vi.fn();
    const onStartNight = vi.fn();
    renderPreNightHud(top, mid, bot, v, {
      onOpenCompany: vi.fn(), onOpenChapter: vi.fn(), onOpenShop: vi.fn(), onOpenReports: vi.fn(), onStartNight, onBatchNight: vi.fn(), onWatchAd,
    });
    const btn = bot.querySelector<HTMLButtonElement>('[data-action="watch-ad"]')!;
    expect(btn.disabled).toBe(false);
    expect(btn.textContent).toContain("看 30 秒广告");
    expect(btn.textContent).toContain("18 分钟");
    btn.click();
    expect(onWatchAd).toHaveBeenCalledOnce();
    expect(onStartNight).not.toHaveBeenCalled();
  });
});

describe("computeMapFit：地图固定在上下 HUD 之间，等比不拉伸，至少看得到 6 个街区", () => {
  const sizes: [number, number][] = [
    [390, 372], [390, 560], [375, 200], [430, 460], [768, 560], [1440, 420], [1440, 640], [320, 260],
    [277, 930], [240, 1000],
  ];
  it.each(sizes)("%i×%i：至少 6 个街区完整可见；城市比视口小的方向居中（两边由郊区补满）", (vw, vh) => {
    const f = computeMapFit(vw, vh, 240, 320);
    // 至少有一个取景框（两列三排 / 竖长屏一整列）四角都落在视口里
    const fits = MAP_VIEWS.some((v) => {
      const x0 = v.x * f.scale + f.offsetX;
      const y0 = v.y * f.scale + f.offsetY;
      const x1 = (v.x + v.w) * f.scale + f.offsetX;
      const y1 = (v.y + v.h) * f.scale + f.offsetY;
      return x0 >= -1 && y0 >= -1 && x1 <= vw + 1 && y1 <= vh + 1;
    });
    expect(fits).toBe(true);
    // 等比：显示宽高之比等于城市宽高之比
    expect(Math.abs(f.displayW / f.displayH - 240 / 320)).toBeLessThan(0.01);
    if (f.displayW <= vw) expect(Math.abs(f.offsetX - (vw - f.displayW) / 2)).toBeLessThanOrEqual(1);
    else {
      expect(f.offsetX).toBeLessThanOrEqual(0);
      expect(f.offsetX + f.displayW).toBeGreaterThanOrEqual(vw);
    }
    if (f.scale >= 2 && Math.floor(f.scale) >= f.scale * 0.9) expect(Number.isInteger(f.scale)).toBe(true);
  });
});

describe("调度员对话框：答过的条目不会被条件重新生成回来", () => {
  it("「司机不够」点了「先这样」后，再次同步同一条不会重新弹出", () => {
    const q = new DialogQueue();
    const make = () => ({
      id: "staff-1",
      kind: "understaffed" as const,
      text: "明晚单多",
      primaryLabel: "去招人",
      secondaryLabel: "先这样",
      onPrimary: vi.fn(),
    });
    q.sync([make()]);
    expect(q.current()?.id).toBe("staff-1");
    q.resolve("secondary");
    q.sync([make()]);
    expect(q.current()).toBeNull();
  });
});

describe("竖长屏：用一整列街区的取景，城市把高度铺满，不露大片郊区", () => {
  it("277×930：城市高度铺满视口（≥98%）", () => {
    const f = computeMapFit(277, 930, 240, 320);
    expect(f.displayH).toBeGreaterThanOrEqual(930 * 0.98);
  });
});

describe("经营看板：核心指标一眼可见，每个都带一句说明", () => {
  it("没跑过夜晚：用户数、司机、现金有值，过程指标显示「—」并提示跑完第一晚", () => {
    const st = makeState({ users: 523 });
    const v = dashboardView(st, tables, reviewOf(st));
    const all = v.sections.flatMap((s) => s.items);
    expect(all.find((m) => m.key === "users")!.value).toBe("523");
    expect(all.find((m) => m.key === "driverHourly")!.value).toBe("—");
    expect(v.scope).toContain("第一晚");
    for (const m of all) expect(m.desc.length, m.key).toBeGreaterThan(8);
  });

  it("跑过几晚：司机时薪 = 司机到手合计 ÷ 在岗小时，按好坏上色", () => {
    const st = makeState();
    st.stat = { ...st.stat, nights: 3, driverPaySum: 3600, driverShifts: 12, workT: 12 * 600, orders: 100, lost: 30 };
    const v = dashboardView(st, tables, reviewOf(st));
    const all = v.sections.flatMap((s) => s.items);
    const hourly = all.find((m) => m.key === "driverHourly")!;
    expect(hourly.value).toBe("¥30/小时"); // 3600 ÷ 120 小时
    expect(hourly.tone).toBe("warn");
    expect(all.find((m) => m.key === "lostRate")!.tone).toBe("bad"); // 30% 丢单
    expect(v.scope).toContain("近 3 晚");
    const sh = document.createElement("div");
    renderDashboardPanel(sh, v, document.createElement("div"));
    expect(sh.querySelectorAll(".dash-card").length).toBe(all.length);
    expect(sh.querySelector('[data-metric="users"] .dash-desc')?.textContent).toContain("客人");
  });
});

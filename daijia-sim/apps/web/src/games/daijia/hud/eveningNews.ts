import type { State } from "../core/api/gen";
import { dayBundle } from "../core/day/dayInfo";

/**
 * 汇总《江城晚报》滚动新闻条（W8 / DS-235，《江城第一》第 5 节）。
 * 覆盖：官司判决、对手倒闭/动态、平台补贴、政策/季节变化。
 */
export function buildEveningNews(st: State): string[] {
  const items: string[] = [];

  // 1. 官司判决
  for (const l of (st.lawsuitLog ?? []).slice(0, 2)) {
    const verdict = l.won
      ? `全身而退（支出 ¥${l.cost}）`
      : `公司担责赔付 ¥${l.payout}`;
    items.push(`【法制·官司判决】第${l.verdictDay}天 ${l.driver}涉诉案宣判：${verdict}`);
  }

  // 2. 对手倒闭/退出/被收购/战役（DS-298）
  for (const r of st.rivals ?? []) {
    if (r.acquired) {
      items.push(`【商界·对手倒闭】同城「${r.name}」资金链断裂退出市场，名下车队与商户已并入夜鹰`);
    } else if (r.retired) {
      items.push(`【商界·对手退出】同城「${r.name}」现金枯竭打崩退出江城代驾市场`);
    } else if (r.inPriceWar) {
      items.push(`【商界·价格战】同城「${r.name}」发动全城价格战，全城代驾散客争夺进入白热化`);
    }
  }

  // 3. 大平台补贴与退潮
  for (const p of (st.platformNews ?? []).slice(0, 3)) {
    items.push(p.startsWith("【") ? p : `【平台·补贴】${p}`);
  }
  if ((st.platformNews ?? []).length === 0) {
    if (st.platformPhase === "subsidy") {
      items.push("【平台·补贴】万象出行江城首月大额发券补贴中，散客单价竞争加剧");
    } else if (st.platformPhase === "ebb") {
      items.push("【平台·退潮】万象出行补贴退潮、抽成上调，熟客与商户回流本土车队");
    }
  }

  // 4. 对手动态（含旧将倒戈、新对手进城、战役开始与结束，DS-298）
  for (const rn of (st.rivalNews ?? []).slice(0, 4)) {
    items.push(rn.startsWith("【") ? rn : `【同行】${rn}`);
  }

  // 5. 节庆与政策：节日来自真实日历（wasm day_info_json 装进 dayBundle），政策冲击是城市事件
  const bundle = (() => {
    try {
      return dayBundle();
    } catch {
      return null;
    }
  })();
  const hol = bundle?.nextHol ?? null;
  if (hol?.name) {
    items.push(`【节庆·预告】${hol.name}临近（${hol.date}），聚餐和散场潮会抬升代驾单量`);
  }
  if (bundle?.view.info.events.includes("policy_shock")) {
    items.push("【政策变化】公务宴请禁酒令叠加交警主干道夜查，商务区单量波动、酒后代驾刚需稳固");
  } else if (items.length === 0) {
    items.push("【江城晚报】交警支队夜间持续查酒驾，全市代驾合规化与责任险关注度上升");
  }

  return items;
}

/** 渲染 HUD 顶部的《江城晚报》滚动新闻条。 */
export function renderEveningNewsTicker(doc: Document, items: string[]): HTMLElement {
  const bar = doc.createElement("div");
  bar.className = "px-panel hud-ticker";
  bar.setAttribute("role", "marquee");
  bar.setAttribute("aria-label", "江城晚报滚动新闻");

  const badge = doc.createElement("span");
  badge.className = "hud-ticker-badge";
  badge.textContent = "江城晚报";

  const viewport = doc.createElement("div");
  viewport.className = "hud-ticker-viewport";

  const track = doc.createElement("div");
  track.className = "hud-ticker-track";

  const joined = items.join("   ·   ");
  const span1 = doc.createElement("span");
  span1.textContent = joined;
  const span2 = doc.createElement("span");
  span2.textContent = `   ·   ${joined}`;
  span2.setAttribute("aria-hidden", "true");

  track.append(span1, span2);
  viewport.append(track);
  bar.append(badge, viewport);
  return bar;
}

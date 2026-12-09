// W6（DS-227）：平台与联盟面板（万象出行阶段/新闻、连横跨界渠道、合纵结盟与吞并收购）。

import type { State } from "../core/api/gen";
import { acquireCost, allianceGate, allyDoneRate, channelGate } from "../core/day/platform";
import type { Tables } from "../core/day/tables";
import { svgIcon } from "../../../../platform/web/src/ui/icons";

export interface PlatformPanelCallbacks {
  onSignChannel: (channel: string) => void;
  onFormAlliance: (rivalId: string) => void;
  onBreakAlliance: (rivalId: string) => void;
  onAcquireRival: (rivalId: string) => void;
  onClose: () => void;
}

function makeHeader(doc: Document, titleText: string, onClose: () => void): HTMLElement {
  const head = doc.createElement("div");
  head.className = "hud-panel-head";
  const rib = doc.createElement("span");
  rib.className = "px-ribbon";
  rib.textContent = titleText;
  const close = doc.createElement("button");
  close.type = "button";
  close.className = "hud-panel-close";
  close.setAttribute("aria-label", "关闭");
  close.textContent = "×";
  close.addEventListener("click", onClose);
  head.append(rib, close);
  return head;
}

export function renderPlatformPanel(
  sheet: HTMLElement,
  st: State,
  tables: Pick<Tables, "channels" | "alliance">,
  cb: PlatformPanelCallbacks,
): void {
  const { fee: ALLIANCE_FEE, acquireCashThreshold: ACQUIRE_CASH_THRESHOLD } = tables.alliance;
  const doc = sheet.ownerDocument;
  sheet.className = "sheet px-panel hud-overlay-panel";
  sheet.replaceChildren();
  sheet.append(makeHeader(doc, "平台与联盟", cb.onClose));

  const body = doc.createElement("div");
  body.className = "hud-panel-body";

  // 1. 万象出行大平台阶段与新闻
  const platCard = doc.createElement("div");
  platCard.className = "px-panel ops-card";
  platCard.append(svgIcon("horn", 24));
  const platInfo = doc.createElement("div");
  platInfo.className = "ops-info";
  const platTitle = doc.createElement("div");
  platTitle.className = "ops-name";
  const phaseTag =
    st.platformPhase === "subsidy"
      ? "万象出行 · 补贴期"
      : st.platformPhase === "ebb"
        ? "万象出行 · 退潮期"
        : "万象出行 · 尚未进城";
  platTitle.textContent = phaseTag;
  const platDesc = doc.createElement("div");
  platDesc.className = "ops-desc";
  platDesc.textContent =
    st.platformPhase === "subsidy"
      ? "补贴发券中：散客单下降 20–40%，保底时薪挖角司机。"
      : st.platformPhase === "ebb"
        ? "补贴退潮：平台抽成上调，散客单与司机商户正在回流。"
        : "预计第 8 周（第 50 晚）进军江城，提前布局连横/合纵。";
  platInfo.append(platTitle, platDesc);
  for (const line of (st.platformNews ?? []).slice(0, 2)) {
    const n = doc.createElement("div");
    n.className = "ops-desc";
    n.textContent = line;
    platInfo.append(n);
  }
  platCard.append(platInfo);

  body.append(platCard);

  // 2. 连横：跨界渠道合作
  const chHead = doc.createElement("div");
  chHead.className = "ops-name";
  chHead.textContent = "连横 · 跨界渠道合作";
  body.append(chHead);
  const chGate = channelGate(st, tables);
  if (!chGate.unlocked) {
    const lock = doc.createElement("div");
    lock.className = "ops-desc";
    lock.dataset.gate = "channels";
    lock.textContent = `🔒 渠道合作未解锁：${chGate.hint}`;
    body.append(lock);
  }

  const chList = doc.createElement("div");
  chList.className = "ops-list";
  const signedChannels = new Set(st.channelPartners ?? []);
  for (const ch of tables.channels) {
    const row = doc.createElement("div");
    row.className = "px-panel ops-card";
    row.append(svgIcon("shop", 22));
    const info = doc.createElement("div");
    info.className = "ops-info";
    const nm = doc.createElement("div");
    nm.className = "ops-name";
    nm.textContent = ch.name;
    const ds = doc.createElement("div");
    ds.className = "ops-desc";
    ds.textContent = `${ch.desc}（签约费 ¥${ch.cost}）`;
    info.append(nm, ds);
    row.append(info);

    const btn = doc.createElement("button");
    btn.type = "button";
    const isSigned = signedChannels.has(ch.key);
    btn.className = isSigned ? "px-btn-sec" : "px-btn";
    btn.dataset.action = `sign-channel-${ch.key}`;
    btn.disabled = isSigned || !chGate.unlocked || st.cash < ch.cost;
    btn.textContent = isSigned ? "已签约" : `签约 ¥${ch.cost}`;
    btn.addEventListener("click", () => cb.onSignChannel(ch.key));
    row.append(btn);
    chList.append(row);
  }
  body.append(chList);

  // 3. 合纵与吞并：同城对手
  const rvHead = doc.createElement("div");
  rvHead.className = "ops-name";
  rvHead.textContent = "合纵结盟与吞并";
  body.append(rvHead);
  const alGate = allianceGate(st, tables);
  if (!alGate.unlocked) {
    const lock = doc.createElement("div");
    lock.className = "ops-desc";
    lock.dataset.gate = "alliance";
    lock.textContent = `🔒 结盟与收购未解锁：${alGate.hint}`;
    body.append(lock);
  }

  const rvList = doc.createElement("div");
  rvList.className = "ops-list";
  for (const r of st.rivals ?? []) {
    const row = doc.createElement("div");
    row.className = "px-panel ops-card";
    row.append(svgIcon("trophy", 22));

    const info = doc.createElement("div");
    info.className = "ops-info";
    const nm = doc.createElement("div");
    nm.className = "ops-name";
    nm.textContent = `${r.name} · 份额 ${Math.round(r.share * 100)}%`;
    const ds = doc.createElement("div");
    ds.className = "ops-desc";
    if (r.acquired) {
      ds.textContent = "已被我司吞并收购，司机与商户合同已并入。";
    } else if (r.allied) {
      ds.textContent = `盟友中 · ★${(r.rating / 10).toFixed(1)} · 司机 ${r.drivers} 人 · 溢出单每晚最多接 ${r.drivers * tables.alliance.overflowCapPerDriver} 张，完单约 ${Math.round(allyDoneRate(r.rating, tables) * 100)}%，分账 ${Math.round(tables.alliance.overflowSplitRate * 100)}%`;
    } else {
      const canAcq = r.cash <= ACQUIRE_CASH_THRESHOLD;
      ds.textContent = `★${(r.rating / 10).toFixed(1)} · 现金 ¥${r.cash} · 司机 ${r.drivers} 人（结盟后完单约 ${Math.round(allyDoneRate(r.rating, tables) * 100)}%） · 签约 ${r.signedZones.length} 商圈${canAcq ? "（现金流断裂，可收购！）" : `（现金 <= ¥${ACQUIRE_CASH_THRESHOLD} 可收购）`}`;
    }
    info.append(nm, ds);
    row.append(info);

    if (!r.acquired) {
      const actions = doc.createElement("div");
      actions.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;justify-content:flex-end";
      if (r.allied) {
        const brk = doc.createElement("button");
        brk.type = "button";
        brk.className = "px-btn-sec";
        brk.dataset.action = `break-alliance-${r.id}`;
        brk.textContent = "解约";
        brk.addEventListener("click", () => cb.onBreakAlliance(r.id));
        actions.append(brk);
      } else {
        const ally = doc.createElement("button");
        ally.type = "button";
        ally.className = "px-btn";
        ally.dataset.action = `form-alliance-${r.id}`;
        ally.disabled = !alGate.unlocked || st.cash < ALLIANCE_FEE;
        ally.textContent = `结盟 ¥${ALLIANCE_FEE}`;
        ally.addEventListener("click", () => cb.onFormAlliance(r.id));
        actions.append(ally);
      }
      if (r.cash <= ACQUIRE_CASH_THRESHOLD) {
        const cost = acquireCost(r, tables);
        const acq = doc.createElement("button");
        acq.type = "button";
        acq.className = "px-btn";
        acq.dataset.action = `acquire-rival-${r.id}`;
        acq.disabled = !alGate.unlocked || st.cash < cost;
        acq.textContent = `收购 ¥${cost}`;
        acq.addEventListener("click", () => cb.onAcquireRival(r.id));
        actions.append(acq);
      }
      row.append(actions);
    }
    rvList.append(row);
  }
  body.append(rvList);

  sheet.append(body);
}

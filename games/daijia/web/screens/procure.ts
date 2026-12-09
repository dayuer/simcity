// 采购页签的内容：系统 / 装备（商品卡）/ 司机（招人、培训、休息、不接偏远单、等级抽成、电动车、招募广告）。
// 数据全部来自 procureView（core/day/procureView.ts），说明文字照网页版「车行」面板。

import type { Command, State } from "../core/api/gen";
import { procureView, type ProcureItem, type ProcureView } from "../core/day/procureView";
import type { Tables } from "../core/day/tables";
import { lockStageTxt, unlockCh } from "../core/day/unlock";
import { COLOR, FONT, LABEL_BG } from "../../../../platform/web/src/ui/theme";
import { button, segmented, shopCard, toggleRow } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { fmtYuan } from "./format";

export const SHOP_SUBS = ["系统", "装备", "司机"] as const;

export interface ProcureUi {
  hire: { deposit: boolean; training: boolean };
}

export interface ProcureActions {
  /** 不需要确认的命令（休息、偏远、抽成、电动车）。 */
  onCmd: (cmd: Command) => void;
  /** 花钱的命令：调用方先做 lowCashWarning，再决定直接发还是弹确认。name 用于提醒文字。 */
  onBuy: (cmd: Command, name: string, cost: number) => void;
  onHireOpt: (key: "deposit" | "training") => void;
}

const note = (text: string, size = 12): UiNode => ({ text, maxLines: 6, pad: 6, style: { fill: LABEL_BG, color: COLOR.dim, size } });
const section = (title: string): UiNode => ({ text: title, pad: 6, style: { fill: LABEL_BG, color: COLOR.amber, size: 16, font: FONT.disp } });

export function procureBody(st: State, tables: Tables, sub: number, ui: ProcureUi, act: ProcureActions): UiNode[] {
  const v = procureView(st, tables);
  if (sub === 0) return [...itemCards(v.systems, st, tables, act), ...staffCards(v, act)];
  if (sub === 1) return itemCards(v.equipment, st, tables, act);
  return driverBody(st, tables, v, ui, act);
}

/**
 * 商品卡。解锁看**阶段**（`st.ch + 1 >= 该装备开放的章节`），和 sim 的 `up_open_at_ch` 一致——
 * `procureView.lockedDay` 是按天算的旧口径，第 1 天会把还没到阶段的装备显示成能买，点了命令却被 sim 以 op_locked 拒绝。
 */
function itemCards(items: ProcureItem[], st: State, tables: Tables, act: ProcureActions): UiNode[] {
  return items.map((item) => {
    const reqCh = unlockCh(tables, "ups", item.key);
    const shut = !item.owned && st.ch + 1 < reqCh;
    const state = item.owned ? "owned" : shut ? "locked" : !item.affordable || item.cost <= 0 ? "poor" : "buy";
    return shopCard({
      id: `up-${item.key}`,
      title: item.n,
      desc: item.d,
      state,
      priceText: item.freeNote ?? fmtYuan(item.cost),
      lockText: lockStageTxt(reqCh),
      recommended: item.recommended,
      onBuy: () => act.onBuy({ type: "buyUpgrade", key: item.key }, item.n, item.cost),
    });
  });
}

/**
 * 系统页下半：司管卡（开岗 / 再雇 / 辞退）和客服卡（步进器）。数据来自 procureView.staff / cs，
 * 价格和管理半径全部读 tables.staff。点花钱的按钮走 onBuy，由调用方做买前提醒。
 */
function staffCards(v: ProcureView, act: ProcureActions): UiNode[] {
  const m = v.staff;
  const c = v.cs;
  const y = fmtYuan;
  const mLine = m.lockedDay !== null
    ? `第 ${m.lockedDay} 天开放`
    : m.lockedStage !== null
      ? lockStageTxt(m.lockedStage)
      : !m.post
        ? "还没开岗"
        : `司管 ${m.managers} 人 · 管 ${m.cover} 人 / 车队 ${m.fleet} 人${m.uncovered > 0 ? `（${m.uncovered} 人没人管）` : ""}`;
  const mSub = m.post
    ? `再雇一名 ${y(m.hireCost)} · 每晚 ${y(m.wage)}/人（每名管 ${m.span} 人）。`
    : `开岗一次性 ${y(m.setupCost)}（含第 1 名司管）；每名司管管 ${m.span} 人，每晚 ${y(m.wage)}。`;
  const mBtns: UiNode[] = [];
  if (m.lockedDay === null && m.lockedStage === null) {
    if (!m.post) {
      mBtns.push(button({ id: "open-manager-post", text: `开岗 ${y(m.setupCost)}`, primary: true, grow: 1, w: 0, disabled: !m.canOpen, onTap: () => act.onBuy({ type: "buyUpgrade", key: "manager" }, "开设司管岗位", m.setupCost) }));
    } else {
      mBtns.push(
        button({ id: "hire-manager", text: `再雇一名 ${y(m.hireCost)}`, primary: true, grow: 1, w: 0, disabled: !m.canHire, onTap: () => act.onBuy({ type: "hireManager" }, "再雇一名司管", m.hireCost) }),
        button({ id: "fire-manager", text: "辞退一名", grow: 1, w: 0, disabled: !m.canFire, onTap: () => act.onCmd({ type: "fireManager" }) }),
      );
    }
  }
  return [
    section("人力（每晚都要养）"),
    {
      id: "staff-manager",
      dir: "col",
      gap: 6,
      pad: 12,
      style: { look: "panel" },
      children: [
        { text: "司管", style: { color: COLOR.text, size: 15, font: FONT.disp } },
        { text: mLine, maxLines: 3, style: { color: m.uncovered > 0 ? COLOR.amber : COLOR.green, size: 13 } },
        note(mSub),
        ...(mBtns.length ? [{ dir: "row", gap: 8, children: mBtns } as UiNode] : []),
      ],
    },
    {
      id: "staff-cs",
      dir: "col",
      gap: 6,
      pad: 12,
      style: { look: "panel" },
      children: [
        { text: "客服", style: { color: COLOR.text, size: 15, font: FONT.disp } },
        { text: `客服 ${c.count} 人 · 每晚能办 ${c.capacity} 件 · 近 7 晚日均 ${c.avg7.toFixed(1)} 件 · 积压 ${c.backlog} 件`, maxLines: 3, style: { color: c.backlog > 0 ? COLOR.red : COLOR.green, size: 13 } },
        note(`老板自己办 ${c.bossCases} 件/晚 · 每名客服每晚 ${y(c.wage)}（招聘费 ${y(c.hireCost)}）。`),
        {
          dir: "row",
          gap: 8,
          align: "center",
          justify: "end",
          children: [
            stepBtn("cs-less", "−", !c.canRemove, () => act.onCmd({ type: "setCs", n: c.count - 1 })),
            { id: "cs-count", text: String(c.count), w: 40, style: { color: COLOR.text, size: 18, font: FONT.num, textAlign: "center" } },
            stepBtn("cs-more", "+", !c.canAdd, () => act.onBuy({ type: "setCs", n: c.count + 1 }, "加一名客服", c.hireCost)),
          ],
        },
      ],
    },
  ];
}

/** 一行「标签 + 人数 + 右侧控件」。 */
const groupRow = (label: string, count: string | null, extra: UiNode[], id?: string): UiNode => ({
  id,
  dir: "row",
  gap: 8,
  pad: 10,
  align: "center",
  style: { look: "panel" },
  children: [
    { text: label, style: { color: COLOR.text, size: 14, font: FONT.disp } },
    ...(count ? [{ text: count, style: { color: COLOR.green, size: 13, font: FONT.num } } as UiNode] : []),
    { grow: 1 },
    ...extra,
  ],
});

const stepBtn = (id: string, text: string, disabled: boolean, onTap: () => void): UiNode => ({
  id,
  text,
  w: 48,
  h: 40,
  pad: 8,
  disabled,
  onTap: disabled ? undefined : onTap,
  style: { look: "secondary", color: COLOR.text, size: 20, font: FONT.disp, textAlign: "center" },
});

function driverBody(st: State, tables: Tables, v: ProcureView, ui: ProcureUi, act: ProcureActions): UiNode[] {
  const out: UiNode[] = [note(v.driverSummary, 13)];

  // 招司机
  out.push({
    dir: "col",
    gap: 8,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: `招司机 · 现有 ${st.drivers.length} 人`, style: { color: COLOR.amber, size: 16, font: FONT.disp } },
      note(v.staffHint),
      { text: v.retention.line, maxLines: 4, style: { color: v.retention.tone === "bad" ? COLOR.red : v.retention.tone === "good" ? COLOR.green : COLOR.dim, size: 12 } },
      toggleRow({ id: "opt-deposit", title: "收押金 ¥300 / 免押", desc: "收押金离职少（进负债，离职退还），不勾选则免押。", on: ui.hire.deposit, onTap: () => act.onHireOpt("deposit") }),
      toggleRow({ id: "opt-training", title: "培训一晚 +0.1 星", desc: "招人慢：该司机第一晚不上线，服务星 +0.1。", on: ui.hire.training, onTap: () => act.onHireOpt("training") }),
      {
        dir: "row",
        gap: 8,
        children: [
          button({
            id: "hire-novice",
            text: `招新手 ${fmtYuan(v.hireCost)}`,
            primary: true,
            grow: 1,
            w: 0,
            disabled: !v.canHire,
            onTap: () => act.onBuy({ type: "hire", senior: false, deposit: ui.hire.deposit, training: ui.hire.training }, "招一个司机", v.hireCost),
          }),
          button({
            id: "hire-senior",
            text: `招老手 ${fmtYuan(v.seniorCost)}`,
            primary: true,
            grow: 1,
            w: 0,
            disabled: !v.canHireSenior,
            onTap: () => act.onBuy({ type: "hire", senior: true, deposit: ui.hire.deposit, training: ui.hire.training }, "招一个熟手司机", v.seniorCost),
          }),
        ],
      },
      note("老手 = ★4.85 即战力，能接 VIP 长途；新手从低星起步。"),
      note(v.retention.recruitHint),
      button({
        id: "recruit-ad",
        text: `招募广告：投 ${v.retention.recruitNights} 晚 ${fmtYuan(v.retention.recruitCost)}`,
        disabled: !v.retention.canRecruit,
        onTap: () => act.onBuy({ type: "recruitAd" }, `投招募广告（${v.retention.recruitNights} 晚）`, v.retention.recruitCost),
      }),
    ],
  });

  // 人头：新手 / 老手 / 休息 / 不接偏远单
  out.push(
    groupRow("新手", `${v.novices.count} 人 ${v.novices.avgStars}`, [
      button({
        id: "train-one",
        text: "培训一个 ¥300",
        w: 176,
        h: 40,
        disabled: !v.canTrain,
        onTap: () => {
          if (v.trainTargetId !== null) act.onBuy({ type: "train", driver: v.trainTargetId }, "培训司机", 300);
        },
      }),
    ]),
    groupRow("老手", `${v.veterans.count} 人 ${v.veterans.avgStars}`, []),
    groupRow("今晚休息", `${v.restCount} 人`, [
      stepBtn("rest-less", "−", v.backNextId === null, () => act.onCmd({ type: "setShift", driver: v.backNextId!, off: false })),
      stepBtn("rest-more", "+", v.restNextId === null, () => act.onCmd({ type: "setShift", driver: v.restNextId!, off: true })),
    ]),
    groupRow("不接偏远单", `${v.noRemoteCount} 人`, [
      stepBtn("remote-less", "−", v.remoteBackId === null, () => act.onCmd({ type: "setDriverNoRemote", driver: v.remoteBackId!, on: false })),
      stepBtn("remote-more", "+", v.noRemoteNextId === null, () => act.onCmd({ type: "setDriverNoRemote", driver: v.noRemoteNextId!, on: true })),
    ]),
    note(`士气太低的司机会离职；歇一晚士气 +8（保险按单从司机收入扣，不出工就不扣）。老手 = ★4.85 以上，能接 VIP 长途。不接偏远单：超过 ${v.remoteKm} 公里的单不派给他。`),
  );

  // 等级与按等级抽成
  out.push(section("司机等级"), note(v.tierSummary, 13), note("按等级抽成（低等级可高抽成，高等级可降抽留人）"));
  for (const tt of v.tierTakes) {
    out.push({
      dir: "col",
      gap: 4,
      pad: 8,
      style: { fill: COLOR.panel2 },
      children: [
        { text: tt.name, style: { color: COLOR.text, size: 13, font: FONT.disp } },
        segmented({
          id: `tiertake-${tt.tier}`,
          options: v.takes.map((tk) => ({ label: tk.n, active: tt.takeIdx === tk.i, disabled: tk.disabled })),
          onPick: (i) => act.onCmd({ type: "setTierTake", tier: tt.tier, i }),
        }),
      ],
    });
  }

  // 电动车
  out.push({
    dir: "col",
    gap: 6,
    pad: 12,
    style: { look: "panel" },
    children: [
      { text: `电动车（${v.ebikeCount}/${v.driverCount} 人已有）`, style: { color: COLOR.text, size: 15, font: FONT.disp } },
      note(`车价 ¥${v.ebikePrice}，司机自购后公司抽佣 ¥${v.ebikeComm}/台（骑行 +35%）`),
      button({
        id: "ebike-btn",
        text: v.canRecommendEbike ? "推荐电动车" : "全员已有车",
        primary: true,
        disabled: !v.canRecommendEbike,
        onTap: () => act.onCmd({ type: "recommendEbike", force: false }),
      }),
    ],
  });
  return out;
}

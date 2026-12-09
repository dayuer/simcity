// 白天界面的根：晨报页（复盘 / BUFF / 章节开场 / 晨间卡）或两个独立阶段界面：
//   1. 白天主界面（!panelOpen）：顶栏 + 状态条 + 通透城市底图（可叠待拍板）+ 底部「经营 / 开工」；
//   2. 经营面板（panelOpen）：顶栏 + 状态条 + 返回栏 + 滚动卡片/详情 + 底部「经营 / 采购 / 战报」页签。

import type { Review } from "../core/api/gen";
import { morningView } from "../core/day/morningView";
import { buildLawsuitDialogItems } from "../core/day/lawsuit";
import { buildDriverDialogItems } from "../core/day/driverEvents";
import { competitionView } from "../core/day/competitionView";
import { caseBacklog } from "../core/day/tables";
import { dayBundle } from "../core/day/dayInfo";
import { headlineBar, headlinesOf } from "../hud/headlineBar";
import type { DaySession } from "../core/day/session";
import type { DialogItem } from "../core/dialog";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";
import { button, dialog, tabBar, toast } from "../../../../platform/web/src/ui/widgets";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { morningScreen } from "./morning";
import { fmtYuan } from "./format";
import { backBar, hubBody, hubCards } from "./hub";
import { reportBody } from "./report";
import { manageBody } from "./manage";
import { procureBody } from "./procure";
import type { Command } from "../core/api/gen";

/** 顶栏日期：江城纪年（「江城二年 五月二日」，农历和星期放不下就不放）；日历包没装（单测）时退回天数。 */
function dayLabel(day: number): string {
  try {
    return dayBundle().view.date.split("（")[0]!.trim();
  } catch {
    return `第${day}天`;
  }
}

export interface DayUi {
  tab: number;
  /** 是否展开经营面板（经营 / 采购 / 战报）；false 或缺省时显示白天主界面（城市地图 + 经营 / 开工）。 */
  panelOpen?: boolean;
  /** 刘海 / 胶囊按钮下沿。 */
  top: number;
  /** 底部安全区高度（如 iPhone Home 条，缺省 0）。 */
  bottom?: number;
  /** 顶栏显示的现金（NumberTween 的当前值，不是存档值，这样数字能跳动）。 */
  cash: number;
  company?: string | null;
  toast: string | null;
  scrollY: (id: string) => number;
  /** 经营 / 采购页签下当前的详情页下标；-1 = 首页（卡片入口）。 */
  manageSub: number;
  shopSub: number;
  reportSub: number;
  /** 招人时的两个选项（押金、培训）。 */
  hire: { deposit: boolean; training: boolean };
  /** 买前确认对话框（钱刚够买、买完不够付今晚固定开销时）。 */
  confirm: { title: string; body: string; yesText?: string; noText?: string } | null;
  /** 文字输入框（改公司名）：value 是当前输入的草稿。 */
  prompt?: { title: string; body: string; value: string } | null;
  /** 复盘卡的数据（wasm review_json 的解析结果；调用方算好带进来，历史线任务 8）。 */
  review?: unknown | null;
}

export interface DayActions {
  onPick: (i: number) => void;
  onBuff: (i: number) => void;
  /** 终局后重开一局。 */
  onReset?: () => void;
  onTab: (i: number) => void;
  /** 从白天主界面点「经营」打开经营面板。 */
  onOpenPanel?: () => void;
  /** 从经营面板首页点「返回」回到白天主界面。 */
  onClosePanel?: () => void;
  /** 点「开工」：开夜。 */
  onNight: () => void;
  onManageSub: (i: number) => void;
  onShopSub: (i: number) => void;
  onReportSub: (i: number) => void;
  /** 点「改名」：弹输入框。 */
  onRename: () => void;
  /** 输入框的确定 / 取消。 */
  onPrompt: (ok: boolean) => void;
  onHireOpt: (key: "deposit" | "training") => void;
  /** 不需要确认的命令。 */
  onCmd: (cmd: Command) => void;
  /** 花钱的命令：由调用方做买前提醒。 */
  onBuy: (cmd: Command, name: string, cost: number) => void;
  /** 买前确认对话框的回答。 */
  onConfirm: (yes: boolean) => void;
}

export const TAB_LABELS = ["经营", "采购", "战报"];

export { fmtYuan };

export function dayRoot(session: DaySession, ui: DayUi, act: DayActions): UiNode {
  const st = session.state;
  const message = ui.toast ?? session.lastError;
  const overlay = message ? [toast(message)] : [];

  const confirmDlg: UiNode[] = ui.confirm
    ? [
        dialog({
          title: ui.confirm.title,
          body: ui.confirm.body,
          buttons: [
            { id: "confirm-yes", text: ui.confirm.yesText ?? "还是要买", primary: true, onTap: () => act.onConfirm(true) },
            { id: "confirm-no", text: ui.confirm.noText ?? "先不买", onTap: () => act.onConfirm(false) },
          ],
        }),
      ]
    : [];

  if (session.screen.k !== "manage") {
    const v = morningView(st, session.tables, (ui.review as Review | null) ?? null, st.prevM, session.chronicleSeen);
    const hl = ((): string[] => {
      try {
        return headlinesOf(dayBundle().view);
      } catch {
        return [];
      }
    })();
    const page = morningScreen(v, { top: ui.top, headlines: hl, scrollY: ui.scrollY("morning-scroll"), onPick: act.onPick, onBuff: act.onBuff, onReset: act.onReset });
    return { ...page, children: [...(page.children ?? []), ...overlay, ...confirmDlg] };
  }

  const isPanel = !!ui.panelOpen;
  let body: UiNode[] = [];
  let header: UiNode[] = [];
  let tabPick = act.onTab;
  if (isPanel) {
    const sub = [ui.manageSub, ui.shopSub, ui.reportSub][ui.tab] ?? -1;
    const setSub = [act.onManageSub, act.onShopSub, act.onReportSub][ui.tab] ?? (() => {});
    const cards = hubCards(ui.tab, st, session.tables, { company: ui.company });
    if (sub < 0 || sub >= cards.length) {
      header = [backBar(TAB_LABELS[ui.tab] ?? "经营", () => act.onClosePanel?.())];
      body = hubBody(cards, setSub);
    } else {
      header = [backBar(cards[sub]!.title, () => setSub(-1))];
      body =
        ui.tab === 0
          ? manageBody(st, session.tables, sub, { onCmd: act.onCmd })
          : ui.tab === 1
            ? procureBody(st, session.tables, sub, { hire: ui.hire }, { onCmd: act.onCmd, onBuy: act.onBuy, onHireOpt: act.onHireOpt })
            : reportBody(sub, st, session.tables, { company: ui.company ?? null }, { onRename: act.onRename, onCmd: act.onCmd });
      // 点已高亮的页签：回到该页签的首页
      tabPick = (i) => (i === ui.tab ? setSub(-1) : act.onTab(i));
    }
  }
  // 小周白天待办队列：跨周官司三选一 + 6 类司机情绪/管理事件（补齐 Web 端核心白天交互闭环）
  const todoItems: DialogItem[] = [
    ...buildLawsuitDialogItems(st, (choice) => act.onCmd({ type: "lawsuit", choice }), session.tables),
    ...buildDriverDialogItems(st, (kind, choice, driverId) =>
      act.onCmd({ type: "resolveDriverEvent", kind, choice, driver_id: driverId ?? null }),
    ),
  ];
  const atTabHome = !isPanel || [ui.manageSub, ui.shopSub, ui.reportSub][ui.tab] === -1;
  const todoCard: UiNode[] =
    todoItems.length > 0 && atTabHome
      ? (() => {
          const item = todoItems[0]!;
          const btns: UiNode[] = [];
          if (item.primaryLabel && item.onPrimary) {
            btns.push(button({ id: "todo-0", text: item.primaryLabel, primary: true, h: 40, size: 13, onTap: item.onPrimary }));
          }
          if (item.secondaryLabel && item.onSecondary) {
            btns.push(button({ id: "todo-1", text: item.secondaryLabel, h: 40, size: 13, onTap: item.onSecondary }));
          }
          if (item.tertiaryLabel && item.onTertiary) {
            btns.push(button({ id: "todo-2", text: item.tertiaryLabel, h: 40, size: 13, onTap: item.onTertiary }));
          }
          return [
            {
              id: "day-todo-card",
              dir: "col",
              gap: 8,
              pad: 12,
              style: { look: "panel", fill: "#231e3a" },
              children: [
                {
                  dir: "row",
                  gap: 8,
                  align: "center",
                  children: [
                    { w: 20, h: 20, icon: "xiaozhou" },
                    { text: `${item.speaker ?? "调度员 小周"} · 待拍板（${todoItems.length}）`, grow: 1, maxLines: 1, style: { color: item.urgent ? COLOR.red : COLOR.amber, size: 14, font: FONT.disp } },
                  ],
                },
                { text: item.text, maxLines: 6, style: { color: COLOR.text, size: 13 } },
                ...(item.defaultHint ? [{ text: item.defaultHint, maxLines: 2, style: { color: COLOR.dim, size: 11 } } as UiNode] : []),
                { dir: "col", gap: 6, children: btns },
              ],
            } as UiNode,
          ];
        })()
      : [];

  const comp = competitionView(st, session.tables);
  const backlog = caseBacklog(st);
  const threatColor = comp.level === "high" ? COLOR.red : comp.level === "mid" ? COLOR.amber : COLOR.teal;

  const topNodes: UiNode[] = [
    // 刘海 / 胶囊那块安全区：要不透明并排在页面内容之后（z:1），不然内容滚上去会从顶栏上方漏出来（M4 总览的「遮罩法」）
    { id: "safe-top", h: ui.top, z: 1, style: { fill: COLOR.ink } },
    {
      id: "topbar",
      dir: "row",
      h: 52,
      pad: 8,
      align: "center",
      gap: 6,
      z: 1,
      style: { fill: COLOR.ink },
      children: [
        { text: ui.company || "未命名公司", grow: 1, maxLines: 1, style: { color: COLOR.amber, size: 18, font: FONT.disp } },
        { text: dayLabel(st.day), maxLines: 1, style: { color: COLOR.dim, size: 12 } },
        { w: 14, h: 14, icon: "coin" },
        { text: fmtYuan(ui.cash), style: { color: COLOR.green, size: 13, font: FONT.num } },
      ],
    },
    {
      id: "status-strip",
      dir: "row",
      h: 28,
      pad: 6,
      gap: 10,
      align: "center",
      z: 1,
      style: { fill: "#131628" },
      children: [
        { dir: "row", gap: 3, align: "center", children: [{ w: 12, h: 12, icon: "star" }, { text: (st.rating / 10).toFixed(1), style: { color: COLOR.amber, size: 11, font: FONT.num } }] },
        { text: `司机 ${st.drivers.length}`, style: { color: COLOR.text, size: 11 } },
        { text: comp.badge, grow: 1, maxLines: 1, style: { color: threatColor, size: 11, textAlign: "right" } },
        ...(backlog > 0 ? [{ text: `积压${backlog}`, style: { color: COLOR.red, size: 11 } } as UiNode] : []),
      ],
    },
    // 当天的时代头条（era；有头条才占位，任务 17）
    ...((): UiNode[] => {
      try {
        const bar = headlineBar(headlinesOf(dayBundle().view));
        return bar ? [bar] : [];
      } catch {
        return [];
      }
    })(),
  ];
  const safeBottom = (fill: string): UiNode[] =>
    (ui.bottom ?? 0) > 0 ? [{ id: "safe-bottom", h: ui.bottom, z: 1, style: { fill } }] : [];
  const promptDlg: UiNode[] = ui.prompt
    ? [
        dialog({
          title: ui.prompt.title,
          body: `${ui.prompt.body}\n\n「${ui.prompt.value || " "}」`,
          buttons: [
            { id: "prompt-ok", text: "确定", primary: true, onTap: () => act.onPrompt(true) },
            { id: "prompt-cancel", text: "取消", onTap: () => act.onPrompt(false) },
          ],
        }),
      ]
    : [];

  const mainContent: UiNode[] = isPanel
    ? [
        ...header,
        { id: "page-scroll", dir: "col", grow: 1, gap: 10, pad: 16, scroll: { y: ui.scrollY("page-scroll") }, style: { fill: "rgba(12,13,24,0.2)" }, children: [...todoCard, ...body] },
        { ...tabBar({ id: "tabs", labels: TAB_LABELS, active: ui.tab, onPick: tabPick }), z: 1, style: { fill: COLOR.ink } },
        ...safeBottom(COLOR.ink),
      ]
    : [
        // 白天主界面：不铺暗幕，保留完整动态城市底图；有待办时靠下浮显，底部只有「经营」与「开工」
        { id: "home-stage", dir: "col", grow: 1, justify: "end", pad: 16, children: todoCard },
        { id: "home-bar-sep", h: 1, z: 1, style: { fill: "#2a3052" } },
        {
          id: "home-actions",
          dir: "row",
          w: "fill",
          pad: 12,
          gap: 12,
          z: 1,
          style: { fill: "#131628" },
          children: [
            button({ id: "open-panel", text: "经营", w: 0, grow: 1, h: 48, size: 18, onTap: () => act.onOpenPanel?.() }),
            button({ id: "to-night", text: "开工", w: 0, grow: 1, h: 48, size: 18, primary: true, onTap: act.onNight }),
          ],
        },
        ...safeBottom("#131628"),
      ];

  return {
    id: "day",
    dir: "col",
    w: "fill",
    h: "fill",
    // 整屏不铺底色：下面是动起来的城市地图（小游戏白天背景）。顶栏、页签栏不透明（遮住滚动溢出），卡片本身不透明
    children: [
      ...topNodes,
      ...mainContent,
      ...overlay,
      ...confirmDlg,
      ...promptDlg,
    ],
  };
}

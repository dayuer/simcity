// 早晨卡片的视图模型（纯函数，网页版和小游戏共用）。画面由各自的界面层负责。
// 历史线任务 8：复盘卡的指标来自 sim 的 review_json（客户端不再自己算口径副本）。
import type { MorningCard, Review, State } from "../api/gen";
import { gameConfig } from "../simConfig";
import { CARD_TEXT, OPENING_TEXT, metricFmt, milestoneAt, type CardCtx, type Tables } from "./tables";

export interface CardView {
  kind: "card" | "chapterIntro" | "review" | "chronicle" | "jump" | "bankrupt" | "buff";
  /** 卡片上的小字副标题（原型的 <p class="sub">）。 */
  sub: string;
  title: string;
  text: string;
  /** 卡片 / 开场 / 复盘 / 跳年 / 倒闭的选项；BUFF 是三张小卡。 */
  options: string[] | null;
  buffs: { k: string; n: string; d: string; layers: number }[] | null;
  /** 复盘卡的指标行；跳年页的结转明细也用这个形状（v=之后，prev=之前）。 */
  metrics: { key: string; n: string; v: string; d: string; prev: string | null; met?: boolean }[] | null;
  /** 章节开场的目标提示框文字。 */
  goalBox: string | null;
  /** 复盘卡的一句话复盘。 */
  lesson: string | null;
  /** 卡片附带的运营手段说明（原型 <div class="fc">）。 */
  opBox: { n: string; d: string } | null;
}

function cardCtx(st: State, tables: Tables): CardCtx {
  return {
    users: st.users,
    takeName: tables.takes[st.take].n,
    driverCount: st.drivers.length,
  };
}

function poolCardView(st: State, tables: Tables, i: number): { t: string; d: string; a: string[] } {
  const def = tables.cards[i];
  const ctx = cardCtx(st, tables);
  const tx = def.op ? CARD_TEXT[def.op] : def.k ? CARD_TEXT[def.k] : null;
  if (tx) return { t: tx.t, d: tx.d(ctx), a: tx.a };
  return { t: "一张卡", d: "", a: ["好", "算了"] };
}

/** 现在这一屏该显示什么卡（配合 flow.ts 的 screenFor 用）。
 *  review 是 wasm review_json 的解析结果（调用方取），复盘卡的指标和评级只认它。 */
export function morningView(
  st: State,
  tables: Tables,
  review: Review | null,
  prevMetrics: Record<string, number> | null,
  /** 大事记页看过没有（会话内标记；默认看过——只有主流程会在第 5 章通关后传 false，任务 20）。 */
  chronicleSeen = true,
): CardView {
  const chDef = st.ch < tables.chapters.length ? tables.chapters[st.ch] : null;

  if (st.bankrupt && !st.chDone) {
    const inChapter = st.ch < tables.chapters.length;
    return {
      kind: "bankrupt",
      sub: chDef ? `第 ${chDef.n} 章 · ${chDef.t}` : tables.freePlay.t,
      title: "公司破产了",
      text: `现金连续 ${tables.bankruptDays} 晚为负。账上 ${st.cash.toLocaleString("en-US")} 元。`,
      options: inChapter ? ["回到本章第一天", "接受倒闭，进入下一章", "全部重开"] : ["回到本章第一天", "全部重开"],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  if (st.chDone) {
    const met = (k: string): boolean | undefined => review?.goals.find((g) => g.metric === k)?.met;
    const val = (k: string): number => review?.metrics[k] ?? review?.goals.find((g) => g.metric === k)?.value ?? 0;
    return {
      kind: "review",
      sub: chDef ? `第 ${chDef.n} 章 · ${chDef.t} · 打了 ${review?.nights ?? st.stat.nights} 晚${st.bankrupt ? " · 倒闭收场" : ""}` : tables.freePlay.t,
      title: "章末复盘",
      text: "",
      options: ["继续"],
      buffs: null,
      metrics: (chDef?.keys ?? []).map((k) => ({
        key: k,
        n: tables.metrics[k]?.n ?? k,
        v: metricFmt(k, val(k)),
        d: tables.metrics[k]?.d ?? "",
        prev: prevMetrics && prevMetrics[k] != null ? metricFmt(k, prevMetrics[k]) : null,
        met: met(k),
      })),
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  // 通关大事记（历史线任务 20）：第 5 章复盘确认后、跳年页前的特刊页。
  // 只列平台的里程碑，夜鹰不在上面；正文读 config 的 chronicle 组。
  if (!chronicleSeen && st.jumpReport && st.ch === 5 && st.jumpReport.fromCh === 4) {
    const ch = gameConfig() as { chronicle?: { title?: string; lines?: string[]; note?: string; object?: string } } | null;
    const lines = (ch?.chronicle?.lines ?? []).map((l) => `・${l}`).join("\n");
    return {
      kind: "chronicle",
      sub: "江城 O2O 十五年",
      title: ch?.chronicle?.title ?? "【江城晚报 · 年终特刊】江城 O2O 十五年",
      text: `${lines}\n\n${ch?.chronicle?.note ?? ""}\n${ch?.chronicle?.object ?? ""}`,
      options: ["继续"],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  if (st.jumpReport) {
    const rep = st.jumpReport;
    return {
      kind: "jump",
      sub: `跳年 · 第 ${rep.fromCh + 1} 章末${rep.bankrupt ? " · 倒闭收场" : ""}`,
      title: `${rep.years} 年以后`,
      text: rep.text,
      options: ["继续"],
      buffs: null,
      metrics: rep.lines.map((l) => ({
        key: l.label,
        n: l.label,
        v: l.after.toLocaleString("en-US"),
        d: "",
        prev: l.before.toLocaleString("en-US"),
      })),
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  if (st.buffOffer) {
    const why = st.buffFree
      ? "阶段晋升奖励"
      : `累计净赚突破 ${fmt(milestoneAt(tables, st.msIdx))}`;
    return {
      kind: "buff",
      sub: why,
      title: "选一样看家本事",
      text: `永久生效。同一样最多叠 ${tables.buffMax} 层。`,
      options: null,
      buffs: st.buffOffer.map((k) => {
        const b = tables.buffs.find((x) => x.k === k)!;
        return { k, n: b.n, d: b.d, layers: st.buffs[k] || 0 };
      }),
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  if (st.chSeen <= st.ch) {
    // 本章新开放的运营手段 / 装备（中文名从表里取，不写进旁白）
    const opened = chDef
      ? [
          ...(chDef.ops.length ? ["运营手段：" + chDef.ops.map((k) => tables.ops.find((o) => o.key === k)?.n ?? k).join("、")] : []),
          ...(chDef.ups.length ? ["装备：" + chDef.ups.map((k) => tables.ups.find((u) => u.key === k)?.n ?? k).join("、")] : []),
        ].join("\n")
      : "";
    return {
      kind: "chapterIntro",
      sub: chDef ? `第 ${chDef.n} 章 · ${chDef.t}` : tables.freePlay.t,
      title: chDef ? chDef.t : tables.freePlay.t,
      text: chDef ? chDef.intro : tables.freePlay.intro,
      options: [chDef ? "开工" : "知道了"],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: opened ? { n: "本章开放", d: opened } : null,
    };
  }

  const card: MorningCard = st.morningQ[0];
  if (card.k === "priceWar") {
    const hasMemberOrRecall = Boolean(st.ops?.member || st.ops?.recall);
    return {
      kind: "card",
      sub: "战役拍板 · 价格战",
      title: `「${card.rival_name}」掀起价格战！`,
      text: `对手大幅降价抢夺客源。请决定今晚的应对策略（默认：不跟，拼服务）：`,
      options: [
        "跟降（车费 88 折，散客不掉）",
        "不跟，拼服务（★4.6+ 商圈只掉一半，其余照掉）",
        hasMemberOrRecall ? "补贴老客（老客不掉单，每单贴 ¥4）" : "补贴老客（需开通会员或召回）",
      ],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "poachWave") {
    const targetsCount = card.targets?.length ?? 3;
    const retainTotal = targetsCount * 300;
    return {
      kind: "card",
      sub: "战役拍板 · 挖角潮",
      title: `「${card.rival_name}」重金挖角！`,
      text: `对手瞄准了你车队里最拔尖的 ${targetsCount} 名司机开出高薪。请拍板留人方案（默认：不留）：`,
      options: [
        `加留人奖（每人 ¥300，共 ¥${retainTotal}，全留且士气+5）`,
        "只留王牌（花 ¥300 留星级最高的 1 人，其余按概率）",
        "不留（每人按留存概率决定走留）",
      ],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "platformWar") {
    const hasAlly = Boolean(st.rivals?.some((r) => r.allied && !r.acquired));
    return {
      kind: "card",
      sub: "战役拍板 · 平台补贴战",
      title: "平台带着大额补贴进城了！",
      text: `平台挟巨资入场抢夺全城客源和司机。请选择应对策略（默认：守大客户）：`,
      options: [
        "跟着烧（每单贴 ¥8 对贴，散客少掉一半）",
        "守大客户（商户返佣升一档，护城河单量不掉）",
        hasAlly ? "合纵抱团（与盟友共担，散客少掉 1/3，盟友背叛率翻倍）" : "合纵抱团（需结成同盟后方可选）",
      ],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "chapter2Fork") {
    // 第 2 章「三条路」（历史线任务 15）：可以多选，选过的选项置灰；文案来自 chapter_events.fork.text
    const done = st.forkDone ?? 0;
    const fork = (gameConfig() as { chapter_events?: { fork?: { text?: { app?: string; share?: string; keep?: string; none?: string } } } } | null)?.chapter_events?.fork?.text;
    const opts = [
      done & 1 ? "已做叫单小程序" : `自己做 App（一次投 ¥30,000）——${fork?.app ?? ""}`,
      done & 2 ? "已接共享订单" : `接共享订单——${fork?.share ?? ""}`,
      done & 4 ? "已守住商户和老客" : `守住商户和老客——${fork?.keep ?? ""}`,
      `都不选——${fork?.none ?? "这张卡不再出现"}`,
    ];
    return {
      kind: "card",
      sub: "战役拍板 · 三条路",
      title: "手机叫代驾的时代来了",
      text: "飞鸽把散客价压到了头上。三条路，可以都走，选过的不再出现：",
      options: opts,
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "contractScore") {
    // 月度考核结果卡（历史线任务 13）：只读
    const marks = card.items.map((ok) => (ok ? "√" : "×")).join(" ");
    return {
      kind: "card",
      sub: "服务商考核 · 月度结算",
      title: `本月考核：达标 ${card.passed}/5，档位 ${card.tier_before} → ${card.tier_after}`,
      text: `五类考核（规模 / 安全 / 治理 / 客诉 / 合规）：${marks}。${card.tier_after < card.tier_before ? "档位升了，佣金降、导流涨。" : card.tier_after > card.tier_before ? "档位降了，佣金涨、导流缩。" : "档位没变。"}`,
      options: ["知道了"],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "contractNotice") {
    // 规则单方改通知卡（历史线任务 14）：正文来自配置 contracts.rule_changes[].era（时代的声音）
    const noticeId = (card as { id?: number }).id;
    const era = (gameConfig() as { contracts?: { rule_changes?: { id: number; era: string; contract?: string }[] } } | null)?.contracts?.rule_changes?.find((r) => r.id === noticeId)?.era;
    return {
      kind: "card",
      sub: "服务商合同 · 平台通知",
      title: "平台发来一封通知",
      text: `${era ?? "（通知原文见合同页）"}\n\n三个工作日内不回复，视为接受；拒绝则解除合同，保证金不退。`,
      options: ["接受新规则", "拒绝（解约，保证金不退）"],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "condolence") {
    // 江城九年 9 月 12 日全城事故的慰问拍板卡（历史线任务 18）：正文和选项来自 chapter_events.fatal
    const fatal = (gameConfig() as { chapter_events?: { fatal?: { text?: string; options?: { condolence?: string; platform?: string; insure?: string } } } } | null)?.chapter_events?.fatal;
    return {
      kind: "card",
      sub: "时代拍板 · 全城事故",
      title: "同行倒在了接单路上",
      text: `${fatal?.text ?? ""}\n\n怎么回应，司机们都看着：`,
      options: [
        fatal?.options?.condolence ?? "给家属慰问金（公司出 ¥8,000）",
        fatal?.options?.platform ?? "按平台保险流程走（公司不出钱）",
        fatal?.options?.insure ?? "给全体司机加意外险（按人包月，公司出）",
      ],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }
  if (card.k === "delistNotice") {
    // 平台单方下线通知卡（历史线任务 19）：正文来自 contracts.defs[].delist.era（时代的声音）
    const delist = (
      gameConfig() as { contracts?: { defs?: { key: string; delist?: { era?: string; negotiate_cost?: number; notice_nights?: number } }[] } } | null
    )?.contracts?.defs?.find((d) => d.delist)?.delist;
    return {
      kind: "card",
      sub: "服务商合同 · 平台下线通知",
      title: "平台发来一封下线通知",
      text: `${delist?.era ?? "平台按合同提前通知，停止订单分发，不视为违约。"}\n\n不答复也一样：${delist?.notice_nights ?? 20} 晚后合同终止。`,
      options: [
        `花钱协商（¥${(delist?.negotiate_cost ?? 15000).toLocaleString("en-US")}，五成把握留下）`,
        "接受（期限到了终止）",
      ],
      buffs: null,
      metrics: null,
      goalBox: null,
      lesson: null,
      opBox: null,
    };
  }

  // 改版：小周的「调度员上班」卡随手动派单一起删了（rw-spec §1），只剩开业卡和经营池卡
  const c = card.k === "opening"
    ? { t: OPENING_TEXT.t, d: OPENING_TEXT.d({ infoFee: tables.infoFee, hireFree: 200, hireCost: tables.hireCost, freeDays: tables.freeDays }), a: OPENING_TEXT.a as string[] }
    : poolCardView(st, tables, card.i);
  const op = card.k === "pool" ? tables.ops[card.i] : null;
  const opDef = card.k === "pool" && tables.cards[card.i].op ? tables.ops.find((o) => o.key === tables.cards[card.i].op) : null;
  return {
    kind: "card",
    sub: "早上 10:00 · 经营决策",
    title: c.t,
    text: c.d,
    options: c.a,
    buffs: null,
    metrics: null,
    goalBox: null,
    lesson: null,
    opBox: opDef ? { n: opDef.n, d: opDef.d + (opDef.fixed ? ` 每晚 ¥${opDef.fixed}。` : opDef.cost ? ` 成本：${opDef.cost}。` : "") } : null,
  };
}

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

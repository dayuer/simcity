import type { DriverTemper, State } from "../api/gen";
import type { DialogItem } from "../dialog";

export type DriverEventResolver = (kind: string, choice: number, driverId?: number) => void;

const TEMPER_TEXT: Record<DriverTemper, string> = {
  steady: "稳重老练",
  hothead: "爆脾气",
  sharp: "精明算账",
  warm: "热心肠",
};

function memoryQuote(st: State, personId: string): string {
  const mem = st.memories?.[personId];
  if (!mem) return "";
  if (mem.tags.length > 0) return `（记得你：${mem.tags[0]}）`;
  return mem.lastNote ? `（${mem.lastNote}）` : "";
}

/**
 * 生成白天调度员对话框里的司机情绪/管理事件（《江城第一》3.1 / §5，DS-208 / DS-233）。
 * 司机页只数人头不列名单，事件里按人点名并带出人物记忆与脾气。
 */
export function buildDriverDialogItems(
  st: State,
  onResolve: DriverEventResolver,
): DialogItem[] {
  const items: DialogItem[] = [];
  const zhouHint = memoryQuote(st, "zhou");
  const doneToday = (kind: string) => st.driverEventsDay?.[kind] === st.day;

  // 1. 被客人夸
  if (!doneToday("praise") && st.pendingPraiseDriver != null) {
    const praised = st.drivers.find((d) => d.id === st.pendingPraiseDriver);
    if (praised) {
      const temper = TEMPER_TEXT[praised.temper ?? "steady"];
      items.push({
        id: `drv-praise-${st.day}-${praised.id}`,
        kind: "incident",
        speaker: "调度员 小周",
        text: `老板，昨晚客人五星好评点名夸 ${praised.name}（${temper}）服务好！${zhouHint}怎么表扬他？`,
        primaryLabel: "全员通报表扬",
        secondaryLabel: "发 ¥50 奖金",
        onPrimary: () => onResolve("praise", 0, praised.id),
        onSecondary: () => onResolve("praise", 1, praised.id),
      });
    }
  }

  // 2. 集体停工（「司机群炸了」，超过一半司机不满）
  const discontentCount = st.drivers.filter((d) => d.discontent > 0 || d.morale < 45).length;
  if (!doneToday("strike") && st.drivers.length > 0 && discontentCount * 2 > st.drivers.length) {
    items.push({
      id: `drv-strike-${st.day}`,
      kind: "incident",
      speaker: "调度员 小周",
      urgent: true,
      text: `老板，司机群炸了！${discontentCount}/${st.drivers.length} 名司机不满，闹着今晚集体停工讨说法！${zhouHint}`,
      primaryLabel: "谈（让步安抚）",
      secondaryLabel: "硬（开除带头停工）",
      tertiaryLabel: "分化（给老手加 ¥80）",
      onPrimary: () => onResolve("strike", 0),
      onSecondary: () => onResolve("strike", 1),
      onTertiary: () => onResolve("strike", 2),
    });
  }

  // 3. 单少了抱怨 / 找老板理论（sim 只在抱怨有新变化时标记该弹：complainedDay == 今天）
  const complainer = doneToday("complain_streak")
    ? undefined
    : st.drivers.find(
        (d) => (d.lowOrderStreak >= 3 || d.discontent === 1) && d.complainedDay === st.day,
      );
  if (complainer) {
    const temper = TEMPER_TEXT[complainer.temper ?? "steady"];
    const dHint = memoryQuote(st, `driver:${complainer.id}`);
    items.push({
      id: `drv-complain-${st.day}-${complainer.id}`,
      kind: "incident",
      speaker: `${complainer.name}（${temper}）`,
      text: `老板，我连着几晚单量不到平均一半，这日子没法跑了${dHint}，给个说法还是补点钱？`,
      primaryLabel: "补贴 ¥50 安抚",
      secondaryLabel: "先画饼拖着",
      onPrimary: () => onResolve("complain_streak", 0, complainer.id),
      onSecondary: () => onResolve("complain_streak", 1, complainer.id),
    });
  }

  // 4. 被挖角（竞争者开高时薪挖最好的或极度不满的司机）
  if (!doneToday("poach_high") && st.drivers.length >= 3) {
    const target =
      st.drivers.find((d) => d.discontent >= 2) ??
      (st.day >= 5 && st.day % 6 === 0
        ? [...st.drivers].sort((a, b) => b.stars - a.stars || b.orders - a.orders)[0]
        : undefined);
    if (target) {
      const temper = TEMPER_TEXT[target.temper ?? "steady"];
      const dHint = memoryQuote(st, `driver:${target.id}`);
      items.push({
        id: `drv-poach-${st.day}-${target.id}`,
        kind: "incident",
        speaker: `${target.name}（${temper}）`,
        urgent: true,
        text: `同行开高时薪挖我（★${target.stars.toFixed(1)}）${dHint}，老板你这边怎么留人？`,
        primaryLabel: "加钱留人 ¥200",
        secondaryLabel: "配车/补贴 ¥100",
        tertiaryLabel: "放人走",
        onPrimary: () => onResolve("poach_high", 0, target.id),
        onSecondary: () => onResolve("poach_high", 1, target.id),
        onTertiary: () => onResolve("poach_high", 2, target.id),
      });
    }
  }

  // 5. 老带新
  const hasVeteran = st.drivers.some((d) => d.orders >= 22);
  const hasRookie = st.drivers.some((d) => d.orders < 10);
  if (!doneToday("mentor") && st.day % 5 === 2 && hasVeteran && hasRookie) {
    items.push({
      id: `drv-mentor-${st.day}`,
      kind: "incident",
      speaker: "调度员 小周",
      text: `队里老司机愿意带新人跑两单，安排「老带新」发 ¥60 补助吗？`,
      primaryLabel: "安排老带新（¥60）",
      secondaryLabel: "各自跑单",
      onPrimary: () => onResolve("mentor", 0),
      onSecondary: () => onResolve("mentor", 1),
    });
  }

  // 6. 司机请假
  if (!doneToday("driver_leave") && st.drivers.length >= 3 && st.day % 4 === 3) {
    const requester = st.drivers[(st.day - 1) % st.drivers.length]!;
    if (!requester.shiftOff) {
      const temper = TEMPER_TEXT[requester.temper ?? "steady"];
      const dHint = memoryQuote(st, `driver:${requester.id}`);
      items.push({
        id: `drv-leave-${st.day}-${requester.id}`,
        kind: "incident",
        speaker: `${requester.name}（${temper}）`,
        text: `老板，家里有点事想今晚请假一晚${dHint}，准不准？`,
        primaryLabel: "准假（士气 +6）",
        secondaryLabel: "驳回（士气 -10）",
        onPrimary: () => onResolve("driver_leave", 0, requester.id),
        onSecondary: () => onResolve("driver_leave", 1, requester.id),
      });
    }
  }

  return items;
}

// 采购（车行）页的视图模型：系统 / 装备条目、招人价、司机分组与休息 / 偏远 / 电动车 / 等级抽成等。纯函数，网页版和小游戏共用。
import { retentionView, type RetentionView } from "./retention";
import type { DriverTier, State } from "../api/gen";
import { unlockCh, unlockDay } from "./unlock";
import { dayBundle } from "./dayInfo";
import {
  caseBacklog,
  caseCapacity,
  expectedOnlineDrivers,
  hireCostOf,
  managerCover,
  summarizeTiers,
  type Tables,
} from "./tables";

const fmt = (n: number) => (n < 0 ? "-¥" : "¥") + Math.abs(Math.round(n)).toLocaleString("en-US");

export interface ProcureItem {
  key: string;
  n: string;
  d: string;
  cost: number;
  owned: boolean;
  lockedDay: number | null;
  affordable: boolean;
  recommended?: boolean;
  freeNote?: string;
}

export interface ProcureView {
  cash: string;
  systems: ProcureItem[];
  equipment: ProcureItem[];
  driverSummary: string;
  hireCost: number;
  canHire: boolean;
  /** 熟手招聘价（★4.85 即战力）与可招状态。 */
  seniorCost: number;
  canHireSenior: boolean;
  staffHint: string;
  /** 司机按新手 / 老手数人头（不列名单）。老手 = ★4.85 及以上（熟招或培训出来的）。 */
  novices: DriverGroup;
  veterans: DriverGroup;
  /** 培训：挑星最低的一个新手（¥300，★+0.15，到 ★4.85 就成了老手）；没有可培训的为 null。 */
  trainTargetId: number | null;
  canTrain: boolean;
  /** 今晚休息：休息人数，+ 让谁歇（士气最低的出工司机）、- 叫谁回来（士气最高的休息司机）。 */
  restCount: number;
  restNextId: number | null;
  backNextId: number | null;
  /** 不接偏远单（规格 2026-11-21 §3.2）：开了几个；+ 给谁开（星最低、还没开）；− 给谁关（星最高、开着）。 */
  noRemoteCount: number;
  noRemoteNextId: number | null;
  remoteBackId: number | null;
  /** 偏远单的公里线（tables.dispatch.remoteKm，说明文字用）。 */
  remoteKm: number;
  ebikePrice: number;
  ebikeComm: number;
  ebikeCount: number;
  canRecommendEbike: boolean;
  tierSummary: string;
  tierCounts: { bronze: number; silver: number; gold: number; king: number; novice: number; veteran: number };
  tierTakes: { tier: DriverTier; key: string; name: string; takeIdx: number; custom: boolean }[];
  takes: { i: number; n: string; disabled: boolean }[];
  /** 司机总人数（司机页只数人头，不列名单）。 */
  driverCount: number;
  /** 车队留存概况与招募广告（v46）。 */
  retention: RetentionView;
  /** 司管卡：开岗 + 雇人 + 管理半径（DS-288）。 */
  staff: ManagerCard;
  /** 客服卡：按事项量加减人（DS-288）。 */
  cs: CsCard;
}

export interface ManagerCard {
  /** 岗位是否已开（开了才有司管，减到 0 人也保留）。 */
  post: boolean;
  managers: number;
  /** 覆盖司机数 = 司管人数 × 管理半径。 */
  cover: number;
  fleet: number;
  /** 覆盖外的司机（不会自动去歇）。 */
  uncovered: number;
  /** 还没开岗：还要等到第几天开放；已经开了是 null。 */
  lockedDay: number | null;
  /** 章节还没到（司管第 2 章起才开）：要升到第几章；已经开岗 / 已解锁是 null。 */
  lockedStage: number | null;
  setupCost: number;
  hireCost: number;
  wage: number;
  span: number;
  canOpen: boolean;
  canHire: boolean;
  canFire: boolean;
}

export interface CsCard {
  count: number;
  /** 老板自己每晚顺手处理几件。 */
  bossCases: number;
  /** 每名客服每晚处理几件。 */
  casesEach: number;
  /** 现在每晚一共能办几件。 */
  capacity: number;
  /** 近 7 晚日均新增事项（件/晚）。 */
  avg7: number;
  /** 还没办完的件数。 */
  backlog: number;
  hireCost: number;
  wage: number;
  canAdd: boolean;
  canRemove: boolean;
}

export interface DriverGroup {
  count: number;
  /** 平均星级文字，如「★4.7」；没人时为空串。 */
  avgStars: string;
}

/** 老手的门槛（和熟招的 ★4.85 一致）。 */
export const VETERAN_STARS = 4.85;

// 改版后系统页只剩热区预测（司管从 DS-288 起是岗位卡，不再是一件买断的装备）
const SYSTEM_KEYS = ["heat"] as const;
// DS-170：电动车改为卖给司机个人，公司装备里去掉锂电折叠车；W3 加行车记录仪
const EQUIP_KEYS = ["station", "dashcam"] as const;

export function procureView(st: State, tables: Tables): ProcureView {
  const buildItems = (keys: readonly string[]): ProcureItem[] => {
    const out: ProcureItem[] = [];
    for (const k of keys) {
      const u = tables.ups.find((x) => x.key === k);
      if (!u) continue;
      const owned = !!(st.up as Record<string, boolean>)[k];
      const reqDay = unlockDay(tables, "ups", k);
      const lockedDay = st.day < reqDay ? reqDay : null;
      out.push({
        key: k,
        n: u.n,
        d:
          k === "heat" && tables.system?.heatPerOrder
            ? `${u.d}（开启后每单附加 ¥${tables.system.heatPerOrder} 系统费）`
            : u.d,
        cost: u.cost,
        owned,
        lockedDay,
        affordable: st.cash >= u.cost,
        recommended: k === "heat" && !owned && lockedDay === null,
      });
    }
    return out;
  };

  const hireCost = hireCostOf(st.take, tables);
  const seniorCost = tables.seniorHireCost;
  const n = st.drivers.length;
  const needDrivers = Math.max(4, Math.round(4 + st.users / 250));
  const staffHint = n < needDrivers ? `明晚预计需要 ${needDrivers} 人，建议再招 ${needDrivers - n} 人` : `当前 ${n} 人，人手够用`;
  const isVet = (d: State["drivers"][number]) => d.stars >= VETERAN_STARS - 1e-9;
  const group = (ds: State["drivers"]): DriverGroup => ({
    count: ds.length,
    avgStars: ds.length ? `★${(ds.reduce((a, d) => a + d.stars, 0) / ds.length).toFixed(2).replace(/0$/, "")}` : "",
  });
  const novices = st.drivers.filter((d) => !isVet(d));
  const vets = st.drivers.filter(isVet);
  const trainable = st.drivers.filter((d) => d.stars < 4.95).sort((a, b) => a.stars - b.stars || a.id - b.id);
  // 优先培训新手（培训一次就成老手）；全是老手时培训星最低的老手
  const trainTarget = trainable.find((d) => !isVet(d)) ?? trainable[0] ?? null;
  const onShift = st.drivers.filter((d) => !d.shiftOff).sort((a, b) => a.morale - b.morale || a.id - b.id);
  const resting = st.drivers.filter((d) => d.shiftOff).sort((a, b) => b.morale - a.morale || a.id - b.id);
  const remoteOff = st.drivers.filter((d) => !d.noRemote).sort((a, b) => a.stars - b.stars || a.id - b.id);
  const remoteOn = st.drivers.filter((d) => d.noRemote).sort((a, b) => b.stars - a.stars || a.id - b.id);
  const expectedOnline = expectedOnlineDrivers(
    st,
    tables,
    (() => { try { return dayBundle().view.info.weather; } catch { return null; } })(),
  );
  const ebikeCount = st.drivers.filter((d) => d.ebike).length;
  const tiers = tables.tiers;
  const tierStats = summarizeTiers(st.drivers, tiers);
  const tierTakes = tiers.map((t, idx) => {
    const ov = st.tierTakes?.[idx] ?? null;
    return {
      tier: t.tier,
      key: t.key,
      name: t.name,
      takeIdx: ov ?? st.take,
      custom: ov !== null,
    };
  });
  const takes = tables.takes.map((t, i) => ({
    i,
    n: t.n,
    disabled: i === 0 && st.day > tables.freeDays,
  }));

  // 司管卡 / 客服卡（DS-288）：价格一律读 tables.staff，客户端不留副本。
  const mgrSetupDay = unlockDay(tables, "ups", "manager");
  const mgrStageCh = unlockCh(tables, "ups", "manager");
  const managers = st.staff.managers;
  const cover = managerCover(tables, managers);
  const staffCard: ManagerCard = {
    post: st.staff.managerPost,
    managers,
    cover,
    fleet: n,
    uncovered: Math.max(0, n - cover),
    lockedDay: !st.staff.managerPost && st.day < mgrSetupDay ? mgrSetupDay : null,
    lockedStage: !st.staff.managerPost && st.ch + 1 < mgrStageCh ? mgrStageCh : null,
    setupCost: tables.staff.managerSetupCost,
    hireCost: tables.staff.managerHireCost,
    wage: tables.staff.managerWage,
    span: tables.staff.managerSpan,
    canOpen:
      !st.staff.managerPost &&
      st.day >= mgrSetupDay &&
      st.ch + 1 >= mgrStageCh &&
      st.cash >= tables.staff.managerSetupCost,
    canHire: st.staff.managerPost && st.cash >= tables.staff.managerHireCost,
    canFire: managers > 0,
  };
  const hist = st.caseHistory ?? [];
  const csCard: CsCard = {
    count: st.staff.cs,
    bossCases: tables.staff.bossCases,
    casesEach: tables.staff.csCases,
    capacity: caseCapacity(tables, st.staff.cs),
    avg7: hist.length > 0 ? hist.reduce((a, b) => a + b, 0) / hist.length : 0,
    backlog: caseBacklog(st),
    hireCost: tables.staff.csHireCost,
    wage: tables.staff.csWage,
    canAdd: st.cash >= tables.staff.csHireCost,
    canRemove: st.staff.cs > 0,
  };

  return {
    staff: staffCard,
    cs: csCard,
    cash: fmt(st.cash),
    systems: buildItems(SYSTEM_KEYS),
    equipment: buildItems(EQUIP_KEYS),
    driverSummary:
      `${n} 人 · 按单保险 ¥${tables.insurance.perOrder}（司机出） · ${ebikeCount} 人有电动车 · 今晚预计上线 ${expectedOnline} 人` +
      (resting.length > 0 ? ` · ${resting.length} 人今晚休息` : ""),
    hireCost,
    canHire: st.cash >= hireCost,
    seniorCost,
    canHireSenior: st.cash >= seniorCost,
    staffHint,
    novices: group(novices),
    veterans: group(vets),
    trainTargetId: trainTarget?.id ?? null,
    canTrain: !!trainTarget && st.cash >= 300,
    restCount: resting.length,
    // 至少留 1 个人出工
    restNextId: onShift.length > 1 ? onShift[0]!.id : null,
    backNextId: resting[0]?.id ?? null,
    noRemoteCount: remoteOn.length,
    noRemoteNextId: remoteOff[0]?.id ?? null,
    remoteBackId: remoteOn[0]?.id ?? null,
    remoteKm: tables.dispatch.remoteKm,
    ebikePrice: tables.ebikePrice,
    ebikeComm: tables.ebikeComm,
    ebikeCount,
    canRecommendEbike: st.drivers.some((d) => !d.ebike),
    tierSummary: tierStats.summary,
    tierCounts: {
      bronze: tierStats.bronze,
      silver: tierStats.silver,
      gold: tierStats.gold,
      king: tierStats.king,
      novice: tierStats.novice,
      veteran: tierStats.veteran,
    },
    tierTakes,
    takes,
    driverCount: n,
    retention: retentionView(st, tables),
  };
}

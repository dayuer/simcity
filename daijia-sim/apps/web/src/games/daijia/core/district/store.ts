// 片区与战报状态管理：承接 /api/district 快照、WS 实时事件与挑战结果。

import type {
  ChallengeOutcome,
  DistrictResp,
  ReportView,
  WsServerEvent,
} from "./types";

export class DistrictStore {
  data: DistrictResp | null = null;
  unreadReports: ReportView[] = [];
  myPlayerId: number | null = null;
  myCompanyName: string | null = null;
  tokens = 0;
  nextTokenAt: number | null = null;
  private liveReportSeq = -1;

  setMe(opts: {
    playerId: number;
    companyName: string | null;
    tokens: number;
    nextTokenAt: number | null;
    reports?: ReportView[];
  }): void {
    this.myPlayerId = opts.playerId;
    this.myCompanyName = opts.companyName;
    this.tokens = opts.tokens;
    this.nextTokenAt = opts.nextTokenAt;
    if (opts.reports && opts.reports.length > 0) {
      this.unreadReports = [...opts.reports];
    }
  }

  applyDistrict(resp: DistrictResp): void {
    this.data = resp;
  }

  /** 应用服务器 WS 推送；若收到 turf.attacked，返回生成的战报以便立即弹窗。 */
  applyWsEvent(ev: WsServerEvent, nowMs: number = Date.now()): ReportView | null {
    if (ev.t === "turf.changed") {
      if (this.data) {
        const turf = this.data.turfs.find((t) => t.slot === ev.slot);
        if (turf) {
          turf.ownerId = ev.ownerId;
          turf.ownerName = ev.owner;
          turf.claimedAt = nowMs;
          turf.shieldUntil = ev.shieldUntil ?? null;
        }
      }
      return null;
    }

    if (ev.t === "rank.changed") {
      if (this.data) {
        this.data.earnedRank = ev.earned;
        this.data.seasonRank = ev.season;
      }
      return null;
    }

    if (ev.t === "presence") {
      if (this.data) {
        this.data.online = ev.online;
      }
      return null;
    }

    if (ev.t === "turf.attacked") {
      const slotName =
        this.data?.turfs.find((t) => t.slot === ev.slot)?.name ?? `商圈 #${ev.slot + 1}`;
      const report: ReportView = {
        id: this.liveReportSeq--,
        districtId: this.data?.district.id ?? 0,
        slot: ev.slot,
        slotName,
        attackerId: ev.attackerId,
        attackerName: ev.attacker,
        won: ev.won,
        createdAt: nowMs,
      };
      this.unreadReports = [report, ...this.unreadReports];
      return report;
    }

    return null;
  }

  applyChallengeOutcome(outcome: ChallengeOutcome, nowMs: number = Date.now()): void {
    this.tokens = outcome.tokens;
    if (outcome.won && this.data && this.myPlayerId !== null) {
      const turf = this.data.turfs.find((t) => t.slot === outcome.slot);
      if (turf) {
        turf.ownerId = this.myPlayerId;
        turf.ownerName = this.myCompanyName ?? `车队 #${this.myPlayerId}`;
        turf.claimedAt = nowMs;
        turf.shieldUntil = outcome.shieldUntil;
      }
    }
  }

  /** 移除已读战报（id > 0 按 upTo 过滤；实时推送的负 id 一并清除）。 */
  clearReports(upToId?: number): number | null {
    let maxServerId: number | null = null;
    for (const r of this.unreadReports) {
      if (r.id > 0 && (maxServerId === null || r.id > maxServerId)) {
        maxServerId = r.id;
      }
    }
    if (upToId === undefined) {
      this.unreadReports = [];
    } else {
      this.unreadReports = this.unreadReports.filter((r) => r.id > 0 && r.id > upToId);
    }
    return maxServerId;
  }
}

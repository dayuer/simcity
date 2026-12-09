// 片区、商圈、排行榜、战报与 WebSocket 事件类型，对应 crates/server 的 JSON 响应。

export interface DistrictInfo {
  id: number;
  name: string;
  city: string;
  cityName: string;
  isMerged: boolean;
}

export interface TurfView {
  slot: number;
  category: "core" | "sub" | "edge" | string;
  name: string;
  ownerId: number | null;
  ownerName: string | null;
  claimedAt: number | null;
  shieldUntil: number | null;
}

export interface RankEntry {
  rank: number;
  playerId: number;
  companyName: string;
  score: number;
  outcome?: string | null;
}

export interface OnlinePlayer {
  playerId: number;
  companyName: string;
  level: number;
  slots: number[];
}

export interface DistrictResp {
  district: DistrictInfo;
  turfs: TurfView[];
  earnedRank: RankEntry[];
  seasonRank: RankEntry[];
  online: OnlinePlayer[];
  offseason: boolean;
}

export interface ChallengeOutcome {
  won: boolean;
  slot: number;
  slotName: string;
  tokens: number;
  shieldUntil: number | null;
  attackerPower: number;
  defenderPower: number;
  seed: number;
}

export interface ReportView {
  id: number;
  districtId: number;
  slot: number;
  slotName: string;
  attackerId: number;
  attackerName: string;
  won: boolean;
  createdAt: number;
}

export type WsServerEvent =
  | {
      t: "turf.changed";
      slot: number;
      owner: string;
      ownerId: number;
      prevOwner?: string | null;
      prevOwnerId?: number | null;
      shieldUntil?: number | null;
    }
  | {
      t: "turf.attacked";
      slot: number;
      attacker: string;
      attackerId: number;
      won: boolean;
    }
  | {
      t: "rank.changed";
      earned: RankEntry[];
      season: RankEntry[];
    }
  | {
      t: "presence";
      online: OnlinePlayer[];
    }
  | {
      t: "resync";
    };

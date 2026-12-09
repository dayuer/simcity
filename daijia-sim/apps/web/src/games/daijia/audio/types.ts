export type SfxId =
  | "orderNew"
  | "orderNewVip"
  | "orderNewLong"
  | "orderDone"
  | "orderLost"
  | "decision"
  | "decisionTick"
  | "alarm"
  | "warn"
  | "callZone"
  | "dueEnd"
  | "uiTap"
  | "purchase"
  | "deny"
  | "stolen"
  | "cashWarn"
  | "settleLine"
  | "settleRoll"
  | "settleLand"
  | "fanfare"
  | "record";

export interface SfxOpts {
  /** 0..1，目前只有 orderDone 用：金额越大音越亮。 */
  level?: number;
}

export type AudioEvent =
  | { type: "sfx"; id: SfxId; level?: number }
  | { type: "weather"; wx: string };

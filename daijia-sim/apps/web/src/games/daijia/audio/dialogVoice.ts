import type { DialogItem } from "../hud/dialogQueue";
import { driverSpeaker, type Speaker } from "./babble";

export interface DialogVoicePlan {
  /** 有真人语音的场合：台词表里的 id。 */
  line?: string;
  /** 这句播完接着播的另一句。 */
  then?: string;
  /** 拟声用的角色（没有真人语音，或真人语音还没加载好时回落到它）。 */
  speaker: Speaker;
}

/** 一个对话框弹出时该配什么声音（纯函数）。 */
export function planDialogVoice(item: Pick<DialogItem, "kind" | "urgent" | "decKind" | "driverId">): DialogVoicePlan {
  if (item.kind === "stolen") return { line: "stolen", speaker: "xiaozhou_urgent" };
  if (item.kind === "cashWarning") return { line: "cash_warn", speaker: "xiaozhou_urgent" };
  if (item.kind === "decision") {
    if (item.decKind === "hurt" || item.decKind === "accident") {
      return { line: "hurt_zhou", then: "hurt_driver", speaker: driverSpeaker(item.driverId) };
    }
    if (item.decKind === "rude") return { speaker: "customer" };
    if (item.decKind === "breakdown") return { speaker: driverSpeaker(item.driverId) };
    return { speaker: "xiaozhou_urgent" };
  }
  return { speaker: item.urgent ? "xiaozhou_urgent" : "xiaozhou" };
}

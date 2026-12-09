// 运营配置客户端共用逻辑：维护页轮询与公告单次去重（web 与小游戏共用）。

import type { GameApi } from "./api/client";
import type { MeResp, NoticeView } from "./api/gen";
import type { KeyValueStore } from "./api/night-store";

export const NOTICE_SEEN_KEY = "ops.notice.seen";
export const MAINTENANCE_POLL_MS = 60_000;

/** 若公告未读且内容非空则返回该公告，否则返回 null。 */
export function unseenNotice(
  store: KeyValueStore,
  notice: NoticeView | null | undefined,
): NoticeView | null {
  if (!notice || !notice.id || !notice.text.trim()) return null;
  if (store.getItem(NOTICE_SEEN_KEY) === notice.id) return null;
  return notice;
}

/** 记录该公告 id 已展示，避免重复弹窗。 */
export function markNoticeSeen(store: KeyValueStore, id: string): void {
  store.setItem(NOTICE_SEEN_KEY, id);
}

/** 格式化预计恢复时间；无时间返回空串。 */
export function formatMaintenanceUntil(until: number | null): string {
  if (until === null || !Number.isFinite(until)) return "";
  const d = new Date(until);
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const mi = String(d.getMinutes()).padStart(2, "0");
  return `预计恢复：${mm}月${dd}日 ${hh}:${mi}`;
}

/** 每 60 秒轮询一次 /api/me；一旦 maintenance 为 null，停止轮询并回调。返回停止函数。 */
export function startMaintenancePoll(
  api: Pick<GameApi, "me">,
  onRecovered: (me: MeResp) => void,
  intervalMs = MAINTENANCE_POLL_MS,
): () => void {
  let stopped = false;
  const timer = setInterval(() => {
    if (stopped) return;
    void api
      .me()
      .then((me) => {
        if (stopped) return;
        if (!me.maintenance) {
          stopped = true;
          clearInterval(timer);
          onRecovered(me);
        }
      })
      .catch(() => {
        /* 轮询遇网络或瞬时错误时保留定时器，下次继续 */
      });
  }, intervalMs);

  return () => {
    if (stopped) return;
    stopped = true;
    clearInterval(timer);
  };
}

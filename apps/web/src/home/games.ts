// 首页列出的剧本，按这里的顺序排。新剧本在这里登记它的 meta。
import type { GameMeta } from "../../../../platform/web/src/base/game";
import { meta as daijia } from "../../../../games/daijia/web/meta";

export const GAMES: readonly GameMeta[] = [daijia];

/** 首页的标题（系列名）。 */
export const HOME_TITLE = "江城 O2O 大战";
export const HOME_SUBTITLE = "同一座江城，选一门生意。";

/** 网址里的 ?game=<id> 直接进剧本、跳过首页（开发和截图脚本用）。不认识的 id 当没给。 */
export function gameFromQuery(search: string): string | null {
  const id = new URLSearchParams(search).get("game");
  return id && GAMES.some((g) => g.id === id) ? id : null;
}

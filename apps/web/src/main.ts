// 网页入口：注册平台 → 首页选剧本 → 按需加载剧本。每个剧本的入口是单独的 chunk，进剧本时才下载。
import "../../../platform/web/src/platform/register-web";
import { mountHome } from "./home/dom";
import { gameFromQuery } from "./home/games";

const ENTRIES: Record<string, () => Promise<unknown>> = {
  daijia: () => import("../../../games/daijia/web/main"),
};

const start = (id: string) => void ENTRIES[id]!();
const direct = gameFromQuery(location.search);
if (direct) start(direct);
else mountHome(document.body, start);

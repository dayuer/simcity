// 配置加载：浏览器里的 sim（wasm）没有内置默认值，必须先从服务器取到两份配置
// （城市事实 + 剧本数值）装进去，并核对合成哈希。对不上就抛错（页面会显示原因），
// 绝不用别的数值悄悄往下跑。

import { platformFetch } from "../../../../platform/web/src/platform";

/** wasm 里和配置有关的几个函数。 */
export interface ConfigurableSim {
  install_config(cityJsonc: string, gameJsonc: string): string;
  config_hash(): string;
  sim_version(): number;
}

export interface GameplayConfigResp {
  simVersion: number;
  /** 对外的合成哈希：fnv1a64(city.hash + ":" + game.hash)。开局校验用的就是它。 */
  hash: string;
  city: { hash: string; config: unknown };
  game: { hash: string; config: unknown };
}

export type FetchFn = (url: string, init?: RequestInit) => Promise<Response>;

/** 最近一次装进 wasm 的剧本配置（合并默认值之前的原文对象；合同页、通知卡文案从这读）。 */
let installedGameConfig: unknown = null;

/** 去掉 JSONC 注释（保留字符串字面量里的 //），返回可 JSON.parse 的文本。 */
export function stripJsonc(src: string): string {
  let out = "";
  let inStr = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (inStr) {
      out += ch;
      if (ch === "\\") {
        out += src[i + 1] ?? "";
        i++;
      } else if (ch === '"') {
        inStr = false;
      }
    } else if (ch === '"') {
      inStr = true;
      out += ch;
    } else if (ch === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") i++;
    } else {
      out += ch;
    }
  }
  return out;
}

/** 装进 wasm 的剧本配置（展示层读条款、通知原文用）；还没装好时返回 null。 */
export function gameConfig(): unknown {
  return installedGameConfig;
}

/** 从 JSONC 原文装配置时（演示 / 截图模式用仓库原文，小游戏用 wasm 内嵌原文）顺手留一份给展示层。 */
export function stashGameConfigJsonc(jsoncText: string): void {
  try {
    installedGameConfig = JSON.parse(stripJsonc(jsoncText));
  } catch {
    installedGameConfig = null;
  }
}

/** 从服务器拉城市 + 剧本两份配置、装进 wasm，返回合成配置哈希。 */
export async function installGameplayConfig(
  sim: ConfigurableSim,
  fetchImpl: FetchFn = platformFetch,
  url = "/api/daijia/config",
): Promise<string> {
  let resp: Response;
  try {
    resp = await fetchImpl(url, { cache: "no-store", credentials: "same-origin" });
  } catch (e) {
    throw new Error(`游戏配置下载失败（网络错误）：${String(e)}。没有配置无法开局，请检查网络后刷新页面。`);
  }
  if (!resp.ok) {
    throw new Error(`游戏配置下载失败（HTTP ${resp.status}）。没有配置无法开局，请稍后刷新页面。`);
  }
  let body: GameplayConfigResp;
  try {
    body = (await resp.json()) as GameplayConfigResp;
  } catch (e) {
    throw new Error(`游戏配置格式不对（不是 JSON）：${String(e)}`);
  }
  if (
    typeof body.hash !== "string" ||
    typeof body.city?.hash !== "string" ||
    typeof body.game?.hash !== "string" ||
    body.city?.config === undefined ||
    body.game?.config === undefined
  ) {
    throw new Error("游戏配置格式不对：缺少 hash、city.hash、game.hash 或两份 config 字段");
  }
  if (body.simVersion !== sim.sim_version()) {
    throw new Error(
      `页面里的模拟核心版本（${sim.sim_version()}）和服务器（${body.simVersion}）不一致，请刷新页面（Ctrl/Cmd+Shift+R）。`,
    );
  }
  let hash: string;
  try {
    hash = sim.install_config(JSON.stringify(body.city.config), JSON.stringify(body.game.config));
  } catch (e) {
    throw new Error(`服务器下发的游戏配置不合法：${String(e)}`);
  }
  if (hash !== body.hash) {
    throw new Error(
      `游戏配置校验失败：服务器的哈希 ${body.hash}，浏览器算出 ${hash}。两端数值不一致，已拒绝开局，请刷新页面。`,
    );
  }
  installedGameConfig = body.game.config;
  return hash;
}

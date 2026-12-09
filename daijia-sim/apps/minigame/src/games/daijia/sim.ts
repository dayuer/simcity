// 代驾剧本的 wasm 玩法内核加载（分包里的 daijia.js 胶水 + daijia_bg.wasm.br）和小游戏这边的画面常量。

import type { WasmSim } from "../../../../web/src/games/daijia/core/night/driver";
// 和编进 mvp wasm 的默认配置是同一个文件、同一次构建（build-minigame.mjs 的 raw-text 插件把原文打进分包）
import defaultGameConfig from "../../../../../config/games/daijia.jsonc?raw";
import { stashGameConfigJsonc } from "../../../../web/src/games/daijia/core/simConfig";
import { installTextCodec } from "../../../textcodec.js";
import { log } from "../../wxEnv";

declare const WXWebAssembly: {
  instantiate(path: string, imports: object): Promise<{ instance?: WebAssembly.Instance } & Partial<WebAssembly.Instance>>;
};
declare const require: (id: string) => any;

/** 固定存档种子（仅演示模式用）。 */
export const SAVE_SEED = 20261122;
/** 白天背景用的游戏时刻（正午 12:00）。 */
export const DAY_BACKDROP_T = 12 * 60;
/** 夜晚地图缩小倍数。 */
export const MAP_ZOOM_OUT = 1.3;
/** 首页与开工夜地图共用的缩放倍数（在 0.575x 基础上放大 10% 至 0.6325x）。 */
export const DAY_HOME_ZOOM = 0.6325;
/** 演示模式夜晚倍速。 */
export const NIGHT_SPEED = 2;

/** 加载 mvp wasm 玩法内核并安装内嵌默认配置（同一份原文留给展示层：合同条款、通知原文、大事记）。 */
export async function loadSim(): Promise<WasmSim> {
  // 补丁要在胶水 require 之前装好：胶水一加载就 new TextDecoder / TextEncoder
  const codec = installTextCodec(globalThis);
  // 分包 daijia/ 里的胶水，和本文件打包后的 daijia/game.js 同目录
  const glue = require("./daijia.js");
  const imports = glue.__wbg_get_imports();
  if (typeof WXWebAssembly === "undefined") {
    throw new Error("没有 WXWebAssembly：这个运行时不是微信小游戏，或基础库太旧");
  }
  const errors: string[] = [];
  let inst: WebAssembly.Instance | null = null;
  for (const p of ["daijia/daijia_bg.wasm.br", "/daijia/daijia_bg.wasm.br"]) {
    try {
      const res = await WXWebAssembly.instantiate(p, imports);
      inst = (res.instance ?? res) as WebAssembly.Instance;
      break;
    } catch (e) {
      errors.push(`${p} → ${(e as Error)?.message ?? String(e)}`);
    }
  }
  if (!inst) throw new Error(`wasm 加载失败：${errors.join(" | ")}`);
  glue.__initWithInstance(inst);
  const hash = glue.install_default_config();
  stashGameConfigJsonc(defaultGameConfig);
  log(`sim v${glue.sim_version()} 配置哈希 ${hash} TextCodec=${codec}`);
  return glue as WasmSim;
}

// 每个测试文件开始前把仓库里的默认玩法配置装进 node 版 wasm（wasm 没有内置默认值，不装会报错）。
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

const here = dirname(fileURLToPath(import.meta.url));
// 两份都要装：城市事实（city.jsonc）+ 剧本数值（games/daijia.jsonc），和服务器下发的一致。
wasm.install_config(
  readFileSync(join(here, "..", "..", "..", "platform", "config", "city.jsonc"), "utf8"),
  readFileSync(join(here, "..", "..", "..", "games", "daijia", "config", "daijia.jsonc"), "utf8"),
);

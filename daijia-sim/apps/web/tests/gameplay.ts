// 测试用：sim 按默认配置算出来的整套规则表（价目表、等级表、返佣档位……），单一来源就是 config/games/daijia.jsonc。
import * as wasm from "../src/games/daijia/wasm/node/daijia.js";
import type { Tables } from "../src/games/daijia/core/day/tables";

export const GAMEPLAY = JSON.parse(wasm.tables_json()) as Tables;

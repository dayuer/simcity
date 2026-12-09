// 测试用：sim 按默认配置算出来的整套规则表（价目表、等级表、返佣档位……），单一来源就是 config/games/daijia.jsonc。
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

export const GAMEPLAY = JSON.parse(wasm.tables_json()) as Tables;

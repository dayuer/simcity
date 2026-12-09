// 副作用模块：小游戏入口先 import 它。wx 是小游戏运行时的全局。
import { setPlatform } from "./index";
import { createWxPlatform, type WxApi } from "./wx";

declare const wx: WxApi;
/** 构建时 MINIGAME_API_BASE / MINIGAME_DEV_TOKEN（仅开发）：开发者工具里连指定服务器、直接用一个现成的会话登录。正式包为空。 */
declare const __API_BASE__: string;
declare const __DEV_TOKEN__: string;

/** 生产服务器。开发者工具里想连本机，往本地存储写 apiBase（例如 http://127.0.0.1:8080）即可覆盖。 */
const DEFAULT_API_BASE = "https://sim.yaodriver.com";

/** 开发构建把服务器地址和会话 token 写进本地存储，下面的 apiBase() 和登录流程照常读它们。 */
function applyDevOverrides(): void {
  try {
    if (__API_BASE__) wx.setStorageSync("apiBase", __API_BASE__);
    if (__DEV_TOKEN__) wx.setStorageSync("daijia-session-token", __DEV_TOKEN__);
  } catch {
    /* 写不进去就按原来的走 */
  }
}
applyDevOverrides();

function apiBase(): string {
  try {
    const v = wx.getStorageSync("apiBase");
    if (typeof v === "string" && /^https?:\/\//.test(v)) return v.replace(/\/+$/, "");
  } catch {
    /* 读不到就用默认 */
  }
  return DEFAULT_API_BASE;
}

setPlatform(createWxPlatform(wx, { baseUrl: apiBase() }));

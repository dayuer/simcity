// 微信小游戏运行时类型、构建期宏、日志上报、字体与更新/分享初始化。

import { getPlatform } from "../../web/src/platform";
import type { CanvasLike } from "../../web/src/gfx";
import { useLoadedFont } from "../../web/src/ui/theme";
import { HOME_SUBTITLE, HOME_TITLE } from "../../web/src/home/games";

export interface TouchEv {
  touches: { clientX: number; clientY: number }[];
  changedTouches: { clientX: number; clientY: number }[];
}

export type ScreenCanvas = CanvasLike & { getContext(t: string, o?: object): any };

export interface WxRuntime {
  createCanvas(): ScreenCanvas;
  createImage(): { src: string; width: number; height: number; onload: (() => void) | null; onerror: (() => void) | null };
  getSystemInfoSync(): {
    windowWidth: number;
    windowHeight: number;
    pixelRatio: number;
    safeArea?: { top: number; bottom: number; left: number; right: number };
    platform?: string;
    system?: string;
    model?: string;
    SDKVersion?: string;
  };
  getMenuButtonBoundingClientRect(): { top: number; bottom: number; left: number; right: number };
  onHide(cb: () => void): void;
  onTouchStart(cb: (e: TouchEv) => void): void;
  onTouchMove(cb: (e: TouchEv) => void): void;
  onTouchEnd(cb: (e: TouchEv) => void): void;
  onTouchCancel(cb: () => void): void;
  onShow(cb: () => void): void;
  getUpdateManager(): {
    onCheckForUpdate(cb: (r: { hasUpdate: boolean }) => void): void;
    onUpdateReady(cb: () => void): void;
    onUpdateFailed(cb: () => void): void;
    applyUpdate(): void;
  };
  showModal(o: { title: string; content: string; showCancel: boolean; success?: () => void }): void;
  loadFont(path: string): string | null;
  showShareMenu(o: { menus: string[] }): void;
  onShareAppMessage(cb: () => { title: string }): void;
  showKeyboard(o: { defaultValue: string; maxLength: number; multiple: boolean; confirmHold: boolean; confirmType: string }): void;
  hideKeyboard(o: object): void;
  onKeyboardInput(cb: (e: { value: string }) => void): void;
  onKeyboardConfirm(cb: (e: { value: string }) => void): void;
  request(o: { url: string; method: string; data: unknown; fail?: () => void }): void;
  loadSubpackage(o: { name: string; success?: () => void; fail?: (e: unknown) => void }): {
    onProgressUpdate?(cb: (r: { progress: number; totalBytesWritten: number; totalBytesExpectedToWrite: number }) => void): void;
  };
}

declare const wx: WxRuntime;
declare const __REPORT_URL__: string;
declare const __FPS_CAP__: number;
declare const __DPR_CAP__: number;

/** 渲染分辨率上限（默认 2，减少 @3x 真机发热）。 */
export const DPR_CAP = __DPR_CAP__;
/** 长按多久（毫秒）切换帧率上限。 */
export const LONG_PRESS_MS = 700;

/** 全局共用的帧率上限（白天背景、夜晚地图、演示都读它）。 */
export const caps = { fpsCap: __FPS_CAP__ };

/** 距上次画过多久够下一帧了（留 2ms 余量防 60Hz 屏抖成 20 帧）。 */
export const dueFrame = (now: number, lastDrawAt: number): boolean =>
  caps.fpsCap <= 0 || lastDrawAt === 0 || now - lastDrawAt >= 1000 / caps.fpsCap - 2;

/** 等一帧，让刚画的「加载中」真的显示出来再做耗时操作。 */
export const nextFrame = () => new Promise<void>((r) => getPlatform().requestFrame(() => r()));

export const log = (...a: unknown[]) => console.log("[sim-mg]", ...a);

export const report = (data: object) => {
  if (!__REPORT_URL__) return;
  try {
    wx.request({ url: __REPORT_URL__, method: "POST", data, fail: () => {} });
  } catch {
    /* 上报失败不影响游戏 */
  }
};

/** 有新版本就强制更新（服务器只认同版本的 sim）。 */
export function setupUpdate(): void {
  try {
    const um = wx.getUpdateManager();
    um.onCheckForUpdate((r) => log(`检查更新：${r.hasUpdate ? "有新版本，下载中" : "已是最新"}`));
    um.onUpdateReady(() => {
      report({ type: "update", phase: "ready" });
      wx.showModal({
        title: "更新提示",
        content: "新版本已经准备好，需要重启才能继续玩。",
        showCancel: false,
        success: () => um.applyUpdate(),
      });
    });
    um.onUpdateFailed(() => log("新版本下载失败，下次启动再试"));
  } catch {
    /* 旧基础库或开发者工具无更新管理器时跳过 */
  }
}

let shareTitle = `${HOME_TITLE}：${HOME_SUBTITLE}`;

export function setShareTitle(title: string): void {
  shareTitle = title;
}

/** 注册右上角菜单转发。 */
export function setupShare(): void {
  try {
    wx.showShareMenu({ menus: ["shareAppMessage"] });
    wx.onShareAppMessage(() => ({ title: shareTitle }));
  } catch {
    /* 无分享接口时跳过 */
  }
}

/** 加载包内子集像素字体。 */
export function loadGameFonts(): void {
  try {
    const disp = wx.loadFont("fonts/ZCOOLQingKeHuangYou-subset.woff");
    const num = wx.loadFont("fonts/PressStart2P-Regular.woff");
    log(`字体：标题 ${disp ?? "加载失败"}，数字 ${num ?? "加载失败"}`);
    useLoadedFont("disp", disp);
    useLoadedFont("num", num);
    report({ type: "fonts", disp, num });
  } catch (e) {
    log("字体加载失败，用系统字体：", (e as Error).message);
  }
}

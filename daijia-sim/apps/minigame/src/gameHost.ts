// 主包和剧本分包之间的约定：主包准备好屏幕，分包加载后登记自己的入口，主包再把屏幕交给它。

import type { Gfx } from "./screen";
import type { ScreenCanvas, WxRuntime } from "./wxEnv";

export interface GameHost {
  gfx: Gfx;
  screen: ScreenCanvas;
  /** 屏幕画布的像素尺寸。 */
  devW: number;
  devH: number;
  dpr: number;
  info: ReturnType<WxRuntime["getSystemInfoSync"]>;
}

export interface GameModule {
  /** 接管屏幕跑这个剧本。主包这时已经停掉首页的界面循环。 */
  start(host: GameHost): Promise<void>;
}

const games = new Map<string, GameModule>();

/** 分包入口执行时调用。 */
export function registerGame(id: string, m: GameModule): void {
  games.set(id, m);
}

export function gameModule(id: string): GameModule | undefined {
  return games.get(id);
}

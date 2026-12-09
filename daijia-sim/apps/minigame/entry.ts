// 微信小游戏主包入口（打包成 dist/game.js）：准备屏幕和字体 → 首页选剧本 → 下载剧本分包 → 把屏幕交给剧本。
// 每个剧本是一个分包（dist/<剧本 id>/），里面是它的界面代码、wasm 和素材；主包只放壳、江城和首页。

import "../web/src/platform/register-wx";
import { homeScreen, subpackageProgressPct, type HomeView } from "../web/src/home/screen";
import { gameModule, type GameHost } from "./src/gameHost";
import { makeGfx, runUi } from "./src/screen";
import { DPR_CAP, loadGameFonts, log, nextFrame, report, setupShare, setupUpdate, type ScreenCanvas, type WxRuntime } from "./src/wxEnv";

declare const wx: WxRuntime;
declare const __AUTO_GAME__: string;

let screenRef: ScreenCanvas | null = null;

/** 启动失败时把错误直接画在屏幕上（真机没有控制台）。 */
function fatal(e: unknown): void {
  const msg = (e as Error)?.message ?? String(e);
  console.error("[sim-mg] 启动失败：", e);
  report({ type: "error", message: msg, stack: (e as Error)?.stack });
  try {
    const c = screenRef?.getContext("2d") as CanvasRenderingContext2D | null;
    if (c) {
      c.fillStyle = "#101418";
      c.fillRect(0, 0, screenRef!.width, screenRef!.height);
      c.fillStyle = "#ff6b6b";
      c.font = "28px sans-serif";
      for (let i = 0, y = 80; i < msg.length; i += 24, y += 36) c.fillText(msg.slice(i, i + 24), 20, y);
    }
  } catch {
    /* 占用了 WebGL 就只打控制台 */
  }
}

async function main(): Promise<void> {
  const info = wx.getSystemInfoSync();
  const screen = wx.createCanvas();
  screenRef = screen;
  const dpr = Math.min(info.pixelRatio || 1, DPR_CAP);
  const devW = Math.round(info.windowWidth * dpr);
  const devH = Math.round(info.windowHeight * dpr);
  screen.width = devW;
  screen.height = devH;
  log(`${info.platform} ${info.system} ${info.model} 基础库 ${info.SDKVersion} 屏幕 ${devW}x${devH} @${dpr}x（设备 ${info.pixelRatio}x，上限 ${DPR_CAP}x）`);

  const gfx = makeGfx(screen, devW, devH, dpr);
  const host: GameHost = { gfx, screen, devW, devH, dpr, info };
  loadGameFonts(); // 同步加载，首页标题就要用标题字体
  setupUpdate();
  setupShare();

  const ui = runUi(gfx, screen, devW, devH, dpr, info.windowWidth, info.windowHeight);
  const view: HomeView = { onPick: (id) => pick(id) };
  const show = () => ui.stage.setRoot(homeScreen(view));

  const pick = (id: string) => {
    let pct = 0;
    view.error = undefined;
    view.loading = { id, text: "正在下载…" };
    show();
    const t0 = Date.now();
    const task = wx.loadSubpackage({
      name: id,
      success: () => {
        const m = gameModule(id);
        report({ type: "subpackage", name: id, ms: Date.now() - t0, ok: !!m });
        if (!m) {
          view.loading = undefined;
          view.error = "剧本包里没有入口，请更新到最新版本";
          show();
          return;
        }
        ui.stop();
        void nextFrame().then(() => m.start(host)).catch(fatal);
      },
      fail: (e) => {
        log(`分包 ${id} 下载失败：`, e);
        view.loading = undefined;
        view.error = "下载失败，检查网络后点卡片重试";
        show();
      },
    });
    task?.onProgressUpdate?.((r) => {
      if (!view.loading) return;
      pct = subpackageProgressPct(pct, r);
      view.loading = { id, text: `正在下载 ${pct}%` };
      show();
    });
  };
  show();
  if (__AUTO_GAME__) pick(__AUTO_GAME__);
}

main().catch(fatal);

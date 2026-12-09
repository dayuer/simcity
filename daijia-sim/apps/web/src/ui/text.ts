// 文字光栅化：用平台的离屏画布把一行字画出来，再作为贴图使用。量宽和光栅化共用一块测量画布。

import type { TextBitmap, TextRasterizer } from "./draw";

type Cv = { width: number; height: number; getContext(t: "2d"): unknown };
interface TextCtx {
  font: string;
  textBaseline: string;
  fillStyle: string;
  measureText(t: string): { width: number };
  fillText(t: string, x: number, y: number): void;
}

/** scale：画布像素 / 逻辑像素（跟屏幕渲染比例一致，文字才不糊）。 */
export function canvasRasterizer(createCanvas: () => Cv, scale: number): TextRasterizer {
  const probe = createCanvas();
  const pctx = probe.getContext("2d") as TextCtx;
  const fontStr = (size: number, font: string) => `${Math.round(size * scale)}px ${font}`;
  /** 回收的文字画布：raster 优先复用，池子空了才新建。 */
  const pool: Cv[] = [];
  // 量宽结果缓存：排版每次都要给每段文字逐字符量宽（折行），滚动时每帧都重排，同样的文字反复量。键是 字号|字体|文字
  const widths = new Map<string, number>();
  return {
    recycle(b) {
      pool.push(b.canvas as Cv);
    },
    measure(text, size, font) {
      const key = `${size}|${font}|${text}`;
      const hit = widths.get(key);
      if (hit !== undefined) return hit;
      pctx.font = fontStr(size, font);
      const w = pctx.measureText(text).width / scale;
      if (widths.size >= 20000) widths.clear(); // 夜里时钟、收入每次都是新字符串，防止只增不减
      widths.set(key, w);
      return w;
    },
    raster(text, size, font, color): TextBitmap {
      const cv = pool.pop() ?? createCanvas();
      pctx.font = fontStr(size, font);
      const wPx = Math.max(1, Math.ceil(pctx.measureText(text).width) + 2);
      const hPx = Math.max(1, Math.ceil(size * 1.35 * scale));
      cv.width = wPx;
      cv.height = hPx;
      const c = cv.getContext("2d") as TextCtx;
      c.font = fontStr(size, font);
      c.textBaseline = "middle";
      c.fillStyle = color;
      c.fillText(text, 1, hPx / 2);
      return { canvas: cv, w: wPx / scale, h: hPx / scale };
    },
  };
}

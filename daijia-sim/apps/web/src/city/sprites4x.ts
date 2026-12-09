// 4 倍精度的精灵：多车型车辆（32×12）和行人（6×14）。
// 车辆采用离屏 Canvas 精灵缓存：每辆车从 200~300 个单像素 fillRect 降至 1 次 drawImage（1 quad），
// 兼顾 4x 精细建模与微信小游戏百人同屏流畅帧率。

import { getPlatform } from "../platform";
import { px, rect, shade, type Ctx2D } from "../gfx/pixel";

export type CarVariant = "sedan" | "suv" | "vip" | "police";

/** 在世界坐标 (x, y) 处切到 4 倍像素坐标系（原点在 (x, y)）画 fn，画完恢复。 */
export function quarter(c: Ctx2D, fn: () => void): void {
  c.save();
  c.scale(0.25, 0.25);
  fn();
  c.restore();
}

/** 4 倍精度俯视小汽车：朝右 32×12。车身 + 车顶 + 前后挡风 + 后视镜 + 四个轮子 + 大灯尾灯。 */
const CAR4 = [
  "....kk..............kk..........",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  ".TbbbbbbbbbbbbbbbbbbbbbbbbbbbbH.",
  ".Tbbwwww.RRRRRRRRRR.gggggbbbbbH.",
  ".bbbwwwwwRRRRRRRRRRggggggbbbbbbm",
  ".bbbwwwwwRRRRRRRRRRgGGgggbbbbbb.",
  ".bbbwwwwwRRRRRRRRRRgGGgggbbbbbb.",
  ".bbbwwwwwRRRRRRRRRRggggggbbbbbbm",
  ".Tbbwwww.RRRRRRRRRR.gggggbbbbbH.",
  ".TbbbbbbbbbbbbbbbbbbbbbbbbbbbbH.",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  "....kk..............kk..........",
];

/** 4 倍精度 SUV / 商务车：车顶更长、行李架线条。 */
const SUV4 = [
  "....kk...............kk.........",
  ".bbbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  ".TbbbbbbbbbbbbbbbbbbbbbbbbbbbbH.",
  ".TbbwwwRRRRRRRRRRRRRRggggbbbbbH.",
  ".bbbwwwRssRRRRRRRRssRgggggbbbbbm",
  ".bbbwwwRRRRRRRRRRRRRRgGGggbbbbb.",
  ".bbbwwwRRRRRRRRRRRRRRgGGggbbbbb.",
  ".bbbwwwRssRRRRRRRRssRgggggbbbbbm",
  ".TbbwwwRRRRRRRRRRRRRRggggbbbbbH.",
  ".TbbbbbbbbbbbbbbbbbbbbbbbbbbbbH.",
  ".bbbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  "....kk...............kk.........",
];

/** 4 倍精度 VIP 豪车：流线长车头、全景天窗、琥珀金装饰条。 */
const VIP4 = [
  "....kk...............kk.........",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbbb..",
  ".TbbssssbbbbbbbbbbbbbbbbssssbbH.",
  ".Tbbwwww.ggGGGGGGgg.gggggbbbbbH.",
  ".bbbwwwwwgGGGGGGGGgggggggbbbbbbm",
  ".bbbwwwwwgGGGGGGGGggGGgggbbbbbb.",
  ".bbbwwwwwgGGGGGGGGggGGgggbbbbbb.",
  ".bbbwwwwwgGGGGGGGGgggggggbbbbbbm",
  ".Tbbwwww.ggGGGGGGgg.gggggbbbbbH.",
  ".TbbssssbbbbbbbbbbbbbbbbssssbbH.",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbbb..",
  "....kk...............kk.........",
];

/** 4 倍精度涂装警车：白车顶、深蓝车头尾、车顶红蓝警灯座。 */
const POLICE4 = [
  "....kk..............kk..........",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  ".TbbbbbbRRRRRRRRRRRRbbbbbbbbbbH.",
  ".TbbwwwwRRpppRRRRRRRgggggbbbbbH.",
  ".bbbwwwwwRppRRRRRRRRggggggbbbbbm",
  ".bbbwwwwwRqqRRRRRRRRgGGgggbbbbb.",
  ".bbbwwwwwRqqRRRRRRRRgGGgggbbbbb.",
  ".bbbwwwwwRppRRRRRRRRggggggbbbbbm",
  ".TbbwwwwRRpppRRRRRRRgggggbbbbbH.",
  ".TbbbbbbRRRRRRRRRRRRbbbbbbbbbbH.",
  "..bbbbbbbbbbbbbbbbbbbbbbbbbbb...",
  "....kk..............kk..........",
];

const CAR_TPL: Record<CarVariant, string[]> = { sedan: CAR4, suv: SUV4, vip: VIP4, police: POLICE4 };

const carSpriteCache = new Map<string, HTMLCanvasElement>();

function getCarSprite(variant: CarVariant, col: string, dir: 0 | 1 | 2 | 3): HTMLCanvasElement {
  const key = `${variant}|${col}|${dir}`;
  const hit = carSpriteCache.get(key);
  if (hit) return hit;
  const hor = dir === 0 || dir === 1;
  const fwd = dir === 0 || dir === 2 ? 1 : -1;
  const w = hor ? 32 : 12;
  const h = hor ? 12 : 32;
  const pad = 4;
  const cv = getPlatform().createCanvas();
  cv.width = w + pad;
  cv.height = h + pad;
  const c = cv.getContext("2d")!;
  const tpl = CAR_TPL[variant];
  const isPolice = variant === "police";
  const pal: Record<string, string> = {
    b: isPolice ? "#1e2e4a" : col,
    R: isPolice ? "#f2f5fb" : shade(col, 0.18),
    s: variant === "vip" ? "#f4c85a" : shade(col, -0.25),
    p: "#ff3b5c",
    q: "#3da9ff",
    w: "#26314c",
    g: "#2f3d5e",
    G: "#8fb0de",
    H: "#fff4c4",
    T: "#ff3b3b",
    k: "#111216",
    m: shade(col, -0.35),
  };
  c.fillStyle = "rgba(0,0,0,.35)";
  c.fillRect(2, 3, w, h);
  for (let r = 0; r < 12; r++) {
    for (let k = 0; k < 32; k++) {
      const ch = tpl[r]![k]!;
      if (ch === ".") continue;
      const along = fwd > 0 ? k : 31 - k;
      c.fillStyle = pal[ch] ?? col;
      c.fillRect(hor ? along : r, hor ? r : along, 1, 1);
    }
  }
  c.fillStyle = "rgba(255,255,255,.18)";
  if (hor) c.fillRect(3, 2, 26, 1);
  else c.fillRect(2, 3, 1, 26);
  carSpriteCache.set(key, cv);
  return cv;
}

/** 世界坐标里画一辆 4 倍精度的车（中心 x, y，朝 dx/dy），走离屏缓存单 quad 绘制。 */
export function drawCarHD(
  c: Ctx2D,
  x: number,
  y: number,
  dx: number,
  dy: number,
  col: string,
  variant: CarVariant = "sedan",
): void {
  const hor = dx !== 0 || dy === 0;
  const dir: 0 | 1 | 2 | 3 = hor ? (dx >= 0 ? 0 : 1) : dy >= 0 ? 2 : 3;
  const sp = getCarSprite(variant, col, dir);
  const w = (hor ? 32 : 12) / 4;
  const h = (hor ? 12 : 32) / 4;
  c.drawImage(sp as unknown as CanvasImageSource, x - w / 2, y - h / 2, sp.width / 4, sp.height / 4);
}

/** 直接在 4x 烘焙画布上画车（city4x 静态停车位用）。 */
export function drawCar4(c: Ctx2D, cx: number, cy: number, dx: number, dy: number, col: string, variant: CarVariant = "sedan") {
  const hor = dx !== 0 || dy === 0;
  const dir: 0 | 1 | 2 | 3 = hor ? (dx >= 0 ? 0 : 1) : dy >= 0 ? 2 : 3;
  const sp = getCarSprite(variant, col, dir);
  const w = hor ? 32 : 12;
  const h = hor ? 12 : 32;
  c.drawImage(sp as unknown as CanvasImageSource, Math.round(cx - w / 2), Math.round(cy - h / 2));
}

/** 人（俯视略带正面）：6×14。头发、脸、上衣、手、裤子、鞋。kid 矮一截。 */
export function drawPerson4(c: Ctx2D, x: number, foot: number, o: { hair: string; skin: string; shirt: string; pants: string; kid?: boolean; step?: number }) {
  const h = o.kid ? 9 : 14;
  const y = foot - h + 1;
  const X = Math.round(x);
  rect(c, X + 1, foot - 1, 6, 2, "rgba(0,0,0,.25)"); // 影子
  rect(c, X + 1, y, 4, 2, o.hair);
  rect(c, X + 1, y + 2, 4, 2, o.skin);
  px(c, X + 1, y + 2, o.hair);
  const bodyH = o.kid ? 3 : 5;
  rect(c, X, y + 4, 6, bodyH, o.shirt);
  rect(c, X, y + 4, 6, 1, shade(o.shirt, 0.2));
  px(c, X, y + 4 + bodyH - 1, o.skin);
  px(c, X + 5, y + 4 + bodyH - 1, o.skin);
  const legY = y + 4 + bodyH;
  const legH = foot - legY;
  const st = (o.step ?? 0) % 2;
  rect(c, X + 1, legY, 2, legH - st, o.pants);
  rect(c, X + 3, legY, 2, legH - (1 - st), o.pants);
  px(c, X + 1, foot - st, "#1a1a1e");
  px(c, X + 4, foot - (1 - st), "#1a1a1e");
}


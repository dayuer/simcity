// 像素绘制工具：从原型 index.html 逐行搬过来的 3x5/5x7 点阵字库、调色、精灵。
// 城市的随机纹理用固定种子的 mulberry32（与原型一致），运行中的视觉粒子用
// Math.random（纯显示，不影响模拟）。

export function mulberry32(a: number): () => number {
  return function () {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export type Ctx2D = CanvasRenderingContext2D;

/** GL 绘制上下文额外提供的能力；真正的 Canvas2D 上下文没有，调用前先探测，探测不到就走原来的渐变代码。 */
export interface GfxExt {
  softDisc(x: number, y: number, r: number, rgb: readonly [number, number, number], a: number): void;
  headBeam(corners: readonly number[], a: number): void;
  flush(): void;
}
const ext = (c: Ctx2D) => c as unknown as Partial<GfxExt>;

/** 柔边圆光斑：中心不透明度 a，到半径 r 线性衰减到 0（雾、警灯光晕）。 */
export function softDisc(c: Ctx2D, x: number, y: number, r: number, rgb: readonly [number, number, number], a: number) {
  const e = ext(c);
  if (e.softDisc) {
    e.softDisc(x, y, r, rgb, a);
    return;
  }
  const gr = c.createRadialGradient(x, y, 0, x, y, r);
  gr.addColorStop(0, `rgba(${rgb[0]},${rgb[1]},${rgb[2]},${a})`);
  gr.addColorStop(1, `rgba(${rgb[0]},${rgb[1]},${rgb[2]},0)`);
  c.fillStyle = gr;
  c.fillRect(x - r, y - r, r * 2, r * 2);
}

/** 提交本帧（GL 上下文才有；Canvas2D 是立即绘制，什么都不用做）。 */
export function gfxFlush(c: Ctx2D) {
  ext(c).flush?.();
}

export const rect = (c: Ctx2D, x: number, y: number, w: number, h: number, col: string) => {
  c.fillStyle = col;
  c.fillRect(x, y, w, h);
};

export const px = (c: Ctx2D, x: number, y: number, col: string) => {
  c.fillStyle = col;
  c.fillRect(x, y, 1, 1);
};

/** 颜色明暗（k ∈ -1..1）。 */
export function shade(hex: string, k: number): string {
  const n = parseInt(hex.slice(1), 16);
  let r = n >> 16;
  let g = (n >> 8) & 255;
  let b = n & 255;
  if (k < 0) {
    r *= 1 + k;
    g *= 1 + k;
    b *= 1 + k;
  } else {
    r += (255 - r) * k;
    g += (255 - g) * k;
    b += (255 - b) * k;
  }
  return (
    "#" +
    ((1 << 24) | (Math.round(r) << 16) | (Math.round(g) << 8) | Math.round(b)).toString(16).slice(1)
  );
}

export function hexA(col: string, a: number): string {
  const n = parseInt(col.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
}

/** rgba 模板（字母 A 留给 glow 替换成透明度，与原型一致）。 */
export function hexAT(col: string): string {
  const n = parseInt(col.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},A)`;
}

/** 3x5 点阵字库（原型 FONT）。 */
export const FONT: Record<string, string> = {
  "0": "111101101101111", "1": "010110010010111", "2": "111001111100111", "3": "111001111001111", "4": "101101111001001",
  "5": "111100111001111", "6": "111100111101111", "7": "111001010010010", "8": "111101111101111", "9": "111101111001111",
  A: "010101111101101", B: "110101110101110", C: "011100100100011", E: "111100110100111", H: "101101111101101",
  I: "111010010010111", K: "101110100110101", L: "100100100100111", O: "010101101101010", P: "110101110100100",
  Q: "010101101110011", R: "110101110101101", T: "111010010010010", U: "101101101101111", V: "101101101101010",
  Y: "101101010010010", ">": "100010001010100", "¥": "101010111010010", "+": "000010111010000", "-": "000000111000000",
  "!": "010010010000010", ":": "000010000010000", " ": "000000000000000", ".": "000000000000010",
};

export function text(c: Ctx2D, s: string, x: number, y: number, col: string) {
  c.fillStyle = col;
  for (let k = 0; k < s.length; k++) {
    const gph = FONT[s[k]] ?? FONT[" "];
    for (let i = 0; i < 15; i++) if (gph[i] === "1") c.fillRect(x + k * 4 + (i % 3), y + Math.floor(i / 3), 1, 1);
  }
}

export const textW = (s: string) => s.length * 4 - 1;

/** 5x7 数字字库（地图气泡用）。 */
export const FONT5: Record<string, string> = {
  "0": "01110100011001110101110011000101110", "1": "00100011000010000100001000010001110", "2": "01110100010000100010001000100011111",
  "3": "11110000010000101110000010000111110", "4": "00010001100101010010111110001000010", "5": "11111100001111000001000011000101110",
  "6": "00110010001000011110100011000101110", "7": "11111000010001000100010000100001000", "8": "01110100011000101110100011000101110",
  "9": "01110100011000101111000010001001100", "¥": "10001010100010011111001001111100100",
};

export function text5(c: Ctx2D, s: string, x: number, y: number, col: string) {
  c.fillStyle = col;
  for (let k = 0; k < s.length; k++) {
    const gph = FONT5[s[k]];
    if (!gph) continue;
    for (let i = 0; i < 35; i++) if (gph[i] === "1") c.fillRect(x + k * 6 + (i % 5), y + Math.floor(i / 5), 1, 1);
  }
}

export const text5W = (s: string) => s.length * 6 - 1;

/** 缩放后第 i 格的起点和宽（最近邻放大，相邻格无缝；倍数为 1 时就是 i 和 1）。 */
function cell(i: number, k: number): [number, number] {
  const a = Math.round(i * k);
  return [a, Math.max(1, Math.round((i + 1) * k) - a)];
}

/** 行字符画精灵，pal 是字符 → 颜色。k 是放大倍数（默认 1）。 */
export function sprite(c: Ctx2D, rows: string[], pal: Record<string, string>, x: number, y: number, flip: boolean, k = 1) {
  for (let j = 0; j < rows.length; j++) {
    const [cy, ch] = cell(j, k);
    for (let i = 0; i < rows[j].length; i++) {
      const ch0 = rows[j][flip ? rows[j].length - 1 - i : i];
      if (ch0 !== ".") {
        const [cx, cw] = cell(i, k);
        c.fillStyle = pal[ch0];
        c.fillRect(x + cx, y + cy, cw, ch);
      }
    }
  }
}

/** 精灵描边（选中/阴影用）。k 是放大倍数（默认 1，保持原来的四点描边）。 */
export function outlineSprite(c: Ctx2D, rows: string[], x: number, y: number, flip: boolean, col: string, k = 1) {
  c.fillStyle = col;
  for (let j = 0; j < rows.length; j++) {
    for (let i = 0; i < rows[j].length; i++) {
      const ch0 = rows[j][flip ? rows[j].length - 1 - i : i];
      if (ch0 === ".") continue;
      if (k === 1) {
        c.fillRect(x + i - 1, y + j, 1, 1);
        c.fillRect(x + i + 1, y + j, 1, 1);
        c.fillRect(x + i, y + j - 1, 1, 1);
        c.fillRect(x + i, y + j + 1, 1, 1);
      } else {
        const [cx, cw] = cell(i, k);
        const [cy, chh] = cell(j, k);
        c.fillRect(x + cx - 1, y + cy, cw + 2, chh);
        c.fillRect(x + cx, y + cy - 1, cw, chh + 2);
      }
    }
  }
}

/** 径向光晕。 */
export function glow(c: Ctx2D, x: number, y: number, r: number, col: string, a: number) {
  const gr = c.createRadialGradient(x, y, 0, x, y, r);
  gr.addColorStop(0, col.replace("A", String(a)));
  gr.addColorStop(1, col.replace("A", "0"));
  c.fillStyle = gr;
  c.fillRect(x - r, y - r, r * 2, r * 2);
}

/** 像素车（路上的车）。 */
/**
 * 俯视小汽车，8×3 像素：一个车长正好一格，车宽 3 正好放进半幅路（8 像素路面，中线在第 4 像素），不压线。
 * 朝右为基准：车尾尾灯 T → 后窗 w → 车顶 R → 前挡风 g → 引擎盖 b → 车头大灯 H。
 * 朝左水平翻转，朝上/下转置成 3×8。位置取整和交通规则包的 carRect 一致。
 */
const CAR_R = [
  "TwRRggbH",
  "bwRRgGbb",
  "TwRRggbH",
];
export function drawCar(
  c: Ctx2D, x: number, y: number, dx: number, dy: number, col: string, mark: boolean, now: number,
) {
  const hor = dx !== 0 || dy === 0;
  const w = hor ? 8 : 3;
  const h = hor ? 3 : 8;
  const x0 = Math.round(x - w / 2);
  const y0 = Math.round(y - h / 2);
  const pal: Record<string, string> = {
    b: col,
    R: shade(col, 0.22),
    w: "#26314c",
    g: "#2f3d5e",
    G: "#7f9cc8",
    H: "#fff4c4",
    T: "#ff3b3b",
  };
  // 投影（往右下 1 像素，落在路面上）
  c.fillStyle = "rgba(0,0,0,.35)";
  c.fillRect(x0 + 1, y0 + 1, w, h);
  const fwd = hor ? (dx >= 0 ? 1 : -1) : dy >= 0 ? 1 : -1;
  for (let r = 0; r < 3; r++) {
    for (let k = 0; k < 8; k++) {
      const ch = CAR_R[r][k];
      const along = fwd > 0 ? k : 7 - k;
      const px0 = hor ? x0 + along : x0 + r;
      const py0 = hor ? y0 + r : y0 + along;
      c.fillStyle = pal[ch];
      c.fillRect(px0, py0, 1, 1);
    }
  }
  if (mark) {
    // mark：车顶一颗闪的琥珀色顶灯（剧本用它标出自家的车）
    const on = Math.floor(now / 300) % 2;
    const mx = hor ? x0 + (fwd > 0 ? 3 : 4) : x0 + 1;
    const my = hor ? y0 + 1 : y0 + (fwd > 0 ? 3 : 4);
    c.fillStyle = on ? "#ffb02e" : "#ffe2a0";
    c.fillRect(mx, my, 1, 1);
  }
}

/**
 * 车头灯：从车头两盏灯往前打的一束光（梯形光锥），近处窄而亮、远处宽而淡，不是一个光球。
 * 车长 8，光束从车头起往前 16 像素，宽度从 3 张到 7，基本不出自己那半幅路。
 */
export function headlight(c: Ctx2D, x: number, y: number, dx: number, dy: number, k: number) {
  if (k <= 0.02) return;
  const hor = dx !== 0 || dy === 0;
  const f = hor ? (dx >= 0 ? 1 : -1) : dy >= 0 ? 1 : -1;
  const LEN = 16;
  const W0 = 1.5;
  const W1 = 3.5;
  // 车头位置（车身中心往前半个车长）
  const hx = hor ? x + f * 4 : x;
  const hy = hor ? y : y + f * 4;
  const ex = hor ? hx + f * LEN : hx;
  const ey = hor ? hy : hy + f * LEN;
  const e = ext(c);
  if (e.headBeam) {
    e.headBeam(
      hor ? [hx, hy - W0, ex, ey - W1, ex, ey + W1, hx, hy + W0] : [hx - W0, hy, ex - W1, ey, ex + W1, ey, hx + W0, hy],
      0.55 * k,
    );
    return;
  }
  const gr = c.createLinearGradient(hx, hy, ex, ey);
  gr.addColorStop(0, `rgba(255,240,190,${0.55 * k})`);
  gr.addColorStop(0.45, `rgba(255,236,170,${0.22 * k})`);
  gr.addColorStop(1, "rgba(255,236,170,0)");
  c.fillStyle = gr;
  c.beginPath();
  if (hor) {
    c.moveTo(hx, hy - W0);
    c.lineTo(ex, ey - W1);
    c.lineTo(ex, ey + W1);
    c.lineTo(hx, hy + W0);
  } else {
    c.moveTo(hx - W0, hy);
    c.lineTo(ex - W1, ey);
    c.lineTo(ex + W1, ey);
    c.lineTo(hx + W0, hy);
  }
  c.closePath();
  c.fill();
}

/**
 * 警车顶灯：车顶一排两颗灯，红蓝交替快闪（亮 120ms 换一边，每闪两下停一拍）。
 * 先画车（drawCar，白车身），再调这个。glowK > 0 时（天黑）在车周围打红蓝光晕。
 */
export function drawPoliceLights(c: Ctx2D, x: number, y: number, dx: number, dy: number, now: number, glowK: number) {
  const hor = dx !== 0 || dy === 0;
  const w = hor ? 8 : 3;
  const h = hor ? 3 : 8;
  const x0 = Math.round(x - w / 2);
  const y0 = Math.round(y - h / 2);
  const fwd = hor ? (dx >= 0 ? 1 : -1) : dy >= 0 ? 1 : -1;
  // 灯排在车顶（沿车身第 3 列），横跨整个车宽：一端红、一端蓝
  const along = fwd > 0 ? 3 : 4;
  const phase = Math.floor(now / 120) % 6; // 0,2 红亮；1,3 蓝亮；4,5 都暗一拍
  const redOn = phase === 0 || phase === 2;
  const blueOn = phase === 1 || phase === 3;
  const RED = redOn ? "#ff2a3a" : "#5a1018";
  const BLUE = blueOn ? "#2f7bff" : "#10224a";
  const ends: [number, number, string][] = hor
    ? [[x0 + along, y0, RED], [x0 + along, y0 + 2, BLUE], [x0 + along, y0 + 1, "#20232c"]]
    : [[x0, y0 + along, RED], [x0 + 2, y0 + along, BLUE], [x0 + 1, y0 + along, "#20232c"]];
  for (const [px0, py0, col] of ends) {
    c.fillStyle = col;
    c.fillRect(px0, py0, 1, 1);
  }
  if (glowK > 0.02 && (redOn || blueOn)) {
    const gx = hor ? x0 + along + 0.5 : x0 + 1.5;
    const gy = hor ? y0 + 1.5 : y0 + along + 0.5;
    softDisc(c, gx, gy, 9, redOn ? [255, 42, 58] : [47, 123, 255], 0.55 * glowK);
  }
}

/** 选中框的四个角。 */
export function corners(c: Ctx2D, x: number, y: number, w: number, h: number, col: string) {
  c.fillStyle = col;
  const cs: [number, number, number, number][] = [
    [x, y, 1, 1], [x + w - 1, y, -1, 1], [x, y + h - 1, 1, -1], [x + w - 1, y + h - 1, -1, -1],
  ];
  for (const [cx, cy, sx, sy] of cs) {
    c.fillRect(cx, cy, 1, 1);
    c.fillRect(cx + sx, cy, 1, 1);
    c.fillRect(cx + 2 * sx, cy, 1, 1);
    c.fillRect(cx, cy + sy, 1, 1);
    c.fillRect(cx, cy + 2 * sy, 1, 1);
  }
}

/** 目的地的大头针。 */
const PIN = [".ttt.", "ttwtt", "ttwtt", ".ttt.", "..t..", "..t.."];
export function pin(c: Ctx2D, x: number, y: number, now: number) {
  const b = Math.floor(now / 300) % 2;
  outlineSprite(c, PIN, x - 2, y - 9 - b, false, "#0a0b14");
  sprite(c, PIN, { t: "#43d3c8", w: "#ffffff" }, x - 2, y - 9 - b, false);
}

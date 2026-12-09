// 颜色字符串 → [r, g, b（0–255）, a（0–1）]，以及打包成顶点用的预乘 RGBA 字节。
// 渲染代码里的颜色都是 #hex 或 rgb()/rgba()；透明度会随帧变化（夜幕 rgba(9,12,40,dk)），
// 所以缓存要有上限，满了就清空。

export type RGBA = readonly [number, number, number, number];

const FALLBACK: RGBA = [255, 0, 255, 1];
const CACHE_MAX = 512;
const cache = new Map<string, RGBA>();
let warned = false;

const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);

function parse(s: string): RGBA | null {
  const t = s.trim().toLowerCase();
  if (t.startsWith("#")) {
    const h = t.slice(1);
    if (/^[0-9a-f]{3}$/.test(h)) {
      return [parseInt(h[0]! + h[0]!, 16), parseInt(h[1]! + h[1]!, 16), parseInt(h[2]! + h[2]!, 16), 1];
    }
    if (/^[0-9a-f]{6}$/.test(h)) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), 1];
    }
    if (/^[0-9a-f]{8}$/.test(h)) {
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), parseInt(h.slice(6, 8), 16) / 255];
    }
    return null;
  }
  const m = /^rgba?\(\s*([\d.]+)\s*,\s*([-\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.e+-]+)\s*)?\)$/.exec(t);
  if (!m) return null;
  return [
    clamp(parseFloat(m[1]!), 0, 255),
    clamp(parseFloat(m[2]!), 0, 255),
    clamp(parseFloat(m[3]!), 0, 255),
    m[4] === undefined ? 1 : clamp(parseFloat(m[4]), 0, 1),
  ];
}

export function parseColor(s: string): RGBA {
  const hit = cache.get(s);
  if (hit) return hit;
  let c = parse(s);
  if (!c) {
    if (!warned) {
      warned = true;
      console.warn(`gfx: 不认识的颜色 "${s}"，按品红处理`);
    }
    c = FALLBACK;
  }
  if (cache.size >= CACHE_MAX) cache.clear();
  cache.set(s, c);
  return c;
}

/** 预乘后打包：字节顺序 r,g,b,a（小端 Uint32 的低字节是 r），顶点属性按 normalized UNSIGNED_BYTE 读。 */
export function packPremul(r: number, g: number, b: number, a: number): number {
  const A = clamp(a, 0, 1);
  const r8 = Math.round(clamp(r * A, 0, 255));
  const g8 = Math.round(clamp(g * A, 0, 255));
  const b8 = Math.round(clamp(b * A, 0, 255));
  const a8 = Math.round(A * 255);
  return ((a8 << 24) | (b8 << 16) | (g8 << 8) | r8) >>> 0;
}

const SVG_NS = "http://www.w3.org/2000/svg";

export type PixelIconName =
  | "coin"
  | "star"
  | "moon"
  | "horn"
  | "shop"
  | "trophy"
  | "scroll"
  | "lock"
  | "weather"
  | "hawk"
  | "xiaozhou"
  | "gear"
  | "radar"
  | "ebike"
  | "station"
  | "medalGold"
  | "medalSilver"
  | "medalBronze"
  | "chart";

export interface RectDef {
  x: number;
  y: number;
  w: number;
  h: number;
  fill: string;
}

export const PIXEL_ICONS: Record<PixelIconName, { size: number; rects: RectDef[] }> = {
  coin: {
    size: 16,
    rects: [
      { x: 5, y: 2, w: 6, h: 12, fill: "#ffb02e" },
      { x: 3, y: 4, w: 10, h: 8, fill: "#ffb02e" },
      { x: 5, y: 3, w: 6, h: 2, fill: "#ffd77f" },
      { x: 4, y: 5, w: 2, h: 6, fill: "#ffd77f" },
      { x: 7, y: 5, w: 2, h: 6, fill: "#b8720c" },
      { x: 5, y: 12, w: 6, h: 2, fill: "#b8720c" },
    ],
  },
  star: {
    size: 16,
    rects: [
      { x: 7, y: 1, w: 2, h: 14, fill: "#ffb02e" },
      { x: 2, y: 5, w: 12, h: 3, fill: "#ffb02e" },
      { x: 4, y: 8, w: 8, h: 3, fill: "#ffb02e" },
      { x: 3, y: 11, w: 3, h: 3, fill: "#ffd77f" },
      { x: 10, y: 11, w: 3, h: 3, fill: "#b8720c" },
      { x: 6, y: 4, w: 4, h: 4, fill: "#ffd77f" },
    ],
  },
  moon: {
    size: 16,
    rects: [
      { x: 6, y: 2, w: 6, h: 2, fill: "#43d3c8" },
      { x: 4, y: 4, w: 4, h: 8, fill: "#43d3c8" },
      { x: 3, y: 6, w: 3, h: 4, fill: "#43d3c8" },
      { x: 6, y: 12, w: 6, h: 2, fill: "#43d3c8" },
      { x: 10, y: 10, w: 3, h: 2, fill: "#8ef0e8" },
      { x: 5, y: 4, w: 2, h: 4, fill: "#8ef0e8" },
    ],
  },
  horn: {
    size: 16,
    rects: [
      { x: 10, y: 3, w: 3, h: 10, fill: "#ffb02e" },
      { x: 7, y: 5, w: 3, h: 6, fill: "#ffd77f" },
      { x: 3, y: 6, w: 4, h: 4, fill: "#ece8f7" },
      { x: 4, y: 10, w: 2, h: 4, fill: "#8c92b8" },
      { x: 13, y: 5, w: 2, h: 6, fill: "#ff5d6c" },
    ],
  },
  shop: {
    size: 16,
    rects: [
      { x: 2, y: 3, w: 12, h: 3, fill: "#ff5d6c" },
      { x: 4, y: 3, w: 2, h: 3, fill: "#ece8f7" },
      { x: 8, y: 3, w: 2, h: 3, fill: "#ece8f7" },
      { x: 12, y: 3, w: 2, h: 3, fill: "#ece8f7" },
      { x: 3, y: 6, w: 10, h: 8, fill: "#ffb02e" },
      { x: 6, y: 9, w: 4, h: 5, fill: "#2a1700" },
      { x: 4, y: 7, w: 3, h: 2, fill: "#43d3c8" },
    ],
  },
  trophy: {
    size: 16,
    rects: [
      { x: 4, y: 2, w: 8, h: 6, fill: "#ffb02e" },
      { x: 2, y: 3, w: 2, h: 3, fill: "#ffd77f" },
      { x: 12, y: 3, w: 2, h: 3, fill: "#b8720c" },
      { x: 5, y: 8, w: 6, h: 2, fill: "#ffd77f" },
      { x: 7, y: 10, w: 2, h: 3, fill: "#ffb02e" },
      { x: 4, y: 13, w: 8, h: 2, fill: "#b8720c" },
    ],
  },
  chart: {
    size: 16,
    rects: [
      { x: 2, y: 13, w: 12, h: 1, fill: "#ece8f7" },
      { x: 3, y: 8, w: 2, h: 5, fill: "#43d3c8" },
      { x: 6, y: 5, w: 2, h: 8, fill: "#ffb02e" },
      { x: 9, y: 9, w: 2, h: 4, fill: "#7be08a" },
      { x: 12, y: 3, w: 2, h: 10, fill: "#ff5d6c" },
    ],
  },
  scroll: {
    size: 16,
    rects: [
      { x: 4, y: 2, w: 9, h: 12, fill: "#ece8f7" },
      { x: 3, y: 2, w: 2, h: 3, fill: "#ffb02e" },
      { x: 3, y: 11, w: 2, h: 3, fill: "#ffb02e" },
      { x: 6, y: 5, w: 5, h: 2, fill: "#333b63" },
      { x: 6, y: 8, w: 5, h: 2, fill: "#333b63" },
      { x: 6, y: 11, w: 3, h: 1, fill: "#ff5d6c" },
    ],
  },
  lock: {
    size: 16,
    rects: [
      { x: 5, y: 2, w: 6, h: 2, fill: "#8c92b8" },
      { x: 5, y: 4, w: 2, h: 3, fill: "#8c92b8" },
      { x: 9, y: 4, w: 2, h: 3, fill: "#8c92b8" },
      { x: 3, y: 7, w: 10, h: 7, fill: "#ffb02e" },
      { x: 7, y: 9, w: 2, h: 3, fill: "#2a1700" },
    ],
  },
  weather: {
    size: 16,
    rects: [
      { x: 5, y: 4, w: 6, h: 2, fill: "#ece8f7" },
      { x: 3, y: 6, w: 10, h: 4, fill: "#ece8f7" },
      { x: 4, y: 12, w: 2, h: 2, fill: "#43d3c8" },
      { x: 7, y: 11, w: 2, h: 2, fill: "#43d3c8" },
      { x: 10, y: 12, w: 2, h: 2, fill: "#43d3c8" },
    ],
  },
  hawk: {
    size: 16,
    rects: [
      { x: 3, y: 3, w: 10, h: 2, fill: "#ffb02e" },
      { x: 7, y: 5, w: 2, h: 8, fill: "#ffb02e" },
      { x: 4, y: 6, w: 8, h: 2, fill: "#ffd77f" },
      { x: 4, y: 9, w: 8, h: 2, fill: "#ffb02e" },
      { x: 5, y: 12, w: 6, h: 2, fill: "#b8720c" },
    ],
  },
  xiaozhou: {
    size: 16,
    rects: [
      // 背景
      { x: 0, y: 0, w: 16, h: 16, fill: "#232a4a" },
      // 头发
      { x: 4, y: 2, w: 8, h: 3, fill: "#1b1e2e" },
      { x: 3, y: 4, w: 2, h: 5, fill: "#1b1e2e" },
      { x: 11, y: 4, w: 2, h: 5, fill: "#1b1e2e" },
      // 脸
      { x: 5, y: 5, w: 6, h: 6, fill: "#ffd2a6" },
      // 眼睛
      { x: 6, y: 7, w: 1, h: 2, fill: "#0c0d18" },
      { x: 9, y: 7, w: 1, h: 2, fill: "#0c0d18" },
      // 耳麦
      { x: 2, y: 5, w: 2, h: 4, fill: "#43d3c8" },
      { x: 4, y: 9, w: 3, h: 1, fill: "#43d3c8" },
      // 衣服
      { x: 3, y: 12, w: 10, h: 4, fill: "#ffb02e" },
      { x: 6, y: 12, w: 4, h: 4, fill: "#ece8f7" },
    ],
  },
  gear: {
    size: 16,
    rects: [
      { x: 6, y: 2, w: 4, h: 12, fill: "#43d3c8" },
      { x: 2, y: 6, w: 12, h: 4, fill: "#43d3c8" },
      { x: 4, y: 4, w: 8, h: 8, fill: "#43d3c8" },
      { x: 6, y: 6, w: 4, h: 4, fill: "#1a1f38" },
    ],
  },
  radar: {
    size: 16,
    rects: [
      { x: 5, y: 2, w: 6, h: 2, fill: "#ffb02e" },
      { x: 3, y: 4, w: 2, h: 8, fill: "#ffb02e" },
      { x: 11, y: 4, w: 2, h: 8, fill: "#ffb02e" },
      { x: 5, y: 12, w: 6, h: 2, fill: "#ffb02e" },
      { x: 7, y: 7, w: 2, h: 2, fill: "#ff5d6c" },
      { x: 9, y: 5, w: 2, h: 2, fill: "#43d3c8" },
    ],
  },
  ebike: {
    size: 16,
    rects: [
      { x: 3, y: 9, w: 3, h: 4, fill: "#8c92b8" },
      { x: 10, y: 9, w: 3, h: 4, fill: "#8c92b8" },
      { x: 5, y: 7, w: 6, h: 3, fill: "#43d3c8" },
      { x: 9, y: 4, w: 2, h: 4, fill: "#ece8f7" },
      { x: 4, y: 5, w: 3, h: 2, fill: "#ffb02e" },
    ],
  },
  station: {
    size: 16,
    rects: [
      { x: 3, y: 4, w: 10, h: 3, fill: "#ffb02e" },
      { x: 4, y: 7, w: 8, h: 7, fill: "#333b63" },
      { x: 6, y: 9, w: 4, h: 5, fill: "#43d3c8" },
      { x: 6, y: 2, w: 4, h: 2, fill: "#ffd77f" },
    ],
  },
  medalGold: {
    size: 16,
    rects: [
      // 丝带
      { x: 4, y: 1, w: 3, h: 4, fill: "#ff5d6c" },
      { x: 9, y: 1, w: 3, h: 4, fill: "#ff5d6c" },
      { x: 6, y: 4, w: 4, h: 2, fill: "#d43b49" },
      // 金色圆牌
      { x: 5, y: 6, w: 6, h: 9, fill: "#ffb02e" },
      { x: 3, y: 8, w: 10, h: 5, fill: "#ffb02e" },
      { x: 5, y: 7, w: 6, h: 2, fill: "#ffd77f" },
      { x: 7, y: 8, w: 2, h: 5, fill: "#fff2b2" },
    ],
  },
  medalSilver: {
    size: 16,
    rects: [
      { x: 4, y: 1, w: 3, h: 4, fill: "#43d3c8" },
      { x: 9, y: 1, w: 3, h: 4, fill: "#43d3c8" },
      { x: 6, y: 4, w: 4, h: 2, fill: "#289b92" },
      // 银色圆牌
      { x: 5, y: 6, w: 6, h: 9, fill: "#c6d0e6" },
      { x: 3, y: 8, w: 10, h: 5, fill: "#c6d0e6" },
      { x: 5, y: 7, w: 6, h: 2, fill: "#ffffff" },
      { x: 6, y: 9, w: 4, h: 3, fill: "#8c98b8" },
    ],
  },
  medalBronze: {
    size: 16,
    rects: [
      { x: 4, y: 1, w: 3, h: 4, fill: "#4c588c" },
      { x: 9, y: 1, w: 3, h: 4, fill: "#4c588c" },
      { x: 6, y: 4, w: 4, h: 2, fill: "#333b63" },
      // 铜色圆牌
      { x: 5, y: 6, w: 6, h: 9, fill: "#cd7f32" },
      { x: 3, y: 8, w: 10, h: 5, fill: "#cd7f32" },
      { x: 5, y: 7, w: 6, h: 2, fill: "#f0a868" },
      { x: 6, y: 9, w: 4, h: 3, fill: "#8a4f16" },
    ],
  },
};

export function svgIcon(name: PixelIconName, sizePx = 18, className = "px-svg"): SVGSVGElement {
  const def = PIXEL_ICONS[name];
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", `0 0 ${def.size} ${def.size}`);
  svg.setAttribute("width", String(sizePx));
  svg.setAttribute("height", String(sizePx));
  svg.setAttribute("shape-rendering", "crispEdges");
  svg.setAttribute("aria-hidden", "true");
  if (className) svg.setAttribute("class", className);
  for (const r of def.rects) {
    const rect = document.createElementNS(SVG_NS, "rect");
    rect.setAttribute("x", String(r.x));
    rect.setAttribute("y", String(r.y));
    rect.setAttribute("width", String(r.w));
    rect.setAttribute("height", String(r.h));
    rect.setAttribute("fill", r.fill);
    svg.append(rect);
  }
  return svg;
}

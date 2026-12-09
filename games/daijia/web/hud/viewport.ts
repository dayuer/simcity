import { H, TS, W } from "../../../../platform/web/src/city/city";

export interface MapCoverLayout {
  scale: number;
  displayW: number;
  displayH: number;
  offsetX: number;
  offsetY: number;
}

/**
 * 计算全屏 cover 缩放与居中偏移：
 * 取 Math.max(viewW/mapW, viewH/mapH)，尽量整数倍，铺不满时向上取整，
 * 保证 displayW >= viewW 且 displayH >= viewH，四边绝不留白。
 */
export function computeMapCover(
  viewW: number,
  viewH: number,
  mapW = W,
  mapH = H,
): MapCoverLayout {
  const safeW = Math.max(1, viewW);
  const safeH = Math.max(1, viewH);
  const raw = Math.max(safeW / mapW, safeH / mapH);
  const scale = Math.max(1, Math.ceil(raw));
  const displayW = mapW * scale;
  const displayH = mapH * scale;
  const offsetX = Math.round((safeW - displayW) / 2);
  const offsetY = Math.round((safeH - displayH) / 2);
  return { scale, displayW, displayH, offsetX, offsetY };
}

/**
 * 将平移偏移量限制在合法范围内：地图比视口大的方向不露白，
 * 比视口小的方向居中（整张都看得见，无需平移）。
 */
export function clampMapOffset(
  offsetX: number,
  offsetY: number,
  viewW: number,
  viewH: number,
  displayW: number,
  displayH: number,
): { offsetX: number; offsetY: number } {
  const axis = (off: number, view: number, disp: number) =>
    disp <= view ? Math.round((view - disp) / 2) : Math.max(view - disp, Math.min(0, off));
  return {
    offsetX: axis(offsetX, viewW, displayW),
    offsetY: axis(offsetY, viewH, displayH),
  };
}

/**
 * 「至少 6 个街区」的取景框（地图像素）：中间两列主街区 × 三排，连同四周的路。
 * 列：x 第 4–25 格（两条竖路之间的两列街区）；行：y 第 3–30 格（三排街区）。
 */
export const SIX_BLOCK_VIEW = { x: 4 * TS, y: 3 * TS, w: 22 * TS, h: 28 * TS };

/**
 * 竖长屏（很窄很高）用的取景框：一整列街区从上到下（右侧那列：商务区 / 夜店街 / 河 / 酒店，
 * 加上中间的主干道 14/15 列），共 7 排街区，同样不少于 6 个。屏幕越窄越高，用它放得越大。
 */
export const TALL_VIEW = { x: 14 * TS, y: 0, w: 12 * TS, h: 40 * TS };
/** 候选取景框：哪个能放得更大就用哪个（都保证至少 6 个街区完整可见）。 */
export const MAP_VIEWS = [SIX_BLOCK_VIEW, TALL_VIEW];

export interface MapFitLayout {
  /** 等比缩放（横纵相同，像素画不拉伸）。 */
  scale: number;
  /** 城市本体（W×H）在视口里的显示尺寸和左上角位置；视口超出城市的部分由郊区层填满。 */
  displayW: number;
  displayH: number;
  offsetX: number;
  offsetY: number;
}

/**
 * 地图固定放在上下两条 HUD 之间（不能拖动），适配不同比例的屏幕，不拉伸：
 * - 等比缩放：在几个「至少 6 个街区」的取景框里（两列三排 / 竖长屏的一整列），取能放得最大的那个；
 * - 缩放 >= 2 且取整最多缩 10% 时取整（像素更整齐），取整只会看到更多；
 * - 取景框居中；城市本体外露出的地方由郊区层补满，所以左右总是铺满的。
 */
export function computeMapFit(
  viewW: number,
  viewH: number,
  mapW = W,
  mapH = H,
): MapFitLayout {
  const safeW = Math.max(1, viewW);
  const safeH = Math.max(1, viewH);
  // 每个取景框能放多大，取最大的那个
  let view = SIX_BLOCK_VIEW;
  let scale = 0;
  for (const v of MAP_VIEWS) {
    const k = Math.min(safeW / v.w, safeH / v.h);
    if (k > scale) {
      scale = k;
      view = v;
    }
  }
  // 取整让像素更整齐，但最多只缩 10%（不然窄长屏会露出大片郊区）
  if (scale >= 2 && Math.floor(scale) >= scale * 0.9) scale = Math.floor(scale);
  const displayW = Math.round(mapW * scale);
  const displayH = Math.round(mapH * scale);
  const cx = view.x + view.w / 2;
  const cy = view.y + view.h / 2;
  // 城市比视口大的方向：把取景框居中但不露出城外；比视口小：城市居中，两边是郊区
  const axis = (viewLen: number, disp: number, c: number) => {
    if (disp <= viewLen) return Math.round((viewLen - disp) / 2);
    const o = Math.round(viewLen / 2 - c * scale);
    return Math.max(viewLen - disp, Math.min(0, o));
  };
  return {
    scale,
    displayW,
    displayH,
    offsetX: axis(safeW, displayW, cx),
    offsetY: axis(safeH, displayH, cy),
  };
}

/** 屏幕坐标（相对视口左上角）换算为原始地图像素坐标。 */
export function screenToMap(
  screenX: number,
  screenY: number,
  offsetX: number,
  offsetY: number,
  scale: number,
  scaleY = scale,
): { x: number; y: number } {
  return {
    x: (screenX - offsetX) / scale,
    y: (screenY - offsetY) / scaleY,
  };
}

/** 原始地图像素坐标换算为屏幕坐标（相对视口左上角）。 */
export function mapToScreen(
  mapX: number,
  mapY: number,
  offsetX: number,
  offsetY: number,
  scale: number,
  scaleY = scale,
): { x: number; y: number } {
  return {
    x: mapX * scale + offsetX,
    y: mapY * scaleY + offsetY,
  };
}

/** 屏幕坐标换算为地图格子坐标 (tx, ty)。 */
export function screenToTile(
  screenX: number,
  screenY: number,
  offsetX: number,
  offsetY: number,
  scale: number,
  tileSize = TS,
): { tx: number; ty: number } {
  const { x, y } = screenToMap(screenX, screenY, offsetX, offsetY, scale);
  return {
    tx: Math.floor(x / tileSize),
    ty: Math.floor(y / tileSize),
  };
}

/** 计算将指定地图像素点尽量居中到视口时的合法偏移量。 */
export function centerOnMapPoint(
  mapX: number,
  mapY: number,
  viewW: number,
  viewH: number,
  displayW: number,
  displayH: number,
  scale: number,
): { offsetX: number; offsetY: number } {
  const targetX = viewW / 2 - mapX * scale;
  const targetY = viewH / 2 - mapY * scale;
  return clampMapOffset(targetX, targetY, viewW, viewH, displayW, displayH);
}

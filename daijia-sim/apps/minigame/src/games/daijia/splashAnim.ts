// 微信小游戏开屏动画（零 WASM/网络依赖、纯代码像素画）：
// 侧视夜景饭店门口，一轮约 7 秒循环播放直到加载完成——
// 代驾司机骑折叠电动车赶到 → 喝了酒的客人出门递车钥匙 → 司机把折叠车收进后备箱 → 两人上车 → 亮灯出发。
// 场景画在低分辨率画布上，再最近邻整数倍放大，保证像素颗粒感；招牌、对白、进度这些文字在放大后的画布上画，保持清晰。
// 标题：「全城爆单」大字，「之」小字在下一行靠左，接着是「超级代驾」字标——
// 「超级」用 superdriver App 启动页的书法笔刷图（assets/chaoji.png），「代驾」照那边的白色粗体 + 紫色辉光。

import { mulberry32, px, rect, type Ctx2D } from "../../../../web/src/gfx/pixel";
import { getPlatform } from "../../../../web/src/platform";
import { FONT } from "../../../../web/src/ui/theme";
import type { Gfx } from "../../screen";
import type { ScreenCanvas } from "../../wxEnv";

export interface SplashController {
  start(): void;
  setStatus(text: string, progress: number): void;
  /** 加载完了：把当前这一轮动画播完（车开走、「出发！」淡出）再停，进主界面前 await 它。 */
  finish(): Promise<void>;
  /** 立即停（出错要马上给提示时用）。 */
  stop(): void;
}

export interface SplashOptions {
  /** 右上角胶囊按钮的下沿（逻辑像素），标题放在它下面。 */
  top: number;
  /** 底部安全区高度（逻辑像素）。 */
  bottom: number;
  /** 「超级」书法笔刷图（白字透明底）；异步加载，到了再重画标题，加载失败给 null 就用粗体字代替。 */
  brush: Promise<{ width: number; height: number } | null>;
}

/** 笔刷图原尺寸 384×159 对应的显示高度（逻辑像素）。 */
const BRUSH_H = 64;

// ---- 场景尺寸（世界像素）与时间轴（毫秒） ----
const SH = 96;
const MIN_SW = 92;
const SIDEWALK_TOP = 66;
const FOOT_WALK = 76; // 人行道上的脚底线
const FOOT_ROAD = 86; // 马路上的轮底 / 脚底线
const CYCLE = 7200;

const T = {
  rideEnd: 1300,
  fold: 1500,
  doorOpen: 1050,
  custOut: 1200,
  custDown: 1600,
  custMeet: 2100,
  driverUp0: 1700,
  driverUp1: 2100,
  give0: 2300,
  keyFly0: 2450,
  keyFly1: 2800,
  sparkle1: 3100,
  doorClose0: 2000,
  doorClose1: 2200,
  custWalk0: 3000,
  custWalk1: 3800,
  custGone: 4000,
  toScooter: 3300,
  toTrunk: 3700,
  trunkOpen0: 3650,
  stow0: 3750,
  stow1: 3950,
  trunkClose: 4150,
  toDoor0: 4100,
  toDoor1: 4600,
  doorFlash: 4750,
  lightsOn: 4650,
  drive0: 5200,
  drive1: 6400,
  go1: 6900,
} as const;

// ---- 调色 ----
const C = {
  night: "#0b0f1c",
  sky: ["#0b0f1c", "#10152a", "#151b36", "#1b2142"],
  skyline: "#151a2e",
  skylineHi: "#1c2238",
  win: ["#ffd98a", "#bfe6ff", "#ffb02e"],
  brick: "#5a2b2e",
  brickDk: "#46202a",
  eave: "#2e1418",
  sign: "#7e1b25",
  signRim: "#e0b33a",
  warm: "#ffcf7a",
  warmHi: "#fff0c8",
  sidewalk: "#343a4f",
  sidewalkLine: "#2b3044",
  curb: "#6c7286",
  road: "#1e2133",
  lane: "#3d3a4e",
  car: "#b8323a",
  carHi: "#dd5a5f",
  carDk: "#7c1f27",
  glass: "#2a3654",
  glassHi: "#5d76a8",
  tire: "#111216",
  hub: "#8f96b0",
  head: "#fff4c4",
  tail: "#ff3b3b",
  key: "#ffd34a",
  smoke: "#9aa0b4",
} as const;

interface PersonPal {
  top: string;
  topDk: string;
  pants: string;
  head: string;
  skin: string;
  shoe: string;
  helmet: boolean;
}

const DRIVER: PersonPal = { top: "#ffb02e", topDk: "#d98a1a", pants: "#24324f", head: "#ffcf4a", skin: "#f1c9a5", shoe: "#14161e", helmet: true };
const CUSTOMER: PersonPal = { top: "#2c3350", topDk: "#20263c", pants: "#20253a", head: "#1a1a22", skin: "#f1c9a5", shoe: "#3b2a20", helmet: false };

const clamp01 = (v: number) => (v < 0 ? 0 : v > 1 ? 1 : v);
const seg = (t: number, a: number, b: number) => clamp01((t - a) / (b - a));
const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
const easeOut = (k: number) => 1 - (1 - k) * (1 - k) * (1 - k);
const easeIn = (k: number) => k * k;
const easeInOut = (k: number) => (k < 0.5 ? 2 * k * k : 1 - 2 * (1 - k) * (1 - k));

/** 侧视小人（脚底中心 x、脚底线 f，dir=1 朝右 / -1 朝左）。step：0 站立，1/2 迈步。 */
function drawPerson(c: Ctx2D, x: number, f: number, dir: 1 | -1, p: PersonPal, step: 0 | 1 | 2, arm: "down" | "fwd" | "carry") {
  x = Math.round(x);
  f = Math.round(f);
  const R = (dx: number, dy: number, w: number, h: number, col: string) => rect(c, dir > 0 ? x + dx : x - dx - w, f + dy, w, h, col);
  // 影子
  c.fillStyle = "rgba(0,0,0,0.32)";
  c.fillRect(x - 4, f - 1, 8, 1);
  // 腿与鞋
  const legs: [number, number] = step === 0 ? [-3, 1] : step === 1 ? [-4, 2] : [-2, 0];
  for (const lx of legs) {
    R(lx, -5, 2, 4, p.pants);
    R(lx, -1, 3, 1, p.shoe);
  }
  R(-3, -6, 6, 1, p.pants);
  // 上身
  R(-3, -12, 6, 6, p.top);
  R(-3, -12, 1, 6, p.topDk);
  if (p.helmet) {
    R(-3, -9, 6, 1, "#fff3b0"); // 反光条
  } else {
    R(0, -12, 2, 3, "#e9ecf2"); // 白衬衫领口
    R(1, -11, 1, 3, "#d6303a"); // 领带
  }
  // 手臂
  if (arm === "fwd") {
    R(1, -11, 4, 2, p.topDk);
    R(5, -11, 1, 2, p.skin);
  } else {
    R(1, -11, 2, 4, p.topDk);
    R(1, -7, 2, 1, p.skin);
  }
  // 头
  R(-2, -16, 5, 4, p.skin);
  if (p.helmet) {
    R(-3, -19, 6, 3, p.head);
    R(-2, -20, 4, 1, p.head);
    R(-2, -19, 2, 1, "#fff0a0");
    R(1, -16, 3, 1, "#232a46"); // 护目镜沿
  } else {
    R(-3, -18, 6, 2, p.head);
    R(-3, -16, 1, 2, p.head);
    R(2, -14, 1, 1, "#f08a8a"); // 喝了酒的红脸
  }
  R(1, -15, 1, 1, "#1a1a22"); // 眼睛
}

/** 侧视折叠电动车（展开骑行）：x 车身中心，f 轮底线。 */
function drawScooter(c: Ctx2D, x: number, f: number, phase: number) {
  x = Math.round(x);
  const wheel = (wx: number) => {
    rect(c, wx - 1, f - 4, 3, 1, C.tire);
    rect(c, wx - 2, f - 3, 5, 2, C.tire);
    rect(c, wx - 1, f - 1, 3, 1, C.tire);
    px(c, wx, f - 2, C.hub);
    px(c, phase % 2 === 0 ? wx : wx - 1, phase % 2 === 0 ? f - 3 : f - 2, "#dce2f4");
  };
  wheel(x - 6);
  wheel(x + 6);
  rect(c, x - 6, f - 5, 12, 1, "#43d3c8"); // 踏板
  rect(c, x + 6, f - 13, 1, 9, "#43d3c8"); // 立管
  rect(c, x + 4, f - 13, 3, 1, "#d8deec"); // 车把
  px(c, x + 7, f - 11, C.head); // 前灯
  rect(c, x - 5, f - 8, 1, 3, "#43d3c8"); // 座杆
  rect(c, x - 7, f - 9, 4, 1, "#2b2f3d"); // 座垫
}

/** 折叠后的电动车（小方块，可拎）。 */
function drawScooterFolded(c: Ctx2D, x: number, f: number) {
  x = Math.round(x);
  f = Math.round(f);
  rect(c, x - 3, f - 3, 3, 3, C.tire);
  rect(c, x + 1, f - 3, 3, 3, C.tire);
  px(c, x - 2, f - 2, C.hub);
  px(c, x + 2, f - 2, C.hub);
  rect(c, x - 4, f - 5, 9, 2, "#43d3c8");
  rect(c, x + 3, f - 6, 2, 1, "#d8deec");
}

/** 骑车的司机（含车）。 */
function drawRider(c: Ctx2D, x: number, f: number, phase: number, bob: number) {
  drawScooter(c, x, f, phase);
  x = Math.round(x);
  const y = f - bob;
  rect(c, x - 4, y - 11, 6, 2, DRIVER.pants); // 大腿
  rect(c, x, y - 10, 2, 5, DRIVER.pants); // 小腿
  rect(c, x, y - 6, 3, 1, DRIVER.shoe);
  rect(c, x - 6, y - 17, 5, 7, DRIVER.top); // 上身
  rect(c, x - 6, y - 14, 5, 1, "#fff3b0");
  rect(c, x - 2, y - 16, 7, 2, DRIVER.topDk); // 手臂伸向车把
  px(c, x + 4, y - 15, DRIVER.skin);
  rect(c, x - 5, y - 21, 5, 4, DRIVER.skin); // 头
  rect(c, x - 6, y - 24, 6, 3, DRIVER.head);
  rect(c, x - 5, y - 25, 4, 1, DRIVER.head);
  rect(c, x - 2, y - 21, 3, 1, "#232a46");
  px(c, x - 2, y - 20, "#1a1a22");
}

interface CarOpts {
  lights: boolean;
  trunk: number; // 0 关 → 1 全开
  front: boolean; // 司机已上车
  rear: boolean; // 客人已上车
  wheel: number;
  flash: boolean; // 司机开门瞬间车门高亮
}

const CAR_LEN = 38;

/** 侧视轿车（朝右）：x0 车尾左端，g 轮底线。 */
function drawCar(c: Ctx2D, x0: number, g: number, o: CarOpts) {
  x0 = Math.round(x0);
  g = Math.round(g);
  c.fillStyle = "rgba(0,0,0,0.38)";
  c.fillRect(x0 + 1, g - 1, CAR_LEN - 2, 2);
  // 车舱（梯形）
  const cab: [number, number, number][] = [
    [g - 14, 13, 25],
    [g - 13, 11, 28],
    [g - 12, 10, 29],
    [g - 11, 9, 31],
  ];
  for (const [y, a, b] of cab) rect(c, x0 + a, y, b - a + 1, 1, C.car);
  rect(c, x0 + 13, g - 14, 13, 1, C.carHi);
  // 车窗
  const glassCol = o.flash ? C.warmHi : C.glass;
  rect(c, x0 + 12, g - 13, 7, 2, C.glass);
  rect(c, x0 + 11, g - 12, 1, 1, C.glass);
  rect(c, x0 + 21, g - 13, 6, 2, glassCol);
  rect(c, x0 + 27, g - 12, 1, 1, glassCol);
  px(c, x0 + 13, g - 13, C.glassHi);
  px(c, x0 + 22, g - 13, C.glassHi);
  if (o.rear) rect(c, x0 + 15, g - 13, 2, 2, "#141824");
  if (o.front) rect(c, x0 + 24, g - 13, 2, 2, "#141824");
  // 车身
  rect(c, x0, g - 10, CAR_LEN, 5, C.car);
  rect(c, x0 + 1, g - 10, CAR_LEN - 2, 1, C.carHi);
  rect(c, x0, g - 5, CAR_LEN, 1, C.carDk);
  rect(c, x0 + 20, g - 10, 1, 5, C.carDk); // 门缝
  rect(c, x0 + 15, g - 8, 2, 1, C.carDk);
  rect(c, x0 + 24, g - 8, 2, 1, C.carDk);
  if (o.flash) rect(c, x0 + 21, g - 10, 8, 4, C.carHi);
  // 灯
  rect(c, x0 + CAR_LEN - 1, g - 9, 1, 2, o.lights ? C.head : "#8a8470");
  rect(c, x0, g - 9, 1, 2, o.lights ? C.tail : "#7a2a2a");
  // 轮子
  for (const cx of [x0 + 8, x0 + 30]) {
    rect(c, cx - 4, g - 6, 9, 1, "#20141a");
    rect(c, cx - 2, g - 6, 5, 1, C.tire);
    rect(c, cx - 3, g - 5, 7, 4, C.tire);
    rect(c, cx - 2, g - 1, 5, 1, C.tire);
    rect(c, cx - 1, g - 4, 3, 2, C.hub);
    const s = Math.floor(o.wheel) % 4;
    px(c, cx + (s === 0 ? -1 : s === 2 ? 1 : 0), g - (s === 1 ? 4 : s === 3 ? 2 : 3), "#dce2f4");
  }
  // 后备箱盖
  if (o.trunk > 0) {
    const lift = Math.round(o.trunk * 6);
    rect(c, x0 + 1, g - 11, 8, 1, "#141824");
    rect(c, x0 - 1, g - 10 - lift, 2, lift, C.carDk);
    rect(c, x0 + 1, g - 11 - lift, 8, 1, C.car);
  }
}

/** 车钥匙（左上角 x, y）。 */
function drawKey(c: Ctx2D, x: number, y: number) {
  x = Math.round(x);
  y = Math.round(y);
  rect(c, x, y, 2, 2, C.key);
  rect(c, x + 2, y + 1, 3, 1, C.key);
  px(c, x + 3, y + 2, C.key);
  px(c, x + 4, y + 2, C.key);
}

export function createSplashAnim(
  gfx: Gfx,
  screen: ScreenCanvas,
  devW: number,
  devH: number,
  dpr: number,
  opts: SplashOptions,
): SplashController {
  const platform = getPlatform();
  const lw = Math.max(240, Math.round(devW / dpr));
  const lh = Math.max(420, Math.round(devH / dpr));

  // ---- 版面（逻辑像素）：整屏是一张海报——街景压在屏幕底部、马路一直铺到底边，状态文字写在马路上；
  // 标题在上方夜空里居中：小字「全城爆单之」→ 主角「超级代驾」（笔刷 + 粗体）→ 副标题。进度画在车道线上。
  const availTop = Math.max(34, Math.round(opts.top) + 12);
  const availBot = lh - Math.round(opts.bottom) - 8;
  const heroK = Math.min(1, (lw - 40) / 252); // 窄屏整体缩小主标题
  const brushH = Math.round(BRUSH_H * heroK);
  const daijiaSize = Math.round(44 * heroK);
  const kickerSize = 20;
  const TITLE_H = kickerSize + 6 + brushH + 8 + 16;
  const STATUS_H = 30;
  const SKY_FREE = 10; // 场景最上面这几行世界像素只有夜空，标题可以压在上面
  const S = Math.max(2, Math.min(Math.floor(lw / MIN_SW), Math.floor((availBot - availTop - TITLE_H - STATUS_H) / (SH - SKY_FREE))));
  const SW = Math.ceil(lw / S);
  const sceneX = Math.round((lw - SW * S) / 2);
  const sceneY = availBot - STATUS_H - SH * S;
  const statusY = sceneY + SH * S + 6;
  const skyBottom = sceneY + SKY_FREE * S;
  const titleTop = Math.round(availTop + Math.max(0, skyBottom - availTop - TITLE_H) * 0.5);
  const heroTop = titleTop + kickerSize + 6;
  const subTop = heroTop + brushH + 8;

  const carX = Math.round(SW * 0.56);
  const stopX = carX - 22; // 电动车停下的位置
  const meetC = carX - 8; // 客人递钥匙时站的位置
  const meetD = carX - 16; // 司机接钥匙时站的位置
  const doorX = carX - 4;
  const fac0 = Math.max(2, carX - 30);
  const fac1 = Math.min(SW - 2, carX + 40);
  const signY = 32;

  // ---- 画布 ----
  const newCanvas = (w: number, h: number) => {
    const cv = platform.createCanvas();
    cv.width = w;
    cv.height = h;
    return { cv, g: cv.getContext("2d") as CanvasRenderingContext2D };
  };
  /** 设备像素分辨率的画布，画的时候按逻辑像素（已乘 dpr），文字清晰。 */
  const hiCanvas = (w: number, h: number) => {
    const c = newCanvas(Math.ceil(w * dpr), Math.ceil(h * dpr));
    c.g.setTransform(dpr, 0, 0, dpr, 0, 0);
    return c;
  };
  // 每帧只有 scene（几十×几十像素）要重画、重传纹理；其余都是静态层，进度卡只在文字/进度变化时重画。
  const bake = newCanvas(SW, SH); // 静态场景
  const scene = newCanvas(SW, SH); // 每帧场景
  const chrome = newCanvas(devW, devH); // 底色 + 标题
  chrome.g.setTransform(dpr, 0, 0, dpr, 0, 0);

  // ---- 烘焙静态场景 ----
  {
    const b = bake.g;
    const bandH = Math.ceil(SIDEWALK_TOP / C.sky.length);
    C.sky.forEach((col, i) => rect(b, 0, i * bandH, SW, bandH, col));
    for (let i = 0; i < SW * 0.4; i++) px(b, Math.floor(Math.random() * SW), Math.floor(Math.random() * 30), Math.random() < 0.3 ? "#bfe6ff" : "#6b7396");
    // 月亮
    const mx = SW - 16;
    rect(b, mx - 2, 6, 5, 7, "#f4ecc8");
    rect(b, mx - 3, 7, 7, 5, "#f4ecc8");
    rect(b, mx + 1, 7, 2, 4, C.sky[1]!);
    // 远处楼群剪影（饭店两侧）
    let bx = 0;
    while (bx < SW) {
      const w = 8 + Math.floor(Math.random() * 10);
      const h = 18 + Math.floor(Math.random() * 26);
      const top = SIDEWALK_TOP - h;
      rect(b, bx, top, w, h, Math.random() < 0.5 ? C.skyline : C.skylineHi);
      for (let wy = top + 3; wy < SIDEWALK_TOP - 3; wy += 4) {
        for (let wx = bx + 2; wx < bx + w - 2; wx += 3) {
          if (Math.random() < 0.3) px(b, wx, wy, C.win[Math.floor(Math.random() * C.win.length)]!);
        }
      }
      bx += w + 1;
    }
    // 饭店立面
    const W = fac1 - fac0;
    rect(b, fac0 - 2, 12, W + 4, 3, C.eave);
    rect(b, fac0, 15, W, SIDEWALK_TOP - 15, C.brick);
    for (let y = 18; y < SIDEWALK_TOP; y += 4) rect(b, fac0, y, W, 1, C.brickDk);
    // 二楼窗
    for (let wx = fac0 + 4; wx + 8 <= fac1 - 2; wx += 12) {
      rect(b, wx - 1, 18, 10, 10, C.eave);
      rect(b, wx, 19, 8, 8, Math.random() < 0.75 ? C.warm : "#3a3046");
      rect(b, wx + 4, 19, 1, 8, C.eave);
      if (Math.random() < 0.4) rect(b, wx + 1, 23, 2, 4, "#7a4a2a"); // 窗里吃饭的人影
    }
    // 招牌
    rect(b, fac0 + 5, signY - 1, W - 10, 11, C.signRim);
    rect(b, fac0 + 6, signY, W - 12, 9, C.sign);
    // 雨棚
    for (let x = fac0 + 1; x < fac1 - 1; x++) px(b, x, 43, Math.floor((x - fac0) / 3) % 2 === 0 ? "#c8343e" : "#eee6d8");
    rect(b, fac0 + 1, 44, W - 2, 1, "#8a2530");
    // 一楼落地窗（门两侧）
    rect(b, fac0 + 3, 47, doorX - 8 - fac0 - 3, 17, C.eave);
    rect(b, fac0 + 4, 48, doorX - 8 - fac0 - 5, 15, C.warm);
    rect(b, doorX + 8, 47, fac1 - 3 - doorX - 8, 17, C.eave);
    rect(b, doorX + 9, 48, fac1 - 5 - doorX - 8, 15, C.warm);
    for (let x = fac0 + 6; x < fac1 - 4; x += 7) {
      if (Math.abs(x - doorX) < 10) continue;
      rect(b, x, 55, 3, 8, "#a8643a"); // 窗里桌边的人
      rect(b, x, 53, 3, 2, "#5a3a2a");
    }
    // 门框
    rect(b, doorX - 6, 46, 12, SIDEWALK_TOP - 46, C.eave);
    // 门口台阶
    rect(b, doorX - 7, SIDEWALK_TOP - 1, 14, 1, "#4a4f63");
    // 人行道、路缘、马路
    rect(b, 0, SIDEWALK_TOP, SW, 11, C.sidewalk);
    for (let x = 0; x < SW; x += 8) rect(b, x, SIDEWALK_TOP + 1, 1, 10, C.sidewalkLine);
    rect(b, 0, SIDEWALK_TOP + 11, SW, 1, C.curb);
    rect(b, 0, SIDEWALK_TOP + 12, SW, SH - SIDEWALK_TOP - 12, C.road);
    // 路灯
    const lx = Math.max(4, fac0 - 10);
    rect(b, lx, 30, 1, SIDEWALK_TOP + 6 - 30, "#3e4560");
    rect(b, lx, 30, 5, 1, "#3e4560");
    rect(b, lx + 4, 31, 2, 1, "#fff0c8");
  }

  // ---- 静态外框（标题区） ----
  let chromeDirty = false;
  const starSeed = Math.floor(Math.random() * 0x7fffffff);
  const paintChrome = (brush: { width: number; height: number } | null) => {
    const g = chrome.g;
    g.clearRect(0, 0, lw, lh);
    rect(g, 0, 0, lw, lh, C.night);
    // 场景上方的夜空也撒像素星星（和场景里同样大小），马路从场景底边一直铺到屏幕底边
    const rnd = mulberry32(starSeed);
    const titleBox = { y0: titleTop - 6, y1: subTop + 20 };
    for (let i = 0; i < Math.round((lw * (sceneY - availTop)) / 2600); i++) {
      const sx = Math.floor((rnd() * lw) / S) * S;
      const sy = Math.floor(rnd() * (sceneY - availTop + 20)) + availTop - 20;
      const dim = rnd() < 0.7;
      if (sy > titleBox.y0 && sy < titleBox.y1 && Math.abs(sx - lw / 2) < 140) continue;
      rect(g, sx, sy, S, S, dim ? "#3b4266" : "#bfe6ff");
    }
    rect(g, 0, sceneY + SH * S - 1, lw, lh, C.road);
    const SHADOW = "#33256e"; // 主标题的像素硬投影（深紫）
    const drop = 3;

    // 小字：「全城爆单之」，字距拉开，两侧短横线
    g.textAlign = "left";
    g.textBaseline = "alphabetic";
    g.font = `${kickerSize}px ${FONT.disp}`;
    const kick = "全城爆单之";
    const kGap = 5;
    const kW = [...kick].reduce((w, ch) => w + Math.ceil(g.measureText(ch).width), 0) + kGap * (kick.length - 1);
    let kx = Math.round((lw - kW) / 2);
    const kBase = titleTop + Math.round(kickerSize * 0.9);
    for (const ch of kick) {
      g.fillStyle = "#3a1d05";
      g.fillText(ch, kx + 2, kBase + 2);
      g.fillStyle = "#ffb02e";
      g.fillText(ch, kx, kBase);
      kx += Math.ceil(g.measureText(ch).width) + kGap;
    }
    const ly = titleTop + Math.round(kickerSize / 2);
    const lineW = Math.min(36, Math.round((lw - kW) / 2) - 18);
    if (lineW > 8) {
      rect(g, Math.round((lw - kW) / 2) - 10 - lineW, ly, lineW, 2, "#ffb02e");
      rect(g, Math.round((lw + kW) / 2) + 10, ly, lineW, 2, "#ffb02e");
    }

    // 主角：「超级」笔刷 +「代驾」粗体，整行居中，统一加深紫硬投影
    g.font = `bold ${daijiaSize}px ${FONT.body}`;
    const dGap = Math.round(4 * heroK);
    const daijiaW = Math.ceil(g.measureText("代").width) + dGap + Math.ceil(g.measureText("驾").width);
    const bw = brush ? Math.round((brushH * brush.width) / brush.height) : Math.ceil(g.measureText("超级").width);
    let x = Math.round((lw - bw - 4 - daijiaW) / 2);
    const base = heroTop + brushH - Math.round(10 * heroK); // 「代驾」基线，落在笔刷下半部

    if (brush) {
      // 笔刷先描一份深紫剪影当投影，再叠白字
      const tint = newCanvas(Math.ceil(bw * dpr), Math.ceil(brushH * dpr));
      tint.g.drawImage(brush as CanvasImageSource, 0, 0, tint.cv.width, tint.cv.height);
      tint.g.globalCompositeOperation = "source-in";
      tint.g.fillStyle = SHADOW;
      tint.g.fillRect(0, 0, tint.cv.width, tint.cv.height);
      g.save();
      g.translate(x + bw / 2, heroTop + brushH / 2);
      g.rotate((-4 * Math.PI) / 180);
      g.drawImage(tint.cv as unknown as CanvasImageSource, -bw / 2 + drop, -brushH / 2 + drop, bw, brushH);
      g.shadowColor = "rgba(140,110,255,0.45)";
      g.shadowBlur = 10;
      g.drawImage(brush as CanvasImageSource, -bw / 2, -brushH / 2, bw, brushH);
      g.restore();
    } else {
      g.fillStyle = SHADOW;
      g.fillText("超级", x + drop, base + drop);
      g.fillStyle = "#ffffff";
      g.fillText("超级", x, base);
    }
    x += bw + 4;
    for (const ch of "代驾") {
      g.fillStyle = SHADOW;
      g.fillText(ch, x + drop, base + drop);
      g.fillStyle = "#ffffff";
      g.fillText(ch, x, base);
      x += Math.ceil(g.measureText(ch).width) + dGap;
    }

    g.textAlign = "center";
    g.textBaseline = "top";
    g.fillStyle = "#8fd3f5";
    g.font = `12px ${FONT.body}`;
    g.fillText("酒后找代驾 · 经营你的代驾公司", lw / 2, subTop);
    chromeDirty = true;
  };
  paintChrome(null);
  opts.brush.then(
    (img) => {
      if (img) paintChrome(img);
    },
    () => undefined,
  );

  const toFrame = (wx: number, wy: number) => ({ x: sceneX + wx * S, y: sceneY + wy * S });

  // ---- 静态文字层：招牌字、两句对白、「出发！」 ----
  const signBox = { x: toFrame(fac0 + 6, 0).x, y: toFrame(0, signY).y, w: (fac1 - fac0 - 12) * S, h: 9 * S };
  const sign = hiCanvas(signBox.w, signBox.h);
  {
    const g = sign.g;
    g.font = `bold ${Math.max(12, Math.round(S * 6.5))}px sans-serif`;
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillStyle = "#3a0c12";
    g.fillText("老街酒家", signBox.w / 2 + 1, signBox.h / 2 + 1);
    g.fillStyle = "#ffd98a";
    g.fillText("老街酒家", signBox.w / 2, signBox.h / 2);
  }

  const makeBubble = (text: string) => {
    const probe = newCanvas(1, 1).g;
    probe.font = "bold 12px sans-serif";
    const w = Math.ceil(probe.measureText(text).width) + 14;
    const c = hiCanvas(w + 2, 25);
    const g = c.g;
    g.fillStyle = "#0a0b14";
    g.fillRect(0, 0, w + 2, 21);
    g.fillStyle = "#f4f1ff";
    g.fillRect(1, 1, w, 19);
    g.font = "bold 12px sans-serif";
    g.fillStyle = "#16141f";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(text, 1 + w / 2, 11);
    return { c, w: w + 2 };
  };
  const bubbleCust = makeBubble("师傅，慢点开～");
  const bubbleDrv = makeBubble("放心，安全送到！");
  const tailCv = hiCanvas(6, 4);
  tailCv.g.fillStyle = "#0a0b14";
  tailCv.g.fillRect(0, 0, 6, 4);
  tailCv.g.fillStyle = "#f4f1ff";
  tailCv.g.fillRect(1, 0, 4, 3);

  const goSize = Math.round(S * 9);
  const goCv = hiCanvas(goSize * 4, goSize + 6);
  {
    const g = goCv.g;
    g.font = `bold ${goSize}px sans-serif`;
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillStyle = "#0a0b14";
    g.fillText("出发！", goSize * 2 + 2, goSize / 2 + 5);
    g.fillStyle = "#ffb02e";
    g.fillText("出发！", goSize * 2, goSize / 2 + 3);
  }

  // ---- 状态文字（场景下方；文字变了才重画）。进度本身画在场景里的车道线上 ----
  const statusW = Math.min(320, lw - 32);
  const card = hiCanvas(statusW, 20);
  const cardX = Math.round((lw - statusW) / 2);
  const cardY = statusY;
  let cardKey = "";

  // ---- 动态元素 ----
  interface Puff {
    x: number;
    y: number;
    born: number;
  }
  let puffs: Puff[] = [];
  let lastPuff = 0;
  let cycleStart = platform.now();
  let lastCycleT = 0;
  let onFinished: (() => void) | null = null;

  let statusText = "正在启动…";
  let targetProg = 0.06;
  let shownProg = 0.02;
  let running = false;
  let lastT = cycleStart;

  const paintCard = () => {
    if (statusText === cardKey) return false;
    cardKey = statusText;
    const g = card.g;
    g.clearRect(0, 0, statusW, 20);
    g.fillStyle = "#c9c3dd";
    g.font = `12px ${FONT.body}`;
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(statusText, statusW / 2, 10);
    return true;
  };

  const drawScene = (t: number, now: number) => {
    const g = scene.g;
    g.drawImage(bake.cv as unknown as CanvasImageSource, 0, 0);

    // 车道线就是进度条：从左到右逐段点亮，最前面一段闪一下
    const lit = Math.min(1, shownProg) * SW;
    for (let x = 2; x < SW; x += 10) {
      const on = x + 5 <= lit;
      const head = !on && x <= lit;
      rect(g, x, 90, 5, 1, on ? "#ffb02e" : head && Math.floor(now / 200) % 2 === 0 ? "#ffd98a" : C.lane);
      if (on) {
        g.fillStyle = "rgba(255,176,46,0.25)";
        g.fillRect(x - 1, 89, 7, 3);
      }
    }

    // 灯笼（轻轻摇晃）
    const sway = Math.round(Math.sin(now / 420));
    for (const lx of [doorX - 10, doorX + 10]) {
      g.fillStyle = "rgba(255,90,60,0.18)";
      g.fillRect(lx - 4 + sway, 44, 9, 10);
      rect(g, lx + sway, 45, 1, 1, C.signRim);
      rect(g, lx - 1 + sway, 46, 3, 1, "#e0473a");
      rect(g, lx - 2 + sway, 47, 5, 3, "#e0473a");
      rect(g, lx - 1 + sway, 50, 3, 1, "#e0473a");
      rect(g, lx + sway, 51, 1, 1, C.signRim);
    }

    // 饭店门：打开 → 关上
    const open = t < T.doorClose0 ? seg(t, T.doorOpen, T.custOut) : 1 - seg(t, T.doorClose0, T.doorClose1);
    rect(g, doorX - 5, 47, 10, SIDEWALK_TOP - 48, open > 0 ? C.warmHi : C.warm);
    const panel = Math.round(5 * (1 - open));
    if (panel > 0) {
      rect(g, doorX - 5, 47, panel, SIDEWALK_TOP - 48, "#c98a3a");
      rect(g, doorX + 5 - panel, 47, panel, SIDEWALK_TOP - 48, "#c98a3a");
    }
    rect(g, doorX, 47, 1, SIDEWALK_TOP - 48, panel > 0 ? C.eave : C.warmHi);
    if (open > 0) {
      // 门里透出的暖光，在人行道上铺成梯形
      for (let i = 0; i < 8; i++) {
        g.fillStyle = `rgba(255,190,90,${0.3 * open * (1 - i / 8)})`;
        g.fillRect(doorX - 5 - i, SIDEWALK_TOP + i, 10 + i * 2, 1);
      }
    }

    // ---- 客人 ----
    const drawCustomer = () => {
      if (t < T.custOut || t >= T.custGone) return;
      let x: number = doorX;
      let f: number = SIDEWALK_TOP;
      let dir: 1 | -1 = -1;
      let walking = false;
      if (t < T.custDown) {
        f = lerp(SIDEWALK_TOP, FOOT_WALK, easeOut(seg(t, T.custOut, T.custDown)));
        walking = true;
      } else if (t < T.custMeet) {
        x = lerp(doorX, meetC, easeInOut(seg(t, T.custDown, T.custMeet)));
        f = FOOT_WALK;
        walking = true;
      } else if (t < T.custWalk0) {
        x = meetC;
        f = FOOT_WALK;
      } else {
        x = lerp(meetC, carX + 12, easeInOut(seg(t, T.custWalk0, T.custWalk1)));
        f = FOOT_WALK;
        dir = 1;
        walking = t < T.custWalk1;
      }
      // 微醺：站着也左右晃
      x += Math.round(Math.sin(now / 300) * 0.8);
      const step = walking ? ((Math.floor(now / 140) % 2) + 1) as 1 | 2 : 0;
      const giving = t >= T.give0 && t < T.keyFly1;
      g.globalAlpha = t < T.custDown ? 0.4 + 0.6 * seg(t, T.custOut, T.custDown) : t > T.custWalk1 ? 1 - seg(t, T.custWalk1, T.custGone) : 1;
      drawPerson(g, x, f, dir, CUSTOMER, step, giving ? "fwd" : "down");
      if (t >= T.give0 && t < T.keyFly0) drawKey(g, x - 8, f - 12);
      g.globalAlpha = 1;
    };

    // ---- 司机 ----
    let carrying = false;
    let driverFront = false; // 在车前（盖住车身）还是车后
    const drawDriver = () => {
      if (t < T.rideEnd) {
        const k = easeOut(seg(t, 0, T.rideEnd));
        const x = lerp(-16, stopX, k);
        drawRider(g, x, FOOT_ROAD, Math.floor(x / 2), k < 0.95 ? Math.floor(now / 120) % 2 : 0);
        return;
      }
      let x = stopX - 9;
      let f: number = FOOT_ROAD;
      let dir: 1 | -1 = 1;
      let walking = false;
      let arm: "down" | "fwd" | "carry" = "down";
      if (t < T.driverUp0) {
        // 下车、折车
      } else if (t < T.driverUp1) {
        const k = easeInOut(seg(t, T.driverUp0, T.driverUp1));
        x = lerp(stopX - 9, meetD, k);
        f = lerp(FOOT_ROAD, FOOT_WALK, k);
        walking = true;
      } else if (t < T.custWalk0) {
        x = meetD;
        f = FOOT_WALK;
        if (t >= T.keyFly0 && t < T.sparkle1) arm = "fwd";
      } else if (t < T.toScooter) {
        const k = easeInOut(seg(t, T.custWalk0, T.toScooter));
        x = lerp(meetD, stopX - 4, k);
        f = lerp(FOOT_WALK, FOOT_ROAD, k);
        dir = -1;
        walking = true;
      } else if (t < T.toTrunk) {
        x = lerp(stopX - 4, carX - 6, easeInOut(seg(t, T.toScooter, T.toTrunk)));
        walking = true;
        carrying = true;
      } else if (t < T.toDoor0) {
        x = carX - 6;
        carrying = t < T.stow0;
        arm = t < T.stow1 ? "fwd" : "down";
      } else if (t < T.toDoor1) {
        x = lerp(carX - 6, carX + 24, easeInOut(seg(t, T.toDoor0, T.toDoor1)));
        walking = true;
        driverFront = true;
      } else {
        return; // 上车了
      }
      const step = walking ? ((Math.floor(now / 130) % 2) + 1) as 1 | 2 : 0;
      drawPerson(g, x, f, dir, DRIVER, step, carrying ? "carry" : arm);
      if (carrying) drawScooterFolded(g, x + 5, f - 2);
    };

    // 停在路边的电动车（下车后、被拎走前）
    if (t >= T.rideEnd && t < T.toScooter) {
      if (t < T.fold) drawScooter(g, stopX, FOOT_ROAD, 0);
      else drawScooterFolded(g, stopX, FOOT_ROAD);
    }

    // 人行道上的人在车后面，先画
    drawCustomer();
    const driverOnWalk = t >= T.rideEnd && t < T.toScooter;
    if (driverOnWalk) drawDriver();

    // ---- 车 ----
    let cx: number = carX;
    let cy = 0;
    if (t >= T.lightsOn && t < T.drive0) cy = Math.floor(now / 60) % 2; // 点火抖动
    if (t >= T.drive0) cx = carX + (SW + 12 - carX) * easeIn(seg(t, T.drive0, T.drive1));
    const lights = t >= T.lightsOn;
    if (lights && t < T.drive1) {
      // 大灯光束
      for (let i = 1; i <= 34; i++) {
        g.fillStyle = `rgba(255,226,140,${0.42 * (1 - i / 34)})`;
        const top = Math.round(FOOT_ROAD - 9 - i * 0.12);
        const bot = Math.round(FOOT_ROAD - 7 + i * 0.32);
        g.fillRect(Math.round(cx) + CAR_LEN + i - 1, top - cy, 1, bot - top);
      }
    }
    if (t < T.drive1 + 200) {
      // 尾气
      if (lights && t < T.drive1 && now - lastPuff > 140) {
        lastPuff = now;
        puffs.push({ x: cx - 1, y: FOOT_ROAD - 3, born: now });
      }
      drawCar(g, cx, FOOT_ROAD - cy, {
        lights,
        trunk: t < T.trunkOpen0 ? 0 : t < T.stow1 ? seg(t, T.trunkOpen0, T.stow0) : 1 - seg(t, T.stow1, T.trunkClose),
        front: t >= T.toDoor1,
        rear: t >= T.custGone,
        wheel: (cx - carX) / 2,
        flash: t >= T.toDoor1 && t < T.doorFlash,
      });
    }
    for (let i = puffs.length - 1; i >= 0; i--) {
      const p = puffs[i]!;
      const k = (now - p.born) / 700;
      if (k >= 1) {
        puffs.splice(i, 1);
        continue;
      }
      g.globalAlpha = 0.55 * (1 - k);
      const r = 1 + Math.round(k * 2);
      rect(g, Math.round(p.x - k * 8) - r, Math.round(p.y - k * 4) - r, r * 2, r * 2, C.smoke);
      g.globalAlpha = 1;
    }

    // 收进后备箱的电动车
    if (t >= T.stow0 && t < T.stow1) {
      const k = seg(t, T.stow0, T.stow1);
      drawScooterFolded(g, lerp(carX - 1, carX + 4, k), lerp(FOOT_ROAD - 4, FOOT_ROAD - 9, k));
    }

    if (!driverOnWalk && (driverFront || t < T.rideEnd || t >= T.toScooter)) drawDriver();

    // 飞过去的钥匙 + 接住的闪光
    if (t >= T.keyFly0 && t < T.keyFly1) {
      const k = seg(t, T.keyFly0, T.keyFly1);
      const x = lerp(meetC - 8, meetD + 4, k);
      const y = lerp(FOOT_WALK - 12, FOOT_WALK - 12, k) - Math.sin(k * Math.PI) * 9;
      drawKey(g, x, y);
    } else if (t >= T.keyFly1 && t < T.sparkle1) {
      const k = seg(t, T.keyFly1, T.sparkle1);
      const sx = meetD + 6;
      const sy = FOOT_WALK - 12;
      const r = 1 + Math.round(k * 3);
      g.globalAlpha = 1 - k;
      for (const [dx, dy] of [[r, 0], [-r, 0], [0, r], [0, -r]] as const) px(g, sx + dx, sy + dy, "#fff6c8");
      px(g, sx, sy, C.key);
      g.globalAlpha = 1;
    }
  };

  const renderFrame = (now: number) => {
    const dtSec = Math.min(0.05, Math.max(0.001, (now - lastT) / 1000));
    lastT = now;
    let t = now - cycleStart;
    if (t >= CYCLE) {
      cycleStart += Math.floor(t / CYCLE) * CYCLE;
      t = now - cycleStart;
    }
    const wrapped = t < lastCycleT;
    if (wrapped) puffs = [];
    lastCycleT = t;
    // 等着收尾时：这一轮车开走、「出发！」淡出（或这一帧已经跨进下一轮）就算播完
    if (onFinished && (t >= T.go1 || wrapped)) {
      const done = onFinished;
      onFinished = null;
      done();
      return;
    }
    shownProg += (targetProg - shownProg) * Math.min(1, dtSec * 8);

    drawScene(t, now);
    const cardChanged = paintCard();

    // 直接合成到主屏：WebGL 下每帧只重传 scene 这张小纹理，进度卡变了才重传；Canvas2D 下照样逐层画。
    const gl = gfx.dc?.gl;
    // mapCv 的尺寸和 GL 视口是地图（stage）共用的：开屏在地图搭好之后还会播完这一轮，画完必须原样还回去，
    // 否则地图按屏幕尺寸当画布尺寸，整张图被放大、左边露黑
    const saved = gl ? { w: gfx.mapCv.width, h: gfx.mapCv.height, view: gl.renderer.view } : null;
    let o: CanvasRenderingContext2D;
    if (gl) {
      const { renderer: glr, ctx: g } = gl;
      gfx.mapCv.width = devW;
      gfx.mapCv.height = devH;
      glr.view = null;
      g.globalCompositeOperation = "source-over";
      g.clearRect(0, 0, devW, devH);
      glr.refresh(scene.cv);
      if (cardChanged) glr.refresh(card.cv);
      if (chromeDirty) glr.refresh(chrome.cv);
      o = g as unknown as CanvasRenderingContext2D;
    } else {
      const sc = screen.getContext("2d") as CanvasRenderingContext2D | null;
      if (!sc) return;
      sc.imageSmoothingEnabled = false;
      o = sc;
    }
    const draw = (cv: unknown, x: number, y: number, w = (cv as { width: number }).width / dpr, h = (cv as { height: number }).height / dpr) =>
      o.drawImage(cv as CanvasImageSource, x, y, w, h);
    o.setTransform(dpr, 0, 0, dpr, 0, 0);
    o.globalAlpha = 1;
    draw(chrome.cv, 0, 0);
    draw(scene.cv, sceneX, sceneY, SW * S, SH * S);
    draw(sign.cv, signBox.x, signBox.y);

    // 对白
    const fadeBox = (a: number, b: number) => Math.min(seg(t, a, a + 150), 1 - seg(t, b - 150, b));
    const bubble = (b: { c: { cv: unknown }; w: number }, wx: number, wy: number, alpha: number) => {
      if (alpha <= 0) return;
      const p = toFrame(wx, wy);
      const bx = Math.round(Math.max(4, Math.min(lw - b.w - 4, p.x - b.w / 2)));
      const by = Math.round(p.y - 24);
      o.globalAlpha = alpha;
      draw(b.c.cv, bx, by);
      draw(tailCv.cv, Math.round(p.x) - 3, by + 20);
      o.globalAlpha = 1;
    };
    bubble(bubbleCust, meetC, FOOT_WALK - 20, fadeBox(T.custMeet + 50, T.keyFly1));
    bubble(bubbleDrv, meetD, FOOT_WALK - 22, fadeBox(T.keyFly1 + 50, T.toTrunk));

    // 出发！
    const go = Math.min(seg(t, T.drive0, T.drive0 + 250), 1 - seg(t, T.go1 - 300, T.go1));
    if (go > 0) {
      const p = toFrame(SW / 2, 3);
      o.globalAlpha = go;
      draw(goCv.cv, Math.round(p.x - goSize * 2), Math.round(p.y - goSize / 2 - 3));
      o.globalAlpha = 1;
    }

    draw(card.cv, cardX, cardY);
    chromeDirty = false;
    if (gl && saved) {
      gl.ctx.flush();
      gfx.mapCv.width = saved.w;
      gfx.mapCv.height = saved.h;
      gl.renderer.view = saved.view;
    }
  };

  const stop = () => {
    if (!running) return;
    running = false;
    const glr = gfx.dc?.gl?.renderer;
    if (glr) for (const cv of [chrome.cv, scene.cv, sign.cv, bubbleCust.c.cv, bubbleDrv.c.cv, tailCv.cv, goCv.cv, card.cv]) glr.release(cv);
  };

  const loop = () => {
    if (!running) return;
    renderFrame(platform.now());
    platform.requestFrame(loop);
  };

  return {
    start() {
      if (running) return;
      running = true;
      lastT = platform.now();
      cycleStart = lastT;
      renderFrame(lastT);
      platform.requestFrame(loop);
    },
    setStatus(text: string, progress: number) {
      statusText = text;
      targetProg = Math.max(targetProg, Math.min(1, progress));
    },
    finish() {
      if (!running) return Promise.resolve();
      return new Promise<void>((resolve) => {
        onFinished = () => {
          stop();
          resolve();
        };
      });
    },
    stop,
  };
}

// 画布界面预览：用浏览器原生 Canvas2D 画登录页、空白白天界面和控件展示，?screen=busy|error|day|widgets 切换，?scale= 改渲染比例。
import { blankDayScreen, loginScreen } from "../screens/login";
import { UiStage } from "../../../../platform/web/src/ui/stage";
import { canvasRasterizer } from "../../../../platform/web/src/ui/text";
import { button, dialog, stepper, tabBar, toast } from "../../../../platform/web/src/ui/widgets";
import { NumberTween } from "../../../../platform/web/src/ui/tween";
import type { UiNode } from "../../../../platform/web/src/ui/layout";
import { COLOR, FONT } from "../../../../platform/web/src/ui/theme";

const q = new URLSearchParams(location.search);
const W = 375;
const H = 667;
const scale = Number(q.get("scale") ?? 2);
const cv = document.getElementById("cv") as HTMLCanvasElement;
cv.width = W * scale;
cv.height = H * scale;
cv.style.width = `${W}px`;
cv.style.height = `${H}px`;
const ctx = cv.getContext("2d")!;
ctx.imageSmoothingEnabled = false;

const stage = new UiStage({
  ctx: ctx as never,
  rasterizer: canvasRasterizer(() => document.createElement("canvas"), scale),
  w: W,
  h: H,
  scale,
  begin: () => ctx.clearRect(0, 0, cv.width, cv.height),
  end: () => {},
});

const which = q.get("screen") ?? "error";
const me = { companyName: "夜猫代驾", cityName: "江城", state: { day: 3, cash: 12800 } } as never;
const root0 = () =>
    which === "day"
      ? blankDayScreen(me, 56, { onNight: () => alert("夜晚地图") })
      : which === "busy"
        ? loginScreen({ kind: "busy", text: "正在登录…" })
        : loginScreen({ kind: "error", text: "网络不通，检查网络后重试", onRetry: () => stage.setRoot(loginScreen({ kind: "busy", text: "正在登录…" })) });

let tab = 0;
let rest = 1;
let showDialog = false;
let toastText: string | null = null;
let toastTimer: ReturnType<typeof setTimeout> | undefined;
const cash = new NumberTween(12800);

function widgetsScreen(): UiNode {
  const rows: UiNode[] = Array.from({ length: 20 }, (_, i) => ({
    id: `row${i}`,
    text: `第 ${i + 1} 位司机 · 点我弹提示`,
    h: 48,
    pad: 12,
    onTap: () => {
      toastText = `点了第 ${i + 1} 位`;
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => {
        toastText = null;
        rebuild();
      }, 1500);
      rebuild();
    },
    style: { look: "secondary", color: COLOR.text, size: 15 },
  }));
  const kids: UiNode[] = [
    {
      id: "top",
      dir: "col",
      gap: 8,
      pad: 12,
      z: 1,
      style: { fill: COLOR.ink },
      children: [
        { text: `现金 ${cash.value}`, style: { color: COLOR.green, size: 18, font: FONT.num } },
        stepper({
          id: "rest",
          value: rest,
          min: 0,
          max: 5,
          onChange: (v) => {
            rest = v;
            cash.to(cash.value + 500, performance.now());
            rebuild();
          },
        }),
        button({
          id: "ask",
          text: "弹对话框",
          primary: true,
          onTap: () => {
            showDialog = true;
            rebuild();
          },
        }),
      ],
    },
    { id: "list", dir: "col", grow: 1, gap: 6, pad: 12, scroll: { y: stage.scrollY("list") }, children: rows },
    { ...tabBar({ id: "tabs", labels: ["经营", "采购", "战报"], active: tab, onPick: (i) => { tab = i; rebuild(); } }), z: 1, style: { fill: COLOR.ink } },
  ];
  if (showDialog) {
    kids.push(
      dialog({
        title: "确认",
        body: "要招这个新手司机吗？押金 ¥200。",
        buttons: [
          { id: "ok", text: "招", primary: true, onTap: () => { showDialog = false; rebuild(); } },
          { id: "no", text: "算了", onTap: () => { showDialog = false; rebuild(); } },
        ],
      }),
    );
  }
  if (toastText) kids.push(toast(toastText));
  return { dir: "col", w: "fill", h: "fill", style: { fill: COLOR.ink }, children: kids };
}

const rebuild = () => stage.setRoot(which === "widgets" ? widgetsScreen() : root0());
rebuild();
let last = performance.now();
const loop = () => {
  const now = performance.now();
  const dt = now - last;
  last = now;
  stage.tick(dt);
  if (which === "widgets" && cash.active) {
    cash.step(now);
    rebuild();
  }
  stage.render();
  requestAnimationFrame(loop);
};
loop();
cv.addEventListener("pointerdown", (e) => stage.down(e.offsetX, e.offsetY, performance.now()));
cv.addEventListener("pointermove", (e) => stage.move(e.offsetX, e.offsetY, performance.now()));
cv.addEventListener("pointerup", (e) => stage.up(e.offsetX, e.offsetY, performance.now()));

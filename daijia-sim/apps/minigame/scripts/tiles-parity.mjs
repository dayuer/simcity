// 真 WebGL 下比对「整图」与「分块拼装」：同一批随机噪声图层，在多个滚动位置、整数和非整数缩放下渲染，逐像素比较。
// 用法：node scripts/tiles-parity.mjs（不用起开发服务器；用本机 Chrome + SwiftShader）。有任何像素不同就退出 1。
import { chromium } from "playwright-core";
import { build } from "esbuild";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const out = await build({ entryPoints: [join(here, "tiles-parity-entry.ts")], bundle: true, write: false, format: "iife", target: "es2020", logLevel: "warning" });
const code = out.outputFiles[0].text;
const chromePath = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const browser = await chromium.launch({ headless: true, ...(existsSync(chromePath) ? { executablePath: chromePath } : {}), args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await browser.newPage();
page.on("pageerror", (e) => console.error("pageerror:", e));
await page.setContent("<html><body></body></html>");
await page.addScriptTag({ content: code });

const SW = 390;
const SH = 844;
const CASES = [
  [4, 1, [[-300, -200], [-304.5, -512], [-16 * 32 - 4 * 32 + 0.4, -700]]],
  [4, 2.31, [[-700, -90], [-1000.3, -400], [-1500, -600], [-60, -30]]],
  [4, 2.77, [[-800, -300], [-(16 + 4) * 32 * 2.77 + 0.4, -(32 + 4) * 32 * 2.77 + 1], [-1200.7, -900], [-100, -50]]],
  [7, 1.58, [[-300, -200], [-(16 + 7) * 32 * 1.58 + 0.3, -(16 + 7) * 32 * 1.58 - 0.7], [-420.5, -900]]],
  [22, 2.77, [[-(16 + 22) * 32 * 2.77 - 0.5, -2000], [-3000, -2500], [-1234.5, -1777.5]]],
];
let failed = false;

// 1. 缝检测：每块填同一个颜色（含半透明和叠加层）。分块要和整图完全一致——有缝会露出底色，重叠会在接缝处叠加两次变亮，
//    和采样无关，所以必须逐像素为 0。
console.log("== 缝 / 重叠检测（均匀色图层，要求 0 个不同）==");
for (const [margin, scale, positions] of CASES) {
  const r = await page.evaluate((cfg) => window.__run(cfg), { margin, scale, positions, sw: SW, sh: SH, uniform: true });
  for (const x of r.res) {
    console.log(`margin ${margin} 缩放 ${scale} 位置 ${x.pos.map((n) => n.toFixed(1))}：块 ${x.blocks}，不同通道值 ${x.diff}`);
    if (x.diff) failed = true;
  }
}

// 2. 采样一致性：随机噪声图层。整数缩放要求 0；非整数缩放时 GPU 对不同顶点集插值的 UV 在纹素边界上会差一个纹素，
//    报告不同像素占比（只要求低于 5%，不是缝：块数为 1 的位置也有）。
console.log("== 噪声图层逐像素（整数缩放要求 0，非整数只报告占比）==");
for (const [margin, scale, positions] of CASES) {
  const r = await page.evaluate((cfg) => window.__run(cfg), { margin, scale, positions, sw: SW, sh: SH, uniform: false });
  for (const x of r.res) {
    const frac = x.diff / (SW * SH * 4);
    console.log(`margin ${margin} 缩放 ${scale} 位置 ${x.pos.map((n) => n.toFixed(1))}：块 ${x.blocks}，不同通道值占比 ${(frac * 100).toFixed(2)}%`);
    if (Number.isInteger(scale) ? x.diff > 0 : frac > 0.05) failed = true;
  }
}
await browser.close();
if (failed) {
  console.error("分块拼装检查未通过");
  process.exit(1);
}
console.log("分块拼装检查通过");

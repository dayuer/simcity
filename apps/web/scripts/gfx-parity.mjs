// 同一帧画面，Canvas2D 和 WebGL 各画一遍，比像素。
// 先在 apps/web/ 下起开发服务器：npm run dev -- --port 5198 --strictPort
// 再跑：node scripts/gfx-parity.mjs [输出目录] [基础地址]
// 阈值是首次实测前的预设：超限时先看输出目录里的 diff 图找原因，不要直接放宽阈值；
// 只有找到并解释了差异来源（例如矩形边缘的抗锯齿）才调整，并在提交说明里写清原因。
import { chromium } from "playwright-core";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const OUT = process.argv[2] ?? join(here, "..", "..", ".beluga", "reports", "gfx-parity");
const BASE = process.argv[3] ?? "http://localhost:5198";
mkdirSync(OUT, { recursive: true });

const MAX_BAD_FRACTION = 0.01; // 任一通道差超过 24 的像素占比
const MAX_MEAN_ABS = 1.0; // 平均每通道绝对差（0–255）
const CHANNEL_TOL = 24;

const chromePath = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const browser = await chromium.launch({
  headless: true,
  ...(existsSync(chromePath) ? { executablePath: chromePath } : {}),
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

async function capture(kind) {
  const page = await (await browser.newContext({ viewport: { width: 1400, height: 1700 } })).newPage();
  page.on("pageerror", (e) => console.error(`[${kind}] pageerror:`, e));
  page.on("console", (m) => { if (m.type() === "error") console.error(`[${kind}] console:`, m.text()); });
  await page.goto(`${BASE}/gfx-lab.html?gfx=${kind}`, { waitUntil: "networkidle", timeout: 120000 });
  await page.waitForSelector("html[data-ready='1']", { timeout: 60000 });
  const r = await page.evaluate(() => window.__gfx.capture());
  const actual = await page.evaluate(() => window.__gfx.kind);
  if (actual !== kind) throw new Error(`要 ${kind}，实际是 ${actual}（WebGL 不可用？）`);
  writeFileSync(join(OUT, `${kind}.png`), Buffer.from(r.url.split(",")[1], "base64"));
  await page.context().close();
  return r;
}

try {
  const a = await capture("2d");
  const b = await capture("gl");
  console.log(`2d: ${a.width}×${a.height}`);
  console.log(`gl: ${b.width}×${b.height}  四边形 ${b.quads}  绘制次数 ${b.calls}`);
  if (a.width !== b.width || a.height !== b.height) throw new Error("两边画布尺寸不同");

  // 在浏览器里算差异（不用在 Node 里解码 PNG）
  const page = await (await browser.newContext()).newPage();
  const m = await page.evaluate(async ({ u1, u2, tol }) => {
    const load = (u) => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = rej; i.src = u; });
    const [i1, i2] = await Promise.all([load(u1), load(u2)]);
    const w = i1.width, h = i1.height;
    const px = (img) => { const c = document.createElement("canvas"); c.width = w; c.height = h; const x = c.getContext("2d"); x.drawImage(img, 0, 0); return x.getImageData(0, 0, w, h).data; };
    const d1 = px(i1), d2 = px(i2);
    const out = document.createElement("canvas"); out.width = w; out.height = h;
    const ox = out.getContext("2d"); const od = ox.createImageData(w, h);
    let bad = 0, sum = 0;
    for (let i = 0; i < d1.length; i += 4) {
      const dr = Math.abs(d1[i] - d2[i]), dg = Math.abs(d1[i + 1] - d2[i + 1]), db = Math.abs(d1[i + 2] - d2[i + 2]);
      const mx = Math.max(dr, dg, db);
      sum += dr + dg + db;
      if (mx > tol) bad++;
      od.data[i] = Math.min(255, mx * 4); od.data[i + 1] = 0; od.data[i + 2] = 0; od.data[i + 3] = 255;
    }
    ox.putImageData(od, 0, 0);
    return { badFraction: bad / (w * h), meanAbs: sum / (w * h * 3), diff: out.toDataURL("image/png") };
  }, { u1: `data:image/png;base64,${(await import("node:fs")).readFileSync(join(OUT, "2d.png")).toString("base64")}`, u2: `data:image/png;base64,${(await import("node:fs")).readFileSync(join(OUT, "gl.png")).toString("base64")}`, tol: CHANNEL_TOL });
  writeFileSync(join(OUT, "diff.png"), Buffer.from(m.diff.split(",")[1], "base64"));

  console.log(`差异像素占比 ${(m.badFraction * 100).toFixed(3)}%（阈值 ${MAX_BAD_FRACTION * 100}%）`);
  console.log(`平均每通道绝对差 ${m.meanAbs.toFixed(3)}（阈值 ${MAX_MEAN_ABS}）`);
  console.log(`图片：${OUT}/{2d,gl,diff}.png`);
  if (m.badFraction > MAX_BAD_FRACTION || m.meanAbs > MAX_MEAN_ABS) {
    console.error("对照未通过：看 diff.png（红色越亮差得越多）");
    process.exitCode = 1;
  } else {
    console.log("对照通过");
  }
} finally {
  await browser.close();
}

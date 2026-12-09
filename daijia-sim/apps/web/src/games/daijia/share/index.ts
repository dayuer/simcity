import type { CardView } from "../day/morning";
import type { SettleView } from "../summary/settle";
import {
  buildReviewShareData,
  buildSettleShareData,
  canvasToPngBlob,
  drawShareCard,
  normalizeCompanyName,
  type ShareCardData,
} from "./card";

export {
  buildReviewShareData,
  buildSettleShareData,
  collectShareTexts,
  drawShareCard,
  normalizeCompanyName,
  type ShareCardData,
  type ShareCardMetric,
} from "./card";

export interface ShareNavigator {
  share?: (data: ShareData) => Promise<void>;
  canShare?: (data?: ShareData) => boolean;
}

export interface ShareEnv {
  navigator?: ShareNavigator;
  document?: Document;
  createCanvas?: () => HTMLCanvasElement;
  canvasToDataUrl?: (canvas: HTMLCanvasElement) => string;
  canvasToBlob?: (canvas: HTMLCanvasElement) => Promise<Blob>;
}

export interface ShareResult {
  mode: "web-share" | "overlay" | "cancelled";
  texts: string[];
  overlay?: HTMLElement;
}

/** 判断浏览器是否支持通过 Web Share API 分享图片文件。 */
export function canWebShareFile(nav: ShareNavigator | undefined, file: File): boolean {
  if (!nav || typeof nav.share !== "function" || typeof nav.canShare !== "function") {
    return false;
  }
  try {
    return nav.canShare({ files: [file] });
  } catch {
    return false;
  }
}

/** 全屏展示生成的分享图，供不支持 Web Share 的环境（含微信内置浏览器）长按保存。 */
export function showShareOverlay(
  doc: Document,
  imageSrc: string,
  companyName: string,
): HTMLElement {
  const existing = doc.querySelector(".share-overlay");
  if (existing) existing.remove();

  const overlay = doc.createElement("div");
  overlay.className = "share-overlay";
  overlay.setAttribute("role", "dialog");
  overlay.setAttribute("aria-modal", "true");
  overlay.style.cssText =
    "position:fixed;inset:0;z-index:9999;background:rgba(8,10,18,0.92);" +
    "display:flex;flex-direction:column;align-items:center;justify-content:center;" +
    "padding:20px;gap:14px;";

  const img = doc.createElement("img");
  img.src = imageSrc;
  img.alt = `${companyName} 战绩分享图`;
  img.style.cssText =
    "max-width:100%;max-height:76vh;border-radius:12px;" +
    "box-shadow:0 12px 36px rgba(0,0,0,0.6);user-select:none;-webkit-touch-callout:default;";

  const tip = doc.createElement("p");
  tip.className = "share-tip";
  tip.textContent = "长按图片保存或发送给朋友";
  tip.style.cssText = "margin:0;color:#ffe89e;font-size:14px;letter-spacing:0.04em;";

  const closeBtn = doc.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "ghost share-close";
  closeBtn.textContent = "关闭";
  closeBtn.style.cssText = "min-width:120px;";

  const close = () => overlay.remove();
  closeBtn.addEventListener("click", close);
  overlay.addEventListener("click", (ev) => {
    if (ev.target === overlay) close();
  });

  overlay.append(img, tip, closeBtn);
  doc.body.append(overlay);
  return overlay;
}

/** 唯一分享入口：生成图片并优先调用系统 Web Share，否则弹出全屏长按保存层。 */
export async function shareCard(data: ShareCardData, env: ShareEnv = {}): Promise<ShareResult> {
  const doc = env.document ?? globalThis.document;
  const nav = env.navigator ?? (globalThis.navigator as ShareNavigator | undefined);
  const canvas = env.createCanvas ? env.createCanvas() : doc.createElement("canvas");
  const texts = drawShareCard(canvas, data);

  const safeName = normalizeCompanyName(data.companyName);
  const blob = await (env.canvasToBlob ? env.canvasToBlob(canvas) : canvasToPngBlob(canvas));
  const file = new File([blob], "night-hawk-share.png", { type: "image/png" });

  if (canWebShareFile(nav, file)) {
    try {
      await nav!.share!({ files: [file], title: safeName });
      return { mode: "web-share", texts };
    } catch (err) {
      if (err instanceof Error && err.name === "AbortError") {
        return { mode: "cancelled", texts };
      }
      // 调起系统分享失败时回退到全屏长按保存
    }
  }

  const dataUrl = env.canvasToDataUrl ? env.canvasToDataUrl(canvas) : canvas.toDataURL("image/png");
  const overlay = showShareOverlay(doc, dataUrl, safeName);
  return { mode: "overlay", texts, overlay };
}

export function shareReviewCard(
  companyName: string | null | undefined,
  card: Pick<CardView, "title" | "sub" | "metrics" | "lesson">,
  env?: ShareEnv,
): Promise<ShareResult> {
  return shareCard(buildReviewShareData(companyName, card), env);
}

export function shareSettleCard(
  companyName: string | null | undefined,
  view: Pick<SettleView, "head" | "sub" | "tot" | "rows" | "notes">,
  env?: ShareEnv,
): Promise<ShareResult> {
  return shareCard(buildSettleShareData(companyName, view), env);
}

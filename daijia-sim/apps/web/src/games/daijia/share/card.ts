import type { CardView } from "../day/morning";
import type { SettleView } from "../summary/settle";

export const DEFAULT_COMPANY_NAME = "夜鹰代驾";

export interface ShareCardMetric {
  label: string;
  value: string;
  sub?: string;
}

/**
 * 分享图渲染所需的全部数据。
 * 约束：身份字段只允许 companyName，绝不接收 playerId、recoveryCode、司机姓名等隐私字段。
 */
export interface ShareCardData {
  companyName: string;
  badge: string;
  title: string;
  subtitle: string;
  metrics: ShareCardMetric[];
  highlight?: string;
}

export function normalizeCompanyName(name: string | null | undefined): string {
  const trimmed = typeof name === "string" ? name.trim() : "";
  return trimmed.length > 0 ? trimmed : DEFAULT_COMPANY_NAME;
}

/** 从经营复盘卡提取安全渲染字段（仅公司名 + 指标 + 一句话复盘）。 */
export function buildReviewShareData(
  companyName: string | null | undefined,
  card: Pick<CardView, "title" | "sub" | "metrics" | "lesson">,
): ShareCardData {
  return {
    companyName: normalizeCompanyName(companyName),
    badge: "经营复盘卡",
    title: card.title,
    subtitle: card.sub,
    metrics: (card.metrics ?? []).slice(0, 6).map((m) => ({
      label: m.n,
      value: m.v,
      sub: m.prev ? `上章 ${m.prev}` : undefined,
    })),
    highlight: card.lesson ?? undefined,
  };
}

/** 从收工结算提取安全渲染字段（仅公司名 + 账本核心指标，不含司机花名册）。 */
export function buildSettleShareData(
  companyName: string | null | undefined,
  view: Pick<SettleView, "head" | "sub" | "tot" | "rows" | "notes">,
): ShareCardData {
  const metrics: ShareCardMetric[] = [
    { label: "今晚净赚", value: view.tot },
    ...view.rows.slice(0, 5).map(([label, value]) => ({ label, value })),
  ];
  return {
    companyName: normalizeCompanyName(companyName),
    badge: "今晚战绩",
    title: view.head,
    subtitle: view.sub,
    metrics,
    highlight: view.notes[0],
  };
}

const FOOTER_TEXT = "夜鹰代驾 · 独立 H5";

/** 收集分享图将绘制的所有文本，便于测试校验不包含非公司名的隐私字段。 */
export function collectShareTexts(data: ShareCardData): string[] {
  const company = normalizeCompanyName(data.companyName);
  const texts: string[] = [company, data.badge, data.title];
  if (data.subtitle) texts.push(data.subtitle);
  for (const m of data.metrics.slice(0, 6)) {
    texts.push(m.label, m.value);
    if (m.sub) texts.push(m.sub);
  }
  if (data.highlight) texts.push(data.highlight);
  texts.push(FOOTER_TEXT);
  return texts;
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);
  ctx.lineTo(x + w, y + h - r);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  ctx.lineTo(x + r, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

/** 在 Canvas 上绘制复盘卡 / 战绩分享图，并返回实际绘制的文本列表。 */
export function drawShareCard(canvas: HTMLCanvasElement, data: ShareCardData): string[] {
  const W = 750;
  const metrics = data.metrics.slice(0, 6);
  const rows = Math.ceil(metrics.length / 2);
  const hasHighlight = Boolean(data.highlight);
  const H = 420 + rows * 128 + (hasHighlight ? 140 : 0);

  canvas.width = W;
  canvas.height = H;

  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return collectShareTexts(data);
  }

  const company = normalizeCompanyName(data.companyName);
  const drawn: string[] = [];
  const putText = (text: string, x: number, y: number, maxWidth?: number) => {
    drawn.push(text);
    if (maxWidth !== undefined) ctx.fillText(text, x, y, maxWidth);
    else ctx.fillText(text, x, y);
  };

  // 夜空背景
  ctx.fillStyle = "#0e101c";
  ctx.fillRect(0, 0, W, H);

  // 卡片主面板
  ctx.fillStyle = "#171a2b";
  drawRoundedRect(ctx, 32, 32, W - 64, H - 64, 20);
  ctx.fill();
  ctx.strokeStyle = "#f5b841";
  ctx.lineWidth = 4;
  ctx.stroke();

  // 顶部公司名 + 类型徽标
  ctx.fillStyle = "#f5b841";
  ctx.font = "bold 34px sans-serif";
  putText(company, 68, 102, 420);

  ctx.fillStyle = "#262b44";
  drawRoundedRect(ctx, W - 240, 66, 172, 44, 10);
  ctx.fill();
  ctx.fillStyle = "#ffe89e";
  ctx.font = "bold 22px sans-serif";
  ctx.textAlign = "center";
  putText(data.badge, W - 154, 96, 156);
  ctx.textAlign = "left";

  // 标题与副标题
  ctx.fillStyle = "#ffffff";
  ctx.font = "bold 42px sans-serif";
  putText(data.title, 68, 178, W - 136);

  if (data.subtitle) {
    ctx.fillStyle = "#9aa3c2";
    ctx.font = "24px sans-serif";
    putText(data.subtitle, 68, 222, W - 136);
  }

  // 指标网格（2 列）
  const startY = 264;
  const colW = (W - 136 - 20) / 2;
  metrics.forEach((m, i) => {
    const col = i % 2;
    const row = Math.floor(i / 2);
    const x = 68 + col * (colW + 20);
    const y = startY + row * 124;

    ctx.fillStyle = "#1f243b";
    drawRoundedRect(ctx, x, y, colW, 108, 12);
    ctx.fill();

    ctx.fillStyle = "#9aa3c2";
    ctx.font = "22px sans-serif";
    putText(m.label, x + 20, y + 36, colW - 40);

    ctx.fillStyle = "#f5b841";
    ctx.font = "bold 32px sans-serif";
    putText(m.value, x + 20, y + 78, colW - 40);

    if (m.sub) {
      ctx.fillStyle = "#7e87a8";
      ctx.font = "18px sans-serif";
      putText(m.sub, x + 20, y + 100, colW - 40);
    }
  });

  // 一句话复盘 / 总结
  if (data.highlight) {
    const hy = startY + rows * 124 + 12;
    ctx.fillStyle = "#222742";
    drawRoundedRect(ctx, 68, hy, W - 136, 96, 12);
    ctx.fill();
    ctx.strokeStyle = "#3b4269";
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = "#e8ecf8";
    ctx.font = "24px sans-serif";
    putText(data.highlight, 88, hy + 56, W - 176);
  }

  // 页脚
  ctx.fillStyle = "#7e87a8";
  ctx.font = "22px sans-serif";
  ctx.textAlign = "center";
  putText(FOOTER_TEXT, W / 2, H - 64);
  ctx.textAlign = "left";

  return drawn;
}

export async function canvasToPngBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  if (typeof canvas.toBlob === "function") {
    const blob = await new Promise<Blob | null>((resolve) => {
      canvas.toBlob((b) => resolve(b), "image/png");
    });
    if (blob) return blob;
  }
  const dataUrl = canvas.toDataURL("image/png");
  const base64 = dataUrl.split(",")[1] ?? "";
  const bin = atob(base64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return new Blob([bytes], { type: "image/png" });
}

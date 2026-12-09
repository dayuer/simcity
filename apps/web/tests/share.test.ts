// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MorningDom, type CardView } from "../../../games/daijia/web/day/morning";
import { SettleDom, type SettleView } from "../../../games/daijia/web/summary/settle";
import {
  buildReviewShareData,
  buildSettleShareData,
  collectShareTexts,
  drawShareCard,
  shareCard,
  shareReviewCard,
  shareSettleCard,
  type ShareEnv,
} from "../../../games/daijia/web/share";

function createMockCanvasEnv() {
  const drawnTexts: string[] = [];
  const ctx = {
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    font: "",
    textAlign: "left",
    fillRect: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    closePath: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    fillText: vi.fn((text: string) => {
      drawnTexts.push(text);
    }),
  } as unknown as CanvasRenderingContext2D;

  const canvas = {
    width: 0,
    height: 0,
    getContext: vi.fn(() => ctx),
    toDataURL: vi.fn(() => "data:image/png;base64,iVBORw0KGgo="),
    toBlob: vi.fn((cb: (b: Blob | null) => void) => {
      cb(new Blob(["png-bytes"], { type: "image/png" }));
    }),
  } as unknown as HTMLCanvasElement;

  return { canvas, drawnTexts };
}

const sampleReviewCard: CardView = {
  kind: "review",
  sub: "第 1 章 · 起步 · 打完了，用了 3 晚",
  title: "经营复盘",
  text: "",
  options: ["领奖励，进下一章"],
  buffs: null,
  metrics: [
    { key: "nights", n: "用时", v: "3 晚", d: "本章共跑", prev: null },
    { key: "rating", n: "口碑", v: "★4.80", d: "期末评分", prev: "★4.50" },
  ],
  goalBox: null,
  lesson: "先把口碑做稳，再扩车队。",
  opBox: null,
};

const sampleSettleView: SettleView = {
  head: "第5晚 收工",
  sub: "晴 · 早上 6:00",
  rows: [
    ["完成订单", "18", ""],
    ["车费流水", "¥1,620", ""],
  ],
  tot: "¥480",
  totNeg: false,
  drivers: { count: 2, avgEarn: "¥270", tiredCount: 1 },
  notes: ["今晚很顺。"],
  paper: [],
  button: "去安排明天",
};

describe("share 分享模块", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("支持 Web Share 且能分享文件时，调用 navigator.share 且不弹出长按保存层", async () => {
    const { canvas, drawnTexts } = createMockCanvasEnv();
    const shareMock = vi.fn().mockResolvedValue(undefined);
    const canShareMock = vi.fn((data?: ShareData) => Boolean(data?.files?.length));

    const env: ShareEnv = {
      document,
      navigator: { share: shareMock, canShare: canShareMock },
      createCanvas: () => canvas,
    };

    const res = await shareReviewCard("星夜代驾", sampleReviewCard, env);

    expect(res.mode).toBe("web-share");
    expect(canShareMock).toHaveBeenCalledTimes(1);
    expect(shareMock).toHaveBeenCalledTimes(1);
    const callArg = shareMock.mock.calls[0][0] as ShareData;
    expect(callArg.title).toBe("星夜代驾");
    expect(callArg.files).toHaveLength(1);
    expect(callArg.files![0]).toBeInstanceOf(File);
    expect(callArg.files![0].type).toBe("image/png");
    expect(document.querySelector(".share-overlay")).toBeNull();
    expect(drawnTexts).toContain("星夜代驾");
  });

  it("不支持 Web Share（含微信内置浏览器无 navigator.share / canShare 返回 false）时，全屏显示图片供长按保存", async () => {
    const { canvas } = createMockCanvasEnv();
    const shareMock = vi.fn();

    // 场景 A：无 navigator.share
    const resNoShare = await shareSettleCard("顺风夜行", sampleSettleView, {
      document,
      navigator: {},
      createCanvas: () => canvas,
    });
    expect(resNoShare.mode).toBe("overlay");
    expect(shareMock).not.toHaveBeenCalled();

    const overlay = document.querySelector(".share-overlay") as HTMLElement | null;
    expect(overlay).not.toBeNull();
    const img = overlay!.querySelector("img") as HTMLImageElement | null;
    expect(img).not.toBeNull();
    expect(img!.src).toContain("data:image/png");
    expect(overlay!.textContent).toContain("长按图片保存");

    // 点击关闭按钮移除浮层
    (overlay!.querySelector(".share-close") as HTMLButtonElement).click();
    expect(document.querySelector(".share-overlay")).toBeNull();

    // 场景 B：有 navigator.share 但 canShare({ files }) 返回 false
    const resCannotShareFiles = await shareCard(
      buildReviewShareData("顺风夜行", sampleReviewCard),
      {
        document,
        navigator: { share: shareMock, canShare: () => false },
        createCanvas: () => canvas,
      },
    );
    expect(resCannotShareFiles.mode).toBe("overlay");
    expect(shareMock).not.toHaveBeenCalled();
    expect(document.querySelector(".share-overlay img")).not.toBeNull();
  });

  it("Web Share 用户主动取消时返回 cancelled，不弹长按层；其他异常时回退到长按层", async () => {
    const { canvas } = createMockCanvasEnv();
    const abortErr = Object.assign(new Error("cancelled"), { name: "AbortError" });
    const resCancel = await shareReviewCard("夜鹰代驾", sampleReviewCard, {
      document,
      navigator: {
        canShare: () => true,
        share: vi.fn().mockRejectedValue(abortErr),
      },
      createCanvas: () => canvas,
    });
    expect(resCancel.mode).toBe("cancelled");
    expect(document.querySelector(".share-overlay")).toBeNull();

    const resFallback = await shareReviewCard("夜鹰代驾", sampleReviewCard, {
      document,
      navigator: {
        canShare: () => true,
        share: vi.fn().mockRejectedValue(new Error("NotAllowedError")),
      },
      createCanvas: () => canvas,
    });
    expect(resFallback.mode).toBe("overlay");
    expect(document.querySelector(".share-overlay")).not.toBeNull();
  });

  it("生成的图片里只有公司名，不含司机姓名、playerId 或恢复码等隐私字段", () => {
    const { canvas, drawnTexts } = createMockCanvasEnv();
    const data = buildSettleShareData("  月光代驾  ", sampleSettleView);
    const rendered = drawShareCard(canvas, data);

    expect(rendered).toEqual(drawnTexts);
    expect(drawnTexts[0]).toBe("月光代驾");
    const joined = drawnTexts.join("\n");
    expect(joined).toContain("月光代驾");
    expect(joined).not.toContain("王师傅_绝密姓名");
    expect(joined).not.toContain("李师傅_绝密姓名");

    // 传入空公司名时回退默认公司名
    const reviewData = buildReviewShareData(null, sampleReviewCard);
    const reviewTexts = collectShareTexts(reviewData);
    expect(reviewTexts[0]).toBe("夜鹰代驾");
    expect(Object.keys(reviewData).sort()).toEqual([
      "badge",
      "companyName",
      "highlight",
      "metrics",
      "subtitle",
      "title",
    ]);
  });

  it("UI 接入：MorningDom 复盘卡和 SettleDom 均提供分享按钮并触发对应回调", () => {
    const root = document.createElement("div");
    const onShareReview = vi.fn();
    const morning = new MorningDom({
      onPick: vi.fn(),
      onBuff: vi.fn(),
      onShare: onShareReview,
    });
    morning.render(root, sampleReviewCard);
    const reviewShareBtn = Array.from(root.querySelectorAll("button")).find(
      (b) => b.textContent === "分享复盘卡",
    );
    expect(reviewShareBtn).toBeDefined();
    reviewShareBtn!.click();
    expect(onShareReview).toHaveBeenCalledTimes(1);

    // 非复盘卡不显示分享按钮
    root.innerHTML = "";
    morning.render(root, { ...sampleReviewCard, kind: "chapterIntro", metrics: null, lesson: null });
    expect(Array.from(root.querySelectorAll("button")).some((b) => b.textContent === "分享复盘卡")).toBe(false);

    // SettleDom 显示分享战绩按钮
    root.innerHTML = "";
    const onShareSettle = vi.fn();
    const settle = new SettleDom(vi.fn(), onShareSettle);
    settle.render(root, sampleSettleView);
    const settleShareBtn = Array.from(root.querySelectorAll("button")).find(
      (b) => b.textContent === "分享战绩",
    );
    expect(settleShareBtn).toBeDefined();
    settleShareBtn!.click();
    expect(onShareSettle).toHaveBeenCalledTimes(1);
  });
});

import { describe, expect, it } from "vitest";
import demoGameConfig from "../../../games/daijia/config/daijia.jsonc?raw";
import { stashGameConfigJsonc } from "../../../games/daijia/web/core/simConfig";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { morningView } from "../../../games/daijia/web/core/day/morningView";
import { screenFor } from "../../../games/daijia/web/core/day/flow";
import type { Review, State } from "../../../games/daijia/web/core/api/gen";
import type { Tables } from "../../../games/daijia/web/core/day/tables";

const tables = JSON.parse(wasm.tables_json()) as Tables;
const fresh = (): State => JSON.parse(wasm.new_state_json()) as State;
const reviewOf = (st: State): Review => JSON.parse(wasm.review_json(JSON.stringify(st))) as Review;

describe("core/day/morningView", () => {
  it("新档第一屏是章节开场，选项只有一个", () => {
    const st = fresh();
    expect(screenFor(st).k).toBe("chapterIntro");
    const v = morningView(st, tables, reviewOf(st), st.prevM);
    expect(v.kind).toBe("chapterIntro");
    expect(v.options).toHaveLength(1);
    expect(v.title.length).toBeGreaterThan(0);
  });
  it("网页版仍从 day/morning 取到同一套函数", async () => {
    const web = await import("../../../games/daijia/web/day/morning");
    expect(web.morningView).toBe(morningView);
  });
});

describe("chronicle 通关大事记（历史线任务 20）", () => {
  stashGameConfigJsonc(demoGameConfig);
  const jump5 = (st: State): State => ({
    ...st,
    ch: 5,
    jumpReport: { fromCh: 4, years: 2, bankrupt: false, text: "白描。", lines: [] },
  });

  it("第 5 章通关后先出大事记页，正文来自配置且没有夜鹰", () => {
    const st = jump5(fresh());
    const v = morningView(st, tables, null, st.prevM, false); // ch=5 已是自由经营，review_json 不再适用
    expect(v.kind).toBe("chronicle");
    expect(v.title).toContain("江城 O2O");
    expect(v.text).toContain("醉驾入刑");
    expect(v.text).toContain("没有出现夜鹰代驾");
    expect(v.options).toEqual(["继续"]);
  });

  it("看过一次以后同一条跳年出跳年页", () => {
    const st = jump5(fresh());
    const v = morningView(st, tables, null, st.prevM, true);
    expect(v.kind).toBe("jump");
  });

  it("别的章末不插大事记（fromCh ≠ 4）", () => {
    const st = { ...fresh(), ch: 1, jumpReport: { fromCh: 0, years: 3, bankrupt: false, text: "白描。", lines: [] } };
    const v = morningView(st, tables, null, st.prevM, false);
    expect(v.kind).toBe("jump");
  });
});

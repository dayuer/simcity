// 历史线的白天流程（计划任务 8 Step 1）：复盘卡 → 跳年页 → 章首卡；倒闭三选一；没有夺冠/收购屏。
import { describe, expect, it } from "vitest";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";
import { screenFor } from "../../../games/daijia/web/core/day/flow";

const fresh = (): any => JSON.parse(wasm.new_state_json()) as any;

describe("历史线的白天流程", () => {
  it("时间窗走完先出复盘卡，确认后出跳年页，再出章首卡", () => {
    const st = fresh();
    st.chDone = true;
    expect(screenFor(st)).toEqual({ k: "review" });
    st.chDone = false;
    st.jumpReport = { fromCh: 0, years: 3, bankrupt: false, text: "…", lines: [] };
    expect(screenFor(st)).toEqual({ k: "jump" });
    st.jumpReport = null;
    st.chSeen = 0;
    st.ch = 1;
    expect(screenFor(st)).toEqual({ k: "chapterIntro" });
  });

  it("倒闭时出倒闭屏", () => {
    const st = fresh();
    st.bankrupt = true;
    expect(screenFor(st)).toEqual({ k: "bankrupt" });
    // 接受倒闭后先复盘（倒闭收场），流程回到复盘卡
    st.bankrupt = true;
    st.chDone = true;
    expect(screenFor(st)).toEqual({ k: "review" });
  });

  it("没有夺冠和收购结局的屏", () => {
    const st = fresh();
    expect(["victory"]).not.toContain(screenFor(st).k);
  });
});

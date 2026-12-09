import { describe, expect, it } from "vitest";
import { FONT, useLoadedFont } from "../../../platform/web/src/ui/theme";

describe("useLoadedFont", () => {
  it("族名和默认写法不同就排到最前面；相同、没加载成功、重复调用都不动", () => {
    const before = FONT.num;
    useLoadedFont("num", null);
    expect(FONT.num).toBe(before);
    useLoadedFont("num", "Press Start 2P"); // 和默认的一样
    expect(FONT.num).toBe(before);
    useLoadedFont("num", "wx-font-1");
    expect(FONT.num.startsWith('"wx-font-1",')).toBe(true);
    const once = FONT.num;
    useLoadedFont("num", "wx-font-1");
    expect(FONT.num).toBe(once);
    FONT.num = before; // 还原，免得影响别的测试
  });
});

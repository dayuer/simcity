import { describe, expect, it } from "vitest";
import { banner } from "./main.js";

describe("replay-worker", () => {
  it("返回启动标识", () => {
    expect(banner()).toBe("replay-worker ready");
  });
});

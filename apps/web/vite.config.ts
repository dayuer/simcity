import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // wasm 没有内置默认数值，测试前先装仓库里的默认玩法配置；平台层也要先注册
    setupFiles: ["tests/setup-gameplay.ts", "tests/setup-platform.ts"],
  },
});

/// <reference types="vite/client" />
import { describe, expect, it } from "vitest";

// 只用 Vite 的 import.meta.glob 读源码（?raw），不碰 node:fs / node:path，避免依赖 @types/node。
// key 形如 "../../../games/daijia/web/core/api/ws.ts"（相对 tests/）。
// 守护范围：代驾的 core、底座 base/、平台抽象 platform/index.ts —— 这些要保持与运行环境无关（便于换壳，如原生 app）。
const RAW = import.meta.glob(["../../../games/daijia/web/core/**/*.ts", "../../../platform/web/src/base/**/*.ts", "../../../platform/web/src/platform/index.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const SRC_PREFIX = "../../../"; // 仓库根

/** 守护的文件：仓库根下的路径（"games/daijia/web/core/api/ws.ts"），rel 同 srcPath。 */
const FILES = Object.entries(RAW).map(([key, src]) => {
  const srcPath = key.slice(SRC_PREFIX.length);
  return { rel: srcPath, srcPath, src };
});

/** 守护的文件只能依赖这些目录（或文件）。 */
const ALLOWED_DEPS = ["games/daijia/web/core/", "games/daijia/web/wasm/", "platform/web/src/base/", "platform/web/src/platform"];

// core 要与运行环境无关：这些浏览器全局一个都不能直接碰，要走 platform。
const FORBIDDEN: [string, RegExp][] = [
  ["document", /\bdocument\b/],
  ["window", /\bwindow\b/],
  ["localStorage", /\blocalStorage\b/],
  ["sessionStorage", /\bsessionStorage\b/],
  ["navigator", /\bnavigator\b/],
  ["location", /\blocation\b/],
  ["requestAnimationFrame", /\brequestAnimationFrame\b/],
  ["new WebSocket", /\bnew WebSocket\b/],
  ["fetch(", /\bfetch\s*\(/],
  ["globalThis.fetch", /\bglobalThis\.fetch\b/],
  ["DOM 元素类型", /\bHTML\w*Element\b/],
  ["AudioContext", /\bAudioContext\b/],
  ["globalThis.crypto", /\bglobalThis\.crypto\b/],
  ["addEventListener", /\baddEventListener\b/],
  ["performance", /\bperformance\.now\b/],
];

/**
 * 例外：platform/index.ts 是平台抽象层本身，负责包装 fetch 与 DOM 类型（Platform 接口的 fetch 方法、
 * platformFetch 包装、createCanvas 的返回类型 HTMLCanvasElement）。其它文件一律不放行。
 */
const ALLOW: Record<string, string[]> = { "platform/web/src/platform/index.ts": ["DOM 元素类型", "fetch("] };

const stripComments = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/.*$/gm, "$1");

/** 把相对 import 说明符解析成仓库根下的路径。 */
function resolveFromSrc(fromSrcPath: string, spec: string): string {
  const parts = fromSrcPath.split("/");
  parts.pop(); // 去掉文件名，只留目录
  for (const seg of spec.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") parts.pop();
    else parts.push(seg);
  }
  return parts.join("/");
}

describe("core 守护", () => {
  it("守护范围非空（目录搬家后 glob 仍然命中）", () => {
    expect(FILES.length).toBeGreaterThan(30);
  });

  it("core/、base/ 和平台抽象不直接使用浏览器全局", () => {
    const bad: string[] = [];
    for (const { rel, src: raw } of FILES) {
      const src = stripComments(raw);
      const hits = FORBIDDEN.filter(([name, re]) => re.test(src) && !(ALLOW[rel] ?? []).includes(name)).map(([n]) => n);
      if (hits.length) bad.push(`${rel}：${hits.join("、")}`);
    }
    expect(bad).toEqual([]);
  });

  it("core/ 和 base/ 不反向依赖 hud / render / city / gfx 等上层目录", () => {
    const bad: string[] = [];
    const RE = /(?:from\s*|import\s*\(\s*)(["'])(\.{1,2}\/[^"']*)\1/g;
    for (const { rel, srcPath, src: raw } of FILES) {
      const src = stripComments(raw);
      for (const m of src.matchAll(RE)) {
        const target = resolveFromSrc(srcPath, m[2]!);
        if (!ALLOWED_DEPS.some((d) => (d.endsWith("/") ? target.startsWith(d) : target === d))) bad.push(`${rel} → ${m[2]}`);
      }
    }
    expect(bad).toEqual([]);
  });
});

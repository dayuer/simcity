// wasm-bindgen --target web 胶水 → 小游戏能 require 的 CommonJS。
// 逻辑照搬 proto/minigame-sim/build.mjs（iOS 真机验证过的版本）：去掉 import.meta / fetch，
// 修正内存视图的刷新判断，多导出 __initWithInstance。原型目录保持不动，这里是正式构建用的一份。
// 把 wasm-bindgen --target web 的 ES 模块胶水改成小游戏能 require 的 CommonJS。
// 小游戏没有 fetch / import.meta / WebAssembly.Module，所以不走它自带的 init，
// 而是由调用方用 WXWebAssembly 实例化，再交给 __initWithInstance 收尾。
// wasm-bindgen --target web 胶水的公共修补（小游戏和 Cocos 都要）：
// 去掉 import.meta 默认路径；修正内存视图的刷新判断。
export function patchGlue(src, crate) {
  let out = src.replace(new RegExp(`new URL\\('${crate}_bg\\.wasm', import\\.meta\\.url\\)`), "undefined");
  // 内存扩容后要换新视图。胶水原本靠「旧 buffer 被 detach（byteLength 变 0 / detached 为 true）」来判断，
  // iOS 小游戏的 WXWebAssembly 扩容后旧 buffer 既不清零也不标 detached，JS 就一直读写旧副本。
  // 改成只看 buffer 是不是同一个对象。
  const views = [
    [/if \(cachedUint8ArrayMemory0 === null \|\| cachedUint8ArrayMemory0\.byteLength === 0\)/, "if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.buffer !== wasm.memory.buffer)"],
    [/if \(cachedDataViewMemory0 === null \|\| cachedDataViewMemory0\.buffer\.detached === true \|\| \(cachedDataViewMemory0\.buffer\.detached === undefined && cachedDataViewMemory0\.buffer !== wasm\.memory\.buffer\)\)/, "if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer !== wasm.memory.buffer)"],
  ];
  for (const [re, to] of views) {
    if (!re.test(out)) throw new Error(`胶水里找不到要替换的内存视图判断：${re}`);
    out = out.replace(re, to);
  }
  if (/\bimport\.meta\b/.test(out)) throw new Error("胶水里还有 import.meta，转换规则需要更新");
  if (!out.includes("function __wbg_finalize_init(")) throw new Error("胶水里找不到 __wbg_finalize_init");
  return out;
}

// 原生小游戏用：CommonJS。不走胶水自带的 init（小游戏没有 fetch / WebAssembly.Module），
// 由调用方用 WXWebAssembly 实例化，再交给 __initWithInstance 收尾。
export function toCommonJs(src, crate) {
  const names = [];
  let out = patchGlue(src, crate).replace(/^export function (\w+)/gm, (_, n) => {
    names.push(n);
    return `function ${n}`;
  });
  out = out.replace(/^export \{[^}]*\};?\s*$/m, "");
  if (/^export /m.test(out)) throw new Error("胶水里还有 export，转换规则需要更新");
  return `${out}
function __initWithInstance(instance) { return __wbg_finalize_init(instance, undefined); }
module.exports = { ${[...names, "__wbg_get_imports", "__initWithInstance"].join(", ")} };
`;
}


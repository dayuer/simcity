// wasm-bindgen 胶水在 require 时就会 new TextDecoder / TextEncoder。
// 部分小游戏运行时（尤其 iOS 的 JavaScriptCore）没有这两个类，这里补一个只管 UTF-8 的版本。
// 返回值记录用的是原生还是补丁。
// 照搬 proto/minigame-sim/game/polyfill.js（iOS 真机验证过），只把导出改成 ES 模块，好被打包和被 Node 脚本直接 import。

function Utf8Encoder() {}
Utf8Encoder.prototype.encode = function (str) {
  str = str === undefined ? "" : String(str);
  const out = [];
  for (let i = 0; i < str.length; i++) {
    let c = str.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < str.length && str.charCodeAt(i + 1) >= 0xdc00 && str.charCodeAt(i + 1) <= 0xdfff) {
      c = 0x10000 + ((c - 0xd800) << 10) + (str.charCodeAt(i + 1) - 0xdc00);
      i++;
    } else if (c >= 0xd800 && c <= 0xdfff) {
      c = 0xfffd; // 落单的代理项（原型这里漏了「高代理项后面不是低代理项」的情况，已修）
    }
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
  }
  return new Uint8Array(out);
};

function Utf8Decoder() {}
Utf8Decoder.prototype.decode = function (bytes) {
  if (!bytes) return "";
  let s = "";
  const chunk = [];
  for (let i = 0; i < bytes.length; ) {
    const b = bytes[i++];
    let c;
    if (b < 0x80) c = b;
    else if (b >= 0xf0) c = ((b & 7) << 18) | ((bytes[i++] & 63) << 12) | ((bytes[i++] & 63) << 6) | (bytes[i++] & 63);
    else if (b >= 0xe0) c = ((b & 15) << 12) | ((bytes[i++] & 63) << 6) | (bytes[i++] & 63);
    else c = ((b & 31) << 6) | (bytes[i++] & 63);
    if (c >= 0x10000) {
      c -= 0x10000;
      chunk.push(0xd800 + (c >> 10), 0xdc00 + (c & 1023));
    } else chunk.push(c);
    if (chunk.length > 8000) {
      s += String.fromCharCode.apply(null, chunk);
      chunk.length = 0;
    }
  }
  return s + String.fromCharCode.apply(null, chunk);
};

/** 装补丁。force 为 true 时无论有没有原生实现都换成补丁（测补丁本身用）。 */
function installTextCodec(g, force) {
  const native = typeof g.TextEncoder === "function" && typeof g.TextDecoder === "function";
  if (!native || force) {
    g.TextEncoder = Utf8Encoder;
    g.TextDecoder = Utf8Decoder;
    return "polyfill";
  }
  return "native";
}

export { installTextCodec };

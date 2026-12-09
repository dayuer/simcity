/** 装 UTF-8 的 TextEncoder / TextDecoder 补丁。force 为 true 时无论有没有原生实现都换成补丁。返回用的是哪个。 */
export function installTextCodec(g: object, force?: boolean): "native" | "polyfill";

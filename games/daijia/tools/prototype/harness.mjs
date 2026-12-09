// 测试脚手架：把 index.html 里的游戏脚本加载进 Node 的 vm 沙箱。
// - 桩 DOM：任何元素/画布/上下文都是可调用的哑代理，读写属性不报错
// - 固定种子：Math.random 换成 mulberry32(seed)，同一种子 → 同一局
// - 内存版 localStorage；没有 requestAnimationFrame 循环（测试手动 step）
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const HTML = path.join(HERE, 'index.html');
export const INDEX = HTML;

// 从 index.html 取出唯一的 <script> 块
export function gameScript() {
  const html = fs.readFileSync(HTML, 'utf8');
  const m = html.match(/<script>([\s\S]*?)<\/script>/);
  if (!m) throw new Error('index.html 里找不到 <script> 块');
  return m[1];
}

// 哑元素：任何属性/方法都返回另一个哑元素；可被当函数调用；转数字为 0
function dummy(name = 'dummy') {
  const fn = function () { return dummy(name + '()'); };
  return new Proxy(fn, {
    get(target, prop) {
      if (prop === Symbol.toPrimitive) return () => 0;
      if (prop === Symbol.iterator) return function* () {};
      if (prop === 'then') return undefined;
      if (prop in target) return target[prop];
      if (prop === 'getBoundingClientRect') return () => ({ left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 });
      if (prop === 'querySelectorAll') return () => [];
      if (prop === 'querySelector' || prop === 'closest') return () => null;
      if (prop === 'getContext') return () => dummy('ctx');
      if (prop === 'classList') return { add() {}, remove() {}, toggle() {}, contains() { return false; } };
      if (prop === 'dataset') return {};
      if (prop === 'innerHTML' || prop === 'textContent' || prop === 'value') return '';
      return dummy(String(prop));
    },
    set() { return true; },
  });
}

// 确定性 PRNG（与 index.html 里的 mulberry32 一致）
function mulberry32(a) {
  return function () {
    a |= 0; a = a + 0x6D2B79F5 | 0;
    let t = Math.imul(a ^ a >>> 15, 1 | a);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}

// 载入游戏。返回 { sim, doManage, ctx, store }（store 是内存存档；传入已有的 store 可模拟重开页面）
//   seed: 决定 Math.random（每晚的订单、天气、节日事件等）
export function loadGame({ seed = 1, store } = {}) {
  const elements = new Map();
  const byId = (id) => {
    if (!elements.has(id)) elements.set(id, dummy(id));
    return elements.get(id);
  };
  const storage = store || new Map();   // 传入同一个 store 可模拟关掉页面再打开
  const sandbox = {
    document: {
      getElementById: byId,
      querySelector: () => dummy('q'),
      querySelectorAll: () => [],
      createElement: () => dummy('el'),
      addEventListener() {},
      body: dummy('body'),
    },
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
      removeItem: (k) => storage.delete(k),
    },
    performance: { now: () => 0 },
    requestAnimationFrame: () => 0,
    setTimeout: () => 0,
    clearTimeout: () => {},
    setInterval: () => 0,
    clearInterval: () => {},
    addEventListener() {},
    devicePixelRatio: 1,
    getComputedStyle: () => dummy('cs'),
    console,
  };
  sandbox.window = sandbox;
  const ctx = vm.createContext(sandbox);
  // 固定种子：在沙箱内覆盖 Math.random（沙箱的 Math 是独立的内置对象）
  vm.runInContext(`Math.random = (${mulberry32.toString()})(${seed | 0});`, ctx);
  vm.runInContext(gameScript(), ctx, { filename: 'index.html' });
  const sim = sandbox.window.__sim;
  return { sim, doManage: sim.doManage, ctx: sandbox, store: storage };
}

// 跑完当前夜晚（从夜里一直 step 到模式离开 'night'）
export function runNight(sim, maxMinutes = 1000) {
  let guard = 0;
  while (sim.mode === 'night' && guard++ < maxMinutes * 4) sim.step(.25);
  return sim.mode;
}

// 把沙箱里的 Math.random 重置到指定种子（比对测试用来对齐 sim 的夜种子）
export function reseed(ctx, seed) {
  vm.runInContext(`Math.random = (${mulberry32.toString()})(${seed | 0});`, ctx);
}

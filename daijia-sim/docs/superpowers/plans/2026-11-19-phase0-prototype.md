# 阶段 0：原型玩法验证 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在现有单文件原型 `index.html` 上做出自动化成长线、一键跑完、BUFF 三选一、破产救济、架空世界和年代战役前 3 章，用来验证「有爽感、不累、能学到经营」。

**Architecture:** 继续只改 `index.html` 这一个文件，不联网、不拆模块（拆分是阶段 1a 的事）。新增逻辑都写成不依赖 DOM 的普通函数，并挂到已有的调试接口 `window.__sim` 上。测试用 Node 自带的测试运行器，通过一个桩 DOM 把 `index.html` 里的脚本直接加载进来调用。

**Tech Stack:** 原生 JavaScript（单文件 HTML）、Node.js ≥ 20（`node --test`、`node:vm`），无第三方依赖。

**规格来源：** `docs/superpowers/specs/2026-11-19-daijia-sim-online-design.md` 第 2 节和第 8 节「阶段 0」。

---

## 开工前要知道的事

**代码结构。** `index.html` 约 1,550 行。第 190 行起是一个大的立即执行函数，按注释分段：`constants`、`city grid`、`meta`、`night state`、`agents`、`simulation step`、`rendering`、`input`、`panel`、`HUD`、`modals`、`audio`、`layout`、`loop`。下面每个任务都用「搜索这一行」来定位，不依赖行号，因为前面的任务会让行号变动。

**几个核心变量。**

- `meta`：跨夜保存的存档（现金、司机、口碑、已买的装备 `meta.up`、开着的运营手段 `meta.ops`）。
- `night`：当晚的状态（订单、司机位置、统计 `night.stats`）。
- `mode`：当前界面，取值 `'intro' | 'card' | 'manage' | 'night' | 'summary'`。本计划会新增 `'buff' | 'chapter' | 'review' | 'confirm'`。
- `R`：就是 `Math.random`。测试里用固定种子的随机数替换它。

**时间单位。** 游戏内分钟。一晚从 `NIGHT_START = 1080`（18:00）到 `NIGHT_END = 1680`（04:00）。`step(dt)` 推进 `dt` 分钟。

**运行测试。** 全部测试：

```bash
npm test
```

**手动看效果。** 直接用浏览器打开 `index.html`。

**提交信息结尾统一加：**

```
Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>
```

## 文件结构

| 文件 | 作用 |
|---|---|
| `index.html`（修改） | 游戏本体，所有玩法改动都在这里 |
| `tests/harness.mjs`（新建） | 桩 DOM + 固定种子，把 `index.html` 的脚本加载进 Node |
| `tests/base.test.mjs`（新建） | 基线：能跑完一晚；命名检查 |
| `tests/economy.test.mjs`（新建） | 破产救济、购买确认、BUFF |
| `tests/automation.test.mjs`（新建） | 智能派单赠送、司管、调度中心、一键跑完 |
| `tests/chapters.test.mjs`（新建） | 章节开放、章节目标、复盘指标 |
| `tests/balance.mjs`（新建） | 平衡脚本：机器人玩家批量跑，对照规格 2.8 的目标 |

---

### Task 1: 测试脚手架，并把经营页的点击逻辑抽成函数

经营页所有按钮的逻辑现在写在 `sheet.addEventListener('click', ...)` 里，测试没法调用。先把它原样抽成 `doManage(k, a)`，这是纯重构，行为不变。

**Files:**
- Create: `tests/harness.mjs`
- Create: `tests/base.test.mjs`
- Modify: `index.html`（`modals` 段的点击监听；`loop` 段的 `window.__sim`）

- [ ] **Step 1: 写测试脚手架**

创建 `tests/harness.mjs`：

```js
// Loads index.html's inline script into Node with a stubbed DOM, so game logic can be tested without a browser.
import fs from 'node:fs';
import vm from 'node:vm';
import {fileURLToPath} from 'node:url';

export const INDEX = fileURLToPath(new URL('../index.html', import.meta.url));

function mulberry32(a){return function(){a|=0;a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}}

// A value that absorbs any property access, call or assignment. Stands in for every DOM node and canvas context.
function stub() {
  return new Proxy(function () {}, {
    get(t, k) {
      if (k === Symbol.toPrimitive) return () => 0;
      if (k === 'hidden' || k === 'disabled') return false;
      if (k === 'dataset') return {};
      if (k === 'length') return 0;
      if (!(k in t)) t[k] = stub();
      return t[k];
    },
    set(t, k, v) { t[k] = v; return true; },
    apply() { return stub(); },
    construct() { return stub(); }
  });
}

export function loadGame(seed = 1) {
  const html = fs.readFileSync(INDEX, 'utf8');
  const src = html.slice(html.indexOf('<script>') + 8, html.lastIndexOf('</script>'));
  const store = new Map();
  const math = Object.create(Math);
  math.random = mulberry32(seed);
  const win = {addEventListener() {}, devicePixelRatio: 1};
  const ctx = vm.createContext({
    window: win, document: stub(), getComputedStyle: () => stub(), navigator: {},
    requestAnimationFrame: () => 0, performance: {now: () => 0},
    setTimeout: () => 0, clearTimeout: () => {}, console, Math: math,
    localStorage: {
      getItem: (k) => (store.has(k) ? store.get(k) : null),
      setItem: (k, v) => store.set(k, String(v)),
      removeItem: (k) => store.delete(k)
    }
  });
  vm.runInContext(src, ctx, {filename: INDEX});
  return {sim: win.__sim, store};
}

export const SAVE_KEY = 'yeying-daijia-v1';
```

- [ ] **Step 2: 写基线测试**

创建 `tests/base.test.mjs`：

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {loadGame} from './harness.mjs';

test('一晚能从开工跑到收工结算', () => {
  const {sim} = loadGame(7);
  assert.equal(sim.mode, 'intro');
  sim.meta.up.auto = true;
  sim.startNight();
  assert.equal(sim.mode, 'night');
  sim.step(700);
  assert.equal(sim.mode, 'summary');
  assert.equal(sim.meta.day, 2);
});

test('doManage 可以招人', () => {
  const {sim} = loadGame(7);
  const n = sim.meta.drivers.length, cash = sim.meta.cash;
  sim.doManage('hire');
  assert.equal(sim.meta.drivers.length, n + 1);
  assert.ok(sim.meta.cash < cash);
});
```

- [ ] **Step 3: 运行，确认第二个测试失败**

Run: `npm test`
Expected: 第一个测试 PASS，第二个 FAIL，报 `sim.doManage is not a function`。

- [ ] **Step 4: 抽出 `doManage`**

在 `index.html` 里搜索 `sheet.addEventListener('click', (e) => {`。把从这一行到它结尾的 `});`（紧跟在 `updateHud();` 后面）整段替换成：

```js
function doManage(k, a) {
  if (k === 'new') { clearSave(); meta = newMeta(); morningQ = [OPENING_CARD]; showCard(); }
  else if (k === 'cont') { const s = load(); if (s) { meta = Object.assign(newMeta(), s); meta.ops = meta.ops || {}; if (meta.take > 3) meta.take = 3; showManage(); } }
  else if (k === 'manage') startMorning();
  else if (k === 'card') applyCard(+a);
  else if (k === 'op') { meta.ops[a] = !meta.ops[a]; showManage(); }
  else if (k === 'train') { const d = meta.drivers[+a]; if (d && meta.cash >= 300 && d.stars < 4.95) { meta.cash -= 300; d.stars = Math.min(5, +(d.stars + .15).toFixed(2)); beep(880, .06); showManage(); } }
  else if (k === 'go') { save(); closeModal(); startNight(); }
  else if (k === 'hire') { if (meta.cash >= hireCost() && meta.drivers.length < MAX_DRIVERS) { meta.cash -= hireCost(); const d = mkDriver(meta.drivers.map(x => x.name)); meta.drivers.push(d); beep(880, .06); showManage(); } }
  else if (k === 'price') { meta.price = +a; showManage(); }
  else if (k === 'take') { if (+a !== 0 || meta.day <= FREE_DAYS) meta.take = +a; showManage(); }
  else if (k === 'ads') { if (meta.cash >= ADS_COST && meta.adsLeft < 6) { meta.cash -= ADS_COST; meta.adsLeft += 3; beep(880, .06); showManage(); } }
  else if (k === 'up') { const u = UPS[a]; if (!meta.up[a] && meta.cash >= u.cost) { meta.cash -= u.cost; meta.up[a] = true; beep(660, .06); beep(990, .08, .07); showManage(); } }
  else if (k === 'restart') { clearSave(); meta = newMeta(); showManage(true); }
  else if (k === 'endless') showManage();
  updateHud();
}
sheet.addEventListener('click', (e) => {
  unlockAudio();
  const el = e.target.closest('[data-m]'); if (!el || el.disabled) return;
  const [k, a] = el.dataset.m.split(':');
  doManage(k, a);
});
```

`doManage` 用到了 `morningQ`，它用 `let` 声明在这段代码后面。函数只在运行时才访问它，所以顺序没问题，不用移动。

- [ ] **Step 5: 扩充调试接口**

搜索 `window.__sim = {`，把整行替换成：

```js
window.__sim = {get meta() { return meta; }, set meta(v) { meta = v; }, get night() { return night; }, get mode() { return mode; },
  step: (m) => { while (m > 0 && mode === 'night') { step(.25); m -= .25; } },
  newMeta, startNight, endNight, assign, avail, etaOf, spawnOrder, doManage, startMorning, applyCard, showManage, HOLIDAYS, OPS, UPS, CARDS};
```

- [ ] **Step 6: 运行测试**

Run: `npm test`
Expected: 2 个测试全部 PASS。

- [ ] **Step 7: 浏览器里确认没改坏**

用浏览器打开 `index.html`，点「开一家新公司」→ 选一个开业选项 → 招一个人 → 「开始第 1 晚」。能正常进入夜晚即可。

- [ ] **Step 8: Commit**

```bash
git add tests/harness.mjs tests/base.test.mjs index.html
git commit -m "Add Node test harness and extract doManage"
```

---

### Task 2: 架空世界，替换所有和现实对应的名字

**Files:**
- Modify: `index.html`（`HOLIDAYS`、`OPS.aggregator`、`CARDS` 里的 aggregator 卡、`showIntro`）
- Modify: `tests/base.test.mjs`

- [ ] **Step 1: 写命名检查测试**

在 `tests/base.test.mjs` 末尾追加：

```js
import fs from 'node:fs';
import {INDEX} from './harness.mjs';

test('文案里不出现现实中的节日、赛事、公司名', () => {
  const html = fs.readFileSync(INDEX, 'utf8');
  const banned = ['情人节', '劳动节', '五一', '世界杯', '七夕', '中秋', '国庆', '双十一', '平安夜', '跨年', '新年快乐', '地图App',
    '滴滴', '美团', '高德', 'e代驾', '微信', '支付宝', '抖音'];
  const hits = banned.filter((w) => html.includes(w));
  assert.deepEqual(hits, []);
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: FAIL，`hits` 里列出 `情人节`、`世界杯` 等词。

- [ ] **Step 3: 替换节日**

搜索 `const HOLIDAYS = {`，把整个对象（到 `};` 为止）替换成：

```js
const HOLIDAYS = {
  2:  {n:'双灯节', dem:1.15, zone:{food:1.3, night:1.4, hotel:1.6}, tip:'澜城的情侣这一晚要在江边点两盏灯。餐厅、酒吧、酒店都忙。'},
  4:  {n:'歇工节', dem:1.35, zone:{hotel:1.3, snack:1.2}, tip:'歇工节假期第一晚，全城出门吃喝。'},
  6:  {n:'澜江杯决赛', dem:1.2, zone:{snack:1.6, night:1.5}, tip:'决赛凌晨开踢，球迷都在夜宵街和酒吧看球，终场哨一响会冒出一大波订单。',
       bursts:[{at:25 * 60, z:['snack','night'], n:6, msg:'澜江杯上半场结束，有人看完半场先走'}, {at:26 * 60 + 50, z:['snack','night','snack'], n:14, msg:'澜江杯决赛终场哨响，球迷全散了'}]},
  7:  {n:'鹊桥夜', dem:1.1, zone:{food:1.3, night:1.3, hotel:1.6}, tip:'鹊桥夜约会的人多，酒店区特别忙。'},
  10: {n:'团月节', dem:1.2, zone:{food:1.6, snack:.8}, tip:'家宴多，餐饮街早早爆满，后半夜清静。', bursts:[{at:21 * 60, z:['food'], n:6, msg:'团月节家宴陆续散场'}]},
  11: {n:'开埠节', dem:1.45, zone:{hotel:1.4}, tip:'纪念澜城开埠的长假第一晚，全城都在外面。'},
  12: {n:'囤货节', dem:.75, zone:{night:.8, snack:.8}, tip:'大家都在家抢购囤货，出门喝酒的人少。'},
  13: {n:'雪灯夜', dem:1.2, zone:{night:1.5, food:1.3}, tip:'雪灯夜聚会多，酒吧街和餐饮街忙。'},
  14: {n:'公司年会', dem:1.15, zone:{cbd:2.2, hotel:1.4}, tip:'商务区好几家公司开年会，喝完都要叫代驾。', bursts:[{at:22 * 60, z:['cbd'], n:8, msg:'环球大厦的年会散场了'}]},
  15: {n:'守岁夜', dem:1.6, zone:{night:1.6, food:1.2}, tip:'全年最忙的一晚。守岁钟声一敲完，满城都要叫代驾。',
       bursts:[{at:24 * 60 + 8, z:['night','food','snack','hotel','cbd','night'], n:18, msg:'守岁钟声敲完了，满城叫代驾'}]}
};
```

数值（`dem`、`zone`、`bursts` 的时间和数量）和原来完全一样，只改了名字和文案。

- [ ] **Step 4: 替换聚合入口的名字**

搜索 `aggregator:   {cat:'拉新', n:'接入地图App入口'`，把这一行替换成：

```js
  aggregator:   {cat:'拉新', n:'接入「万象出行」入口', d:'总单量 +25%，新用户 +20/晚。万象对导来的单抽 8%。', cost:'约车费的 2%'},
```

搜索 `{op:'aggregator', t:'地图App发来入驻邀请'`，把这一行替换成：

```js
  {op:'aggregator', t:'「万象出行」发来入驻邀请', d:() => '万象出行把全城的叫车入口都收进了一个应用。接入后，客人在万象里就能叫到你家代驾，万象对导过来的单抽 8%。', a:['接入', '不接']},
```

- [ ] **Step 5: 改开场介绍**

在 `showIntro` 里：

搜索 `<p>你在河边这座小城开了一家代驾公司。`，把 `你在河边这座小城` 改成 `你在澜城`。

搜索 `还有情人节、世界杯决赛、跨年夜这些节日`，改成 `还有双灯节、澜江杯决赛、守岁夜这些节日`。

- [ ] **Step 6: 运行测试**

Run: `npm test`
Expected: 3 个测试全部 PASS。

- [ ] **Step 7: Commit**

```bash
git add index.html tests/base.test.mjs
git commit -m "Move the game to the fictional city of Lancheng"
```

---

### Task 3: 取消 15 晚硬目标，加破产救济和累计净赚

**Files:**
- Modify: `index.html`（`constants`、`newMeta`、`endNight`、`showSummary`、`showIntro`、`updateHud`、`doManage`、`window.__sim`）
- Create: `tests/economy.test.mjs`

- [ ] **Step 1: 写失败的测试**

创建 `tests/economy.test.mjs`：

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {loadGame, SAVE_KEY} from './harness.mjs';

function runNightEndingWithCash(sim, cash) {
  sim.meta.up.auto = true;
  sim.startNight();
  sim.step(599);
  sim.meta.cash = cash;       // force the balance just before closing time
  sim.step(5);
}

test('现金为负时先救济到 1000，不清档', () => {
  const {sim, store} = loadGame(3);
  runNightEndingWithCash(sim, -50000);
  assert.equal(sim.mode, 'summary');
  assert.equal(sim.lastEnd, 'rescue');
  assert.equal(sim.meta.cash, 1000);
  assert.equal(sim.meta.rescueDay, 1);
  assert.ok(store.has(SAVE_KEY));
});

test('7 晚内第二次为负才破产', () => {
  const {sim, store} = loadGame(3);
  runNightEndingWithCash(sim, -50000);
  runNightEndingWithCash(sim, -50000);
  assert.equal(sim.lastEnd, 'bankrupt');
  assert.equal(store.has(SAVE_KEY), false);
});

test('过了 7 晚可以再救济一次', () => {
  const {sim} = loadGame(3);
  runNightEndingWithCash(sim, -50000);
  sim.meta.day = 8;
  runNightEndingWithCash(sim, -50000);
  assert.equal(sim.lastEnd, 'rescue');
});

test('累计净赚只增不减', () => {
  const {sim} = loadGame(3);
  runNightEndingWithCash(sim, 99999);
  const e1 = sim.meta.earned;
  assert.ok(e1 > 0);
  runNightEndingWithCash(sim, -50000);
  assert.equal(sim.meta.earned, e1);
});

test('第 15 晚不会结束游戏', () => {
  const {sim} = loadGame(3);
  sim.meta.day = 15;
  runNightEndingWithCash(sim, 500);
  assert.equal(sim.lastEnd, null);
  assert.equal(sim.meta.day, 16);
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 全部 FAIL（`sim.lastEnd` 是 `undefined`）。

- [ ] **Step 3: 改常量和存档字段**

搜索 `const GOAL_DAY = 15, GOAL_CASH = 8000;`，替换成：

```js
const RESCUE_CASH = 1000, RESCUE_CD = 7;   // a negative balance is topped up to RESCUE_CASH at most once every RESCUE_CD nights
```

搜索 `function newMeta() {`，把函数里 `const m = {...};` 这一行替换成：

```js
  const m = {day: 1, cash: 3000, rating: 4.5, drivers: [], up: {auto: false, ebike: false, heat: false, station: false}, autoOn: true, price: 1, take: 2, adsLeft: 0, users: 400, ops: {}, warLeft: 0,
    earned: 0, rescueDay: null};
```

- [ ] **Step 4: 改 `endNight` 的结局判断**

在 `night state` 段搜索 `let night = null, mode = 'intro'`，在这一行下面加一行：

```js
let lastEnd = null;   // how the last night ended: null | 'rescue' | 'bankrupt'
```

在 `endNight` 里搜索 `let end = null;`，把从这一行到 `showSummary(summary, end);` 的整段替换成：

```js
  summary.net = meta.cash - n.cash0;
  meta.earned += Math.max(0, summary.net);
  let end = null;
  if (meta.cash < 0) {
    if (meta.rescueDay == null || summary.day - meta.rescueDay >= RESCUE_CD) {
      summary.rescue = RESCUE_CASH - meta.cash; meta.cash = RESCUE_CASH; meta.rescueDay = summary.day; end = 'rescue';
    } else end = 'bankrupt';
  }
  lastEnd = end;
  if (end === 'bankrupt') clearSave(); else save();
  showSummary(summary, end);
```

- [ ] **Step 5: 改结算页**

在 `showSummary` 里：

搜索 `const s = sm.s, net = meta.cash - sm.cash0;`，替换成：

```js
  const s = sm.s, net = sm.net;
```

搜索 `if (end === 'bankrupt') { head =`，把这一行以及它下面以 `if (end === 'timeout')` 和 `if (end === 'win')` 开头的两行，一共三行，替换成：

```js
  if (end === 'bankrupt') { head = `<h2>公司破产了</h2><p>第 ${sm.day} 晚结束，账上 ${fmt(meta.cash)}。上次周转的钱还没缓过来，这次没人再借了。</p>`; tail = `<button class="btn" data-m="restart">重开一家</button>`; }
  if (end === 'rescue') notes.unshift(`账上亏空了。几个老主顾凑了 ${fmt(sm.rescue)} 借给你周转，账上现在是 ${fmt(RESCUE_CASH)}。${RESCUE_CD} 晚之内再亏空，就真的破产了。`);
```

`notes` 在这几行之前已经声明并填好，`unshift` 会把救济说明放到最前面。但 `if (!notes.length) notes.push('今晚很顺。');` 在它前面，救济的晚上可能同时出现「今晚很顺」。搜索 `if (!notes.length) notes.push('今晚很顺。');`，替换成：

```js
  if (!notes.length && end !== 'rescue') notes.push('今晚很顺。');
```

- [ ] **Step 6: 改开场介绍、HUD、重开**

在 `showIntro` 里搜索 `<p class="sub">目标：第 ${GOAL_DAY} 晚结束前`，把整行替换成：

```js
  <p class="sub">没有期限。把夜鹰做成澜城最大的车队。账上亏空会有人借你周转一次，再亏就破产。</p>
```

在 `updateHud` 里搜索 `hGoal.textContent =`，把整行替换成：

```js
  hGoal.textContent = `用户${meta.users} · 累计 ${fmt(meta.earned || 0)}`;
```

在同一个函数里搜索 `const key = [day, Math.floor(t), Math.round(meta.cash)`，在数组末尾的 `meta.users` 后面加上 `, Math.round(meta.earned || 0)`。

在 `doManage` 里搜索 `else if (k === 'restart') {`，把这一行和下一行（`else if (k === 'endless') showManage();`）替换成：

```js
  else if (k === 'restart') { const keep = meta.earned || 0; clearSave(); meta = newMeta(); meta.earned = keep; showManage(true); }
```

- [ ] **Step 7: 暴露 `lastEnd`**

搜索 `window.__sim = {`，在 `get mode() { return mode; },` 后面加：

```js
 get lastEnd() { return lastEnd; },
```

- [ ] **Step 8: 确认没有残留**

Run: `grep -n "GOAL_\|meta.won\|'win'\|'timeout'\|endless" index.html`
Expected: 没有任何输出。

- [ ] **Step 9: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 10: Commit**

```bash
git add index.html tests/economy.test.mjs
git commit -m "Drop the 15-night goal, add bankruptcy rescue and lifetime earnings"
```

---

### Task 4: 自动化成长线（免费智能派单、司管、调度中心）

**Files:**
- Modify: `index.html`（`UPS`、`newMeta`、`step`、`doAct`、`renderPanel`、`startMorning`、`applyCard`、`showManage`、`window.__sim`）
- Create: `tests/automation.test.mjs`

- [ ] **Step 1: 写失败的测试**

创建 `tests/automation.test.mjs`：

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {loadGame} from './harness.mjs';

test('第 2 天早上免费送智能派单', () => {
  const {sim} = loadGame(5);
  assert.equal(sim.meta.up.auto, false);
  sim.meta.day = 2;
  sim.startMorning();
  assert.equal(sim.meta.up.auto, true);
  assert.equal(sim.mode, 'card');
});

test('智能派单不在商店里卖了，司管和调度中心在卖', () => {
  const {sim} = loadGame(5);
  assert.equal(sim.UPS.auto, undefined);
  assert.equal(sim.UPS.manager.cost, 3000);
  assert.equal(sim.UPS.center.cost, 6000);
});

function vipOrder(sim) {
  sim.spawnOrder('night', true);
  const o = sim.night.orders.at(-1);
  o.type = 'vip';
  return o;
}

test('没有调度中心时 VIP 单不会自动派', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true;
  sim.meta.drivers.forEach((d) => { d.stars = 5; });
  sim.startNight();
  const o = vipOrder(sim);
  sim.step(6);
  assert.equal(o.state, 'wait');
});

test('有调度中心时 VIP 单自动派给够星级的司机', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true; sim.meta.up.center = true;
  sim.meta.drivers.forEach((d) => { d.stars = 5; });
  sim.startNight();
  const o = vipOrder(sim);
  sim.step(6);
  assert.notEqual(o.state, 'wait');
});

test('调度中心不会把 VIP 单派给星级不够的司机', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true; sim.meta.up.center = true;
  sim.meta.drivers.forEach((d) => { d.stars = 4.5; });
  sim.startNight();
  const o = vipOrder(sim);
  sim.step(6);
  assert.equal(o.state, 'wait');
});

test('有司管时，疲劳到 70% 的空闲司机自动去休息', () => {
  const {sim} = loadGame(5);
  sim.meta.up.manager = true;
  sim.startNight();
  const d = sim.night.drivers[0];
  d.fat = .75;
  sim.step(1);
  assert.equal(d.state, 'rest');
});

test('没有司管时不会自动休息', () => {
  const {sim} = loadGame(5);
  sim.startNight();
  const d = sim.night.drivers[0];
  d.fat = .75;
  sim.step(1);
  assert.notEqual(d.state, 'rest');
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 多数 FAIL。

- [ ] **Step 3: 改装备表**

搜索 `const UPS = {`，把整个对象替换成：

```js
const UPS = {
  manager: {n:'司管', cost:3000, d:'司机疲劳到 70% 就自动安排去歇，歇好了自己回热区。不用你盯着谁累了。'},
  center:  {n:'调度中心', cost:6000, d:'VIP 单和长途单也自动派。VIP 只派给 ★4.7 以上、不太累的司机。'},
  heat:    {n:'热区预测', cost:2000, d:'地图显示热力，空闲司机去接下来最火的地方蹲单。'},
  ebike:   {n:'锂电折叠车', cost:2500, d:'司机骑车赶路快 35%，接单更准时。'},
  station: {n:'司机驿站', cost:1500, d:'在热区设歇脚点，司机歇 15 分钟就能恢复原来 30 分钟的体力。'}
};
const AUTO_RANGE = 18;      // minutes: auto dispatch never sends a driver further than this
const MANAGER_REST = .7;    // fatigue at which the manager sends a driver to rest
```

在 `newMeta` 里把 `up: {auto: false, ebike: false, heat: false, station: false}` 改成：

```js
up: {auto: false, manager: false, center: false, heat: false, ebike: false, station: false}
```

- [ ] **Step 4: 抽出「去休息」并让司管调用**

在 `agents` 段，`function assign(o, d) {` 的上面，加：

```js
function startRest(d) {
  const rm = meta.up.station ? 15 : 30;
  d.state = 'rest'; d.restUntil = night.t + rm; d.path = [curTile(d)]; d.seg = 0; d.frac = 0;
  log(`${d.name} 去${meta.up.station ? '驿站' : '路边'}歇 ${rm} 分钟。`);
}
const autoRange = () => AUTO_RANGE;
```

在 `doAct` 里搜索 `else if (k === 'rest') {`，把整行替换成：

```js
  else if (k === 'rest') { const d = night.drivers[+a]; if (avail(d)) startRest(d); }
```

- [ ] **Step 5: 改 `step` 里的自动派单和司机循环**

在 `step` 里搜索 `// auto dispatch`，把它下面以 `if (meta.up.auto && meta.autoOn) for (const o of n.orders)` 开头、一直到对应的 `}` 结束的 5 行替换成：

```js
  if (meta.up.auto && meta.autoOn) for (const o of n.orders) if (o.state === 'wait' && n.t - o.t0 >= 2 && (o.type === 'normal' || meta.up.center)) {
    let best = null, be = 1e9;
    for (const d of n.drivers) if (avail(d) && (o.type !== 'vip' || (d.m.stars >= VIP_STARS && d.fat <= .6))) { const e = etaOf(o, d); if (e < be) { be = e; best = d; } }
    if (best && be <= autoRange()) assign(o, best);
  }
```

在同一个函数里搜索 `if (d.wait > 0) { d.wait -= dt; continue; }`，在这一行下面加：

```js
    if (meta.up.manager && d.fat >= MANAGER_REST && avail(d)) startRest(d);
```

- [ ] **Step 6: 第 2 天送智能派单**

在 `modals` 段搜索 `const OPENING_CARD = {`，在这一行上面加：

```js
const ZHOU_CARD = {k:'zhou', t:'调度员小周来上班了', d:() => '昨晚你一个人接电话、派司机，忙到凌晨四点。今天朋友介绍来一个叫小周的年轻人，说以前在出租车公司干过调度。从今晚起，普通的单他会替你派：等了 2 分钟还没人管的，就交给最近的空闲司机。VIP 和长途单还得你自己拿主意。', a:['太好了', '先试用一晚']};
```

在 `startMorning` 里搜索 `morningQ = [];`，在这一行下面加：

```js
  if (day >= 2 && !meta.up.auto) { meta.up.auto = true; meta.autoOn = true; morningQ.push(ZHOU_CARD); }
```

`applyCard` 不需要为 `zhou` 加分支：这张卡没有 `op`，其他 `else if (c.k === ...)` 都不匹配，两个选项都只是关掉卡片。

- [ ] **Step 7: 经营页显示小周，夜里的提示文案跟着条件变**

在 `showManage` 里搜索 `<h3>装备与系统</h3>`，把这一行和下一行（`<div class="ups">${ups}</div>`）替换成：

```js
  <h3>装备与系统</h3>
  <p class="sub">${m.up.auto ? '调度员小周在岗：普通单等 2 分钟没人管，就派给最近的空闲司机。' : '现在所有订单都要你亲手派。'}</p>
  <div class="ups">${ups}</div>
```

在 `renderPanel` 里搜索 `不然口碑掉得厉害。自动派单不接。</div>`，把 `自动派单不接。` 改成 `${meta.up.center ? '调度中心会自动派。' : '小周不敢接，得你来派。'}`。

在下一行搜索 `长途单，出城送到 ${selO.dest.name}。自动派单不接。</div>`，同样把 `自动派单不接。` 改成 `${meta.up.center ? '调度中心会自动派。' : '小周不敢接，得你来派。'}`。

- [ ] **Step 8: 暴露 `startRest`**

在 `window.__sim` 的函数列表里，`spawnOrder,` 后面加 `startRest,`。

- [ ] **Step 9: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 10: Commit**

```bash
git add index.html tests/automation.test.mjs
git commit -m "Make automation the upgrade path: free dispatcher, manager, dispatch center"
```

---

### Task 5: 一键跑完今晚

**Files:**
- Modify: `index.html`（`step`、`beep`、`doAct`、`renderPanel`、`window.__sim`；在 `simulation step` 段加 `skipNight`）
- Modify: `tests/automation.test.mjs`

- [ ] **Step 1: 写失败的测试**

在 `tests/automation.test.mjs` 末尾追加：

```js
test('有智能派单时可以一键跑完今晚', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true;
  sim.startNight();
  sim.step(60);
  sim.skipNight();
  assert.equal(sim.mode, 'summary');
  assert.equal(sim.meta.day, 2);
});

test('没有智能派单时不能一键跑完', () => {
  const {sim} = loadGame(5);
  sim.startNight();
  sim.skipNight();
  assert.equal(sim.mode, 'night');
});

test('一键跑完时，夜里要拍板的事全部走默认，不会卡住', () => {
  for (let seed = 1; seed <= 20; seed++) {
    const {sim} = loadGame(seed);
    sim.meta.up.auto = true;
    sim.startNight();
    sim.skipNight();
    assert.equal(sim.mode, 'summary', `seed ${seed}`);
  }
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 新加的 3 个 FAIL，报 `sim.skipNight is not a function`。

- [ ] **Step 3: 实现 `skipNight`**

在 `simulation step` 段，`function endNight() {` 的上面，加：

```js
// Run the rest of the night instantly under automation. Pending and upcoming decisions take the default (second) option.
function skipNight() {
  if (mode !== 'night' || !meta.up.auto) return;
  night.skip = true; meta.autoOn = true; sel = null;
  if (night.dec) applyDecision(1, true);
  let guard = 20000;
  while (mode === 'night' && guard-- > 0) step(.25);
}
```

在 `step` 里搜索 `if (!n.dec && n.decs.length && n.lastMin >= n.decs[0].at) triggerDecision(n.decs.shift());`，替换成：

```js
    if (!n.dec && n.decs.length && n.lastMin >= n.decs[0].at) { triggerDecision(n.decs.shift()); if (n.skip && n.dec) applyDecision(1, true); }
```

- [ ] **Step 4: 跑完时静音**

在 `audio` 段搜索 `if (!AC || muted) return;`，替换成：

```js
  if (!AC || muted || (night && night.skip && mode === 'night')) return;
```

- [ ] **Step 5: 加按钮**

在 `renderPanel` 里搜索 `if (meta.up.auto) h += \`<button class="tog${meta.autoOn ? ' on' : ''}" data-act="auto">`，在这一行下面加：

```js
    if (meta.up.auto) h += `<button class="tog skip" data-act="skip">跑完今晚 ▶▶</button>`;
```

在 `doAct` 里搜索 `else if (k === 'auto') meta.autoOn = !meta.autoOn;`，在这一行下面加：

```js
  else if (k === 'skip') { skipNight(); return; }
```

在 `<style>` 里搜索 `.tog.on{border-color:var(--teal);color:var(--teal)}`，在这一行下面加：

```css
.tog.skip{border-color:var(--amber);color:var(--amber)}
```

- [ ] **Step 6: 暴露接口**

在 `window.__sim` 的函数列表里，`startRest,` 后面加 `skipNight,`。

- [ ] **Step 7: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 8: 浏览器里确认**

打开 `index.html`，新开公司玩到第 2 晚。夜里调度台右上角出现「跑完今晚 ▶▶」。点它，应立刻进入收工结算。

- [ ] **Step 9: Commit**

```bash
git add index.html tests/automation.test.mjs
git commit -m "Add one-tap finish for the night"
```

---

### Task 6: 里程碑 BUFF 三选一和收益倍率

原型阶段没有地盘，所以 BUFF 池不包含规格里的「地头蛇」，一共 7 个。

**Files:**
- Modify: `index.html`（`meta` 段加 BUFF 定义；`newMeta`；`spawnOrder`；`step`；`finish`；`endNight`；`startMorning`；`doManage`；`showManage`；`window.__sim`）
- Modify: `tests/economy.test.mjs`

- [ ] **Step 1: 写失败的测试**

在 `tests/economy.test.mjs` 末尾追加：

```js
test('里程碑门槛：5千、2万、5万、10万，之后每次乘 2.5', () => {
  const {sim} = loadGame(1);
  assert.deepEqual([0, 1, 2, 3, 4, 5].map(sim.milestoneAt), [5000, 20000, 50000, 100000, 250000, 625000]);
});

test('累计净赚没到门槛时不给 BUFF', () => {
  const {sim} = loadGame(1);
  sim.meta.earned = 4999;
  sim.rollBuffOffer();
  assert.equal(sim.meta.buffOffer, null);
});

test('到门槛时抽 3 个不同的 BUFF，选 1 个生效', () => {
  const {sim} = loadGame(1);
  sim.meta.earned = 5000;
  sim.rollBuffOffer();
  const offer = sim.meta.buffOffer;
  assert.equal(offer.length, 3);
  assert.equal(new Set(offer).size, 3);
  sim.pickBuff(1);
  assert.equal(sim.meta.buffs[offer[1]], 1);
  assert.equal(sim.meta.buffOffer, null);
  assert.equal(sim.meta.msIdx, 1);
});

test('刷新不会换一组：已有的选项不重抽', () => {
  const {sim} = loadGame(1);
  sim.meta.earned = 5000;
  sim.rollBuffOffer();
  const first = sim.meta.buffOffer.slice();
  sim.rollBuffOffer();
  assert.deepEqual([...sim.meta.buffOffer], [...first]);
});

test('满 3 层的 BUFF 不再出现', () => {
  const {sim} = loadGame(1);
  for (const k of Object.keys(sim.BUFFS)) sim.meta.buffs[k] = 3;
  sim.meta.buffs.brand = 2;
  sim.meta.earned = 5000;
  sim.rollBuffOffer();
  assert.deepEqual([...sim.meta.buffOffer], ['brand']);
});

test('收益倍率：金字招牌每层车费 +10%', () => {
  const {sim} = loadGame(1);
  assert.equal(sim.incomeMult(), 1);
  sim.meta.buffs.brand = 3;
  assert.ok(Math.abs(sim.incomeMult() - 1.3) < 1e-9);
});

test('金字招牌真的让车费变高', () => {
  const fares = (layers) => {
    const {sim} = loadGame(11);
    sim.meta.buffs.brand = layers;
    sim.startNight();
    for (let i = 0; i < 200; i++) sim.spawnOrder('food', true);
    return sim.night.orders.reduce((a, o) => a + o.fare, 0);
  };
  const ratio = fares(3) / fares(0);
  assert.ok(ratio > 1.28 && ratio < 1.32, `ratio ${ratio}`);
});

test('到了里程碑，第二天早上先弹 BUFF 选择', () => {
  const {sim} = loadGame(1);
  sim.meta.day = 3; sim.meta.up.auto = true; sim.meta.earned = 6000;
  sim.startMorning();
  assert.equal(sim.mode, 'buff');
  sim.doManage('buff', '0');
  assert.notEqual(sim.mode, 'buff');
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 新加的测试 FAIL。

- [ ] **Step 3: 加 BUFF 定义和函数**

在 `meta` 段搜索 `let meta = newMeta();`，在这一行**上面**加：

```js
const MILESTONES = [5000, 20000, 50000, 100000];
const milestoneAt = (i) => i < MILESTONES.length ? MILESTONES[i] : 100000 * Math.pow(2.5, i - MILESTONES.length + 1);
const BUFF_MAX = 3;
const BUFFS = {
  brand: {n:'金字招牌', d:'车费 +10%'},
  owl:   {n:'夜猫子',   d:'23:00–02:00 的订单 +15%'},
  vip:   {n:'抢手货',   d:'VIP 单出现的机会 +50%'},
  iron:  {n:'铁人司机', d:'司机累得慢 15%'},
  eyes:  {n:'眼观六路', d:'自动派单能派到更远，距离 +30%'},
  word:  {n:'口口相传', d:'每晚多 30 个新用户'},
  loyal: {n:'熟客满城', d:'老客每晚流失率 -0.4%'}
};
```

在 `let meta = newMeta();` 这一行**下面**加：

```js
const buffN = (k) => (meta.buffs && meta.buffs[k]) || 0;
const fatK = () => 1 - .15 * buffN('iron');
// Offer three buffs when lifetime earnings pass the next milestone. Pass free=true for a chapter reward (no milestone needed).
function rollBuffOffer(free) {
  if (meta.buffOffer) return;
  if (!free && meta.earned < milestoneAt(meta.msIdx)) return;
  const pool = Object.keys(BUFFS).filter(k => buffN(k) < BUFF_MAX);
  if (!pool.length) { if (!free) meta.msIdx++; return; }
  const offer = [];
  while (offer.length < 3 && pool.length) offer.push(pool.splice(Math.floor(R() * pool.length), 1)[0]);
  meta.buffOffer = offer; meta.buffFree = !!free;
}
function pickBuff(i) {
  const k = meta.buffOffer && meta.buffOffer[i]; if (!k) return;
  meta.buffs[k] = buffN(k) + 1;
  if (!meta.buffFree) meta.msIdx++;
  meta.buffOffer = null; meta.buffFree = false;
  save();
}
```

在 `newMeta` 里把上一个任务加的 `earned: 0, rescueDay: null};` 改成：

```js
    earned: 0, rescueDay: null, buffs: {}, msIdx: 0, buffOffer: null, buffFree: false};
```

- [ ] **Step 4: 加收益倍率**

`incomeMult` 要用到需求曲线 `g` 和 `GZ`，它们定义在 `demand curves` 段，早于 `meta` 段，所以可以直接接在上一步的 `pickBuff` 后面：

```js
// Share of a night's demand that falls in 23:00–02:00, taken from the demand curves.
let OWL_SHARE = 0; for (let t = 23 * 60; t < 26 * 60; t++) for (const z of VENUE_Z) OWL_SHARE += g(z, t);
OWL_SHARE /= GZ;
// Headline multiplier shown on the manage page: fare multiplier × city-wide order-volume multiplier. Price tier is not counted.
function incomeMult() {
  const fare = 1 + .1 * buffN('brand');
  const vol = (1 + .15 * buffN('owl') * OWL_SHARE) * (meta.ops.aggregator ? 1.25 : 1) * (meta.ops.member ? 1.08 : 1) * (meta.adsLeft > 0 ? 1.22 : 1);
  return fare * vol;
}
```

只计入对全城生效的单量加成（万象入口、会员卡、广告）。只对某条街生效的地推和商户签约不计入，否则这个数字没法一眼看懂。

- [ ] **Step 5: 把 7 个 BUFF 接进模拟**

**金字招牌和抢手货**，在 `spawnOrder` 里：

搜索 `const type = ['hotel','cbd','night'].includes(z) && R() < .09 ? 'vip'`，把 `R() < .09` 改成 `R() < .09 * (1 + .5 * buffN('vip'))`。

搜索 `const fare = Math.round((45 + Math.max(0, km - 5) * 8) * PRICES[meta.price].mult`，在 `* PRICES[meta.price].mult` 后面加 ` * (1 + .1 * buffN('brand'))`。

**夜猫子**，在 `step` 里搜索 `let lam = n.N * g(z, n.lastMin) / GZ`，在这一行末尾的分号前加：

```js
 * (n.lastMin >= 23 * 60 && n.lastMin < 26 * 60 ? 1 + .15 * buffN('owl') : 1)
```

**铁人司机**，在 `step` 的司机循环里，把三处疲劳增长乘上 `fatK()`：

- `case 'returning': d.fat += 0.0006 * dt;` → `d.fat += 0.0006 * fatK() * dt;`
- `case 'toPickup': d.fat += 0.0021 * dt;` → `d.fat += 0.0021 * fatK() * dt;`
- `case 'driving': d.fat += 0.0024 * dt;` → `d.fat += 0.0024 * fatK() * dt;`

在 `finish` 里搜索 `d.fat = clamp(d.fat + away * .0025, 0, 1);`，改成 `d.fat = clamp(d.fat + away * .0025 * fatK(), 0, 1);`。

注意 `case 'idle': d.fat -= 0.0006 * dt;` 是恢复，不要改。

**眼观六路**，搜索 `const autoRange = () => AUTO_RANGE;`，替换成：

```js
const autoRange = () => AUTO_RANGE * (1 + .3 * buffN('eyes'));
```

`autoRange` 在 `agents` 段，`buffN` 在更靠前的 `meta` 段，顺序没问题。

**口口相传和熟客满城**，在 `endNight` 里：

搜索 `let nu = 8 + s.done * .15 * rk`，在这一行末尾的分号前加 ` + 30 * buffN('word')`。

搜索 `const churn = Math.max(.008, .03 + lostRate * .1 - (ops.member ? .012 : 0) - (ops.recall ? .01 : 0));`，在 `- (ops.recall ? .01 : 0)` 后面加 ` - .004 * buffN('loyal')`。

- [ ] **Step 6: 加选择界面**

在 `modals` 段，`function showCard() {` 的上面，加：

```js
function showBuffPick() {
  mode = 'buff';
  const why = meta.buffFree ? '打完一章的奖励' : `累计净赚突破 ${fmt(milestoneAt(meta.msIdx))}`;
  openModal(`<p class="sub">${why}</p><h2>选一样看家本事</h2><p>永久生效。同一样最多叠 ${BUFF_MAX} 层。</p>
  <div class="ups buffs">${meta.buffOffer.map((k, i) => `<button class="up" data-m="buff:${i}"><b>${BUFFS[k].n}</b><span>${BUFFS[k].d}</span><em>${buffN(k) ? `已有 ${buffN(k)} 层` : '新'}</em></button>`).join('')}</div>`);
  beep(660, .08); beep(880, .08, .09); beep(1320, .14, .18);
}
```

在 `<style>` 里搜索 `.ups{display:grid;grid-template-columns:1fr 1fr;gap:6px}`，在这一行下面加：

```css
.ups.buffs{grid-template-columns:1fr}
.ups.buffs .up{border-color:var(--amber)}
.chips{display:flex;flex-wrap:wrap;gap:4px}
.chips span{border:2px solid var(--amber);color:var(--amber-l);font-size:11px;padding:1px 6px}
```

在 `startMorning` 的最开头（`const day = meta.day,` 这一行的上面）加：

```js
  rollBuffOffer();
  if (meta.buffOffer) return showBuffPick();
```

在 `doManage` 里搜索 `else if (k === 'manage') startMorning();`，在这一行下面加：

```js
  else if (k === 'buff') { pickBuff(+a); startMorning(); }
```

选完后再调一次 `startMorning`：如果一晚跨过了两个里程碑，会接着弹第二次；否则正常进入早上的卡片。

- [ ] **Step 7: 经营页显示收益倍率和已有 BUFF**

在 `showManage` 里搜索 `${m.rival ? \`<div class="fc rv">`，在这一行**上面**加：

```js
  <div class="fc"><b>收益 ×${incomeMult().toFixed(2)}</b><span>车费和全城单量的加成合在一起。下一样看家本事：累计净赚到 ${fmt(milestoneAt(m.msIdx))}（现在 ${fmt(m.earned)}）。</span>
  ${Object.keys(m.buffs).length ? `<div class="chips">${Object.entries(m.buffs).map(([k, v]) => `<span>${BUFFS[k].n}${v > 1 ? ' ×' + v : ''}</span>`).join('')}</div>` : ''}</div>
```

- [ ] **Step 8: 重开时保留里程碑进度，暴露接口**

在 `doManage` 里搜索 `else if (k === 'restart') { const keep = meta.earned || 0;`，把整行替换成：

```js
  else if (k === 'restart') { const keep = {earned: meta.earned || 0, msIdx: meta.msIdx || 0}; clearSave(); meta = newMeta(); Object.assign(meta, keep); showManage(true); }
```

重开保留累计净赚和里程碑序号，但 BUFF 本身清空。这样不会因为重开而把同一个里程碑再领一次。

在 `window.__sim` 的函数列表里，`skipNight,` 后面加 `milestoneAt, rollBuffOffer, pickBuff, incomeMult, BUFFS,`。

- [ ] **Step 9: 读旧存档时补字段**

在 `doManage` 里搜索 `else if (k === 'cont') {`，把其中的 `meta.ops = meta.ops || {};` 改成：

```js
meta.ops = meta.ops || {}; meta.buffs = meta.buffs || {}; meta.up = Object.assign(newMeta().up, meta.up);
```

- [ ] **Step 10: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 11: Commit**

```bash
git add index.html tests/economy.test.mjs
git commit -m "Add milestone buffs and the income multiplier"
```

---

### Task 7: 购买确认

买完东西后现金不够今晚固定开销时，先问一句。这正是最初那位朋友踩的坑。

**Files:**
- Modify: `index.html`（`doManage`；`modals` 段加 `nightFixedCost`、`showBuyConfirm`；`window.__sim`）
- Modify: `tests/economy.test.mjs`

- [ ] **Step 1: 写失败的测试**

在 `tests/economy.test.mjs` 末尾追加：

```js
test('今晚固定开销 = 司机保险 + 开着的运营手段', () => {
  const {sim} = loadGame(1);
  assert.equal(sim.nightFixedCost(), 40);          // 4 drivers × ¥10
  sim.meta.ops.ground = true;                       // ¥120 per night
  sim.meta.ops.coupon = true;                       // about ¥90 per night
  assert.equal(sim.nightFixedCost(), 250);
});

test('买完不够今晚开销时先弹确认，不扣钱', () => {
  const {sim} = loadGame(1);
  sim.meta.cash = 3020; sim.meta.ch = 4;          // ch 4 = everything unlocked (chapters arrive in Task 9)
  sim.doManage('up', 'manager');                    // ¥3000, leaves ¥20 < ¥40
  assert.equal(sim.mode, 'confirm');
  assert.equal(sim.meta.cash, 3020);
  assert.equal(sim.meta.up.manager, false);
});

test('确认后才真的买', () => {
  const {sim} = loadGame(1);
  sim.meta.cash = 3020; sim.meta.ch = 4;          // ch 4 = everything unlocked (chapters arrive in Task 9)
  sim.doManage('up', 'manager');
  sim.doManage('buyok');
  assert.equal(sim.meta.up.manager, true);
  assert.equal(sim.meta.cash, 20);
  assert.equal(sim.mode, 'manage');
});

test('取消就什么都不变', () => {
  const {sim} = loadGame(1);
  sim.meta.cash = 3020; sim.meta.ch = 4;          // ch 4 = everything unlocked (chapters arrive in Task 9)
  sim.doManage('up', 'manager');
  sim.doManage('buyno');
  assert.equal(sim.meta.up.manager, false);
  assert.equal(sim.meta.cash, 3020);
  assert.equal(sim.mode, 'manage');
});

test('钱够的时候不弹确认', () => {
  const {sim} = loadGame(1);
  sim.meta.cash = 9000; sim.meta.ch = 4;
  sim.doManage('up', 'manager');
  assert.equal(sim.meta.up.manager, true);
  assert.equal(sim.mode, 'manage');
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 新加的 5 个 FAIL。

- [ ] **Step 3: 实现**

在 `modals` 段，`function doManage(k, a) {` 的上面，加：

```js
// What tonight will cost no matter how many orders come in.
function nightFixedCost() {
  let c = meta.drivers.length * INS_PER_DRIVER;
  for (const k in meta.ops) if (meta.ops[k] && OPS[k]) c += OPS[k].fixed || 0;
  if (meta.ops.coupon) c += 90;
  return c;
}
const BUY_COST = {hire: () => hireCost(), up: (a) => UPS[a] ? UPS[a].cost : 0, ads: () => ADS_COST, train: () => 300};
const BUY_NAME = {hire: () => '招一个司机', up: (a) => UPS[a].n, ads: () => '投广告', train: () => '培训'};
let pendingBuy = null;
function showBuyConfirm(k, a, cost) {
  mode = 'confirm'; pendingBuy = [k, a];
  const left = meta.cash - cost, need = nightFixedCost() + (k === 'hire' ? INS_PER_DRIVER : 0);
  openModal(`<p class="sub">等一下</p><h2>${BUY_NAME[k](a)} ${fmt(cost)}</h2>
  <p>买完账上只剩 <b class="negc">${fmt(left)}</b>，而今晚收工至少要付 <b>${fmt(need)}</b>（司机保险和开着的运营手段）。今晚生意要是不好，账上就会亏空。</p>
  <div class="choice"><button class="ghost" data-m="buyno">先不买</button><button class="btn" data-m="buyok">还是要买</button></div>`);
}
```

把 `function doManage(k, a) {` 这一行替换成：

```js
function doManage(k, a, force) {
  if (BUY_COST[k] && !force) {
    const cost = BUY_COST[k](a), need = nightFixedCost() + (k === 'hire' ? INS_PER_DRIVER : 0);
    if (cost > 0 && meta.cash >= cost && meta.cash - cost < need) return showBuyConfirm(k, a, cost);
  }
  if (k === 'buyok') { const p = pendingBuy; pendingBuy = null; if (p) return doManage(p[0], p[1], true); return showManage(); }
  if (k === 'buyno') { pendingBuy = null; return showManage(); }
```

紧接在它下面的原有第一行是 `if (k === 'new') {...}`，保持不动。

确认弹窗只在「钱够买，但买完不够今晚开销」时出现。钱不够买的情况，原有逻辑本来就什么都不做。

- [ ] **Step 4: 暴露接口**

在 `window.__sim` 的函数列表里，`incomeMult, BUFFS,` 后面加 `nightFixedCost,`。

- [ ] **Step 5: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 6: Commit**

```bash
git add index.html tests/economy.test.mjs
git commit -m "Confirm purchases that leave too little cash for tonight"
```

---

### Task 8: 给复盘卡累计经营指标

复盘卡要用玩家这一章的真实数字。这个任务只负责把数字攒起来，下一个任务再显示。

**Files:**
- Modify: `index.html`（`meta` 段加 `newStat`、`chapterMetrics`；`newMeta`；`finish`；`step`；`endNight`；`doManage`；`window.__sim`）
- Create: `tests/chapters.test.mjs`

- [ ] **Step 1: 写失败的测试**

创建 `tests/chapters.test.mjs`：

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {loadGame} from './harness.mjs';

function autoNight(sim) {
  sim.meta.up.auto = true;
  sim.startNight();
  sim.skipNight();
}

test('跑完一晚后，各项指标都有合理的数', () => {
  const {sim} = loadGame(9);
  autoNight(sim);
  const m = sim.chapterMetrics();
  assert.equal(m.nights, 1);
  assert.ok(m.lostRate >= 0 && m.lostRate <= 1, `lostRate ${m.lostRate}`);
  assert.ok(m.pickup > 0 && m.pickup < 40, `pickup ${m.pickup}`);
  assert.ok(m.idleRide > 0 && m.idleRide < 1, `idleRide ${m.idleRide}`);
  assert.ok(m.keep > .8 && m.keep < 1, `keep ${m.keep}`);
});

test('上一晚的数字单独记一份，给章节目标用', () => {
  const {sim} = loadGame(9);
  autoNight(sim);
  const L = sim.meta.last;
  assert.ok(L.done > 0);
  assert.ok(L.lostRate >= 0 && L.lostRate <= 1);
  assert.ok(L.pickup > 0);
});

test('获客成本 = 拉新花的钱 ÷ 新增用户', () => {
  const {sim} = loadGame(9);
  sim.meta.ops.ground = true;                       // ¥120 per night
  autoNight(sim);
  const s = sim.meta.stat;
  assert.equal(s.acqSpend, 120);
  assert.ok(s.newUsers >= 30);
  assert.ok(Math.abs(sim.chapterMetrics().cac - 120 / s.newUsers) < 1e-9);
});

test('投广告的钱也算进获客成本', () => {
  const {sim} = loadGame(9);
  sim.meta.cash = 9000; sim.meta.ch = 4;
  sim.doManage('ads');
  assert.equal(sim.meta.stat.acqSpend, 500);
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 全部 FAIL。

- [ ] **Step 3: 加统计结构**

在 `meta` 段搜索 `function newMeta() {`，在这一行上面加：

```js
// Running totals for the current chapter; reset when a chapter starts. Feeds the business review card.
const newStat = () => ({nights: 0, orders: 0, lost: 0, waitSum: 0, waitN: 0, bikeT: 0, workT: 0, acqSpend: 0, newUsers: 0, keepSum: 0});
```

在 `newMeta` 里把 `earned: 0, rescueDay: null, buffs: {}, msIdx: 0, buffOffer: null, buffFree: false};` 改成：

```js
    earned: 0, rescueDay: null, buffs: {}, msIdx: 0, buffOffer: null, buffFree: false, stat: newStat(), last: null};
```

在 `const buffN = (k) =>` 这一行上面加：

```js
function chapterMetrics() {
  const s = meta.stat;
  return {nights: s.nights, lostRate: s.orders ? s.lost / s.orders : 0, cac: s.newUsers ? s.acqSpend / s.newUsers : 0,
    keep: s.nights ? s.keepSum / s.nights : 0, pickup: s.waitN ? s.waitSum / s.waitN : 0, idleRide: s.workT ? s.bikeT / s.workT : 0};
}
```

- [ ] **Step 4: 在模拟里攒数字**

**接驾时间和回程空跑**，在 `finish` 里：

搜索 `const wait = tp - o.t0, late = wait > 16;`，在这一行下面加：

```js
  meta.stat.waitSum += wait; meta.stat.waitN++; s.waitSum = (s.waitSum || 0) + wait;
```

搜索 `const away = awayMin(o);`，在这一行下面加：

```js
  meta.stat.workT += away; meta.stat.bikeT += o.km * .8 / (meta.up.ebike ? 1.35 : 1) * (meta.ops.shuttle ? .5 : 1);   // the ride back is unpaid time
```

这里的回程时间公式和 `awayMin` 里的骑车部分是同一个式子。

**在城里的工作时间和骑车时间**，在 `step` 的司机循环里，搜索上一个任务加的 `if (meta.up.manager && d.fat >= MANAGER_REST && avail(d)) startRest(d);`，在这一行下面加：

```js
    if (d.state === 'returning' || d.state === 'toPickup') meta.stat.bikeT += dt;
    if (d.state !== 'off' && d.state !== 'away') meta.stat.workT += dt;
```

出城送客（`away`）的时间已经在 `finish` 里一次性算过，这里不重复算。

**每晚汇总**，在 `endNight` 里：

搜索 `s.users = {u0, nu: Math.round(nu), gone: Math.round(gone), u1: meta.users, keep: 1 - churn};`，在这一行下面加：

```js
  const st = meta.stat, all = s.done + s.lost + s.snatched;
  st.nights++; st.orders += all; st.lost += s.lost + s.snatched; st.newUsers += Math.round(nu); st.keepSum += 1 - churn;
  st.acqSpend += (ops.coupon ? 90 : 0) + (ops.ground ? OPS.ground.fixed : 0) + (ops.referral ? Math.round(refU * 12) : 0);
  meta.last = {done: s.done, lostRate: all ? (s.lost + s.snatched) / all : 0, pickup: s.done ? (s.waitSum || 0) / s.done : 0};
```

这一行用到的 `nu`、`churn`、`refU`、`ops` 都在它上面几行已经算好。

**广告费**，在 `doManage` 里搜索 `else if (k === 'ads') { if (meta.cash >= ADS_COST && meta.adsLeft < 6) { meta.cash -= ADS_COST; meta.adsLeft += 3;`，在 `meta.adsLeft += 3;` 后面加 ` meta.stat.acqSpend += ADS_COST;`。

- [ ] **Step 5: 读旧存档时补字段，暴露接口**

在 `doManage` 的 `cont` 分支里，上一个任务加的 `meta.buffs = meta.buffs || {};` 后面加 ` meta.stat = meta.stat || newStat();`。

在 `window.__sim` 的函数列表里，`nightFixedCost,` 后面加 `chapterMetrics,`。

- [ ] **Step 6: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 7: Commit**

```bash
git add index.html tests/chapters.test.mjs
git commit -m "Track per-chapter business metrics"
```

---

### Task 9: 年代战役前 3 章

章节负责三件事：讲一段剧情、按章节开放玩法、检查目标并出复盘卡。打完第 3 章后进入「自由经营」，所有玩法开放，对手进城（后 4 章在阶段 1a 补）。

**Files:**
- Modify: `index.html`（`meta` 段加章节定义；`newMeta`；`endNight`；`startMorning`；`showManage`；`doManage`；`CARDS`；`showIntro`；`updateHud`；对手进城条件；`window.__sim`）
- Modify: `tests/chapters.test.mjs`

- [ ] **Step 1: 写失败的测试**

在 `tests/chapters.test.mjs` 末尾追加：

```js
test('第 1 章：运营手段、装备、广告都还没开放', () => {
  const {sim} = loadGame(2);
  sim.meta.cash = 99999;
  sim.doManage('op', 'coupon');
  assert.ok(!sim.meta.ops.coupon);
  sim.doManage('up', 'heat');
  assert.equal(sim.meta.up.heat, false);
  sim.doManage('ads');
  assert.equal(sim.meta.adsLeft, 0);
});

test('第 2 章开放拉新手段和广告，装备还没开放', () => {
  const {sim} = loadGame(2);
  sim.meta.cash = 99999; sim.meta.ch = 2;
  sim.doManage('op', 'coupon');
  assert.equal(sim.meta.ops.coupon, true);
  sim.doManage('ads');
  assert.equal(sim.meta.adsLeft, 3);
  sim.doManage('up', 'heat');
  assert.equal(sim.meta.up.heat, false);
  sim.doManage('op', 'member');
  assert.ok(!sim.meta.ops.member);
});

test('第 3 章开放装备', () => {
  const {sim} = loadGame(2);
  sim.meta.cash = 99999; sim.meta.ch = 3;
  sim.doManage('up', 'heat');
  assert.equal(sim.meta.up.heat, true);
});

test('三章打完后全部开放', () => {
  const {sim} = loadGame(2);
  sim.meta.ch = 4;
  sim.doManage('op', 'member');
  assert.equal(sim.meta.ops.member, true);
});

test('第 1 章目标：一晚完成 30 单且丢单率低于 20%', () => {
  const {sim} = loadGame(2);
  sim.advanceChapter({done: 29, lostRate: .1, pickup: 5});
  assert.equal(sim.meta.chDone, null);
  sim.advanceChapter({done: 30, lostRate: .25, pickup: 5});
  assert.equal(sim.meta.chDone, null);
  sim.advanceChapter({done: 30, lostRate: .19, pickup: 5});
  assert.equal(sim.meta.chDone.n, 1);
});

test('第 2 章目标：用户到 800 并签下餐饮和酒吧两类商户', () => {
  const {sim} = loadGame(2);
  sim.meta.ch = 2; sim.meta.users = 800; sim.meta.ops.partner_food = true;
  sim.advanceChapter({done: 40, lostRate: .1, pickup: 5});
  assert.equal(sim.meta.chDone, null);
  sim.meta.ops.partner_night = true;
  sim.advanceChapter({done: 40, lostRate: .1, pickup: 5});
  assert.equal(sim.meta.chDone.n, 2);
});

test('第 3 章目标要连续 3 晚，中间断了重新数', () => {
  const {sim} = loadGame(2);
  sim.meta.ch = 3;
  const good = {done: 40, lostRate: .1, pickup: 7.9}, bad = {done: 40, lostRate: .1, pickup: 8.1};
  sim.advanceChapter(good); sim.advanceChapter(good); sim.advanceChapter(bad);
  assert.equal(sim.meta.chProg, 0);
  sim.advanceChapter(good); sim.advanceChapter(good);
  assert.equal(sim.meta.chDone, null);
  sim.advanceChapter(good);
  assert.equal(sim.meta.chDone.n, 3);
});

test('早上的顺序：复盘卡 → 章节奖励 BUFF → 新一章开场', () => {
  const {sim} = loadGame(2);
  sim.meta.day = 4; sim.meta.up.auto = true; sim.meta.chSeen = 1; sim.meta.opened = true;
  sim.advanceChapter({done: 30, lostRate: .1, pickup: 5});
  sim.startMorning();
  assert.equal(sim.mode, 'review');
  sim.doManage('review');
  assert.equal(sim.meta.ch, 2);
  assert.equal(sim.meta.stat.nights, 0);
  assert.equal(sim.mode, 'buff');
  sim.doManage('buff', '0');
  assert.equal(sim.mode, 'chapter');
  sim.doManage('chapter');
  assert.equal(sim.meta.chSeen, 2);
  assert.notEqual(sim.mode, 'chapter');
});

test('新开公司：先看第 1 章开场，再选开业抽成', () => {
  const {sim} = loadGame(2);
  sim.doManage('new');
  assert.equal(sim.mode, 'chapter');
  sim.doManage('chapter');
  assert.equal(sim.mode, 'card');
  sim.applyCard(0);
  assert.equal(sim.mode, 'manage');
});

test('对手在第 4 章才进城', () => {
  const {sim} = loadGame(2);
  sim.meta.day = 9; sim.meta.up.auto = true; sim.meta.ch = 3; sim.meta.chSeen = 3; sim.meta.opened = true;
  sim.startMorning();
  while (sim.mode === 'card') sim.applyCard(1);
  assert.ok(!sim.meta.rival);
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 新加的测试 FAIL。

- [ ] **Step 3: 加章节定义**

在 `meta` 段，`function chapterMetrics() {` 的上面，加：

```js
// Campaign. ops/ups list what each chapter unlocks. check(L) looks at last night's numbers L and returns true when the night counts toward the goal.
const CHAPTERS = [
  {n:1, t:'零容忍令', ops:[], ups:[],
   intro:'澜城市议会昨晚通过了「零容忍令」：酒后开车，一律重罚。今天一早，你那部订车电话就没停过。全城喝了酒的人都在找代驾，而你只有四个司机。',
   goal:'一晚完成 30 单，而且丢单率低于 20%', need:1, streak:false, check:(L) => L.done >= 30 && L.lostRate < .2,
   lesson:'单子来了接不住，等于没有。先有司机，再有生意。', keys:['lostRate','pickup']},
  {n:2, t:'灯牌之战', ops:['coupon','ground','referral','partner_food','partner_night'], ups:[],
   intro:'零容忍令之后，澜城一下冒出十几家代驾。酒楼门口、酒吧吧台，到处是同行的灯牌和纸巾盒。客人喝完酒想起谁，就打谁的电话。',
   goal:'用户达到 800，并且签下餐饮、酒吧两类商户', need:1, streak:false, check:() => meta.users >= 800 && !!meta.ops.partner_food && !!meta.ops.partner_night,
   lesson:'渠道就是护城河。每拉来一个新客人花了多少钱，心里要有数。', keys:['cac','keep','lostRate']},
  {n:3, t:'调度台', ops:[], ups:['manager','center','heat','ebike','station'],
   intro:'一个背着电脑包的工程师找上门，说他写了一套派单的系统：谁离客人最近，谁快累垮了，哪条街一会儿要爆单，机器都算得出来。',
   goal:'平均接驾时间低于 8 分钟，连续 3 晚', need:3, streak:true, check:(L) => L.pickup > 0 && L.pickup < 8,
   lesson:'利润藏在效率里。司机少跑一分钟冤枉路，就多一分钟在挣钱。', keys:['pickup','idleRide','lostRate']}
];
const FREE_PLAY = {t:'自由经营', intro:'前三章打完了。澜城的故事还没讲完，后面四章正在写。从今天起，所有经营手段都对你开放。另外听说有一家外地的大公司，正在打听澜城的行情。'};
const METRIC = {
  lostRate: {n:'丢单率', f:(v) => (v * 100).toFixed(0) + '%', d:'每 100 个想叫你家代驾的客人里，有几个没等到司机就走了。'},
  cac:      {n:'获客成本', f:(v) => '¥' + v.toFixed(1), d:'拉新花的钱 ÷ 新增的用户。每多一个新客人，你花了这么多。'},
  keep:     {n:'老客留存', f:(v) => (v * 100).toFixed(1) + '%', d:'今晚的老客人里，明晚还认你家的比例。'},
  pickup:   {n:'平均接驾时间', f:(v) => v.toFixed(1) + ' 分钟', d:'从客人下单到司机赶到，平均要多久。'},
  idleRide: {n:'空跑占比', f:(v) => (v * 100).toFixed(0) + '%', d:'司机上工的时间里，有多少花在骑车赶路和回城上，没在挣钱。'}
};
const chOf = () => CHAPTERS[meta.ch - 1] || null;
const chUnlock = (kind, k) => { const c = CHAPTERS.find(c => c[kind].includes(k)); return c ? c.n : CHAPTERS.length + 1; };
const opOpen = (k) => meta.ch >= chUnlock('ops', k);
const upOpen = (k) => meta.ch >= chUnlock('ups', k);
const adsOpen = () => meta.ch >= 2;
function advanceChapter(L) {
  const c = chOf(); if (!c || meta.chDone) return;
  meta.chProg = c.check(L) ? meta.chProg + 1 : (c.streak ? 0 : meta.chProg);
  if (meta.chProg >= c.need) meta.chDone = {n: c.n, m: chapterMetrics()};
}
```

不在任何一章 `ops`/`ups` 清单里的手段，`chUnlock` 返回 4，也就是三章打完后才开放。

在 `newMeta` 里把 `stat: newStat(), last: null};` 改成：

```js
stat: newStat(), last: null, ch: 1, chProg: 0, chDone: null, chSeen: 0, opened: false, prevM: {}};
```

- [ ] **Step 4: 每晚收工时检查章节目标**

在 `endNight` 里搜索上一个任务加的 `meta.last = {done: s.done,`，在这一行下面加：

```js
  advanceChapter(meta.last);
```

- [ ] **Step 5: 章节开场和复盘卡界面**

在 `modals` 段，`function showBuffPick() {` 的上面，加：

```js
function showChapterIntro() {
  mode = 'chapter';
  const c = chOf() || FREE_PLAY;
  openModal(`<p class="sub">${c.n ? `第 ${c.n} 章` : '三章之后'}</p><h2>${c.t}</h2><p>${c.intro}</p>
  ${c.goal ? `<div class="fc hol"><b>这一章的目标</b><span>${c.goal}。没有期限，达成了就进下一章。</span></div>` : ''}
  <button class="btn" data-m="chapter">${c.n ? '开工' : '知道了'}</button>`);
}
function showReview() {
  mode = 'review';
  const done = meta.chDone, c = CHAPTERS[done.n - 1];
  const rows = c.keys.map(k => {
    const def = METRIC[k], v = done.m[k], prev = meta.prevM[k];
    return `<div class="mrow"><b>${def.n}</b><span class="num">${def.f(v)}</span><span class="sub">${def.d}${prev != null ? ` 上一章是 ${def.f(prev)}。` : ''}</span></div>`;
  }).join('');
  openModal(`<p class="sub">第 ${c.n} 章 · ${c.t} · 打完了，用了 ${done.m.nights} 晚</p><h2>经营复盘</h2>
  <div class="review">${rows}</div>
  <div class="fc hol"><b>这一章教的事</b><span>${c.lesson}</span></div>
  <button class="btn" data-m="review">领奖励，进下一章</button>`);
  beep(660, .08); beep(990, .1, .1);
}
```

在 `<style>` 里，上一个任务加的 `.chips span{...}` 那一行下面加：

```css
.review{display:flex;flex-direction:column;gap:8px}
.mrow{display:grid;grid-template-columns:1fr auto;gap:2px 10px;border-left:3px solid var(--teal);padding-left:8px}
.mrow b{font-family:var(--f-disp);font-weight:400;font-size:16px}
.mrow .num{font-family:var(--f-num);color:var(--amber-l);font-size:16px}
.mrow .sub{grid-column:1/-1}
```

- [ ] **Step 6: 早上的流程**

在 `startMorning` 里，把 Task 6 加在最开头的两行：

```js
  rollBuffOffer();
  if (meta.buffOffer) return showBuffPick();
```

替换成：

```js
  if (meta.chDone) return showReview();
  rollBuffOffer();
  if (meta.buffOffer) return showBuffPick();
  if (meta.chSeen !== meta.ch) return showChapterIntro();
  if (!meta.opened) { meta.opened = true; morningQ = [OPENING_CARD]; return showCard(); }
```

在 `doManage` 里，把 `if (k === 'new') { clearSave(); meta = newMeta(); morningQ = [OPENING_CARD]; showCard(); }` 替换成：

```js
  if (k === 'new') { clearSave(); meta = newMeta(); startMorning(); }
  else if (k === 'review') {
    Object.assign(meta.prevM, meta.chDone.m);
    meta.chDone = null; meta.ch++; meta.chProg = 0; meta.stat = newStat();
    rollBuffOffer(true); save(); startMorning();
  }
  else if (k === 'chapter') { meta.chSeen = meta.ch; save(); startMorning(); }
```

在同一个函数里，把 Task 6 改过的 `restart` 分支整行替换成：

```js
  else if (k === 'restart') { const keep = {earned: meta.earned || 0, msIdx: meta.msIdx || 0}; clearSave(); meta = newMeta(); Object.assign(meta, keep); startMorning(); }
```

在 `cont` 分支里，Task 8 加的 `meta.stat = meta.stat || newStat();` 后面加：

```js
 meta.prevM = meta.prevM || {}; if (s.ch == null) { meta.ch = CHAPTERS.length + 1; meta.chSeen = meta.ch; meta.opened = true; }
```

这里要判断存档对象 `s` 本身有没有 `ch`，不能判断 `meta.ch`：`meta` 是用 `newMeta()` 垫底合并出来的，`ch` 永远有默认值 1。没有章节字段的旧存档直接算作「三章已打完」，不强迫老玩家从头再来。

- [ ] **Step 7: 按章节开放玩法**

**购买和开关加门槛。** 在 `doManage` 里：

把 `else if (k === 'op') { meta.ops[a] = !meta.ops[a]; showManage(); }` 替换成：

```js
  else if (k === 'op') { if (opOpen(a)) meta.ops[a] = !meta.ops[a]; showManage(); }
```

把 `else if (k === 'ads') { if (meta.cash >= ADS_COST && meta.adsLeft < 6) {` 改成 `else if (k === 'ads') { if (adsOpen() && meta.cash >= ADS_COST && meta.adsLeft < 6) {`。

把 `else if (k === 'up') { const u = UPS[a]; if (!meta.up[a] && meta.cash >= u.cost) {` 改成 `else if (k === 'up') { const u = UPS[a]; if (u && upOpen(a) && !meta.up[a] && meta.cash >= u.cost) {`。

在 Task 7 加的购买确认判断里，把 `if (cost > 0 && meta.cash >= cost && meta.cash - cost < need) return showBuyConfirm(k, a, cost);` 改成：

```js
    const open = k === 'up' ? upOpen(a) : k === 'ads' ? adsOpen() : true;
    if (open && cost > 0 && meta.cash >= cost && meta.cash - cost < need) return showBuyConfirm(k, a, cost);
```

**早上的卡片只出已开放的。** 在 `CARDS` 里给三张没有 `op` 的卡加上最早出现的章节：

- `{k:'complainTake', need:() => meta.take >= 2,` 不改，第 1 章就可以出。
- `{k:'license', need:() => !meta.licensed && meta.drivers.length > 0,` 改成 `{k:'license', minCh:4, need:() => !meta.licensed && meta.drivers.length > 0,`
- `{k:'media', t:'本地电视台想拍专题',` 改成 `{k:'media', minCh:2, t:'本地电视台想拍专题',`

在 `startMorning` 里搜索 `pool = CARDS.filter(c => (c.op ? !meta.ops[c.op] : true) && (!c.need || c.need()));`，替换成：

```js
pool = CARDS.filter(c => (c.op ? opOpen(c.op) && !meta.ops[c.op] : meta.ch >= (c.minCh || 1)) && (!c.need || c.need()));
```

**对手第 4 章进城。** 搜索 `const RIVAL_DAY = 5, RIVAL = '快马代驾';`，替换成：

```js
const RIVAL_CH = 4, RIVAL = '快马代驾';
```

在 `startMorning` 里：

把 `if (!meta.rival && day >= RIVAL_DAY && !meta.rivalGone) morningQ.push(RIVAL_IN);` 改成 `if (!meta.rival && meta.ch >= RIVAL_CH && !meta.rivalGone) morningQ.push(RIVAL_IN);`

把 `else if (meta.rival && meta.rival.share < .06 && day > RIVAL_DAY + 3) morningQ.push(RIVAL_OUT);` 改成 `else if (meta.rival && meta.rival.share < .06 && day > meta.rival.day0 + 3) morningQ.push(RIVAL_OUT);`

在 `applyCard` 里把 `else if (c.k === 'rivalIn') { meta.rival = {share: .18, tmp: []};` 改成 `else if (c.k === 'rivalIn') { meta.rival = {share: .18, tmp: [], day0: meta.day};`

在 `showIntro` 里搜索 `<li data-n="7">第 ${RIVAL_DAY} 晚起，竞争对手`，把 `第 ${RIVAL_DAY} 晚起，竞争对手` 改成 `生意做大以后，竞争对手`。

- [ ] **Step 8: 经营页显示章节目标和「未开放」**

在 `showManage` 里：

在函数开头 `mode = 'manage'; const m = meta;` 这一行下面加：

```js
  const chap = chOf();
  const chBox = chap ? `<div class="fc hol"><b>第 ${chap.n} 章 · ${chap.t}</b><span>目标：${chap.goal}。${chap.need > 1 ? `已连续 ${m.chProg}/${chap.need} 晚。` : ''}</span></div>` : '';
  const lockTxt = (n) => n > CHAPTERS.length ? '打完前三章开放' : `第 ${n} 章开放`;
```

搜索 `const on = !!m.ops[k], lock = !on && o.minRate && m.rating < o.minRate;`，把这一行和它下面的 `return \`<button class="up op...` 一行替换成：

```js
    const on = !!m.ops[k], shut = !opOpen(k), lock = !on && o.minRate && m.rating < o.minRate;
    return `<button class="up op${on ? ' own' : shut ? ' cant' : ''}" data-m="op:${k}" ${lock || shut ? 'disabled' : ''}><b>${o.n}</b><span>${o.d}</span><em>${shut ? lockTxt(chUnlock('ops', k)) : on ? '已开启 · 点击关闭' : lock ? `要口碑 ★${o.minRate}` : o.fixed ? `¥${o.fixed}/晚` : o.cost}</em></button>`;
```

搜索 `const own = m.up[k], can = !own && m.cash >= u.cost;`，把这一行和它下面的 `return \`<button class="up${own ? ' own'...` 一行替换成：

```js
    const own = m.up[k], shut = !upOpen(k), can = !own && !shut && m.cash >= u.cost;
    return `<button class="up${own ? ' own' : can ? '' : ' cant'}" data-m="up:${k}" ${own || !can ? 'disabled' : ''}><b>${u.n}</b><span>${u.d}</span><em>${own ? '已拥有' : shut ? lockTxt(chUnlock('ups', k)) : fmt(u.cost)}</em></button>`;
```

搜索 Task 6 加的 `<div class="fc"><b>收益 ×${incomeMult().toFixed(2)}</b>`，在这一行**上面**加一行：

```js
  ${chBox}
```

搜索 `<button class="btn" data-m="ads" ${m.cash < ADS_COST || m.adsLeft >= 6 ? 'disabled' : ''}>投 ${fmt(ADS_COST)}</button>`，替换成：

```js
<button class="btn" data-m="ads" ${!adsOpen() || m.cash < ADS_COST || m.adsLeft >= 6 ? 'disabled' : ''}>${adsOpen() ? `投 ${fmt(ADS_COST)}` : '第 2 章开放'}</button>
```

- [ ] **Step 9: HUD 显示章节，暴露接口**

在 `updateHud` 里，把 Task 3 改过的 `hGoal.textContent = ...` 整行替换成：

```js
  hGoal.textContent = `${chOf() ? `第${meta.ch}章` : '自由经营'} · 累计 ${fmt(meta.earned || 0)}`;
```

在同一个函数的 `const key = [...]` 数组末尾再加 `, meta.ch`。

在 `window.__sim` 的函数列表里，`chapterMetrics,` 后面加 `advanceChapter, CHAPTERS,`。

- [ ] **Step 10: 确认没有残留**

Run: `grep -n "RIVAL_DAY" index.html`
Expected: 没有任何输出。

- [ ] **Step 11: 运行测试**

Run: `npm test`
Expected: 全部 PASS。如果 `tests/automation.test.mjs` 里「第 2 天早上免费送智能派单」失败在 `assert.equal(sim.mode, 'card')`，是因为现在早上会先弹章节开场。把那个测试改成：

```js
test('第 2 天早上免费送智能派单', () => {
  const {sim} = loadGame(5);
  assert.equal(sim.meta.up.auto, false);
  sim.meta.day = 2; sim.meta.chSeen = 1; sim.meta.opened = true;
  sim.startMorning();
  assert.equal(sim.meta.up.auto, true);
  assert.equal(sim.mode, 'card');
});
```

同理，`tests/economy.test.mjs` 里「到了里程碑，第二天早上先弹 BUFF 选择」不受影响（BUFF 的检查排在章节开场之前）。

- [ ] **Step 12: 浏览器里走一遍**

打开 `index.html`，清掉旧存档（开发者工具里执行 `localStorage.clear()` 后刷新）。检查：

1. 点「开一家新公司」先看到「第 1 章 · 零容忍令」。
2. 经营页里运营手段和装备都是灰的，写着第几章开放。
3. 第 2 天早上小周来上班。

- [ ] **Step 13: Commit**

```bash
git add index.html tests/chapters.test.mjs tests/automation.test.mjs
git commit -m "Add campaign chapters 1-3 with gated mechanics and review cards"
```

---

### Task 10: 爽感表现（飘字、现金滚动、结算逐行跳出）

这一任务全是画面效果，逻辑测试只覆盖「数据有没有产生」，观感靠浏览器里看。

**Files:**
- Modify: `index.html`（`startNight`、`finish`、`render`、`updateHud`、`showSummary`、`<style>`）
- Modify: `tests/automation.test.mjs`

- [ ] **Step 1: 写失败的测试**

在 `tests/automation.test.mjs` 末尾追加：

```js
test('完成一单会在地图上留下一个 +¥ 飘字', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true;
  sim.startNight();
  sim.step(240);
  assert.ok(sim.night.stats.done > 0);
  assert.ok(sim.night.floats.length > 0);
  assert.match(sim.night.floats[0].s, /^\+¥\d+$/);
});

test('一键跑完时不攒飘字', () => {
  const {sim} = loadGame(5);
  sim.meta.up.auto = true;
  sim.startNight();
  const n = sim.night;
  sim.skipNight();
  assert.equal(n.floats.length, 0);
});
```

- [ ] **Step 2: 运行，确认失败**

Run: `npm test`
Expected: 新加的 2 个 FAIL（`floats` 是 `undefined`）。

- [ ] **Step 3: 产生飘字**

在 `startNight` 里搜索 `night.N = demandN();`，在这一行上面加：

```js
  night.floats = [];
```

在 `finish` 里搜索 `beep(1320, .05, 0, .05); beep(1760, .08, .06, .05);`，在这一行上面加：

```js
  if (!night.skip && co >= 1) { const p = posOf(d); night.floats.push({x: clamp(p.x - 8, 2, W - 30), y: clamp(p.y - 10, 8, H - 8), s: '+¥' + Math.round(co), t0: performance.now()}); }
```

飘的数字是公司这一单的收入 `co`，不是车费，和 HUD 上现金涨的数对得上。免佣期加上商户返点时 `co` 可能不到 1 元，这种单不飘字。

- [ ] **Step 4: 画飘字**

在 `render` 里搜索 `// rain`（它下面一行是 `drawFx(now);`），在 `// rain` 这一行**上面**加：

```js
  // floating income numbers: rise for 1.2 s, then disappear
  n.floats = n.floats.filter(f => now - f.t0 < 1200);
  for (const f of n.floats) {
    const age = now - f.t0, y = Math.round(f.y - age / 45), w = textW(f.s);
    rect(ctx, f.x - 2, y - 2, w + 4, 9, '#0a0b14');
    text(ctx, f.s, f.x, y, age > 900 ? '#3f8f58' : '#7dff9a');
  }
```

原型的 3×5 像素字体已经有 `+`、`¥` 和数字，不用加字形。

- [ ] **Step 5: HUD 现金滚动**

在 `HUD` 段搜索 `let hudCache = '';`，在这一行下面加：

```js
let shownCash = null;   // the cash figure on screen eases toward meta.cash instead of jumping
```

在 `updateHud` 里，在函数的第一行（`const t = night ? night.t : NIGHT_START,` 那一行）上面加：

```js
  if (shownCash == null || Math.abs(meta.cash - shownCash) < 1 || mode !== 'night') shownCash = meta.cash;
  else shownCash += (meta.cash - shownCash) * .18;
```

把 `const key = [day, Math.floor(t), Math.round(meta.cash),` 里的 `Math.round(meta.cash)` 改成 `Math.round(shownCash)`。

把 `hCash.textContent = fmt(meta.cash);` 改成 `hCash.textContent = fmt(shownCash);`。同一行后半句 `hCash.classList.toggle('neg', meta.cash < 0);` 不改。

- [ ] **Step 6: 结算逐行跳出**

在 `<style>` 里搜索 `.ledger .tot{border-top:2px dashed var(--line);padding-top:5px;margin-top:2px;color:var(--amber-l)}`，在这一行下面加：

```css
.ledger.reveal span{opacity:0;animation:rise .28s ease-out forwards}
.ledger.reveal .tot{animation:rise .28s ease-out forwards,pop .5s ease-out .28s}
.ledger .tot:nth-child(even){font-size:20px}
@keyframes rise{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:none}}
@keyframes pop{0%{transform:scale(1)}40%{transform:scale(1.25)}100%{transform:scale(1)}}
@media (prefers-reduced-motion:reduce){.ledger.reveal span{animation:none;opacity:1}}
```

在 `showSummary` 里：

把 `<div class="ledger">` 改成 `<div class="ledger reveal">`。

搜索函数末尾的 `updateHud();`（在 `openModal(...)` 调用之后），在这一行**上面**加：

```js
  // reveal the ledger one row at a time, with a rising tone per row and a flourish on the total
  const cells = sheet.querySelectorAll('.ledger span');
  for (let i = 0; i < cells.length; i++) {
    const row = Math.floor(i / 2), delay = .25 + row * .16;
    cells[i].style.animationDelay = cells[i].classList.contains('tot') ? `${delay}s, ${delay + .28}s` : `${delay}s`;
    if (i % 2 === 0) beep(620 + row * 45, .04, delay, .035);
  }
  if (net > 0) { const end = .25 + Math.floor(cells.length / 2) * .16; beep(1320, .08, end, .05); beep(1760, .16, end + .09, .05); }
```

`sheet` 是 `modals` 段开头已有的变量。

- [ ] **Step 7: 运行测试**

Run: `npm test`
Expected: 全部 PASS。

- [ ] **Step 8: 浏览器里看效果**

打开 `index.html`，玩一晚。检查三件事：

1. 司机送完一单，地图上冒出绿色的 `+¥xx` 往上飘约 1 秒。
2. 顶栏的现金数字是滚动上涨的，不是直接跳。
3. 收工结算的账目一行一行出现，「今晚净赚」最后出现并放大一下，净赚为正时有上扬的音效。

- [ ] **Step 9: Commit**

```bash
git add index.html tests/automation.test.mjs
git commit -m "Add floating income numbers, rolling cash and a staged ledger reveal"
```

---

### Task 11: 平衡脚本，按规格 2.8 调数值

前面改了开局能买什么、什么时候能买，原来的数值是按「15 晚 ¥8000」调的，现在需要重新验证。这个任务先写一个机器人玩家批量跑，再照着结果调。

**Files:**
- Create: `tests/balance.mjs`
- Modify: `index.html`（只改数值常量）
- Modify: `docs/superpowers/specs/2026-11-19-daijia-sim-online-design.md`（如果数值有变，同步规格里的初始值）

- [ ] **Step 1: 写平衡脚本**

创建 `tests/balance.mjs`：

```js
// Balance check: a bot plays many seeds and the result is compared with the targets in spec section 2.8.
// Usage: node tests/balance.mjs [seeds=200] [nights=20]
import {loadGame} from './harness.mjs';

const SEEDS = +(process.argv[2] || 200), NIGHTS = +(process.argv[3] || 20);

// Night 1 has no auto dispatch: stand in for a player who assigns every waiting order to the nearest free driver once a minute.
function manualNight(sim) {
  let guard = 5000;
  while (sim.mode === 'night' && guard-- > 0) {
    const n = sim.night;
    if (n.dec) sim.applyDecision(1, true);
    for (const o of n.orders) if (o.state === 'wait') {
      let best = null, be = 1e9;
      for (const d of n.drivers) if (sim.avail(d) && (o.type !== 'vip' || d.m.stars >= 4.7)) { const e = sim.etaOf(o, d); if (e < be) { be = e; best = d; } }
      if (best && be <= 18) sim.assign(o, best);
    }
    sim.step(1);
  }
}

// A cautious owner: accepts every proposal, hires while cash allows, buys unlocked systems cheapest first, always keeps a cushion.
function morning(sim) {
  let guard = 50;
  sim.doManage('manage');
  while (sim.mode !== 'manage' && guard-- > 0) {
    if (sim.mode === 'review') sim.doManage('review');
    else if (sim.mode === 'buff') sim.doManage('buff', '0');
    else if (sim.mode === 'chapter') sim.doManage('chapter');
    else if (sim.mode === 'card') sim.applyCard(0);
    else if (sim.mode === 'confirm') sim.doManage('buyno');
    else break;
  }
  const m = () => sim.meta, CUSHION = 800;
  const hireCost = () => (m().take === 0 ? 200 : 600);
  while (m().drivers.length < 8 && m().cash - hireCost() > CUSHION) { sim.doManage('hire'); if (sim.mode === 'confirm') { sim.doManage('buyno'); break; } }
  const ups = Object.entries(sim.UPS).sort((a, b) => a[1].cost - b[1].cost);
  for (const [k, u] of ups) if (!m().up[k] && m().cash - u.cost > CUSHION) { sim.doManage('up', k); if (sim.mode === 'confirm') sim.doManage('buyno'); }
}

function play(seed) {
  const {sim} = loadGame(seed);
  const out = {nets: [], rescueNight: null, bankrupt: false, firstBuff: null, manager: null, center: null, chapter: {}};
  sim.doManage('new');
  sim.doManage('chapter');
  sim.applyCard(0);                         // opening: commission-free start
  for (let night = 1; night <= NIGHTS; night++) {
    if (night > 1) morning(sim);
    const m = sim.meta;
    if (out.firstBuff == null && m.msIdx >= 1) out.firstBuff = night;      // milestone buffs only, not chapter rewards
    if (out.manager == null && m.up.manager) out.manager = night;
    if (out.center == null && m.up.center) out.center = night;
    if (!out.chapter[m.ch]) out.chapter[m.ch] = night;
    const cash0 = m.cash;
    sim.doManage('go');
    if (sim.meta.up.auto) sim.skipNight(); else manualNight(sim);
    out.nets.push(sim.lastEnd === 'rescue' ? -1 : sim.meta.cash - cash0);
    if (sim.lastEnd && out.rescueNight == null) out.rescueNight = night;
    if (sim.lastEnd === 'bankrupt') { out.bankrupt = true; break; }
  }
  return out;
}

const runs = [];
for (let s = 1; s <= SEEDS; s++) runs.push(play(s));

const pct = (a, p) => { const v = a.filter(x => x != null).sort((x, y) => x - y); return v.length ? v[Math.min(v.length - 1, Math.floor(v.length * p))] : null; };
const share = (f) => runs.filter(f).length / runs.length;
const posNights = runs.map(r => r.nets.slice(1, 10).filter(n => n > 0).length / Math.max(1, r.nets.slice(1, 10).length));
const avgPos = posNights.reduce((a, b) => a + b, 0) / posNights.length;
const med = (k) => pct(runs.map(r => r[k]), .5);
const chMed = (c) => pct(runs.map(r => r.chapter[c] || null), .5);

const checks = [
  ['第 2–10 晚净赚为正的比例 ≥ 90%', avgPos >= .9, (avgPos * 100).toFixed(1) + '%'],
  ['第一个 BUFF 出现在第 4–6 晚（中位数）', med('firstBuff') >= 4 && med('firstBuff') <= 6, String(med('firstBuff'))],
  ['第 5 晚左右买得起司管（中位数 4–7）', med('manager') >= 4 && med('manager') <= 7, String(med('manager'))],
  ['第 10 晚左右买得起调度中心（中位数 8–13）', med('center') >= 8 && med('center') <= 13, String(med('center'))],
  ['前 15 晚不触发破产救济的比例 ≥ 95%', share(r => r.rescueNight == null || r.rescueNight > 15) >= .95, (share(r => r.rescueNight == null || r.rescueNight > 15) * 100).toFixed(1) + '%'],
  ['第 1 章在第 2–5 晚打完（中位数）', chMed(2) >= 3 && chMed(2) <= 6, String(chMed(2))],
  ['第 2 章用 4–12 晚（中位数）', chMed(3) - chMed(2) >= 4 && chMed(3) - chMed(2) <= 12, String(chMed(3) - chMed(2))],
  ['第 3 章用 4–12 晚（中位数）', chMed(4) - chMed(3) >= 4 && chMed(4) - chMed(3) <= 12, String(chMed(4) - chMed(3))]
];
console.log(`种子 ${SEEDS} 个，每个 ${NIGHTS} 晚`);
for (const [name, ok, val] of checks) console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  →  ${val}`);
const byNight = Array.from({length: NIGHTS}, (_, i) => Math.round(pct(runs.map(r => r.nets[i]), .5) ?? 0));
console.log('每晚净赚中位数：', byNight.join(' '));
process.exit(checks.every(c => c[1]) ? 0 : 1);
```

脚本用到 `applyDecision`，它还没挂在调试接口上。在 `index.html` 的 `window.__sim` 函数列表里，`advanceChapter, CHAPTERS,` 后面加 `applyDecision,`。

第 2、3 章的时长检查需要跑到 30 晚以上才有数据，所以调数值时用 `node tests/balance.mjs 200 40`。

- [ ] **Step 2: 跑一遍，记录现状**

Run: `node tests/balance.mjs 200 40`
Expected: 打印 8 行 PASS/FAIL 和每晚净赚中位数。第一次跑很可能有若干 FAIL，这是正常的，下一步就是调。把输出原样贴进提交说明里留底。

- [ ] **Step 3: 按下表调数值，直到 8 项全部 PASS**

每次只改一个数，改完重跑 `node tests/balance.mjs 200 40`。按表里从上到下的顺序处理失败项，因为前面的会影响后面的。

| 失败的检查 | 先调哪个数（在 `index.html` 里搜索） | 往哪个方向 |
|---|---|---|
| 净赚为正的比例太低 | `newMeta` 里的 `cash: 3000`；`const INS_PER_DRIVER = 10` | 开局现金调高（每次 +500）；保险不动 |
| 触发救济太多 | `FREE_DAYS = 6`（免佣期）；`TAKES` 里 10% 档 | 免佣期缩短到 4，公司更早有抽成收入 |
| 第一个 BUFF 太晚 | `const MILESTONES = [5000, ...` 的第一个数 | 调低（每次 -500，不低于 2500） |
| 第一个 BUFF 太早 | 同上 | 调高 |
| 司管买得太晚 | `UPS.manager.cost` | 调低（每次 -500，不低于 1500） |
| 调度中心买得太晚 | `UPS.center.cost` | 调低（每次 -500，不低于 4000） |
| 第 1 章太久 | `CHAPTERS[0].check` 里的 `L.done >= 30` | 把 30 调低（每次 -3，不低于 20） |
| 第 2 章太久 | `CHAPTERS[1].check` 里的 `meta.users >= 800` | 把 800 调低（每次 -50，不低于 600） |
| 第 2 章太快 | 同上 | 调高 |
| 第 3 章太久或打不完 | `CHAPTERS[2].check` 里的 `L.pickup < 8` | 把 8 调高（每次 +1，不高于 12） |
| 第 3 章太快 | 同上，或 `need:3` | 把 8 调低，或把 `need` 改成 4 |

如果某一项调到了表里写的上下限仍然 FAIL，停下来，把当前输出和已经试过的数值报告给负责人，不要越过上下限继续调。那说明问题不在数值，在机制。

调章节目标的数字时，章节的 `goal` 文案里也有同一个数字，要一起改。

- [ ] **Step 4: 确认单元测试仍然通过**

Run: `npm test`
Expected: 全部 PASS。如果因为改了数值导致某个测试里写死的数字不对（比如 `UPS.manager.cost` 是 3000、第 1 章目标是 30 单），把测试里的数字改成新值。

- [ ] **Step 5: 把最终数值同步回规格**

打开 `docs/superpowers/specs/2026-11-19-daijia-sim-online-design.md`。凡是这一步改过的数值，在规格里对应的位置改成最终值：2.2 的系统价格表、2.4 的里程碑门槛、2.9 七章表格里前 3 章的目标。没改过的不动。

- [ ] **Step 6: Commit**

```bash
git add tests/balance.mjs index.html tests/ docs/superpowers/specs/2026-11-19-daijia-sim-online-design.md
git commit -m "Add balance bot and tune numbers to the phase 0 targets"
```

提交说明正文里贴上调整前和调整后的 `balance.mjs` 输出。

---

### Task 12: 整体走查，交给试玩

**Files:**
- Modify: `index.html`（只修走查中发现的问题）

- [ ] **Step 1: 全量测试和平衡检查**

Run: `npm test && npm run balance`
Expected: 单元测试全部 PASS；平衡检查 8 项全部 PASS，进程退出码 0。

- [ ] **Step 2: 手机尺寸下完整玩一遍**

用浏览器打开 `index.html`，开发者工具切到手机尺寸（390×844）。执行 `localStorage.clear()` 后刷新，从新开公司玩到第 3 章结束。逐条核对，有问题就修，修完重跑 Step 1：

| 检查点 | 应该看到 |
|---|---|
| 新开公司 | 第 1 章开场 → 开业抽成卡 → 经营页 |
| 第 1 晚 | 没有「跑完今晚」按钮，要手动派单 |
| 第 2 天早上 | 小周来上班的卡片 |
| 第 2 晚 | 普通单自动派出；有「跑完今晚」按钮，点了立刻结算 |
| 经营页 | 顶部有章节目标和收益倍率；没开放的手段是灰的，写着第几章开放 |
| 买东西 | 钱刚够时弹「买完只剩……」确认 |
| 完成第 1 章目标后的早上 | 复盘卡（丢单率、接驾时间）→ BUFF 三选一 → 第 2 章开场 |
| 第 2 章 | 可以开新人券、地推、签商户、投广告 |
| 第 3 章 | 可以买司管、调度中心等；买了司管后司机累了自己去歇 |
| 打完第 3 章 | 「自由经营」说明；之后的早上对手进城 |
| 累计净赚过里程碑 | BUFF 三选一；选完经营页出现对应的小标签 |
| 故意把钱花光再亏一晚 | 结算页说明有人借钱周转，账上回到 ¥1,000，游戏继续 |
| 全程文案 | 没有任何现实中的节日、公司、赛事名 |
| 关掉页面再打开 | 「继续第 N 晚」能接着玩，章节和 BUFF 都在 |

- [ ] **Step 3: 把原型交给试玩的人**

按规格第 8 节「阶段 0」的验收标准，把 `index.html` 发给最初给反馈的朋友和另外 2–3 个人。请他们玩完后回答三个问题，把原话记下来：

1. 你玩了多少晚？中途有没有不想玩了的时候，是在哪？
2. 还觉得「没有爽感」或者「太累」吗？
3. 看完第 2 章的复盘卡，「获客成本」是什么意思？（让他用自己的话说）

通过标准：主动玩过 20 晚以上；不再提没有爽感或太累；能说出获客成本的意思。没通过就根据他们卡住的地方继续改原型，不进入阶段 1。

- [ ] **Step 4: Commit**

```bash
git add index.html
git commit -m "Fix issues found in the phase 0 walkthrough"
```

如果走查没有发现需要改的问题，这一步跳过。

---

## 本计划没有覆盖的规格内容

以下内容属于后续阶段，各自另写计划：

| 规格章节 | 内容 | 阶段 |
|---|---|---|
| 2.3 | 夜晚储备、批量结算 | 1b（依赖服务器时间） |
| 2.6 | 公司名 | 1b |
| 2.9 | 第 4–7 章 | 1a |
| 2.4 | BUFF「地头蛇」 | 2（依赖地盘） |
| 3 | 片区、地盘、挑战、赛季、排行榜 | 2 |
| 4、5、10 | Rust `sim`、WASM、服务器、安全、运维 | 1a、1b |
| 6、7 | 接单时不能玩、和司机端打通 | 1b、3 |

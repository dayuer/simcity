# 夜鹰代驾 声音设计规格（音效 · 音乐 · 语音）

日期：2026-11-20
状态：第 1 版，待评审

## 1. 背景和目标

游戏目前完全没有声音（客户端没有任何 Audio / AudioContext 调用，也没有音频资源）。这次给游戏做一套完整的声音，包括音效、背景音乐和角色语音。

目标：

- 声音和像素画面同一个风格：8-bit / chiptune。
- 手机 H5 几乎不增加包体，离线也能用。
- 声音跟着局面变：夜里单量越大，音乐越密，天气有对应的环境声。
- 自动派单一晚几十单，声音不能吵。高频事件要节流，重的声音只留给关键时刻。

不做的事：

- 不用第三方音乐或音效素材包，不用 AI 生成的音乐文件。全部程序合成，不需要处理素材许可。
- 不做全台词真人语音，也不在玩家设备上实时调用 TTS。
- 不念动态内容（金额、商圈名、司机名）。

## 2. 技术路线

所有音效、音乐和拟声都用 Web Audio API 现场合成，只有约 15 句关键句真人语音是预先生成的 mp3 文件。

万一程序作曲的效果达不到要求，退路是只把音乐换成预录的循环片段（混合方案），音效、语音和对外接口都不用改。

## 3. 架构

新模块放在 `client/src/audio/`：

| 文件 | 职责 |
|---|---|
| `index.ts` | 对外接口：`audio.unlock()`、`audio.play(sfxId, opts?)`、`audio.voice(speaker, text, lineId?)`、`audio.music(trackId)`、`audio.setIntensity(0..1)`、`audio.settings` |
| `bus.ts` | AudioContext 和总线：master → music / sfx / voice 三条 GainNode；语音播放时压低音乐（ducking） |
| `synth.ts` | 基础音色：方波、三角波、噪声、包络、滑音；各个音效的配方 |
| `sfx.ts` | 音效表（id → 配方 + 节流规则），以及合并、节流逻辑 |
| `sequencer.ts` | 音序器：按拍子调度音符，支持分层、可无缝循环、交叉淡化 |
| `tracks.ts` | 三首曲子的乐谱数据（白天、夜里分层、结算）和章节开场短乐句 |
| `babble.ts` | 角色拟声：每个角色一组音色参数，按文字生成音节序列 |
| `lines.ts` | 加载 `voice-lines.json`，按场合挑一个版本，播放 mp3 |
| `nightEvents.ts` | 纯函数 `diffSnapshots(prev, cur) → AudioEvent[]`，把夜里两帧快照的差别翻译成声音事件 |
| `settings.ts` | 音量和静音设置，读写 `localStorage`（包 try/catch，读不到就用默认值） |

游戏代码只调用 `index.ts`。夜里的声音由 `main.ts` 的 `onSnapshot` 调用 `diffSnapshots`，再把事件交给 `audio`；白天的声音挂在已有的按钮、对话框和结算流程上。

音频资源：

- `client/public/audio/voice/<lineId>.mp3`：单声道，48kbps。
- `client/public/audio/voice-lines.json`：台词表，结构见 §6.3。

## 4. 音效清单

### 4.1 夜里（来自快照对比）

| AudioEvent | 触发条件 | 声音 | 节流 |
|---|---|---|---|
| `orderNew` | 订单首次出现 | 轻"啵"；VIP 单高八度，长途单加一个滑音 | 同一秒内合并成一声 |
| `orderDone` | 订单变成完成，现金增加 | 硬币"叮"，金额越大音越亮 | 0.3 秒内合并成一声，像连击 |
| `orderLost` | `lost` 计数增加 | 低沉的短促"嘟" | 不合并，音量小 |
| `decision` | `dec` 从无到有 | 两声提示铃 | 每个拍板一次 |
| `decisionTick` | `dec.leftMin` 不到初始值的 1/3 | 每游戏分钟一声"滴答" | 只在拍板期间 |
| `alarm` | `dec.k` 是 `accident` 或 `hurt` | 刺耳的急促警报 | 每次都响 |
| `warn` | `dec.k` 是 `breakdown`、`rude` 或 `lateCare` | 普通警示音 | 每次都响 |
| `weather` | `wx` 变化 | 环境底噪：雨、暴雨（加远处的雷声）、雪各一层 | 淡入淡出 2 秒 |
| `callZone` | 玩家点商圈调人 | 无线电"咔"一声，加一段很短的对讲杂音 | 由玩家操作触发 |
| `dueEnd` | `dueEnd` 由 false 变成 true | 下班铃 | 每晚一次 |

一键跑完是同步推进几千个 tick，跑的过程中不发任何快照声音，只在收工时播一次 `dueEnd`。

节流的实现是"窗口内只响第一声"，不做累加。

### 4.2 白天和界面

| id | 场合 | 声音 |
|---|---|---|
| `uiTap` | 按钮、切换面板、开关运营活动 | 很轻的像素"嗒" |
| `purchase` | 招人、买装备、培训成功 | 收银机"咔嚓" |
| `deny` | 钱不够、命令被拒（`CmdError`） | "嘟嘟" |
| `stolen` | 地盘被抢的对话框弹出 | 低音"咚" |
| `cashWarn` | 现金流预警的对话框弹出 | 比 `stolen` 更沉的低音 |

### 4.3 结算

| id | 场合 | 声音 |
|---|---|---|
| `settleLine` | 每行收入跳出 | "嗒" |
| `settleRoll` | 钱数滚动 | 连续计数声，越滚越快 |
| `settleLand` | 最终数字落定 | "锵" |
| `fanfare` | 达到里程碑、出现三选一 BUFF | 短小的升调乐句 |
| `record` | 破纪录 | 比 `fanfare` 更长的一段 |

## 5. 音乐

三首曲子，音色都是两条方波（旋律和和声）、一条三角波（低音）、一条噪声（鼓），各自可无缝循环 16–32 小节。

- **白天 `day`**：轻快明亮，约 110 BPM。
- **夜里 `night`**：霓虹、城市夜色，约 96 BPM，分三层：
  - L1 贝斯和铺底，一直在。
  - L2 鼓点，热度 ≥ 0.35 时加入。
  - L3 主旋律，热度 ≥ 0.7 时加入。
  - 热度 = clamp(在途订单数 / max(司机数, 1) × 0.7 + (1 − 空闲司机比例) × 0.3, 0, 1)，每秒更新一次。各层按热度在 1.5 秒内淡入淡出。
  - 一键跑完时只保留 L1 和 L2，不跟着加速。
- **结算 `settle`**：短小温和，钱数滚完后接一个收尾音。
- **章节开场**：4 小节的短乐句，播放期间压低当前曲子。

过渡：白天和夜里之间交叉淡化 1.5 秒；语音播放时音乐压低 6dB，播完后在 0.4 秒内恢复。

## 6. 语音

### 6.1 角色

| speaker | 用在哪里 | 拟声音色 |
|---|---|---|
| `xiaozhou` | 调度员小周，对话框默认说话人 | 音偏高、语速快、语气轻快 |
| `xiaozhou_urgent` | "要你拍板"，以及 `urgent` 对话框 | 同上，再快一些，音调略往上走 |
| `driver_a/b/c` | 拍板事件里的主角司机（`dec.dr`） | 3 套音色，按司机 id 取模固定分配 |
| `customer` | `rude` 事件 | 偏低，带点拖腔 |

### 6.2 拟声

- 对话框目前一次性显示全部文字，没有打字机效果。拟声在对话框弹出时播一段，和文字显示不做逐字同步。
- 音节数 = min(ceil(文字长度 / 3), 14)，每个音节 60–90ms，总时长最多约 1.2 秒。
- 句末是"？"时最后两个音节上扬，是"！"时整体音量提高 3dB。
- 同一个对话框只播一次；被某句真人语音取代时不播。

### 6.3 关键句真人语音

台词表 `voice-lines.json`：

```json
{
  "lines": [
    {
      "id": "night_start",
      "speaker": "xiaozhou",
      "mood": "cheerful",
      "variants": [
        { "file": "night_start_1.mp3", "text": "老板，今晚交给我了！" },
        { "file": "night_start_2.mp3", "text": "开工！今晚看我的。" }
      ],
      "tts": { "rate": 1.05 },
      "placeholder": true
    }
  ]
}
```

台词场合（每个场合 1–2 个版本，共约 15–20 个文件）：

| id | 场合 |
|---|---|
| `night_start` | 开始今晚 |
| `night_end` | 收工 |
| `night_hot` | 当晚热度第一次 ≥ 0.85 |
| `stolen` | 地盘被抢 |
| `retaken` | 抢回地盘 |
| `cash_warn` | 现金流预警 |
| `record` | 破纪录 |
| `milestone` | 达到里程碑 |
| `buff_pick` | 选定 BUFF |
| `hurt_zhou` / `hurt_driver` | 司机受伤、车祸（小周一句，司机一句） |
| `chapter_<n>` | 各章开场 |

文案只用固定短句，不含数字、商圈名和人名。

### 6.4 生成脚本

`tools/gen-voice.mjs`：读取台词表，为每个版本生成 mp3。后端可以换：

- `--backend say`（默认，占位）：用 macOS `say -v Tingting`（司机用 `Eddy`/`Reed`/`Rocko`）生成 AIFF，再用 ffmpeg 转成单声道 48kbps mp3，并把该条的 `placeholder` 写成 `true`。
- 以后接商用 TTS 时，加一个后端（例如 `--backend volc`），key 从环境变量读，生成后把 `placeholder` 写成 `false`。

Apple 系统语音的许可不适合用在上线的产品里，所以占位文件上线前必须换掉。`scripts/check.sh` 加一项检查：台词表里还有 `placeholder: true` 时打印警告（不让检查失败，开发期仍能通过）。

## 7. 设置和平台

- 夜里的顶栏和白天的 HUD 各加一个喇叭按钮：点一下切换总静音；点旁边的箭头弹出音乐、音效、语音三个音量滑块。
- 默认值：总音量开，音乐 0.5，音效 0.8，语音 0.9。
- `localStorage` 的 key 用 `yeying.audio.v1`。不可用时照常运行，只是不保存设置。
- 解锁：iOS 和移动端浏览器要在玩家第一次点击时才能出声，所以 `audio.unlock()` 挂在页面第一次 `pointerdown` 上（覆盖登录、开始按钮）。解锁之前的 `play` 调用直接丢弃，不排队。
- `visibilitychange` 切到 hidden 时调用 `ctx.suspend()`，回来后调用 `resume()`。
- 浏览器不支持 Web Audio 时，`audio` 降级成什么都不做的空实现，游戏照常运行。

## 8. 分期

| 期 | 内容 | 完成标准 |
|---|---|---|
| P1 | 底座和音效：`bus`、`synth`、`sfx`、`settings`、`nightEvents`，§4 的音效全部接上，加喇叭按钮，加试听页 | 夜里、白天、结算都有音效；静音和音量设置生效并能保存 |
| P2 | 音乐：`sequencer`、`tracks`，夜里分层动态，交叉淡化，语音时压低音乐 | 三首曲子能循环；夜里热度变化时各层按规则进出 |
| P3 | 语音：`babble`、`lines`、台词表、`gen-voice.mjs`，生成占位语音，接进对话框 | 对话框有拟声；§6.3 的场合会播语音；check.sh 警告还有占位语音 |
| P4（以后） | 接入商用 TTS 后端，重新生成正式语音 | 台词表里没有 `placeholder: true` |

## 9. 测试

- **vitest 单元测试**：
  - `diffSnapshots` 对每类事件都能正确识别；节流和合并逻辑正确；加速时只剩 `decision`、`alarm` 和 `dueEnd`。
  - 热度公式的边界：0 个司机、全部空闲、全部在忙。
  - `settings`：能读写；`localStorage` 抛异常时回落到默认值。
  - `babble`：音节数按 §6.2 计算，上限是 14。
  - 台词表：每个版本的 `file` 都存在于 `client/public/audio/voice/`。
  - 用假的 AudioContext 测 `bus`、`sfx` 会创建和连接正确的节点；没有解锁时不发声；不支持 Web Audio 时降级成空实现、不抛错。
- **试听页** `client/audio-lab.html`（只在开发时用，不进生产构建）：每个音效、每首曲子（可以手动拖热度）、每个角色的拟声、每句语音都能单独点开听，用来靠人耳调整。
- 每个阶段做完都跑 `scripts/check.sh`，全部通过才算完成。

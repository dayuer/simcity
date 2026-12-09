// 夜晚主循环：按真实时间 × 速度折算成游戏分钟，每次 0.25 分钟一个 tick。
// 拍板出现时自动暂停，选完恢复。到 28:00 停下来等收工。

import type { Input, Snapshot } from "../api/gen";
import { DEC_TEXT } from "./decisions";
import type { NightDriver } from "./driver";
import { getPlatform } from "../../../../../platform/web/src/platform";

/** 1 游戏分钟对应的真实毫秒数（1X，在原 1000ms 基础上加快 50%）。车 4 格/分钟 → 1X 下约 6 格/秒。 */
export const MIN_MS = 1000 / 1.5;

/** 同商圈槽点名调人的冷却（游戏分钟；与 sim CALL_CD 一致）。 */
export const CALL_CD_MIN = 15;

export interface NightUi {
  onSnapshot(snap: Snapshot): void;
  onEnd(): void;
  /** 每个动画帧调用一次（不管这帧有没有推进 tick），用来画地图。 */
  onFrame?(now: number): void;
  /** 每记一次检查点哈希时回调（用于实时落盘）。 */
  onCheckpoint?(checkpoints: string[]): void;
}

export class NightController {
  speed = 0;
  private acc = 0;
  private last = 0;
  private prevSpeed = 1;
  private ended = false;
  /** 本晚收到的操作日志（联网版提交给服务器重放）。 */
  inputs: Input[] = [];
  /** 按 checkpointTicks 采样的状态哈希序列。 */
  checkpoints: string[] = [];
  private checkpointTicks = 0;
  /** 当前 tick 序号（0 起）。 */
  tickNow = 0;
  /** 一键跑完中（拍板走默认，不再等输入）。 */
  skipping = false;
  /** 各商圈槽点名调人的冷却截止（游戏分钟；成功调人时记下，sim 侧同式校验）。 */
  callCdUntil = new Map<number, number>();

  constructor(private driver: NightDriver, private ui: NightUi) {
    this.checkpointTicks = this.driver.checkpointTicks?.() ?? 0;
  }

  start() {
    this.speed = 1;
    this.prevSpeed = 1;
    this.acc = 0;
    this.last = getPlatform().now();
    this.ended = false;
    this.inputs = [];
    this.checkpoints = [];
    this.checkpointTicks = this.driver.checkpointTicks?.() ?? 0;
    this.tickNow = 0;
    this.callCdUntil.clear();
    this.ui.onSnapshot(this.driver.snapshot());
    getPlatform().requestFrame(this.frame);
  }

  setSpeed(s: number) {
    if (s > 0) this.prevSpeed = s;
    // 有待拍板时也照常按玩家选的倍速跑：事件不卡住司机接单（sim 超时自动走默认）
    this.speed = s;
  }

  /** 发一条操作：记进日志并交给 sim。 */
  send(inp: Input): boolean {
    const ok = this.driver.input(inp);
    if (ok) {
      this.inputs.push(inp);
      this.refreshCheckpoint();
    }
    const snap = this.driver.snapshot();
    this.ui.onSnapshot(snap);
    return ok;
  }

  private refreshCheckpoint() {
    if (
      this.checkpointTicks > 0 &&
      this.tickNow > 0 &&
      this.tickNow % this.checkpointTicks === 0 &&
      this.driver.stateHashNow
    ) {
      this.checkpoints[this.checkpoints.length - 1] = this.driver.stateHashNow();
      this.ui.onCheckpoint?.(this.checkpoints);
    }
  }

  /**
   * 引导司机去热区：点商圈调人（rw-spec §3）。
   * 冷却中返回剩余分钟（不产生 Input）；成功返回 null。
   * @param lot 场所地块下标（Input.CallZone 用它）
   * @param lotSlot 该地块对应的商圈槽位（冷却按槽位计）
   */
  callZone(lot: number, lotSlot: number): number | null {
    const snap = this.driver.snapshot();
    const until = this.callCdUntil.get(lotSlot);
    if (until !== undefined && snap.t < until) {
      return Math.ceil(until - snap.t);
    }
    const ok = this.send({ type: "callZone", tick: this.tickNow - 1, lot });
    if (!ok) {
      // sim 拒了（非场所地块或冷却没对上）：按已知冷却显示
      return until !== undefined ? Math.max(1, Math.ceil(until - snap.t)) : 1;
    }
    this.callCdUntil.set(lotSlot, snap.t + CALL_CD_MIN);
    return null;
  }

  /** 某商圈槽当前冷却剩余分钟（0 = 可点名）。 */
  zoneCdLeft(lotSlot: number): number {
    const until = this.callCdUntil.get(lotSlot);
    if (until === undefined) return 0;
    return Math.max(0, Math.ceil(until - this.driver.snapshot().t));
  }

  /** 商圈槽当前的溢价倍数（快照 surge；1 = 没溢价）。 */
  zoneSurge(lotSlot: number): number {
    return this.driver.snapshot().surge?.[lotSlot] ?? 1;
  }

  private frame = (now: number) => {
    const dt = Math.min(100, now - this.last);
    this.last = now;
    if (!this.ended && this.speed > 0) {
      this.acc += (dt / MIN_MS) * this.speed;
      while (this.acc >= 0.25 && this.speed > 0 && !this.ended) {
        this.acc -= 0.25;
        this.stepOnce();
      }
    }
    if (!this.ended) this.ui.onFrame?.(now);
    // 收工后不再续帧：否则每过一晚就多留一个空转的帧回调（start() 重新开夜时会再注册）
    if (!this.ended) getPlatform().requestFrame(this.frame);
  };

  /** 距下一个 tick 走了多少（0–1），画面在两个 tick 之间插值用。 */
  get subTick(): number {
    return Math.max(0, Math.min(1, this.acc / 0.25));
  }

  /** 推进一个 tick 并处理收工。 */
  stepOnce() {
    if (this.ended) return;
    const due = this.driver.tick();
    this.tickNow += 1;
    if (
      this.checkpointTicks > 0 &&
      this.tickNow % this.checkpointTicks === 0 &&
      this.driver.stateHashNow
    ) {
      this.checkpoints.push(this.driver.stateHashNow());
      this.ui.onCheckpoint?.(this.checkpoints);
    }
    const snap = this.driver.snapshot();
    // 有待拍板时不暂停、不降速：司机照常接单，没人拍板就由 sim 超时走默认（老板说的「别卡住接单」）
    this.ui.onSnapshot(snap);
    if (due) {
      this.ended = true;
      this.speed = 0;
      this.ui.onEnd();
    }
  }

  /** 一键跑完今晚（原型的 skipNight）：剩下的拍板全走各事件的默认项，同步推进到收工。 */
  skipToEnd() {
    if (this.ended) return;
    this.skipping = true;
    let guard = 40000;
    while (!this.ended && guard-- > 0) {
      const snap = this.driver.snapshot();
      if (snap.dec) {
        // 改版：默认项不再硬编码第二项，按事件自己的 def（rw-spec §5）
        const defIdx = DEC_TEXT[snap.dec.k]?.def ?? 1;
        const inp: Input = { type: "decide", tick: this.tickNow - 1, choice: defIdx };
        const ok = this.driver.input(inp);
        if (ok) {
          this.inputs.push(inp);
          this.refreshCheckpoint();
        }
      }
      this.stepOnce();
    }
    this.skipping = false;
  }

  /** 拍板选完/恢复。 */
  resume() {
    if (!this.driver.snapshot().dec) this.speed = this.prevSpeed;
  }

  finish() {
    return this.driver.finish();
  }
}

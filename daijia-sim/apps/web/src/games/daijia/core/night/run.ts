// 夜晚编排：向服务器开夜（拿种子和快照）→ 本地用 sim 逐 tick 跑（NightController）→ 记操作日志 → 收工提交。
// 不碰界面：界面通过回调拿快照；网页版和小游戏共用。

import type { Input, NightFinishResp, NightResult, Snapshot } from "../api/gen";
import type { PendingNight } from "../api/night-store";
import { NightController } from "./controller";
import type { NightDriver } from "./driver";

/** GameApi 里夜晚用到的三个方法（测试里换成假的）。 */
export interface NightRunApi {
  startNight(): Promise<PendingNight>;
  recordInput(entry: Input): void;
  recordCheckpoints?(checkpoints: string[]): void;
  finishNight(clientHash?: string): Promise<NightFinishResp>;
}

export interface NightRunOpts {
  api: NightRunApi;
  driver: NightDriver;
  onSnapshot: (snap: Snapshot) => void;
  /** 每个动画帧一次（画地图用）。 */
  onFrame?: (now: number) => void;
  /** 跑到收工点。 */
  onEnd: () => void;
  /** 本地收工后存档的哈希（`state_hash_json(result.state)`，服务器比对的就是它）。给了就随收工交给服务器，服务器重放后核对「重跑是否一致」。 */
  hashOf?: (result: NightResult) => string;
}

export class NightRun {
  controller!: NightController;
  /** 最新快照。 */
  snap!: Snapshot;
  /** 开夜时的现金和天数（今晚净收入 = 快照现金 − startCash）。 */
  startCash = 0;
  day = 0;
  private recorded = false;
  private clientHash: string | undefined;
  private localResult: NightResult | undefined;

  constructor(private o: NightRunOpts) {}

  /** 开夜：服务器给种子和快照，本地照着建一晚。autostart 为 false 时不挂动画帧（测试自己 stepOnce）。 */
  async begin(autostart = true): Promise<void> {
    const started = await this.o.api.startNight();
    this.day = started.start.day;
    this.startCash = started.start.cash;
    this.o.driver.newNight(started.start, started.ctx, started.seed);
    this.snap = this.o.driver.snapshot();
    this.controller = new NightController(this.o.driver, {
      onSnapshot: (s) => {
        this.snap = s;
        this.o.onSnapshot(s);
      },
      onFrame: this.o.onFrame,
      onEnd: this.o.onEnd,
      onCheckpoint: (cps) => this.o.api.recordCheckpoints?.(cps),
    });
    this.recorded = false;
    this.clientHash = undefined;
    this.localResult = undefined;
    if (autostart) this.controller.start();
    this.o.onSnapshot(this.snap);
  }

  /** 拍板：选第 choice 项。 */
  decide(choice: number): boolean {
    return this.controller.send({ type: "decide", tick: this.controller.tickNow - 1, choice });
  }

  /** 点名调人。冷却中返回剩余分钟；成功返回 null。 */
  callZone(lot: number, slot: number): number | null {
    return this.controller.callZone(lot, slot);
  }

  setSpeed(speed: number): void {
    this.controller.setSpeed(speed);
  }

  /** 一键跑完：剩下的拍板走默认项，同步推进到收工。 */
  skipToEnd(): void {
    this.controller.skipToEnd();
  }

  /**
   * 收工时本地算出的结果（只算一次）。和服务器跑的是同一份 sim，玩家先看这份结算，不用等服务器；
   * 同时把操作日志和检查点落盘，之后断网、刷新也能续交。
   */
  local(): NightResult {
    if (!this.recorded) {
      for (const inp of this.controller.inputs) this.o.api.recordInput(inp);
      this.o.api.recordCheckpoints?.(this.controller.checkpoints);
      this.recorded = true;
    }
    if (this.localResult === undefined) {
      this.localResult = this.o.driver.finish();
      if (this.o.hashOf) this.clientHash = this.o.hashOf(this.localResult);
    }
    return this.localResult;
  }

  /** 收工提交：交给服务器重跑结算（失败后可重试，操作日志不会重复记）。 */
  async finish(): Promise<NightFinishResp> {
    this.local();
    return this.o.api.finishNight(this.clientHash);
  }
}

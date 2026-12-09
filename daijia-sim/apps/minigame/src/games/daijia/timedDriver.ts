// 计量 sim 耗时的夜晚驱动（调试 HUD 和性能上报读它）。

import type { Snapshot } from "../../../../web/src/games/daijia/core/api/gen";
import { WasmDriver } from "../../../../web/src/games/daijia/core/night/driver";
import { getPlatform } from "../../../../web/src/platform";

/** 包裹 WasmDriver 计量每帧 sim 步进与快照耗时。 */
export class TimedDriver extends WasmDriver {
  simMs = 0;
  simCalls = 0;

  tick(): boolean {
    const t = getPlatform().now();
    const r = super.tick();
    this.simMs += getPlatform().now() - t;
    this.simCalls++;
    return r;
  }

  snapshot(): Snapshot {
    const t = getPlatform().now();
    const r = super.snapshot();
    this.simMs += getPlatform().now() - t;
    return r;
  }
}

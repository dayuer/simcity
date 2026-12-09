import type { StreetWorld } from '../scene/world'

/** 信号相位：0 大道绿 1 大道黄 2 十字路绿 3 十字路黄 4 行人专属 5 全红。
 *  车辆与行人读同一个相位。 */
const DUR = [16, 2.5, 9, 2.5, 13, 1.5]

export class Signals {
  phase = 0
  t = 0
  constructor(private world: StreetWorld) {}

  /** 0 红 1 黄 2 绿 */
  groupState(group: 'ave' | 'cross'): number {
    if (group === 'ave') return this.phase === 0 ? 2 : this.phase === 1 ? 1 : 0
    return this.phase === 2 ? 2 : this.phase === 3 ? 1 : 0
  }
  pedWalk() { return this.phase === 4 && this.t < DUR[4] - 5 }
  pedFlashing() { return this.phase === 4 && this.t >= DUR[4] - 5 }

  update(dt: number) {
    this.t += dt
    if (this.t >= DUR[this.phase]) { this.t = 0; this.phase = (this.phase + 1) % DUR.length }
    for (const g of ['ave', 'cross'] as const) {
      const st = this.groupState(g)
      for (const h of this.world.signalHeads[g]) {
        h.red.emissiveIntensity = st === 0 ? 7 : 0.02
        h.yel.emissiveIntensity = st === 1 ? 7 : 0.02
        h.grn.emissiveIntensity = st === 2 ? 7 : 0.02
      }
    }
    const walk = this.pedWalk()
    const blink = this.pedFlashing() && Math.floor(this.t * 3) % 2 === 0 // 闪烁的是红色禁行手势
    for (const p of this.world.pedHeads) {
      p.walk.emissiveIntensity = walk ? 5 : 0
      p.stop.emissiveIntensity = walk ? 0 : this.pedFlashing() ? (blink ? 5 : 0) : 5
    }
  }
}

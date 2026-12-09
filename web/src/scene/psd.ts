import * as THREE from 'three'
import * as M from './materials'
import { mergeDirect } from './merge'
import { PLAT_TOP } from './world'
import type { MetroTrain } from './train'

/** A 线站台屏蔽门：固定玻璃 + 对准车门的 6 对滑动门，随列车开关。 */
export class PlatformDoors {
  private leaves: { node: THREE.Object3D; dir: number; x0: number }[] = []
  constructor(scene: THREE.Object3D, private train: MetroTrain, z = 3.85) {
    const parent = new THREE.Group()
    scene.add(parent)
    const steel = M.textured(0xb3b8bf, 0.3, 0.9, 0.6, 150)
    const gl = M.glass(0.22, 0x9cc4dd)
    const y0 = PLAT_TOP
    const bx = (p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, zz: number, m: THREE.Material, sh = false) => {
      const b = new THREE.Mesh(new THREE.BoxGeometry(sx, sy, sz), m); b.position.set(x, y, zz); b.castShadow = sh; p.add(b); return b
    }
    const doorXs = Array.from({ length: 6 }, (_, k) => train.stopDoorX(k))
    bx(parent, 66, 0.12, 0.2, 0, y0 + 2.15, z, steel, true)
    bx(parent, 66, 0.12, 0.2, 0, y0 + 0.05, z, steel, true)
    // 固定段：门之间的玻璃
    const edges = [-33, ...doorXs.flatMap((x) => [x - 0.8, x + 0.8]), 33].sort((a, b) => a - b)
    for (let i = 0; i < edges.length; i += 2) {
      const a = edges[i], b = edges[i + 1]
      if (b - a > 0.05) bx(parent, b - a, 2.0, 0.04, (a + b) / 2, y0 + 1.1, z, gl)
    }
    for (const x of edges) bx(parent, 0.1, 2.2, 0.2, x, y0 + 1.1, z, steel, true)
    // 滑动门
    const led = M.glow(0x33ff66, 1.2)
    for (const dx of doorXs) {
      bx(parent, 1.6, 0.1, 0.22, dx, y0 + 2.28, z, led)
      for (const ls of [-1, 1]) {
        const leaf = new THREE.Group()
        leaf.position.set(dx + ls * 0.4, y0 + 1.05, z - 0.03)
        parent.add(leaf)
        bx(leaf, 0.76, 2.0, 0.04, 0, 0, 0, gl)
        bx(leaf, 0.76, 0.06, 0.06, 0, 1.0, 0, steel)
        bx(leaf, 0.76, 0.06, 0.06, 0, -1.0, 0, steel)
        this.leaves.push({ node: leaf, dir: ls, x0: dx + ls * 0.4 })
      }
    }
    mergeDirect(parent)
  }
  tick() {
    const e = THREE.MathUtils.smoothstep(this.train.doorAmt, 0, 1)
    for (const l of this.leaves) l.node.position.x = l.x0 + l.dir * 0.78 * e
  }
}

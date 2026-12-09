import * as THREE from 'three'
import * as M from './materials'
import { mergeDirect } from './merge'

/** 闸机：有人靠近时挡板收进机身，指示灯由红叉变绿；通过后延迟关闭。 */
export class FareGate {
  readonly root = new THREE.Group()
  readonly center: THREE.Vector3
  openAmt = 0
  private req = 0
  private pivots: THREE.Object3D[] = []
  private red = M.glow(0xff1a0d, 3)
  private green = M.glow(0x33ff73, 0)

  constructor(parent: THREE.Object3D, pos: THREE.Vector3, rotY: number) {
    this.root.position.copy(pos)
    this.root.rotation.y = rotY
    this.center = pos.clone()
    parent.add(this.root)
    const steel = M.textured(0xb3b8bf, 0.3, 0.9, 0.6, 140)
    const body = M.plain(0x1f242e, 0.35, 0.5)
    const disp = M.glow(0x80d9ff, 2)
    const flapM = M.glass(0.42, 0xffa633)
    const b = (p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, z: number, m: THREE.Material, sh = true) => {
      const k = new THREE.Mesh(new THREE.BoxGeometry(sx, sy, sz), m)
      k.position.set(x, y, z); k.castShadow = sh; p.add(k); return k
    }
    for (const sg of [-1, 1]) {
      b(this.root, 1.3, 1.0, 0.2, 0, 0.5, sg * 0.55, body)
      b(this.root, 1.32, 0.05, 0.22, 0, 1.02, sg * 0.55, steel)
      b(this.root, 0.22, 0.01, 0.1, 0.3, 1.056, sg * 0.55, this.red, false)
      b(this.root, 0.22, 0.01, 0.1, 0.3, 1.058, sg * 0.55, this.green, false)
      b(this.root, 0.3, 0.2, 0.02, -0.1, 0.8, sg * 0.445, disp, false)
      const piv = new THREE.Group()
      piv.position.set(0.05, 0, sg * 0.45)
      this.root.add(piv)
      b(piv, 0.03, 0.85, 0.43, 0, 0.62, -sg * 0.215, flapM, false)
      this.pivots.push(piv)
    }
    mergeDirect(this.root)
  }

  request() { this.req = 0.9 }

  tick(dt: number) {
    this.req = Math.max(0, this.req - dt)
    const tgt = this.req > 0 ? 1 : 0
    const dv = tgt - this.openAmt
    this.openAmt += Math.sign(dv) * Math.min(Math.abs(dv), dt * 3.2)
    const e = THREE.MathUtils.smoothstep(this.openAmt, 0, 1)
    for (const p of this.pivots) p.scale.z = THREE.MathUtils.lerp(1, 0.04, e)
    this.red.emissiveIntensity = 3 * (1 - e)
    this.green.emissiveIntensity = 4 * e
  }
}

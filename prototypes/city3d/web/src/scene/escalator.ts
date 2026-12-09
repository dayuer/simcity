import * as THREE from 'three'
import * as M from './materials'
import { mergeDirect } from './merge'

/** 真实运动的台阶：每级踏板沿斜线移动，端部潜入梳齿板下；乘客用同一个 s 参数，与台阶严格同步。 */
export class Escalator {
  readonly root = new THREE.Group()
  L: number; cosT: number; sinT: number; d: number; n: number
  phase = Math.random() * 3
  speed = 0.5
  private tw = 0.36
  private tread: THREE.InstancedMesh
  private riser: THREE.InstancedMesh
  private lip: THREE.InstancedMesh
  private m = new THREE.Matrix4()
  readonly axisX = new THREE.Vector3()
  readonly axisZ = new THREE.Vector3()

  constructor(parent: THREE.Object3D, top: THREE.Vector3, bottom: THREE.Vector3, readonly down: boolean, readonly wid = 0.95) {
    const hv = new THREE.Vector3(bottom.x - top.x, 0, bottom.z - top.z)
    const horiz = hv.length()
    const drop = top.y - bottom.y
    this.L = Math.hypot(horiz, drop)
    this.cosT = horiz / this.L
    this.sinT = drop / this.L
    const hd = hv.normalize()
    this.root.position.copy(top)
    const up = new THREE.Vector3(0, 1, 0)
    const zz = hd.clone().cross(up)
    this.root.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(hd, up, zz))
    this.axisX.copy(hd); this.axisZ.copy(zz)
    this.d = this.tw / this.cosT
    this.n = Math.ceil(this.L / this.d) + 4
    parent.add(this.root)

    const steel = M.textured(0x8c9199, 0.35, 0.9, 0.6, 130)
    const dark = M.textured(0x1a1a1c, 0.5, 0.7, 1.5, 131)
    const rubber = M.plain(0x26262b, 0.3, 0.1)
    const railGlow = M.glow(0xb3e6ff, 2)
    const yellow = M.plain(0xf2bf0d, 0.5)
    const mk = (sx: number, sy: number, sz: number, m: THREE.Material) => {
      const im = new THREE.InstancedMesh(new THREE.BoxGeometry(sx, sy, sz), m, this.n)
      im.frustumCulled = false
      this.root.add(im)
      return im
    }
    this.tread = mk(this.tw, 0.035, wid, dark)
    this.riser = mk(0.03, this.tw * (this.sinT / this.cosT), wid, dark)
    this.lip = mk(0.03, 0.036, wid, yellow)
    const inc = new THREE.Group()
    inc.rotation.z = -Math.asin(this.sinT)
    this.root.add(inc)
    const bx = (p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, z: number, m: THREE.Material, sh = true) => {
      const b = new THREE.Mesh(new THREE.BoxGeometry(sx, sy, sz), m)
      b.position.set(x, y, z); b.castShadow = sh; b.receiveShadow = true; p.add(b); return b
    }
    const L = this.L
    bx(inc, L + 0.9, 0.5, wid + 0.55, L * 0.5, -0.56, 0, dark)
    const glass = M.glass(0.3, 0x8cb3cc)
    const strip = M.glow(0x59ccff, 3)
    for (const sg of [-1, 1]) {
      const zz2 = sg * (wid * 0.5 + 0.12)
      bx(inc, L + 0.6, 0.3, 0.22, L * 0.5, 0, zz2, steel)
      bx(inc, L + 0.5, 0.42, 0.06, L * 0.5, 0.36, zz2, steel) // 实心裙板
      bx(inc, L + 0.5, 0.42, 0.03, L * 0.5, 0.78, zz2, glass, false) // 玻璃栏板
      bx(inc, L + 0.5, 0.025, 0.05, L * 0.5, 0.97, zz2, railGlow, false) // 扶手带下沿灯
      bx(inc, L + 0.9, 0.09, 0.14, L * 0.5, 1.03, zz2, rubber) // 扶手带
      // 扶手带两端的弧形收口
      for (const ex of [-0.45, L + 0.45]) {
        const cap = bx(inc, 0.3, 0.09, 0.14, ex, 0.98, zz2, rubber)
        cap.rotation.z = ex < 0 ? 0.6 : -0.6
        bx(inc, 0.1, 0.45, 0.14, ex, 0.78, zz2, rubber)
      }
      bx(inc, L, 0.025, 0.03, L * 0.5, -0.05, sg * (wid * 0.5), strip, false)
    }
    const plate = M.textured(0x999a9e, 0.4, 0.8, 1, 132)
    const r = this.root
    bx(r, 1.1, 0.05, wid + 0.55, -0.5, -0.021, 0, plate)
    bx(r, 0.04, 0.052, wid, 0.52, -0.02, 0, yellow, false)
    const bxp = L * this.cosT, byp = -L * this.sinT
    bx(r, 1.1, 0.05, wid + 0.55, bxp + 0.5, byp - 0.021, 0, plate)
    bx(r, 0.04, 0.052, wid, bxp - 0.52, byp - 0.02, 0, yellow, false)
    mergeDirect(inc)
    mergeDirect(this.root)
    this.updateSteps()
  }

  pointAt(s: number, out = new THREE.Vector3()) {
    return this.root.localToWorld(out.set(s * this.cosT, -s * this.sinT, 0))
  }

  private sink(s: number) {
    const L = this.L, S = THREE.MathUtils.smoothstep
    let off = -0.12 * S(s, L - 0.25, L + 0.2) - 0.65 * S(s, L + 0.15, L + 0.8)
    if (s < 0.5) off += -0.65 * (1 - S(s, 0, 0.28))
    return off
  }

  private updateSteps() {
    const lc = this.n * this.d, rise = this.tw * (this.sinT / this.cosT), L = this.L
    for (let i = 0; i < this.n; i++) {
      const s = (((this.phase + i * this.d) % lc) + lc) % lc
      let x = s * this.cosT
      let y = -s * this.sinT + this.sink(s)
      if (s > L + 0.9) { y = -L * this.sinT - 0.7; x = Math.min(x, L * this.cosT) }
      this.tread.setMatrixAt(i, this.m.makeTranslation(x, y - 0.0175, 0))
      this.riser.setMatrixAt(i, this.m.makeTranslation(x + this.tw * 0.5 - 0.015, y - rise * 0.5 - 0.035, 0))
      this.lip.setMatrixAt(i, this.m.makeTranslation(x + this.tw * 0.5, y - 0.018, 0))
    }
    for (const im of [this.tread, this.riser, this.lip]) im.instanceMatrix.needsUpdate = true
  }

  tick(dt: number) {
    const lc = this.n * this.d
    this.phase = (((this.phase + (this.down ? this.speed : -this.speed) * dt) % lc) + lc) % lc
    this.updateSteps()
  }
}

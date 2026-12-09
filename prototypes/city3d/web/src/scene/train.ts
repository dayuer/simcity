import * as THREE from 'three'
import * as M from './materials'
import { buildPed } from '../sim/ped-model'
import { mulberry32 } from './world'
import { mergeDirect, mergeStatic } from './merge'

const CAR_LEN = 10, CAR_W = 2.9, FLOOR_Y = 0.85, DOOR_X = [-3, 3]
const RAIL_Y = -12.6, CAR_STEP = 10.3, HEAD_X0 = -206

interface Leaf { node: THREE.Object3D; dir: number; x0: number }

const gbox = new Map<string, THREE.BoxGeometry>()
function bx(p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, z: number, m: THREE.Material, sh = true) {
  const k = `${sx},${sy},${sz}`
  let g = gbox.get(k); if (!g) { g = new THREE.BoxGeometry(sx, sy, sz); gbox.set(k, g) }
  const b = new THREE.Mesh(g, m); b.position.set(x, y, z); b.castShadow = sh; p.add(b); return b
}

let shared: Record<string, THREE.Material> | null = null
function mats() {
  return (shared ??= {
    silver: M.textured(0xbdc2c9, 0.32, 0.85, 0.4, 120),
    blue: M.glow(0x1a73f2, 0.9),
    floor: M.plain(0x525459, 0.5),
    seat: M.plain(0x1a408c, 0.7),
    under: M.plain(0x141417, 0.6, 0.4),
    bogie: M.plain(0x0d0d0f, 0.5, 0.6),
    wheel: M.plain(0x595961, 0.4, 0.9),
    roof: M.plain(0x8c9199, 0.5, 0.7),
    glass: M.glass(0.35, 0x1a2a38),
    cab: M.plain(0x040508, 0.05, 0.3),
    strip: M.glow(0xd9f2ff, 3.4),
    pole: M.plain(0xccd1d9, 0.3, 1),
    dark: M.plain(0x050508, 0.5),
    green: M.glow(0x33ff66, 1.2),
    head: M.glow(0xfff2d9, 6),
    tail: M.glow(0xff0d08, 6),
  })
}

function buildCar(isHead: boolean, isTail: boolean, rng: () => number) {
  const m = mats()
  const root = new THREE.Group()
  const leaves: (Leaf & { side: number })[] = []
  const hw = CAR_W / 2, lenh = CAR_LEN / 2
  bx(root, CAR_LEN, 0.2, CAR_W - 0.3, 0, FLOOR_Y - 0.2, 0, m.under)
  bx(root, CAR_LEN - 0.1, 0.1, CAR_W - 0.06, 0, FLOOR_Y - 0.05, 0, m.floor)
  for (const x of [-3.4, 3.4]) {
    bx(root, 2.4, 0.38, 1.8, x, 0.4, 0, m.bogie)
    for (const dz of [-0.72, 0.72]) for (const dx of [-0.6, 0.6]) {
      const w = new THREE.Mesh(new THREE.CylinderGeometry(0.4, 0.4, 0.12, 16), m.wheel)
      w.rotation.x = Math.PI / 2; w.position.set(x + dx, 0.4, dz); root.add(w)
    }
  }
  bx(root, CAR_LEN, 0.15, CAR_W - 0.1, 0, 3.55, 0, m.silver)
  bx(root, CAR_LEN, 0.1, CAR_W - 0.5, 0, 3.67, 0, m.silver)
  for (const ax of [-2.8, 2.8]) bx(root, 1.8, 0.28, 1.3, ax, 3.84, 0, m.roof)
  const segs: [number, number][] = [[-lenh, -3.7], [-2.3, 2.3], [3.7, lenh]]
  for (const sgn of [-1, 1]) {
    const zc = sgn * (hw - 0.05)
    for (const [x0, x1] of segs) {
      const xc = (x0 + x1) / 2, wl = x1 - x0
      bx(root, wl, 0.62, 0.1, xc, FLOOR_Y + 0.31, zc, m.silver)
      bx(root, wl, 0.18, 0.12, xc, FLOOR_Y + 0.36, zc + sgn * 0.01, m.blue, false)
      bx(root, wl, 0.72, 0.1, xc, 3.15, zc, m.silver)
      bx(root, wl, 1.2, 0.04, xc, 2.1, zc, m.glass, false)
      for (let wx = x0; wx <= x1 + 0.01; wx += wl > 3 ? wl / 3 : wl) bx(root, 0.1, 1.25, 0.11, wx, 2.1, zc, m.silver, false)
    }
    for (const dx of DOOR_X) {
      bx(root, 1.4, 0.7, 0.1, dx, 3.15, zc, m.silver)
      bx(root, 1.4, 0.12, 0.13, dx, 3.53, zc, m.green, false)
      for (const ls of [-1, 1]) {
        const leaf = new THREE.Group()
        leaf.position.set(dx + ls * 0.35, 0, zc + sgn * 0.075)
        root.add(leaf)
        bx(leaf, 0.7, 2.05, 0.05, 0, FLOOR_Y + 1.05, 0, m.silver)
        bx(leaf, 0.5, 1.25, 0.055, 0, FLOOR_Y + 1.35, 0, m.glass, false)
        leaves.push({ node: leaf, dir: ls, side: sgn, x0: dx + ls * 0.35 })
      }
    }
  }
  for (const ex of [-1, 1]) {
    const xe = ex * (lenh - 0.05)
    const front = (ex > 0 && isHead) || (ex < 0 && isTail)
    bx(root, 0.1, 2.7, CAR_W - 0.1, xe, 2.2, 0, m.silver)
    if (front) {
      bx(root, 0.05, 0.9, CAR_W - 0.8, xe + ex * 0.06, 2.5, 0, m.cab)
      for (const z of [-0.9, 0.9]) bx(root, 0.08, 0.2, 0.32, xe + ex * 0.08, 1.4, z, isHead && ex > 0 ? m.head : m.tail, false)
    } else bx(root, 0.05, 1.3, 1.2, xe + ex * 0.06, 2.0, 0, m.dark)
  }
  for (const sx of [-3, 0, 3]) bx(root, 2.2, 0.04, 0.3, sx, 3.42, 0, m.strip, false)
  for (const sgn of [-1, 1]) {
    bx(root, 3.9, 0.12, 0.5, 0, FLOOR_Y + 0.46, sgn * (hw - 0.45), m.seat)
    bx(root, 3.9, 0.5, 0.08, 0, FLOOR_Y + 0.75, sgn * (hw - 0.17), m.seat)
    bx(root, 3.9, 0.36, 0.5, 0, FLOOR_Y + 0.22, sgn * (hw - 0.45), m.dark)
  }
  const bar = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.025, 8, 8), m.pole)
  bar.rotation.z = Math.PI / 2; bar.position.set(0, 3, 0); root.add(bar)
  for (const px of [-3, 0, 3]) for (const pz of [-0.5, 0.5]) {
    const p = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.025, 2.2, 8), m.pole)
    p.position.set(px, FLOOR_Y + 1.1, pz); root.add(p)
  }
  const n = 2 + Math.floor(rng() * 4)
  for (let i = 0; i < n; i++) {
    const pd = buildPed(rng)
    mergeStatic(pd.root)
    pd.root.position.set(-4 + rng() * 8, FLOOR_Y, -0.5 + rng())
    pd.root.rotation.y = (rng() - 0.5) * Math.PI * 2
    root.add(pd.root)
  }
  mergeDirect(root) // 车体静态部件按材质合并（车门叶和乘客是子组，不受影响）
  return { root, leaves }
}

export type TrainState = 'wait' | 'pass' | 'arrive' | 'dwell' | 'depart'

/** 三节编组。停靠车：按恒定减速度曲线进站（jerk 限制）→ 开门 → 停站 → 关门 → 加速出站；过站车恒速通过。 */
export class MetroTrain {
  readonly root = new THREE.Group()
  readonly cars: THREE.Group[] = []
  private leaves: (Leaf & { side: number })[] = []
  state: TrainState = 'wait'
  timer = 0
  head = HEAD_X0
  v = 0
  a = 0
  doorAmt = 0
  dwellLeft = 0
  stopHead = 15
  cruise = 17
  private rng: () => number

  constructor(parent: THREE.Object3D, private trackZ: number, private dir: number, private stops: boolean, seed: number) {
    this.rng = mulberry32(seed)
    for (let i = 0; i < 3; i++) {
      const c = buildCar(i === 0, i === 2, this.rng)
      c.root.position.set(-(5 + CAR_STEP * i), 0, 0)
      this.root.add(c.root)
      this.cars.push(c.root)
      for (const l of c.leaves) if (l.side > 0) this.leaves.push(l)
    }
    this.root.rotation.y = dir > 0 ? 0 : Math.PI
    const hl = new THREE.SpotLight(0xfff2d9, 900, 90, THREE.MathUtils.degToRad(20), 0.6, 1.2)
    hl.position.set(0.3, 1.5, 0)
    hl.target.position.set(30, 1, 0)
    this.root.add(hl, hl.target)
    parent.add(this.root)
    this.apply()
  }

  startIn(state: TrainState, head: number, speed: number) { this.state = state; this.head = head; this.v = speed; this.apply() }

  private apply() {
    this.root.visible = this.state !== 'wait'
    this.root.position.set(this.head, RAIL_Y, this.trackZ)
    const e = THREE.MathUtils.smoothstep(this.doorAmt, 0, 1)
    for (const l of this.leaves) l.node.position.x = l.x0 + l.dir * 0.72 * e
  }

  doorX(k: number) { return this.head - (5 + CAR_STEP * Math.floor(k / 2)) + DOOR_X[k % 2] }
  /** 停靠位置下的车门 x（乘客规划路线用，与列车当前位置无关） */
  stopDoorX(k: number) { return this.stopHead - (5 + CAR_STEP * Math.floor(k / 2)) + DOOR_X[k % 2] }
  doorOpen() { return this.doorAmt > 0.92 }
  boardingOk() { return this.state === 'dwell' && this.doorAmt > 0.92 && this.dwellLeft > 5 }

  tick(dt: number) {
    const mt = (a: number, b: number, d: number) => (Math.abs(b - a) <= d ? b : a + Math.sign(b - a) * d)
    switch (this.state) {
      case 'wait':
        this.timer -= dt
        if (this.timer <= 0) { this.head = this.dir > 0 ? HEAD_X0 : -HEAD_X0; this.v = this.cruise; this.state = this.stops ? 'arrive' : 'pass' }
        break
      case 'pass':
        this.head += this.dir * this.v * dt
        if (Math.abs(this.head) > 245 && this.head * this.dir > 0) { this.state = 'wait'; this.timer = 20 + this.rng() * 20 }
        break
      case 'arrive': {
        const dist = this.stopHead - this.head
        const brake = (this.v * this.v) / (2 * 1.05)
        let ac: number
        if (dist <= brake + 2) ac = THREE.MathUtils.clamp(-(this.v * this.v) / (2 * Math.max(dist, 0.4)), -1.5, 0)
        else ac = THREE.MathUtils.clamp((this.cruise - this.v) * 0.6, -0.5, 0.9)
        this.a += THREE.MathUtils.clamp(ac - this.a, -0.9 * dt, 0.9 * dt)
        this.v = Math.max(0, this.v + this.a * dt)
        this.head += this.v * dt
        if (dist < 0.08 || (this.v < 0.05 && dist < 0.8)) { this.v = 0; this.a = 0; this.head = this.stopHead; this.state = 'dwell'; this.timer = 0; this.dwellLeft = 20 }
        break
      }
      case 'dwell':
        this.timer += dt
        if (this.timer > 1 && this.timer < 21) this.doorAmt = mt(this.doorAmt, 1, dt / 2.4)
        this.dwellLeft = 21 - this.timer
        if (this.dwellLeft < 2.5) this.doorAmt = mt(this.doorAmt, 0, dt / 2.4)
        if (this.timer >= 24) this.state = 'depart'
        break
      case 'depart':
        this.a += THREE.MathUtils.clamp(THREE.MathUtils.clamp((this.cruise - this.v) * 0.5, 0, 1) - this.a, -0.8 * dt, 0.8 * dt)
        this.v = Math.min(this.cruise, this.v + this.a * dt)
        this.head += this.v * dt
        if (this.head > 245) { this.state = 'wait'; this.timer = 12 + this.rng() * 8; this.v = 0 }
    }
    this.apply()
  }
}
export { CAR_STEP, FLOOR_Y }

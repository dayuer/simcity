import * as THREE from 'three'
import { buildPed, type PedModel } from './ped-model'
import type { Signals } from './signals'
import type { StreetWorld } from '../scene/world'
import type { Escalator } from '../scene/escalator'
import type { FareGate } from '../scene/gate'
import { mulberry32 } from '../scene/world'
import { FLOOR_Y, type MetroTrain } from '../scene/train'

const GY = 0.12, MY = -5.97, PY = -11.76
const MAX_PEDS = 110

type Wp =
  | { k: 'walk'; p: THREE.Vector3; v: number; gate?: FareGate }
  | { k: 'curb'; p: THREE.Vector3; arrived?: boolean }
  | { k: 'esc'; e: Escalator; top: boolean }
  | { k: 'wait_train'; door: number; spot?: THREE.Vector3; arrived?: boolean; go: number }
  | { k: 'board'; door: number; stage: number }
  | { k: 'hide' }

interface Ped {
  m: PedModel
  pos: THREE.Vector3
  yaw: number
  sp: number
  phase: number
  base: number
  off: number
  state: 'walk' | 'esc' | 'train'
  car?: THREE.Object3D
  loff?: THREE.Vector3
  alight?: boolean
  yoff?: number
  go?: number
  wps: Wp[]
  esc?: Escalator
  s: number
}

export interface Fixtures { dn1: Escalator; up1: Escalator; dn2: Escalator; up2: Escalator; gatesE: FareGate[]; gatesW: FareGate[]; train: MetroTrain }

/** 行人路径点状态机：过街等红绿灯、扶梯随台阶移动、过闸机（自动开合）、站台停留后返回地面。
 *  列车尚未移植：站台上的乘客停留一段时间再原路返回。 */
export class People {
  readonly group = new THREE.Group()
  readonly peds: Ped[] = []
  private rng = mulberry32(21)
  private spawnT = 1
  private grid = new Map<string, Ped[]>()

  constructor(parent: THREE.Object3D, private world: StreetWorld, private signals: Signals, private fx: Fixtures) {
    parent.add(this.group)
    for (let i = 0; i < 30; i++) this.step(0.3)
  }

  private rr(a: number, b: number) { return a + (b - a) * this.rng() }
  private W = (p: THREE.Vector3, v = 0): Wp => ({ k: 'walk', p, v })
  private gp = (x: number, z: number) => new THREE.Vector3(x, GY, z)
  private lane = (dx: number, tx: number) => (tx > dx ? -10.6 : -9.4)

  private exitDoor(d: { out: THREE.Vector3; face: THREE.Vector3 }, tx: number): Wp[] {
    const o = d.out, lz = this.lane(o.x, tx)
    const a: Wp[] = [this.W(this.gp(o.x, o.z), 1.2)]
    if (Math.abs(d.face.x) > 0.5) {
      const sx = Math.sign(o.x) * 7
      a.push(this.W(this.gp(sx, o.z)), this.W(this.gp(sx, lz)))
    } else a.push(this.W(this.gp(o.x, lz)))
    return a
  }
  private enterDoor(d: { out: THREE.Vector3; face: THREE.Vector3; inside: THREE.Vector3 }, fromX: number): Wp[] {
    const o = d.out, lz = this.lane(fromX, o.x)
    const a: Wp[] = []
    if (Math.abs(d.face.x) > 0.5) {
      const sx = Math.sign(o.x) * 7
      a.push(this.W(this.gp(sx, lz)), this.W(this.gp(sx, o.z)))
    } else a.push(this.W(this.gp(o.x, lz)))
    a.push(this.W(this.gp(o.x, o.z), 1.2), this.W(this.gp(d.inside.x, d.inside.z), 1.2), { k: 'hide' })
    return a
  }
  private crossNS(cx: number, xFrom: number): Wp[] {
    const lx = cx + (this.rng() < 0.5 ? 0.8 : -0.8)
    return [this.W(this.gp(lx, this.lane(xFrom, lx))), { k: 'curb', p: this.gp(lx, -9.1) }, this.W(this.gp(lx, 5.7), 1.7)]
  }
  private crossSN(cx: number): Wp[] {
    const lx = cx + (this.rng() < 0.5 ? 0.8 : -0.8)
    return [{ k: 'curb', p: this.gp(lx, 5.75) }, this.W(this.gp(lx, -9), 1.7)]
  }
  private V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z)

  private planMetroIn(d: { out: THREE.Vector3; face: THREE.Vector3 }): Wp[] {
    const o = d.out, west = o.x < 0, cx = west ? -9.9 : 9.9
    const a = this.exitDoor(d, cx)
    a.push(...this.crossNS(cx, o.x))
    if (!west) a.push(this.W(this.gp(8, 6.8)))
    a.push(this.W(this.gp(-13.5, 6.8)), this.W(this.gp(-18.2, 6.3)))
    a.push(this.W(this.fx.dn1.pointAt(0), 1), { k: 'esc', e: this.fx.dn1, top: true })
    const gl = this.fx.gatesE[Math.floor(this.rng() * this.fx.gatesE.length)]
    a.push(this.W(this.V(-26.5, MY, 6.1)), this.W(this.V(-11.5, MY, gl.center.z)))
    a.push({ k: 'walk', p: this.V(-8, MY, gl.center.z), v: 1.2, gate: gl })
    a.push(this.W(this.V(-5.5, MY, gl.center.z)), this.W(this.V(0, MY, 4.3)), this.W(this.V(14.4, MY, 4.3)), this.W(this.V(14.4, MY, 6)))
    a.push(this.W(this.fx.dn2.pointAt(0), 1), { k: 'esc', e: this.fx.dn2, top: true })
    a.push({ k: 'wait_train', door: Math.floor(this.rng() * 6), go: 0 })
    return a
  }

  private planAlight(k: number): Wp[] {
    const dx = this.fx.train.stopDoorX(k)
    return [this.W(this.V(dx, PY, 3.45), 1.1), this.W(this.V(dx, PY, 5), 1.3), ...this.planReturn()]
  }

  private ridersSpawned = false
  private spawnRiders() {
    const tr = this.fx.train
    for (let k = 0; k < 6; k++) {
      const n = Math.floor(this.rng() * 3)
      for (let i = 0; i < n; i++) {
        const car = tr.cars[Math.floor(k / 2)]
        const m = buildPed(this.rng)
        this.group.add(m.root)
        const p: Ped = {
          m, pos: new THREE.Vector3(), yaw: 0, sp: 0, phase: this.rng() * 6.28, base: this.rr(1.2, 1.5), off: this.rr(-0.25, 0.25),
          state: 'train', wps: this.planAlight(k), s: 0, car, alight: true, yoff: -Math.PI / 2, go: 0,
          loff: new THREE.Vector3((k % 2 ? 3 : -3) + this.rr(-0.5, 0.5), FLOOR_Y, this.rr(0.5, 1)),
        }
        this.peds.push(p)
      }
    }
  }

  /** 站台 → 上行扶梯 → 西侧闸机 → 上行扶梯 → 过街进店 */
  private planReturn(): Wp[] {
    const a: Wp[] = []
    const bp = this.fx.up2.pointAt(this.fx.up2.L)
    a.push(this.W(this.V(bp.x - 0.3, bp.y, bp.z), 1.3), this.W(bp.clone(), 1), { k: 'esc', e: this.fx.up2, top: false })
    const gl = this.fx.gatesW[Math.floor(this.rng() * this.fx.gatesW.length)]
    a.push(this.W(this.V(14.4, MY, 7.5)), this.W(this.V(14.4, MY, 4.3)), this.W(this.V(0, MY, 4.3)), this.W(this.V(-4.5, MY, gl.center.z)))
    a.push({ k: 'walk', p: this.V(-8, MY, gl.center.z), v: 1.2, gate: gl })
    a.push(this.W(this.V(-11, MY, gl.center.z)), this.W(this.V(-26.5, MY, 7.6)))
    a.push(this.W(this.fx.up1.pointAt(this.fx.up1.L), 1), { k: 'esc', e: this.fx.up1, top: false })
    a.push(this.W(this.gp(-16.5, 7)))
    const west = this.rng() < 0.55
    let cands = this.world.doors.filter((dd) => (dd.out.x < 0) === west)
    if (!cands.length) cands = this.world.doors
    const dd = cands[Math.floor(this.rng() * cands.length)]
    const cx = west ? -9.9 : 9.9
    a.push(west ? this.W(this.gp(-12, 6.6)) : this.W(this.gp(8, 6.8)))
    a.push(...this.crossSN(cx), ...this.enterDoor(dd, cx))
    return a
  }

  private planStreetWalk(d: { out: THREE.Vector3; face: THREE.Vector3; inside: THREE.Vector3 }): Wp[] {
    const same = this.world.doors.filter((dd) => dd.out !== d.out && Math.sign(dd.out.x) === Math.sign(d.out.x))
    const d2 = same.length ? same[Math.floor(this.rng() * same.length)] : d
    return [...this.exitDoor(d, d2.out.x), ...this.enterDoor(d2, d.out.x)]
  }

  private spawn() {
    const ds = this.world.doors
    if (!ds.length) return
    const d = ds[Math.floor(this.rng() * ds.length)]
    const plan = this.rng() < 0.7 ? this.planMetroIn(d) : this.planStreetWalk(d)
    const m = buildPed(this.rng)
    this.group.add(m.root)
    const p: Ped = {
      m, pos: new THREE.Vector3(d.inside.x, GY, d.inside.z), yaw: Math.atan2(-d.face.z, d.face.x), sp: 0,
      phase: this.rng() * 6.28, base: this.rr(1.2, 1.5), off: this.rr(-0.25, 0.25), state: 'walk', wps: plan, s: 0,
    }
    this.peds.push(p)
    this.apply(p)
  }

  update(dt: number) { this.step(Math.min(dt, 0.05)) }

  private step(dt: number) {
    const tr = this.fx.train
    tr.root.updateMatrixWorld(true)
    if (tr.state === 'arrive' && !this.ridersSpawned) { this.ridersSpawned = true; this.spawnRiders() }
    if (tr.state === 'wait') this.ridersSpawned = false
    this.spawnT -= dt
    if (this.spawnT <= 0) {
      this.spawnT = this.rr(0.45, 1.1)
      if (this.peds.length < MAX_PEDS) this.spawn()
    }
    this.grid.clear()
    for (const p of this.peds) {
      if (p.state !== 'walk') continue
      const k = this.key(p.pos.x, p.pos.z, p.pos.y)
      const l = this.grid.get(k)
      if (l) l.push(p); else this.grid.set(k, [p])
    }
    const dead: Ped[] = []
    for (const p of this.peds) this.update1(p, dt, dead)
    for (const p of dead) {
      this.group.remove(p.m.root)
      this.peds.splice(this.peds.indexOf(p), 1)
    }
  }

  private level = (y: number) => (y > -3 ? 0 : y > -9 ? 1 : 2)
  private key(x: number, z: number, y: number) { return `${Math.floor(x)},${Math.floor(z)},${this.level(y)}` }

  private separation(p: Ped, dt: number, out: THREE.Vector3) {
    out.set(0, 0, 0)
    const cx = Math.floor(p.pos.x), cz = Math.floor(p.pos.z), lv = this.level(p.pos.y)
    for (let ix = -1; ix <= 1; ix++) for (let iz = -1; iz <= 1; iz++) {
      const l = this.grid.get(`${cx + ix},${cz + iz},${lv}`)
      if (!l) continue
      for (const o of l) {
        if (o === p) continue
        const dx = p.pos.x - o.pos.x, dz = p.pos.z - o.pos.z, len = Math.hypot(dx, dz)
        if (len < 0.55 && len > 0.001) { out.x += (dx / len) * (0.55 - len); out.z += (dz / len) * (0.55 - len) }
      }
    }
    return out.multiplyScalar(1.6 * dt)
  }

  private update1(p: Ped, dt: number, dead: Ped[]) {
    if (p.state === 'esc') return this.updateEsc(p, dt)
    if (p.state === 'train') return this.updateTrain(p, dt)
    const wp = p.wps[0]
    if (!wp || wp.k === 'hide') { dead.push(p); return }
    switch (wp.k) {
      case 'esc':
        p.state = 'esc'; p.esc = wp.e; p.s = wp.top ? 0.3 : wp.e.L - 0.25; p.wps.shift(); return
      case 'curb':
        if (!wp.arrived) { if (this.walkTo(p, wp.p, dt, p.base, 0.2)) wp.arrived = true; return }
        this.idle(p, dt)
        if (this.signals.phase === 4 && this.signals.t < 5 && !this.crosswalkBusy(wp.p.x)) p.wps.shift()
        return
      case 'wait_train': return this.waitTrain(p, wp, dt)
      case 'board': return this.board(p, wp, dt)
      case 'walk':
        if (this.walkTo(p, wp.p, dt, wp.v > 0 ? wp.v : p.base, 0.3, wp.gate)) p.wps.shift()
    }
  }

  vehicles?: { cars: { pos: THREE.Vector3 }[] }
  /** 过街前确认斑马线区域没有车（含刚过停止线还在转弯的车） */
  private crosswalkBusy(x: number) {
    const cx = x < 0 ? -9.9 : 9.9
    return !!this.vehicles?.cars.some((c) => Math.abs(c.pos.x - cx) < 3.4 && c.pos.z > -9.6 && c.pos.z < 5.6)
  }

  private tmp = new THREE.Vector3()
  private walkTo(p: Ped, tgt: THREE.Vector3, dt: number, spd: number, rad: number, gate?: FareGate): boolean {
    const pos = p.pos
    const tx = tgt.x - pos.x, tz = tgt.z - pos.z, dist = Math.hypot(tx, tz)
    if (dist < rad) { p.sp = moveToward(p.sp, 0, 4 * dt); return true }
    let want = spd
    if (gate) {
      const gd = Math.hypot(pos.x - gate.center.x, pos.z - gate.center.z)
      if (gd < 2.6) gate.request()
      if (gd < 1 && gate.openAmt < 0.85 && (tgt.x - gate.center.x) * tx + (tgt.z - gate.center.z) * tz > 0) want = 0
    }
    if (dist < 1.2 && rad < 0.25) want = Math.min(want, 0.4 + dist * 0.9)
    p.sp = moveToward(p.sp, want, 2.2 * dt)
    const dx = tx / dist, dz = tz / dist
    const sep = this.separation(p, dt, this.tmp)
    pos.x += dx * p.sp * dt + sep.x
    pos.z += dz * p.sp * dt + sep.z
    pos.y = moveToward(pos.y, tgt.y, 5 * dt)
    p.yaw = lerpAngle(p.yaw, Math.atan2(-dz, dx), 1 - Math.exp(-9 * dt))
    this.anim(p, dt); this.apply(p)
    return false
  }

  private idle(p: Ped, dt: number) {
    p.sp = moveToward(p.sp, 0, 4 * dt)
    this.anim(p, dt); this.apply(p)
  }

  private waitTrain(p: Ped, wp: Extract<Wp, { k: 'wait_train' }>, dt: number) {
    const tr = this.fx.train
    if (!wp.spot) wp.spot = this.V(tr.doorX(wp.door) + this.rr(-0.7, 0.7), PY, this.rr(4.75, 5.6))
    if (!wp.arrived) { if (this.walkTo(p, wp.spot, dt, p.base, 0.2)) wp.arrived = true; return }
    p.yaw = lerpAngle(p.yaw, Math.PI / 2, 1 - Math.exp(-4 * dt))
    this.idle(p, dt)
    if (tr.boardingOk() && tr.timer > 4.5) {
      wp.go += dt
      if (wp.go > this.rr(0.2, 1.6) * 0.5 + (wp.door % 3) * 0.2) p.wps[0] = { k: 'board', door: wp.door, stage: 0 }
    }
  }

  private board(p: Ped, wp: Extract<Wp, { k: 'board' }>, dt: number) {
    const tr = this.fx.train, dx = tr.doorX(wp.door)
    if (wp.stage === 0) { if (this.walkTo(p, this.V(dx, PY, 3.4), dt, 1.3, 0.2)) wp.stage = 1 }
    else if (this.walkTo(p, this.V(dx, PY, 1.9), dt, 1.1, 0.25)) {
      const car = tr.cars[Math.floor(wp.door / 2)]
      p.state = 'train'; p.car = car; p.alight = false; p.yoff = this.rr(0, Math.PI); p.go = 0
      p.loff = car.worldToLocal(new THREE.Vector3(p.pos.x + this.rr(-0.5, 0.5), p.pos.y, p.pos.z + this.rr(0, 0.5)))
      p.wps = []
    }
  }

  private updateTrain(p: Ped, dt: number) {
    const tr = this.fx.train
    p.car!.localToWorld(p.pos.copy(p.loff!))
    p.yaw = tr.root.rotation.y + p.yoff!
    p.sp = 0
    this.anim(p, dt); this.apply(p)
    if (p.alight) {
      if (tr.doorOpen() && tr.state === 'dwell') {
        p.go! += dt
        if (p.go! > p.off + 1.05) { p.state = 'walk'; p.pos.y = PY }
      }
      return
    }
    if (tr.head > 150 || tr.state === 'wait') { p.wps = [{ k: 'hide' }]; p.state = 'walk' }
  }

  private updateEsc(p: Ped, dt: number) {
    const e = p.esc!
    p.s += e.speed * (e.down ? 1 : -1) * dt
    const done = e.down ? p.s >= e.L - 0.25 : p.s <= 0.3
    e.pointAt(THREE.MathUtils.clamp(p.s, 0.3, e.L - 0.25), p.pos)
    p.pos.addScaledVector(e.axisZ, p.off * 0.8)
    const fx = e.down ? e.axisX.x : -e.axisX.x, fz = e.down ? e.axisX.z : -e.axisX.z
    p.yaw = lerpAngle(p.yaw, Math.atan2(-fz, fx), 1 - Math.exp(-6 * dt))
    p.sp = 0
    this.anim(p, dt); this.apply(p)
    if (done) p.state = 'walk'
  }

  private anim(p: Ped, dt: number) {
    p.phase += p.sp * dt * 4.2
    const amp = THREE.MathUtils.clamp(p.sp / 1.4, 0, 1), ph = p.phase
    const { legs, arms, knees, elbows, body } = p.m
    legs[0].rotation.z = Math.sin(ph) * 0.62 * amp
    legs[1].rotation.z = -Math.sin(ph) * 0.62 * amp
    arms[0].rotation.z = -Math.sin(ph) * 0.5 * amp + 0.04
    arms[1].rotation.z = Math.sin(ph) * 0.5 * amp + 0.04
    knees[0].rotation.z = -Math.max(0, -Math.cos(ph)) * 0.95 * amp
    knees[1].rotation.z = -Math.max(0, Math.cos(ph)) * 0.95 * amp
    elbows[0].rotation.z = -(0.15 + Math.max(0, Math.sin(ph)) * 0.5 * amp)
    elbows[1].rotation.z = -(0.15 + Math.max(0, -Math.sin(ph)) * 0.5 * amp)
    body.position.y = Math.abs(Math.sin(ph)) * 0.03 * amp
  }

  private apply(p: Ped) {
    p.m.root.position.copy(p.pos)
    p.m.root.rotation.y = p.yaw
  }
}

function moveToward(a: number, b: number, d: number) { return Math.abs(b - a) <= d ? b : a + Math.sign(b - a) * d }
function lerpAngle(a: number, b: number, t: number) {
  let d = (b - a) % (Math.PI * 2)
  if (d > Math.PI) d -= Math.PI * 2
  if (d < -Math.PI) d += Math.PI * 2
  return a + d * t
}

import * as THREE from 'three'
import { buildCar, type CarKind, type CarModel } from './car-model'
import type { Signals } from './signals'
import { mulberry32 } from '../scene/world'

interface Route {
  name: string
  pts: THREE.Vector3[]
  cum: number[]
  len: number
  group: 'ave' | 'cross'
  stop: number
  w: number
  turn: [number, number]
}

interface Car {
  model: CarModel
  route: number
  s: number
  v: number
  a: number
  v0: number
  pos: THREE.Vector3
  fwd: THREE.Vector3
  hasLeader: boolean
}

const MAX_CARS = 44
const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z)

/** 路径 + IDM 跟驰 + 停止线。加速度做 jerk 限制，刹车时车头下沉、刹车灯点亮。 */
export class Vehicles {
  readonly group = new THREE.Group()
  readonly cars: Car[] = []
  private routes: Route[] = []
  private spawnT: number[] = []
  private rng = mulberry32(7)

  constructor(parent: THREE.Object3D, private signals: Signals) {
    parent.add(this.group)
    this.buildRoutes()
    this.spawnT = this.routes.map(() => this.rng() * 3)
    for (let i = 0; i < 40; i++) this.step(0.25) // 预热
  }

  private bez(p0: THREE.Vector3, p1: THREE.Vector3, p2: THREE.Vector3, n = 14) {
    const a: THREE.Vector3[] = []
    for (let i = 1; i <= n; i++) {
      const t = i / n
      a.push(p0.clone().lerp(p1, t).lerp(p1.clone().lerp(p2, t), t))
    }
    return a
  }

  private mk(name: string, pts: THREE.Vector3[], group: 'ave' | 'cross', stop: number, w: number, turn: [number, number] = [-1, -1]): Route {
    const cum = [0]
    for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + pts[i].distanceTo(pts[i - 1]))
    return { name, pts, cum, len: cum[cum.length - 1], group, stop, w, turn }
  }

  private buildRoutes() {
    const y = 0.02, X = 43
    const r = this.routes
    r.push(this.mk('E1', [V(-X, y, 0), V(X, y, 0)], 'ave', X - 12.9, 22))
    r.push(this.mk('E2', [V(-X, y, 3.3), V(X, y, 3.3)], 'ave', X - 12.9, 18))
    r.push(this.mk('W1', [V(X, y, -3.4), V(-X, y, -3.4)], 'ave', X - 12.9, 22))
    r.push(this.mk('W2', [V(X, y, -6.7), V(-X, y, -6.7)], 'ave', X - 12.9, 12))
    const t1 = [V(X, y, -6.7), V(7, y, -6.7), ...this.bez(V(7, y, -6.7), V(2.75, y, -6.7), V(2.75, y, -11)), V(2.75, y, -43)]
    r.push(this.mk('W2T', t1, 'ave', X - 12.9, 12, [X - 7 - 8, X - 7 + 8]))
    const t2 = [V(-2.75, y, -43), V(-2.75, y, -10), ...this.bez(V(-2.75, y, -10), V(-2.75, y, -6.7), V(-7, y, -6.7)), V(-X, y, -6.7)]
    r.push(this.mk('ST', t2, 'cross', 43 - 10.3, 14, [32, 44]))
  }

  private posAt(r: Route, s: number): [THREE.Vector3, THREE.Vector3] {
    let i = 1
    while (i < r.cum.length - 1 && r.cum[i] < s) i++
    const seg = r.cum[i] - r.cum[i - 1]
    const t = seg <= 1e-4 ? 0 : THREE.MathUtils.clamp((s - r.cum[i - 1]) / seg, 0, 1)
    return [r.pts[i - 1].clone().lerp(r.pts[i], t), r.pts[i].clone().sub(r.pts[i - 1]).normalize()]
  }

  private pickKind(): CarKind {
    const q = this.rng()
    return q < 0.08 ? 'bus' : q < 0.26 ? 'taxi' : q < 0.48 ? 'suv' : 'sedan'
  }

  private spawn(ri: number) {
    const r = this.routes[ri]
    const p0 = r.pts[0]
    for (const c of this.cars) if (c.pos.distanceTo(p0) < 13) return
    const kind = this.pickKind()
    const colors = [0x24262e, 0xd1d4d9, 0x808590, 0x991a1a, 0x1a4780, 0x235740, 0xe6e6eb, 0x47474f]
    const col = kind === 'bus' ? 0x1f6bc7 : colors[Math.floor(this.rng() * colors.length)]
    const model = buildCar(kind, col)
    this.group.add(model.root)
    const car: Car = {
      model, route: ri, s: 0, v: 7 + this.rng() * 3, a: 0,
      v0: (10 + this.rng() * 3) * (kind === 'bus' ? 0.8 : 1), pos: p0.clone(), fwd: V(1, 0, 0), hasLeader: false,
    }
    this.cars.push(car)
    this.place(car)
  }

  private place(c: Car) {
    const r = this.routes[c.route]
    const [p, d] = this.posAt(r, c.s)
    c.pos.copy(p)
    c.fwd.copy(d)
    const yaw = Math.atan2(-d.z, d.x)
    const pitch = THREE.MathUtils.clamp(c.a * 0.012, -0.05, 0.03)
    c.model.root.position.copy(p)
    c.model.root.rotation.set(0, yaw, pitch, 'YXZ')
  }

  update(dt: number) { this.step(Math.min(dt, 0.05)) }

  private step(dt: number) {
    for (let i = 0; i < this.routes.length; i++) {
      this.spawnT[i] -= dt
      if (this.spawnT[i] <= 0) {
        this.spawnT[i] = (0.7 + this.rng() * 1.7) * (100 / (this.routes[i].w * 4.5))
        if (this.cars.length < MAX_CARS) this.spawn(i)
      }
    }
    const dead: Car[] = []
    const right = new THREE.Vector3()
    for (const c of this.cars) {
      const r = this.routes[c.route]
      let v = c.v
      right.copy(c.fwd).cross(THREE.Object3D.DEFAULT_UP)
      const half = c.model.length / 2
      let gap = 1000
      let vlead = v
      for (const o of this.cars) {
        if (o === c) continue
        const dx = o.pos.x - c.pos.x, dz = o.pos.z - c.pos.z
        const al = dx * c.fwd.x + dz * c.fwd.z
        if (al <= 0 || al > 40) continue
        const lat = Math.abs(dx * right.x + dz * right.z)
        if (lat > (c.model.width + o.model.width) * 0.5 * 0.92) continue
        const g = al - half - o.model.length * 0.5
        if (g < gap) { gap = g; vlead = o.v }
      }
      const distStop = r.stop - (c.s + half)
      if (distStop > -0.3 && distStop < 60) {
        const st = this.signals.groupState(r.group)
        const mustStop = st === 0 || (st === 1 && (v * v) / (2 * 3.4) <= distStop - 0.5)
        if (mustStop) {
          const g2 = Math.max(distStop - 0.2, 0.01)
          if (g2 < gap) { gap = g2; vlead = 0 }
        }
      }
      let v0 = c.v0
      if (r.turn[0] >= 0 && c.s > r.turn[0] - 9 && c.s < r.turn[1]) v0 = Math.min(v0, 5.2)
      const sStar = 2 + Math.max(0, v * 1.25 + (v * (v - vlead)) / (2 * Math.sqrt(2.4 * 2.6)))
      const free = 1 - Math.pow(v / Math.max(v0, 0.1), 4)
      const inter = gap > 900 ? 0 : Math.pow(sStar / Math.max(gap, 0.3), 2)
      const aT = THREE.MathUtils.clamp(2.3 * (free - inter), -7, 2.3)
      c.a += THREE.MathUtils.clamp(aT - c.a, -6 * dt, 3.2 * dt)
      v = Math.max(0, v + c.a * dt)
      if (v === 0 && c.a < 0) c.a = 0
      c.v = v
      c.s += v * dt
      c.hasLeader = gap < 900
      this.place(c)
      for (const w of c.model.wheels) w.rotation.z -= (v * dt) / c.model.wheelR
      c.model.tail.emissiveIntensity = c.a < -0.6 || (v < 0.4 && gap < 6) ? 7 : 0.7
      if (c.s >= r.len) dead.push(c)
    }
    for (const c of dead) {
      this.group.remove(c.model.root)
      this.cars.splice(this.cars.indexOf(c), 1)
    }
  }
}

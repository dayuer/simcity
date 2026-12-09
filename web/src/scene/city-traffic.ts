import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { mulberry32 } from './world'
import data from '../../data/fidi.json'

interface St { n: string; lay: string; pts: number[][] }
const STREETS = (data as unknown as { streets: St[] }).streets.filter((s) => s.pts.length > 1 && s.lay !== 'STREETS_PEDESTRI')

const halfW = (s: St) => (s.n.startsWith('MARKET') ? 13 : /ST|AVE|BLVD|WAY/.test(s.n) ? 7.5 : 4.5)

interface Seg { pts: number[][]; len: number[]; total: number; half: number; nodeA: string; nodeB: string }
const key = (p: number[]) => `${Math.round(p[0] / 4)},${Math.round(p[1] / 4)}`

function buildGraph() {
  const segs: Seg[] = STREETS.map((s) => {
    const len: number[] = [0]
    for (let i = 1; i < s.pts.length; i++) len.push(len[i - 1] + Math.hypot(s.pts[i][0] - s.pts[i - 1][0], s.pts[i][1] - s.pts[i - 1][1]))
    return { pts: s.pts, len, total: len[len.length - 1], half: halfW(s), nodeA: key(s.pts[0]), nodeB: key(s.pts[s.pts.length - 1]) }
  }).filter((s) => s.total > 8)
  const at = new Map<string, { seg: number; end: 0 | 1 }[]>()
  segs.forEach((s, i) => {
    for (const [k, e] of [[s.nodeA, 0], [s.nodeB, 1]] as [string, 0 | 1][]) {
      const a = at.get(k) ?? []
      a.push({ seg: i, end: e })
      at.set(k, a)
    }
  })
  return { segs, at }
}

/** 沿线取点：返回位置、朝向（dir=+1 沿点序） */
function sample(s: Seg, d: number, out: { x: number; z: number; tx: number; tz: number }) {
  let i = 1
  while (i < s.len.length - 1 && s.len[i] < d) i++
  const t = (d - s.len[i - 1]) / ((s.len[i] - s.len[i - 1]) || 1)
  const a = s.pts[i - 1], b = s.pts[i]
  out.x = a[0] + (b[0] - a[0]) * t
  out.z = a[1] + (b[1] - a[1]) * t
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1
  out.tx = (b[0] - a[0]) / l
  out.tz = (b[1] - a[1]) / l
}

interface Agent { seg: number; dir: 1 | -1; s: number; v: number; v0: number; side: number; col: number; wait: number }

/** 路口信号：两相位（按进口道方向分组），绿 16 s → 黄 3 s → 全红 1.5 s → 另一相位 */
const GREEN = 16, AMBER = 3, ALLRED = 1.5, CYCLE = 2 * (GREEN + AMBER + ALLRED)
interface Signal { x: number; z: number; offset: number; phase: Map<number, 0 | 1>; heads: { seg: number; end: 0 | 1; idx: number }[] }

/** 车距模型（IDM）参数 */
const IDM = { a: 1.6, b: 2.8, s0: 2.2, T: 1.3, len: 4.6 }

/** 城市级车流和行人：沿 SF 街道线运动；路口有两相位信号灯，车辆按 IDM 跟车。 */
export class CityTraffic {
  readonly root = new THREE.Group()
  private g = buildGraph()
  private cars: Agent[] = []
  private peds: Agent[] = []
  private carMesh: THREE.InstancedMesh
  private pedMesh: THREE.InstancedMesh
  private headMesh!: THREE.InstancedMesh
  private signals = new Map<string, Signal>()
  private nHeads = 0
  private t = 0
  private rng = mulberry32(99)
  private tmp = { x: 0, z: 0, tx: 0, tz: 0 }
  private m = new THREE.Matrix4()
  private q = new THREE.Quaternion()
  private p = new THREE.Vector3()
  private sc = new THREE.Vector3(1, 1, 1)
  private lanes = new Map<number, Agent[]>()
  private cols = { r: new THREE.Color(0xff2a1a), y: new THREE.Color(0xffb020), g: new THREE.Color(0x30ff7a) }

  constructor(nCars = 420, nPeds = 900) {
    const body = new THREE.BoxGeometry(4.4, 0.85, 1.85); body.translate(0, 0.65, 0)
    const cab = new THREE.BoxGeometry(2.3, 0.65, 1.6); cab.translate(-0.2, 1.4, 0)
    const car = mergeGeometries([body, cab], false)!
    this.carMesh = new THREE.InstancedMesh(car, new THREE.MeshStandardMaterial({ roughness: 0.35, metalness: 0.5 }), nCars)
    const ped = new THREE.CapsuleGeometry(0.22, 1.1, 2, 6); ped.translate(0, 0.9, 0)
    this.pedMesh = new THREE.InstancedMesh(ped, new THREE.MeshStandardMaterial({ roughness: 0.8 }), nPeds)
    const palette = [0xe8e6e0, 0x2a2d33, 0x8a9199, 0x9c3a30, 0x30506e, 0xc9b27a, 0x4a5a4a].map((c) => new THREE.Color(c))
    const ppal = [0x3d4a63, 0x8a4a3a, 0xc9c2b0, 0x2e3a2e, 0x555a63, 0xb88a4a].map((c) => new THREE.Color(c))
    const mk = (n: number, side: (r: () => number) => number): Agent[] => Array.from({ length: n }, () => {
      const seg = Math.floor(this.rng() * this.g.segs.length)
      return { seg, dir: this.rng() < 0.5 ? 1 : -1, s: this.rng() * this.g.segs[seg].total, v: 0, v0: 0, side: side(this.rng), col: Math.floor(this.rng() * 7), wait: 0 }
    })
    this.cars = mk(nCars, () => 0.45)
    this.peds = mk(nPeds, (r) => (r() < 0.5 ? -1 : 1))
    for (const c of this.cars) { c.v0 = 9 + this.rng() * 4; c.v = c.v0 * 0.5 }
    for (const p of this.peds) { p.v = 1.1 + this.rng() * 0.5 }
    this.cars.forEach((c, i) => this.carMesh.setColorAt(i, palette[c.col % palette.length]))
    this.peds.forEach((c, i) => this.pedMesh.setColorAt(i, ppal[c.col % ppal.length]))
    for (const m of [this.carMesh, this.pedMesh]) { m.castShadow = false; m.frustumCulled = false; this.root.add(m) }
    this.buildSignals()
    // 初始重叠的车先拉开：同一车道按进度排开，间距不足的往后挪
    this.bucket()
    for (const lane of this.lanes.values()) {
      for (let i = lane.length - 2; i >= 0; i--) {
        const sg = this.g.segs[lane[i].seg], lead = this.prog(lane[i + 1])
        if (lead - this.prog(lane[i]) < IDM.len + IDM.s0) {
          const np = Math.max(0.05, lead - IDM.len - IDM.s0 - 1)
          lane[i].s = lane[i].dir === 1 ? np : sg.total - np
        }
      }
    }
    this.update(0)
  }

  /** 节点上 ≥3 条街段相交的路口设信号；进口道按方向分两组 */
  private buildSignals() {
    const t = this.tmp
    for (const [k, list] of this.g.at) {
      if (list.length < 3) continue
      let ref: [number, number] | null = null
      let x = 0, z = 0
      const phase = new Map<number, 0 | 1>()
      const heads: Signal['heads'] = []
      for (const o of list) {
        const sg = this.g.segs[o.seg]
        // 进入路口的方向：end=1 时沿点序进入，end=0 时逆点序进入
        sample(sg, o.end === 1 ? sg.total - 0.01 : 0.01, t)
        const dx = o.end === 1 ? t.tx : -t.tx, dz = o.end === 1 ? t.tz : -t.tz
        x += t.x; z += t.z
        if (!ref) ref = [dx, dz]
        const along = Math.abs(dx * ref[0] + dz * ref[1]) > 0.7071
        phase.set(o.seg * 2 + o.end, along ? 0 : 1)
        heads.push({ seg: o.seg, end: o.end, idx: this.nHeads++ })
      }
      this.signals.set(k, { x: x / list.length, z: z / list.length, offset: this.rng() * CYCLE, phase, heads })
    }
    // 灯头：每个进口道一个，立在停车线右前方 4.5 m 高处
    const head = new THREE.BoxGeometry(0.7, 2.0, 0.7); head.translate(0, 5.2, 0)
    const pole = new THREE.CylinderGeometry(0.12, 0.14, 4.2, 6); pole.translate(0, 2.1, 0)
    const poles = new THREE.InstancedMesh(pole, new THREE.MeshStandardMaterial({ color: 0x3a3d40, roughness: 0.6, metalness: 0.4 }), this.nHeads)
    this.headMesh = new THREE.InstancedMesh(head, new THREE.MeshBasicMaterial({ color: 0xffffff, toneMapped: false }), this.nHeads)
    for (const sig of this.signals.values()) {
      for (const h of sig.heads) {
        const sg = this.g.segs[h.seg]
        sample(sg, h.end === 1 ? Math.max(0, sg.total - 7) : Math.min(sg.total, 7), t)
        const dx = h.end === 1 ? t.tx : -t.tx, dz = h.end === 1 ? t.tz : -t.tz
        const off = sg.half + 1.2
        this.m.makeTranslation(t.x - dz * off, 0.05, t.z + dx * off)
        poles.setMatrixAt(h.idx, this.m)
        this.headMesh.setMatrixAt(h.idx, this.m)
        this.headMesh.setColorAt(h.idx, this.cols.r)
      }
    }
    for (const m of [poles, this.headMesh]) { m.castShadow = false; m.frustumCulled = false; this.root.add(m) }
  }

  /** 某个进口道当前灯色：0 绿 1 黄 2 红 */
  private light(sig: Signal, seg: number, end: 0 | 1) {
    const ph = sig.phase.get(seg * 2 + end) ?? 0
    let c = (this.t + sig.offset) % CYCLE
    if (ph === 1) c = (c + CYCLE / 2) % CYCLE
    return c < GREEN ? 0 : c < GREEN + AMBER ? 1 : 2
  }

  /** 沿行驶方向的进度（0 → total） */
  private prog(a: Agent) { return a.dir === 1 ? a.s : this.g.segs[a.seg].total - a.s }
  private laneKey(a: Agent) { return a.seg * 2 + (a.dir === 1 ? 1 : 0) }

  private bucket() {
    for (const l of this.lanes.values()) l.length = 0
    for (const c of this.cars) {
      const k = this.laneKey(c)
      let l = this.lanes.get(k)
      if (!l) { l = []; this.lanes.set(k, l) }
      l.push(c)
    }
    for (const l of this.lanes.values()) l.sort((a, b) => this.prog(a) - this.prog(b))
  }

  /** 目标车道入口处是否有空位 */
  private entryFree(seg: number, dir: 1 | -1) {
    const l = this.lanes.get(seg * 2 + (dir === 1 ? 1 : 0))
    if (!l || !l.length) return true
    return this.prog(l[0]) > IDM.len + IDM.s0 + 1
  }

  private stepCar(c: Agent, lead: Agent | null, dt: number) {
    const sg = this.g.segs[c.seg]
    const p = this.prog(c)
    // 前方障碍：前车车尾，或红/黄灯时的停车线
    let gap = Infinity, dv = 0
    if (lead) { gap = this.prog(lead) - p - IDM.len; dv = c.v - lead.v }
    const node = c.dir === 1 ? sg.nodeB : sg.nodeA
    const end: 0 | 1 = c.dir === 1 ? 1 : 0
    const sig = this.signals.get(node)
    const toStop = sg.total - 6 - p
    if (sig && toStop > -1) {
      const L = this.light(sig, c.seg, end)
      // 黄灯：刹得住才停（按舒适减速度判断），否则通过
      const canStop = toStop > (c.v * c.v) / (2 * IDM.b)
      if (L === 2 || (L === 1 && canStop)) {
        if (toStop < gap) { gap = Math.max(toStop, 0.01); dv = c.v }
      }
    }
    const sStar = IDM.s0 + Math.max(0, c.v * IDM.T + (c.v * dv) / (2 * Math.sqrt(IDM.a * IDM.b)))
    let acc = IDM.a * (1 - (c.v / c.v0) ** 4 - (gap === Infinity ? 0 : (sStar / Math.max(gap, 0.1)) ** 2))
    acc = Math.max(acc, -9)
    c.v = Math.max(0, c.v + acc * dt)
    const np = Math.min(p + c.v * dt, lead ? Math.max(p, this.prog(lead) - IDM.len - 0.5) : Infinity)
    c.s = c.dir === 1 ? np : sg.total - np
    if (np < sg.total) return
    // 过路口：随机选一条出口；出口入口被占则停在线上等
    const opts = (this.g.at.get(node) ?? []).filter((o) => o.seg !== c.seg)
    if (!opts.length) { c.dir = c.dir === 1 ? -1 : 1; c.s = Math.min(Math.max(c.s, 0.01), sg.total - 0.01); c.v = 0; return }
    const o = opts[Math.floor(this.rng() * opts.length)]
    const ndir: 1 | -1 = o.end === 0 ? 1 : -1
    if (!this.entryFree(o.seg, ndir)) {
      c.s = c.dir === 1 ? sg.total - 0.01 : 0.01
      c.v = 0
      if (++c.wait < 600) return // 卡住太久（约 10 s）就硬插进去，避免死锁
    }
    c.wait = 0
    const ns = this.g.segs[o.seg]
    c.seg = o.seg
    c.dir = ndir
    c.s = o.end === 0 ? 0.05 : ns.total - 0.05
    // 转弯减速
    c.v = Math.min(c.v, 7)
  }

  private advancePed(a: Agent, dt: number) {
    const sg = this.g.segs[a.seg]
    a.s += a.v * dt * a.dir
    if (a.s > 0 && a.s < sg.total) return
    const node = a.dir === 1 ? sg.nodeB : sg.nodeA
    const opts = (this.g.at.get(node) ?? []).filter((o) => o.seg !== a.seg)
    if (!opts.length) { a.dir = (a.dir === 1 ? -1 : 1); a.s = Math.min(Math.max(a.s, 0.01), sg.total - 0.01); return }
    const o = opts[Math.floor(this.rng() * opts.length)]
    const ns = this.g.segs[o.seg]
    a.seg = o.seg
    a.dir = o.end === 0 ? 1 : -1
    a.s = o.end === 0 ? 0.05 : ns.total - 0.05
  }

  update(dt: number) {
    dt = Math.min(dt, 0.1)
    this.t += dt
    const t = this.tmp
    // 跟车：每条车道按进度排序，后车只看紧前一辆
    this.bucket()
    for (const lane of this.lanes.values()) {
      // 从队尾往前算：前车还在旧位置，所有车用同一时刻的状态
      for (let i = 0; i < lane.length; i++) this.stepCar(lane[i], i + 1 < lane.length ? lane[i + 1] : null, dt)
    }
    this.cars.forEach((c, i) => {
      const sg = this.g.segs[c.seg]
      sample(sg, c.s, t)
      const tx = t.tx * c.dir, tz = t.tz * c.dir
      const off = sg.half * 0.5
      this.p.set(t.x - tz * off, 0.1, t.z + tx * off)
      this.q.setFromAxisAngle(THREE.Object3D.DEFAULT_UP, -Math.atan2(tz, tx))
      this.carMesh.setMatrixAt(i, this.m.compose(this.p, this.q, this.sc))
    })
    this.peds.forEach((c, i) => {
      this.advancePed(c, dt)
      const sg = this.g.segs[c.seg]
      sample(sg, c.s, t)
      const tx = t.tx * c.dir, tz = t.tz * c.dir
      const off = (sg.half + 1.8) * c.side
      this.p.set(t.x - tz * off, 0.05, t.z + tx * off)
      this.q.setFromAxisAngle(THREE.Object3D.DEFAULT_UP, -Math.atan2(tz, tx))
      this.pedMesh.setMatrixAt(i, this.m.compose(this.p, this.q, this.sc))
    })
    for (const sig of this.signals.values()) {
      for (const h of sig.heads) {
        const L = this.light(sig, h.seg, h.end)
        this.headMesh.setColorAt(h.idx, L === 0 ? this.cols.g : L === 1 ? this.cols.y : this.cols.r)
      }
    }
    this.headMesh.instanceColor!.needsUpdate = true
    this.carMesh.instanceMatrix.needsUpdate = true
    this.pedMesh.instanceMatrix.needsUpdate = true
  }
}

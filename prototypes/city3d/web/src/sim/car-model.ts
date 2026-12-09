import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import * as M from '../scene/materials'

export type CarKind = 'sedan' | 'suv' | 'taxi' | 'bus'
export interface CarModel {
  root: THREE.Group
  wheels: THREE.Object3D[]
  tail: THREE.MeshStandardMaterial
  length: number
  width: number
  wheelR: number
}

// ───────── 共享材质 ─────────
const tireM = new THREE.MeshStandardMaterial({ color: 0x0a0a0b, roughness: 0.9 })
const rimM = new THREE.MeshStandardMaterial({ color: 0xdfe3ea, roughness: 0.34, metalness: 0.75, emissive: 0x20242c, emissiveIntensity: 0.6 })
const dishM = new THREE.MeshStandardMaterial({ color: 0x1b1d22, roughness: 0.5, metalness: 0.6 })
const brakeM = new THREE.MeshStandardMaterial({ color: 0x55575c, roughness: 0.5, metalness: 0.9 })
const trimM = new THREE.MeshStandardMaterial({ color: 0x070708, roughness: 0.55, metalness: 0.15 })
const glassM = new THREE.MeshStandardMaterial({ color: 0x04070a, roughness: 0.03, metalness: 0.75 })
const chromeM = new THREE.MeshStandardMaterial({ color: 0xcfd3da, roughness: 0.15, metalness: 1 })
const plateM = M.plain(0xe8e8dc, 0.4)
const headLensM = M.glow(0xfff1d6, 5)
const drlM = M.glow(0xdff0ff, 3)
const paintCache = new Map<number, THREE.MeshPhysicalMaterial>()
const paintOf = (c: number) => {
  let m = paintCache.get(c)
  if (!m) { m = M.carPaint(c); paintCache.set(c, m) }
  return m
}

// ───────── 合并工具：按材质累积几何，最后每种材质一个网格 ─────────
class Acc {
  private parts = new Map<THREE.Material, THREE.BufferGeometry[]>()
  add(g: THREE.BufferGeometry, m: THREE.Material, mat?: THREE.Matrix4) {
    const c = g.clone()
    if (mat) c.applyMatrix4(mat)
    const a = this.parts.get(m) ?? []
    a.push(c); this.parts.set(m, a)
  }
  box(m: THREE.Material, sx: number, sy: number, sz: number, x: number, y: number, z: number, ry = 0, rz = 0) {
    const mat = new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(0, ry, rz, 'YXZ')), new THREE.Vector3(1, 1, 1))
    this.add(new THREE.BoxGeometry(sx, sy, sz), m, mat)
  }
  cylZ(m: THREE.Material, r: number, len: number, x: number, y: number, z: number) {
    const g = new THREE.CylinderGeometry(r, r, len, 20)
    g.rotateX(Math.PI / 2)
    this.add(g, m, new THREE.Matrix4().makeTranslation(x, y, z))
  }
  build(root: THREE.Object3D, shadow = true) {
    for (const [m, gs] of this.parts) {
      const mesh = new THREE.Mesh(mergeGeometries(gs, false)!, m)
      mesh.castShadow = shadow
      root.add(mesh)
    }
  }
}

// ───────── 放样：沿 x 的一组圆角截面 ─────────
const sstep = (a: number, b: number, t: number) => { const u = Math.min(1, Math.max(0, (t - a) / (b - a))); return u * u * (3 - 2 * u) }
/** 分段平滑插值：pts = [x, value][]，x 升序 */
function curve(pts: [number, number][], x: number) {
  if (x <= pts[0][0]) return pts[0][1]
  for (let i = 1; i < pts.length; i++) {
    if (x <= pts[i][0]) return pts[i - 1][1] + (pts[i][1] - pts[i - 1][1]) * sstep(pts[i - 1][0], pts[i][0], x)
  }
  return pts[pts.length - 1][1]
}

interface LoftOpts {
  xs: number[]
  halfW: (x: number) => number
  yBot: (x: number) => number
  yTop: (x: number) => number
  n: number // 截面圆角指数，2=椭圆，越大越方
  ring?: number
  /** 面材质选择：(x, 截面角度的 sin, cos) → 材质键 */
  pick: (x: number, s: number, c: number) => string
}

function loft(o: LoftOpts): Record<string, THREE.BufferGeometry> {
  const K = o.ring ?? 22
  const pos: number[] = []
  const e = 2 / o.n
  for (const x of o.xs) {
    const hw = Math.max(o.halfW(x), 0.002)
    const yb = o.yBot(x), yt = Math.max(o.yTop(x), yb + 0.002)
    const ym = (yb + yt) / 2, h = (yt - yb) / 2
    for (let k = 0; k < K; k++) {
      const a = (k / K) * Math.PI * 2
      const c = Math.cos(a), s = Math.sin(a)
      pos.push(x, ym + h * Math.sign(s) * Math.pow(Math.abs(s), e), hw * Math.sign(c) * Math.pow(Math.abs(c), e))
    }
  }
  const idx: Record<string, number[]> = {}
  for (let i = 0; i < o.xs.length - 1; i++) {
    const xm = (o.xs[i] + o.xs[i + 1]) / 2
    for (let k = 0; k < K; k++) {
      const k2 = (k + 1) % K
      const a = ((k + 0.5) / K) * Math.PI * 2
      const key = o.pick(xm, Math.sin(a), Math.cos(a))
      if (!key) continue
      const p00 = i * K + k, p01 = i * K + k2, p10 = (i + 1) * K + k, p11 = (i + 1) * K + k2
      ;(idx[key] ??= []).push(p00, p10, p11, p00, p11, p01)
    }
  }
  const out: Record<string, THREE.BufferGeometry> = {}
  for (const [key, ids] of Object.entries(idx)) {
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos.slice(), 3))
    g.setAttribute('uv', new THREE.Float32BufferAttribute(new Array((pos.length / 3) * 2).fill(0), 2))
    g.setIndex(ids)
    g.computeVertexNormals()
    out[key] = g
  }
  return out
}

// ───────── 车轮：轮胎(车床体，圆肩) + 轮毂辐条 + 刹车盘 ─────────
const wheelGeo = (() => {
  const mk = (r: number, w: number) => {
    const hw = w / 2
    const tp: THREE.Vector2[] = [
      [r * 0.64, -hw * 0.9], [r * 0.9, -hw], [r * 0.985, -hw * 0.7], [r, -hw * 0.3], [r, hw * 0.3], [r * 0.985, hw * 0.7], [r * 0.9, hw], [r * 0.64, hw * 0.9],
    ].map(([x, y]) => new THREE.Vector2(x, y))
    const tire = new THREE.LatheGeometry(tp, 28); tire.rotateX(Math.PI / 2)
    const rim = new THREE.CylinderGeometry(r * 0.66, r * 0.66, w * 0.82, 24); rim.rotateX(Math.PI / 2)
    const spokes: THREE.BufferGeometry[] = []
    for (let i = 0; i < 5; i++) {
      const sp = new THREE.BoxGeometry(r * 0.58, r * 0.15, w * 0.2)
      sp.translate(r * 0.3, 0, w * 0.42)
      sp.rotateZ((i / 5) * Math.PI * 2)
      spokes.push(sp)
    }
    const cap = new THREE.CylinderGeometry(r * 0.12, r * 0.12, w * 0.2, 12); cap.rotateX(Math.PI / 2); cap.translate(0, 0, w * 0.45)
    const brake = new THREE.CylinderGeometry(r * 0.5, r * 0.5, w * 0.1, 24); brake.rotateX(Math.PI / 2); brake.translate(0, 0, -w * 0.1)
    return { tire, rim: mergeGeometries([cap, ...spokes], false)!, disc: rim, brake }
  }
  const cache = new Map<string, ReturnType<typeof mk>>()
  return (r: number, w: number) => { const k = `${r}:${w}`; let v = cache.get(k); if (!v) { v = mk(r, w); cache.set(k, v) } return v }
})()

function makeWheel(r: number, w: number) {
  const g = new THREE.Group()
  const { tire, rim, disc, brake } = wheelGeo(r, w)
  const t = new THREE.Mesh(tire, tireM); t.castShadow = true
  void brake
  g.add(t, new THREE.Mesh(rim, rimM), new THREE.Mesh(disc, dishM))
  return g
}

// ───────── 乘用车 ─────────
interface Spec {
  L: number; W: number; wr: number
  belt: [number, number][]   // 车身顶线（腰线）
  roof: [number, number][]   // 车顶线
  gx0: number; gx1: number   // 车窗区 x 范围
  roofX0: number; roofX1: number // 车顶平直段（涂装）
  bot: number
  seatX: number
}
const SPECS: Record<'sedan' | 'suv', Spec> = {
  sedan: {
    L: 4.5, W: 0.92, wr: 0.33, bot: 0.19,
    belt: [[-2.25, 0.86], [-1.9, 0.97], [-1.3, 0.97], [0.0, 0.93], [0.8, 0.9], [1.6, 0.8], [2.25, 0.7]],
    roof: [[-1.7, 0.97], [-1.15, 1.4], [-0.6, 1.47], [0.25, 1.47], [0.7, 1.42], [1.1, 0.92]],
    gx0: -1.7, gx1: 1.1, roofX0: -1.1, roofX1: 0.7, seatX: -0.2,
  },
  suv: {
    L: 4.95, W: 0.98, wr: 0.38, bot: 0.24,
    belt: [[-2.48, 1.02], [-2.2, 1.12], [-1.2, 1.12], [0.0, 1.08], [1.0, 1.04], [1.85, 0.95], [2.48, 0.84]],
    roof: [[-2.35, 1.1], [-2.15, 1.72], [-1.4, 1.78], [0.55, 1.78], [0.95, 1.7], [1.4, 1.08]],
    gx0: -2.35, gx1: 1.4, roofX0: -2.05, roofX1: 0.9, seatX: -0.3,
  },
}

function buildPassenger(kind: 'sedan' | 'suv' | 'taxi', color: number): CarModel {
  const sp = SPECS[kind === 'suv' ? 'suv' : 'sedan']
  const { L, W, wr } = sp
  const paint = paintOf(kind === 'taxi' ? 0xf2ad0d : color)
  const root = new THREE.Group()
  const acc = new Acc()
  const hl = L / 2
  // 平面外形：前端更圆，后端略方
  const plan = (x: number) => {
    const u = Math.abs(x) / hl
    const p = x > 0 ? 2.5 : 3.6, q = x > 0 ? 2.2 : 2.6
    return W * Math.pow(Math.max(0, 1 - Math.pow(u, p)), 1 / q)
  }
  const belt0 = (x: number) => curve(sp.belt, x)
  // 车头/车尾在侧视图里也收圆：顶线下压、底线上抬
  const endE = (x: number) => { const u = Math.min(1, Math.max(0, (Math.abs(x) - (hl - 0.55)) / 0.55)); return u * u }
  const belt = (x: number) => belt0(x) - 0.2 * endE(x)
  const WXS = [hl - 1.02, -hl + 0.9]
  const archR = wr + 0.08
  // 车轮处车身底线抬高成圆拱，车轮从拱里露出来
  const yBot = (x: number) => {
    let y = sp.bot + 0.14 * endE(x)
    for (const wx of WXS) { const d = Math.abs(x - wx); if (d < archR) y = Math.max(y, wr + Math.sqrt(archR * archR - d * d) * 0.92) }
    return y
  }
  /** 在高度 y、横向 z 处，车头(+)/车尾(-)表面的 x */
  const surfX = (y: number, z: number, front: boolean) => {
    const pl = front ? frontX(z) : rearX(z)
    let lo = 0, hi = pl
    for (let i = 0; i < 24; i++) {
      const m = (lo + hi) / 2
      const xx = front ? m : -m
      if (yBot(xx) <= y - 0.03 && belt(xx) >= y + 0.03) lo = m; else hi = m
    }
    return lo
  }
  const xs: number[] = []
  const N = 46
  for (let i = 0; i <= N; i++) xs.push(hl * Math.sin(((i / N) * 2 - 1) * (Math.PI / 2)))
  const body = loft({
    xs, n: 3.2, ring: 24, halfW: plan, yBot, yTop: belt,
    pick: (_x, s) => (s < -0.78 ? 'trim' : 'paint'),
  })
  const bodyMat: Record<string, THREE.Material> = { paint, trim: trimM }
  for (const [k, g] of Object.entries(body)) { const m = new THREE.Mesh(g, bodyMat[k]); m.castShadow = true; root.add(m) }
  // 车窗/车顶：车舱放样，窗为玻璃，立柱与车顶为车漆
  const gxs: number[] = []
  const GN = 34
  for (let i = 0; i <= GN; i++) gxs.push(sp.gx0 + ((sp.gx1 - sp.gx0) * i) / GN)
  const roofTop = (x: number) => curve(sp.roof, x)
  const cabinW = (x: number) => plan(x) * 0.8 * (0.88 + 0.12 * Math.min(1, (roofTop(x) - belt(x)) / 0.35))
  const pillar = (x: number) => {
    if (x < sp.gx0 + 0.34 || x > sp.gx1 - 0.1) return true
    const bx = sp.seatX - 0.2
    return Math.abs(x - bx) < 0.07
  }
  const cabin = loft({
    xs: gxs, n: 3, ring: 22, halfW: cabinW, yBot: (x) => belt(x) - 0.03, yTop: (x) => Math.max(roofTop(x), belt(x) - 0.02),
    pick: (x, s, c) => {
      const isTop = s > 0.82
      if (isTop && x > sp.roofX0 && x < sp.roofX1) return 'paint'
      if (s < 0) return 'trim'
      if (!isTop && Math.abs(c) > 0.55 && pillar(x)) return 'paint'
      return 'glass'
    },
  })
  const cabMat: Record<string, THREE.Material> = { paint, glass: glassM, trim: trimM }
  for (const [k, g] of Object.entries(cabin)) { const m = new THREE.Mesh(g, cabMat[k]); m.castShadow = true; root.add(m) }

  // ── 细节（合并） ──
  const frontX = (z: number) => hl * Math.pow(Math.max(0.0001, 1 - Math.pow(Math.min(0.98, Math.abs(z) / W), 2.2)), 1 / 2.5)
  const rearX = (z: number) => hl * Math.pow(Math.max(0.0001, 1 - Math.pow(Math.min(0.98, Math.abs(z) / W), 2.6)), 1 / 3.6)
  const hy = 0.62
  for (const sg of [-1, 1]) {
    // 前大灯：嵌入车身的灯壳 + 灯珠 + 日行灯条，位置取真实表面
    const zx = sg * W * 0.64
    const fx = surfX(hy, zx, true)
    const yaw = sg * 0.42
    acc.box(trimM, 0.08, 0.12, 0.4, fx - 0.035, hy, zx, yaw)
    acc.box(headLensM, 0.03, 0.08, 0.3, fx - 0.012, hy, zx, yaw)
    acc.box(drlM, 0.03, 0.022, 0.34, fx - 0.008, hy + 0.075, zx, yaw)
    // 尾灯：横向灯条
    const tx = -surfX(0.66, sg * W * 0.62, false)
    acc.box(trimM, 0.05, 0.12, 0.46, tx + 0.03, 0.66, sg * W * 0.62, -sg * 0.3)
    // 后视镜
    const mx = sp.gx1 - 0.55
    acc.box(trimM, 0.1, 0.09, 0.16, mx, belt(mx) + 0.07, sg * (cabinW(mx) + plan(mx) * 0.12), 0)
    acc.box(paint, 0.09, 0.07, 0.15, mx - 0.01, belt(mx) + 0.075, sg * (cabinW(mx) + plan(mx) * 0.12 + 0.01), 0)
    // 门缝、门把手、腰线饰条
    const sy = (sp.bot + belt(0)) / 2 + 0.06
    for (const dx of [sp.seatX + 0.95, sp.seatX - 0.2, sp.seatX - 1.1]) {
      acc.box(trimM, 0.012, belt(dx) - sp.bot - 0.22, 0.012, dx, sy, sg * (plan(dx) * 0.985))
    }
    for (const dx of [sp.seatX + 0.55, sp.seatX - 0.55]) acc.box(chromeM, 0.16, 0.03, 0.03, dx, belt(dx) - 0.13, sg * (plan(dx) * 0.995))
    acc.box(chromeM, L * 0.62, 0.014, 0.014, 0, belt(0) - 0.045, sg * (plan(0) * 0.997))
  }
  // 进气格栅、下进气口、牌照
  const gy = 0.56
  const nx = surfX(gy, 0, true)
  acc.box(trimM, 0.05, 0.14, W * 0.68, nx - 0.02, gy, 0)
  acc.box(chromeM, 0.015, 0.015, W * 0.66, nx + 0.0, gy + 0.085, 0)
  acc.box(trimM, 0.05, 0.09, W * 0.95, surfX(sp.bot + 0.22, 0, true) - 0.02, sp.bot + 0.22, 0)
  acc.box(plateM, 0.012, 0.11, 0.36, surfX(sp.bot + 0.4, 0, true) + 0.0, sp.bot + 0.4, 0)
  acc.box(plateM, 0.012, 0.11, 0.36, -surfX(0.45, 0, false) - 0.0, 0.45, 0)
  acc.box(trimM, 1.2, 0.05, W * 1.6, (WXS[0] + WXS[1]) / 2, sp.bot + 0.08, 0) // 两轮之间的底盘黑板
  acc.box(chromeM, 0.1, 0.05, 0.08, -rearX(0.3) + 0.02, sp.bot + 0.04, 0.45)
  if (kind === 'taxi') {
    acc.box(trimM, 0.28, 0.16, 0.7, 0.0, belt(0) + (roofTop(0) - belt(0)) + 0.1, 0)
    acc.box(M.glow(0xffe680, 3), 0.26, 0.13, 0.66, 0.0, roofTop(0) + 0.1, 0)
  } else {
    acc.box(trimM, 0.18, 0.035, 0.035, -1.05, roofTop(-1.05) + 0.02, 0, 0.0, 0.3) // 鲨鱼鳍天线
  }
  acc.build(root, false)

  // 车轮
  const wheels: THREE.Object3D[] = []
  const tw = kind === 'suv' ? 0.28 : 0.25
  for (const wx of WXS) for (const sg of [-1, 1]) {
    const w = makeWheel(wr, tw)
    w.position.set(wx, wr, sg * (plan(wx) - tw * 0.5 - 0.02))
    if (sg < 0) w.scale.z = -1 // 轮毂朝外
    root.add(w); wheels.push(w)
  }
  // 尾灯材质（刹车时增亮）
  const tail = M.glow(0xff0a05, 0.7)
  for (const sg of [-1, 1]) {
    const tx = -surfX(0.66, sg * W * 0.62, false)
    const t = new THREE.Mesh(new THREE.BoxGeometry(0.03, 0.085, 0.4), tail)
    t.position.set(tx + 0.015, 0.66, sg * W * 0.62)
    t.rotation.y = -sg * 0.3
    root.add(t)
  }
  const bar = new THREE.Mesh(new THREE.BoxGeometry(0.03, 0.03, W * 0.7), tail)
  bar.position.set(-surfX(0.7, 0, false) + 0.005, 0.7, 0)
  root.add(bar)
  addPool(root, hl)
  return { root, wheels, tail, length: L, width: W * 2, wheelR: wr }
}

// ───────── 公交车（盒体，细节简化） ─────────
function buildBus(color: number): CarModel {
  const root = new THREE.Group()
  const L = 8.4, W = 2.5, wr = 0.5
  const paint = paintOf(color)
  const acc = new Acc()
  const glowCabin = M.glow(0xffebbf, 1.1)
  const tail = M.glow(0xff0a05, 0.7)
  acc.box(paint, L, 1.0, W, 0, 0.78, 0)
  acc.box(trimM, L - 0.1, 1.55, W - 0.1, 0, 2.05, 0)
  acc.box(glowCabin, L - 0.3, 1.2, W - 0.06, 0, 2.1, 0)
  for (let i = 0; i < 6; i++) acc.box(paint, 0.1, 1.4, W + 0.02, -3.3 + i * 1.32, 2.08, 0)
  acc.box(paint, L, 0.18, W, 0, 2.95, 0)
  acc.box(chromeM, 1.8, 0.28, 1.2, -2, 3.2, 0)
  acc.box(M.glow(0xff9a1a, 3), 0.1, 0.36, 1.7, L / 2 + 0.02, 2.75, 0)
  acc.box(trimM, L, 0.12, W * 0.96, 0, 0.3, 0)
  acc.build(root, true)
  const wheels: THREE.Object3D[] = []
  for (const xw of [2.7, -2.6]) for (const zw of [-1, 1]) {
    const w = makeWheel(wr, 0.34); w.position.set(xw, wr, zw * (W / 2 - 0.2)); if (zw < 0) w.scale.z = -1
    root.add(w); wheels.push(w)
  }
  for (const z of [-0.9, 0.9]) {
    const h = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.2, 0.34), headLensM); h.position.set(L / 2, 0.95, z); root.add(h)
    const t = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.2, 0.34), tail); t.position.set(-L / 2, 0.95, z); root.add(t)
  }
  addPool(root, L / 2)
  return { root, wheels, tail, length: L, width: W, wheelR: wr }
}

export function buildCar(kind: CarKind, color: THREE.ColorRepresentation): CarModel {
  const c = new THREE.Color(color).getHex()
  return kind === 'bus' ? buildBus(c) : buildPassenger(kind, c)
}

// ───────── 车头灯光池 ─────────
let _pool: THREE.MeshBasicMaterial | null = null
let _poolGeo: THREE.PlaneGeometry | null = null
function addPool(root: THREE.Object3D, hl: number) {
  if (!_pool) {
    const c = document.createElement('canvas')
    c.width = 128; c.height = 64
    const g = c.getContext('2d')!
    const gr = g.createRadialGradient(0, 32, 1, 0, 32, 31)
    gr.addColorStop(0, 'rgba(255,240,205,0.9)'); gr.addColorStop(1, 'rgba(255,240,205,0)')
    g.fillStyle = gr; g.fillRect(0, 0, 128, 64)
    const tex = new THREE.CanvasTexture(c)
    tex.colorSpace = THREE.SRGBColorSpace
    _pool = new THREE.MeshBasicMaterial({ map: tex, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, opacity: 0.35, toneMapped: false })
    _poolGeo = new THREE.PlaneGeometry(9, 4)
  }
  const pool = new THREE.Mesh(_poolGeo!, _pool)
  pool.rotation.x = -Math.PI / 2
  pool.position.set(hl + 4.2, 0.03, 0)
  root.add(pool)
}

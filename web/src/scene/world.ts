import * as THREE from 'three'
import * as M from './materials'

/** 硅谷街区静态世界。坐标与 legacy/godot/scenes/silicon_street/world.gd 完全一致：
 *  Y 向上，地面 Y=0，大道沿 X，南侧 z=9 为剖切面。 */
export const AVE_Z0 = -8.4
export const AVE_Z1 = 5.0
export const AVE_ZC = -1.7
export const CROSS_X = 5.5
export const CUT_Z = 9.0
export const SLAB_X = 250.0
export const SLAB_Z0 = -52.0
export const MEZZ_TOP = -6.0
export const PLAT_TOP = -11.8
export const TRACK_A_Z = 1.4
export const TRACK_B_Z = -2.2
const RS = 48 // 地表道路/人行道延伸范围

export interface Door { out: THREE.Vector3; inside: THREE.Vector3; face: THREE.Vector3 }
export interface SignalHead { red: THREE.MeshStandardMaterial; yel: THREE.MeshStandardMaterial; grn: THREE.MeshStandardMaterial }

export class StreetWorld {
  readonly root = new THREE.Group()
  readonly doors: Door[] = []
  readonly lampHeads: THREE.Vector3[] = []
  readonly signalHeads: Record<'ave' | 'cross', SignalHead[]> = { ave: [], cross: [] }
  readonly pedHeads: { walk: THREE.MeshStandardMaterial; stop: THREE.MeshStandardMaterial }[] = []
  readonly beacons: THREE.Mesh[] = []

  private concrete = M.textured(0x808080, 0.85, 0, 0.25, 5)
  private steel = M.textured(0x8c9199, 0.38, 0.9, 0.5, 7)
  private dark = M.plain(0x080809, 0.6, 0.2)

  constructor(parent: THREE.Object3D) {
    this.root.name = 'World'
    parent.add(this.root)
  }

  build() {
    this.buildSlab()
    this.buildSurface()
    this.buildBlocks()
    this.buildGatehouses()
    this.buildFurniture()
    this.buildSignals()
    this.buildKiosk()
    this.buildStation()
    this.buildRailings()
  }

  // ───────── 基础图元 ─────────
  boxr(p: THREE.Object3D, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number, m: THREE.Material, shadow = true) {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0), m)
    mesh.position.set((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2)
    mesh.castShadow = shadow
    mesh.receiveShadow = true
    p.add(mesh)
    return mesh
  }
  box(p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, z: number, m: THREE.Material, shadow = true) {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(sx, sy, sz), m)
    mesh.position.set(x, y, z)
    mesh.castShadow = shadow
    mesh.receiveShadow = true
    p.add(mesh)
    return mesh
  }
  cyl(p: THREE.Object3D, rt: number, rb: number, h: number, x: number, y: number, z: number, m: THREE.Material, seg = 14) {
    const mesh = new THREE.Mesh(new THREE.CylinderGeometry(rt, rb, h, seg), m)
    mesh.position.set(x, y, z)
    mesh.castShadow = true
    mesh.receiveShadow = true
    p.add(mesh)
    return mesh
  }
  sphere(p: THREE.Object3D, r: number, x: number, y: number, z: number, m: THREE.Material, sy = 1) {
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(r, 20, 12), m)
    mesh.position.set(x, y, z)
    mesh.scale.y = sy
    mesh.castShadow = true
    mesh.receiveShadow = true
    p.add(mesh)
    return mesh
  }
  point(p: THREE.Object3D, x: number, y: number, z: number, color: THREE.ColorRepresentation, intensity: number, dist: number) {
    const l = new THREE.PointLight(color, intensity, dist, 2)
    l.position.set(x, y, z)
    p.add(l)
    return l
  }

  // ───────── 土层剖面：用实心块拼出站厅/隧道空腔 ─────────
  private buildSlab() {
    const s = M.soil()
    const g = new THREE.Group()
    g.name = 'Slab'
    this.root.add(g)
    const X = SLAB_X
    const b = (x0: number, x1: number, y0: number, y1: number, z0: number, z1: number) => this.boxr(g, x0, x1, y0, y1, z0, z1, s, true)
    b(-X, X, -30, -13, SLAB_Z0, CUT_Z) // 深层土
    // 顶板（带扶梯口）
    b(-X, -24.5, -1.2, 0, SLAB_Z0, CUT_Z)
    b(-17.95, X, -1.2, 0, SLAB_Z0, CUT_Z)
    b(-24.5, -17.95, -1.2, 0, SLAB_Z0, 5.4)
    b(-24.5, -17.95, -1.2, 0, 8.6, CUT_Z)
    // 站厅段两侧：隧道上方实心，隧道高度内只留北侧
    for (const [x0, x1] of [[-X, -34], [34, X]]) {
      b(x0, x1, -7, -1.2, SLAB_Z0, CUT_Z)
      b(x0, x1, -13, -7, SLAB_Z0, -5.2)
    }
    b(-34, 34, -13, -1.2, SLAB_Z0, -7) // 站厅北侧实心
  }

  // ───────── 地表 ─────────
  private buildSurface() {
    const road = M.road()
    this.boxr(this.root, -RS, RS, -0.04, 0.02, AVE_Z0, AVE_Z1, road, false)
    this.boxr(this.root, -CROSS_X, CROSS_X, -0.04, 0.02, SLAB_Z0, AVE_Z0, road, false)
    const pave = M.pavement()
    this.boxr(this.root, -RS, -CROSS_X, -0.04, 0.12, -12.4, AVE_Z0, pave)
    this.boxr(this.root, CROSS_X, RS, -0.04, 0.12, -12.4, AVE_Z0, pave)
    this.boxr(this.root, -9.5, -CROSS_X, -0.04, 0.12, SLAB_Z0, -12.4, pave)
    this.boxr(this.root, CROSS_X, 9.5, -0.04, 0.12, SLAB_Z0, -12.4, pave)
    this.boxr(this.root, -RS, -24.5, -0.04, 0.12, AVE_Z1, CUT_Z, pave)
    this.boxr(this.root, -17.95, RS, -0.04, 0.12, AVE_Z1, CUT_Z, pave)
    this.boxr(this.root, -24.5, -17.95, -0.04, 0.12, AVE_Z1, 5.4, pave)
    this.boxr(this.root, -24.5, -17.95, -0.04, 0.12, 8.6, CUT_Z, pave)
    const curb = M.textured(0x9e9e99, 0.7, 0, 0.4, 9)
    this.boxr(this.root, -RS, -CROSS_X, 0, 0.14, AVE_Z0 - 0.15, AVE_Z0, curb)
    this.boxr(this.root, CROSS_X, RS, 0, 0.14, AVE_Z0 - 0.15, AVE_Z0, curb)
    this.boxr(this.root, -RS, RS, 0, 0.14, AVE_Z1, AVE_Z1 + 0.15, curb)
    this.boxr(this.root, -CROSS_X - 0.15, -CROSS_X, 0, 0.14, SLAB_Z0, AVE_Z0, curb)
    this.boxr(this.root, CROSS_X, CROSS_X + 0.15, 0, 0.14, SLAB_Z0, AVE_Z0, curb)
    const white = M.plain(0x808078, 0.5)
    const yellow = M.plain(0xdba81a, 0.45)
    for (const [a, b] of [[-38, -13], [13, 38]]) {
      this.boxr(this.root, a, b, 0.015, 0.03, AVE_ZC - 0.12, AVE_ZC - 0.05, yellow, false)
      this.boxr(this.root, a, b, 0.015, 0.03, AVE_ZC + 0.05, AVE_ZC + 0.12, yellow, false)
      for (const lz of [AVE_ZC + 3.35, AVE_ZC - 3.35]) {
        for (let x = a; x < b - 3; x += 7) this.boxr(this.root, x, x + 3, 0.015, 0.03, lz - 0.07, lz + 0.07, white, false)
      }
    }
    this.boxr(this.root, -12.9, -12.4, 0.015, 0.03, AVE_ZC, AVE_Z1, white, false)
    this.boxr(this.root, 12.4, 12.9, 0.015, 0.03, AVE_Z0, AVE_ZC, white, false)
    this.boxr(this.root, -CROSS_X, 0, 0.015, 0.03, -10.5, -10.0, white, false)
    for (const cx of [-9.9, 9.9]) {
      for (let z = AVE_Z0 + 0.45; z < AVE_Z1 - 0.3; z += 1) this.boxr(this.root, cx - 1.75, cx + 1.75, 0.015, 0.03, z, z + 0.5, white, false)
    }
    for (let z = -48; z < -14; z += 7) this.boxr(this.root, -0.07, 0.07, 0.015, 0.03, z, z + 3, white, false)
  }

  // ───────── 建筑 ─────────
  private buildBlocks() {
    const B = (x0: number, x1: number, z0: number, z1: number, h: number, front: string, kind: string, title: string, accent: number, seed: number) =>
      this.building(x0, x1, z0, z1, h, front, kind, title, accent, seed)
    B(-38, -29, -26.4, -12.4, 15, 'S', 'brick', 'NOODLE LAB', 0xff5938, 1)
    B(-29, -20, -26.4, -12.4, 36, 'S', 'glass', 'STARTUP HUB', 0x33bfff, 2)
    B(-20, -9.5, -26.4, -12.4, 24, 'S', 'mid', 'VALLEY COFFEE', 0xffb333, 3)
    B(9.5, 19, -26.4, -12.4, 20, 'S', 'mid', 'BYTE BURGER', 0xff4040, 4)
    B(19, 28, -26.4, -12.4, 42, 'S', 'glass', 'CLOUD LABS', 0x9966ff, 5)
    B(28, 38, -26.4, -12.4, 17, 'S', 'brick', 'GARAGE BOOKS', 0x40ff99, 6)
    B(-24, -9.5, -40, -26.4, 46, 'E', 'glass', 'ORBIT AI', 0x4dd9ff, 7)
    B(-38, -24, -40, -26.4, 60, 'X', 'glass', '', 0xffffff, 8)
    B(9.5, 24, -40, -26.4, 52, 'W', 'glass', 'NEXA BANK', 0xffbf4d, 9)
    B(24, 38, -40, -26.4, 64, 'X', 'glass', '', 0xffffff, 10)
    B(-48, -38, -52, -12.4, 28, 'X', 'mid', '', 0xffffff, 11)
    B(-38, -9.5, -52, -40, 36, 'X', 'mid', '', 0xffffff, 12)
    B(38, 48, -52, -12.4, 30, 'X', 'mid', '', 0xffffff, 13)
    B(9.5, 38, -52, -40, 40, 'X', 'mid', '', 0xffffff, 14)
  }

  building(x0: number, x1: number, z0: number, z1: number, h: number, front: string, kind: string, title: string, accent: number, seed: number) {
    const w = x1 - x0, d = z1 - z0
    const fr = new THREE.Group()
    this.root.add(fr)
    let span = w
    switch (front) {
      case 'E': fr.position.set(x1, 0, (z0 + z1) / 2); fr.rotation.y = Math.PI / 2; span = d; break
      case 'W': fr.position.set(x0, 0, (z0 + z1) / 2); fr.rotation.y = -Math.PI / 2; span = d; break
      default: fr.position.set((x0 + x1) / 2, 0, z1)
    }
    const depth = front === 'S' || front === 'X' ? d : w
    const gh = 4.8
    let baseM: THREE.Material
    let up: THREE.MeshStandardMaterial
    if (kind === 'brick') {
      baseM = M.textured(0x6b3326, 0.9, 0, 0.5, 20 + seed)
      up = M.facade({ frame: 0x33191a, tint: 0x28333d, cell: [2.2, 3.4], lit: 0.5, floorY0: gh })
    } else if (kind === 'mid') {
      baseM = M.textured(0x8c8478, 0.85, 0, 0.4, 20 + seed)
      up = M.facade({ frame: 0x808080, tint: 0x1a2933, cell: [2.0, 3.5], lit: 0.4, floorY0: gh })
    } else {
      baseM = M.textured(0x404247, 0.5, 0.3, 0.4, 20 + seed)
      up = M.facade({ frame: 0x0d0f14, tint: 0x172940, cell: [1.6, 3.8], lit: 0.32, floorY0: gh })
    }
    this.box(fr, span, gh, depth, 0, gh / 2, -depth / 2, baseM)
    this.box(fr, span, h - gh, depth, 0, gh + (h - gh) / 2, -depth / 2, up)
    // 立柱与挑檐
    if (front !== 'X') {
      const fin = M.textured(0x1f2126, 0.4, 0.7, 0.4, 33 + seed)
      const nf = Math.floor(span / (kind === 'mid' ? 2.0 : kind === 'brick' ? 2.2 : 1.6))
      for (let i = 0; i <= nf; i++) this.box(fr, 0.14, h - gh, 0.28, -span / 2 + (i * span) / nf, gh + (h - gh) / 2, 0.1, fin)
      for (let fl = 1; fl <= Math.floor((h - gh) / 14); fl++) this.box(fr, span + 0.2, 0.22, 0.45, 0, gh + 14 * fl, 0.15, this.concrete)
    }
    // 屋顶
    this.box(fr, span + 0.2, 0.5, depth + 0.2, 0, h + 0.25, -depth / 2, this.concrete)
    if (h > 30) {
      this.box(fr, span * 0.66, 3.2, depth * 0.66, 0, h + 2.1, -depth / 2, M.facade({ frame: 0x0d0f14, tint: 0x172940, cell: [1.6, 3.2], lit: 0.5, floorY0: 0 }))
      this.cyl(fr, 0.05, 0.08, 6, span * 0.25, h + 6.5, -depth * 0.4, this.steel, 8)
      const bm = M.glow(0xff1a1a, 5)
      const bc = new THREE.Mesh(new THREE.SphereGeometry(0.22, 12, 8), bm)
      bc.position.set(span * 0.25, h + 9.6, -depth * 0.4)
      fr.add(bc)
      this.beacons.push(bc)
    }
    for (let i = 0; i < 3; i++) {
      this.box(fr, span * 0.2, 1.6 + (i % 2), depth * 0.22, (i - 1) * span * 0.28, h + 1.6, -depth / 2, M.textured(0x9a9da3, 0.5, 0.7, 0.6, 30 + i))
    }
    if (front === 'X') return
    // 一楼橱窗、门、雨棚、招牌
    const bays = Math.max(2, Math.floor(span / 3.4))
    const bw = span / bays
    const doorBay = Math.floor(bays / 2)
    const accentC = new THREE.Color(accent)
    const tint = accentC.clone().lerp(new THREE.Color(1.0, 0.78, 0.5), 0.55)
    fr.updateMatrixWorld(true)
    for (let i = 0; i < bays; i++) {
      const cx = -span / 2 + (i + 0.5) * bw
      if (i === doorBay) {
        const dm = new THREE.MeshStandardMaterial({ color: 0x0a0c0f, roughness: 0.1, metalness: 0.1, emissive: tint, emissiveIntensity: 0.9 })
        this.box(fr, 1.6, 3.0, 0.08, cx, 1.5, 0.02, dm)
        this.box(fr, 1.8, 0.05, 0.9, cx, 0.03, 0.45, M.plain(0x0d0d0d, 0.9))
        const out = new THREE.Vector3(cx, 0.12, 0.9).applyMatrix4(fr.matrixWorld)
        const ins = new THREE.Vector3(cx, 0.12, -1.4).applyMatrix4(fr.matrixWorld)
        const face = new THREE.Vector3(0, 0, 1).transformDirection(fr.matrixWorld)
        this.doors.push({ out, inside: ins, face })
      } else {
        const sf = this.box(fr, bw - 0.35, 3.4, 0.06, cx, 2.0, 0.02, M.storefront(tint, seed * 7 + i), false)
        sf.castShadow = false
        this.box(fr, bw - 0.2, 0.5, 0.12, cx, 0.25, 0.04, this.dark)
      }
      this.box(fr, 0.18, gh, 0.22, cx - bw / 2, gh / 2, 0.06, this.steel)
      const aw = this.box(fr, bw - 0.1, 0.08, 1.3, cx, 3.9, 0.65, M.plain(accentC.clone().multiplyScalar(0.55), 0.7))
      aw.rotation.x = THREE.MathUtils.degToRad(10)
    }
    this.box(fr, span, 0.8, 0.3, 0, gh - 0.4, 0.12, M.plain(0x080809, 0.5, 0.3))
    this.box(fr, span * 0.9, 0.06, 0.06, 0, gh - 0.78, 0.3, M.glow(accent, 3.2), false)
    if (title) {
      const lbl = M.labelMesh(title, '#' + new THREE.Color(accent).multiplyScalar(1.0).getHexString(), Math.min(span * 0.8, 7.5))
      lbl.position.set(0, gh - 0.4, 0.31)
      fr.add(lbl)
    }
  }

  // ───────── 隧道口 ─────────
  private buildGatehouses() {
    const m = M.textured(0x5c5e66, 0.8, 0.2, 0.3, 40)
    const inner = M.plain(0x040405, 0.9)
    for (const sg of [-1, 1]) {
      const z0 = -12.4, z1 = CUT_Z
      const x0 = sg > 0 ? 38 : -48, x1 = sg > 0 ? 48 : -38
      this.boxr(this.root, x0, x1, 0, 10, z0, AVE_Z0 - 0.2, m)
      this.boxr(this.root, x0, x1, 0, 10, AVE_Z1 + 0.2, z1, m)
      this.boxr(this.root, x0, x1, 5.4, 10, AVE_Z0 - 0.2, AVE_Z1 + 0.2, m)
      this.boxr(this.root, sg > 0 ? 47 : -48, sg > 0 ? 48 : -47, 0, 5.4, AVE_Z0 - 0.2, AVE_Z1 + 0.2, inner)
      const l = M.labelMesh('PARKING', '#4dccff', 4)
      l.position.set(sg * 37.9, 6.2, -1.7)
      l.rotation.y = sg > 0 ? -Math.PI / 2 : Math.PI / 2
      this.root.add(l)
    }
    this.boxr(this.root, -9.5, -5.7, 0, 10, -52, -40, m)
    this.boxr(this.root, 5.7, 9.5, 0, 10, -52, -40, m)
    this.boxr(this.root, -5.7, 5.7, 5.4, 10, -52, -40, m)
    this.boxr(this.root, -5.7, 5.7, 0, 5.4, -52, -50.5, inner)
  }

  // ───────── 街道设施 ─────────
  lamp(x: number, z: number, dir: number) {
    const p = new THREE.Group()
    p.position.set(x, 0, z)
    this.root.add(p)
    this.cyl(p, 0.06, 0.1, 7, 0, 3.5, 0, this.steel, 10)
    this.box(p, 0.1, 0.1, 2, 0, 7, dir * 1, this.steel)
    this.box(p, 0.45, 0.14, 0.9, 0, 6.92, dir * 1.9, M.glow(0xffbf6b, 6), false)
    this.lampHeads.push(new THREE.Vector3(x, 6.85, z + dir * 1.9))
  }

  tree(x: number, z: number, h: number, seed: number) {
    const p = new THREE.Group()
    p.position.set(x, 0.12, z)
    this.root.add(p)
    const rng = mulberry32(seed)
    const bark = M.textured(0x332419, 0.95, 0, 1.2, 50)
    const trunkH = h * 0.55
    this.cyl(p, 0.1, 0.2, trunkH, 0, trunkH / 2, 0, bark, 10)
    const fol = M.foliage(new THREE.Color(0.06 + 0.04 * rng(), 0.2, 0.05), new THREE.Color(0.26 + 0.1 * rng(), 0.44, 0.1))
    for (let i = 0; i < 5; i++) {
      const ang = (Math.PI * 2 * i) / 5 + rng() * 0.6
      const baseY = trunkH * (0.65 + 0.3 * rng())
      const tip = new THREE.Vector3(Math.cos(ang) * (0.8 + 0.5 * rng()), baseY + 0.7 + 0.7 * rng(), Math.sin(ang) * (0.8 + 0.5 * rng()))
      const from = new THREE.Vector3(0, baseY, 0)
      const len = from.distanceTo(tip)
      const br = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.06, len, 6), bark)
      br.position.copy(from.clone().lerp(tip, 0.5))
      br.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), tip.clone().sub(from).normalize())
      p.add(br)
      for (let k = 0; k < 3; k++) {
        this.sphere(p, 0.55 + 0.3 * rng(), tip.x + (rng() - 0.5) * 0.8, tip.y + (rng() - 0.3) * 0.7, tip.z + (rng() - 0.5) * 0.8, fol, 0.85)
      }
    }
    this.sphere(p, 1.15, 0, trunkH + 1.1, 0, fol, 0.8)
  }

  private buildFurniture() {
    for (const x of [-35, -26, -17, 17, 26, 35]) { this.lamp(x, -9, 1); this.tree(x + 4, -10.6, 5.5, x + 100) }
    for (const x of [-34, -29, -14, 14, 29, 34]) this.lamp(x, 8.2, -1)
    for (const x of [-31, -13, 13, 31]) this.tree(x, 7.6, 5, x + 300)
    for (const z of [-20, -32, -44]) { this.lamp(-8.2, z, 1); this.lamp(8.2, z, 1) }
    const wood = M.textured(0x59381f, 0.8, 0, 1.5, 70)
    for (const x of [-22, -12, 12, 22]) {
      const b = new THREE.Group(); b.position.set(x, 0.12, 6); this.root.add(b)
      this.box(b, 1.8, 0.07, 0.5, 0, 0.5, 0, wood); this.box(b, 1.8, 0.45, 0.07, 0, 0.78, 0.24, wood)
      this.box(b, 0.07, 0.5, 0.45, -0.8, 0.25, 0, this.steel); this.box(b, 0.07, 0.5, 0.45, 0.8, 0.25, 0, this.steel)
    }
    // 数字广告牌
    const adMat = new THREE.ShaderMaterial({
      uniforms: { t: { value: 0 } },
      vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.0); }',
      fragmentShader: `varying vec2 vUv; uniform float t; void main(){
        float w = 0.5 + 0.5 * sin(vUv.x * 9.0 + t * 0.8);
        vec3 c = mix(vec3(0.1, 0.35, 1.0), vec3(1.0, 0.3, 0.7), vUv.y + 0.2 * w);
        gl_FragColor = vec4(c * (1.2 + 0.4 * sin(t * 0.7 + vUv.x * 3.0)), 1.0); }`,
      toneMapped: false,
    })
    ;(this.root.userData.adMat = adMat)
    const scr = new THREE.Mesh(new THREE.BoxGeometry(9, 4.5, 0.4), [this.dark, this.dark, this.dark, this.dark, adMat, this.dark])
    scr.position.set(-14.5, 11.5, -12.2)
    this.root.add(scr)
    const sign = M.labelMesh('SHIP IT.', '#ffffff', 6)
    sign.position.set(-14.5, 11.5, -11.99)
    this.root.add(sign)
    this.point(this.root, -14.5, 11, -9, 0x8073ff, 120, 22)
  }

  // ───────── 红绿灯 ─────────
  /** 灯头：镜片在局部 +z，yaw 决定朝向（朝向来车方向）。 */
  private head(p: THREE.Object3D, x: number, y: number, z: number, yaw: number): SignalHead {
    const h = new THREE.Group(); h.position.set(x, y, z); h.rotation.y = yaw; p.add(h)
    this.box(h, 0.38, 1.1, 0.32, 0, 0, 0, M.plain(0x050505, 0.5, 0.3))
    this.box(h, 0.44, 1.16, 0.06, 0, 0, -0.18, M.plain(0x050505, 0.5, 0.3), false)
    const r = M.glow(0xff0d08, 0), yv = M.glow(0xffa60d, 0), g = M.glow(0x1aff4d, 0)
    ;[[r, 0.34], [yv, 0], [g, -0.34]].forEach(([m, yy]) => {
      const s = this.sphere(h, 0.12, 0, yy as number, 0.14, m as THREE.Material, 0.6)
      s.castShadow = false
      this.box(h, 0.3, 0.03, 0.2, 0, (yy as number) + 0.16, 0.2, M.plain(0x050505, 0.6), false) // 遮阳帽檐
    })
    return { red: r, yel: yv, grn: g }
  }

  /** 悬臂灯杆：杆在路边 (px,pz)，臂指向 (ex,ez)，灯头挂在 heads 的位置，朝向 yaw。 */
  private mast(group: 'ave' | 'cross', px: number, pz: number, ex: number, ez: number, heads: [number, number][], yaw: number) {
    const dx = ex - px, dz = ez - pz, len = Math.hypot(dx, dz)
    this.cyl(this.root, 0.07, 0.1, 5.4, px, 2.8, pz, this.steel, 10)
    const arm = this.box(this.root, len, 0.09, 0.09, (px + ex) / 2, 5.2, (pz + ez) / 2, this.steel)
    arm.rotation.y = Math.atan2(-dz, dx)
    for (const [hx, hz] of heads) this.signalHeads[group].push(this.head(this.root, hx, 4.55, hz, yaw))
  }

  /** 行人灯：立在过街对岸，朝向等待的行人。 */
  private pedPole(x: number, z: number, yaw: number) {
    const pp = new THREE.Group(); pp.position.set(x, 0.12, z); pp.rotation.y = yaw; this.root.add(pp)
    this.cyl(pp, 0.05, 0.06, 2.6, 0, 1.3, 0, this.steel, 8)
    this.box(pp, 0.4, 0.55, 0.14, 0, 2.4, 0, M.plain(0x050505, 0.5, 0.3))
    const stop = M.glow(0xff1a0d, 0), walk = M.glow(0x80ffb3, 0)
    this.box(pp, 0.26, 0.2, 0.04, 0, 2.52, 0.08, stop, false)
    this.box(pp, 0.26, 0.2, 0.04, 0, 2.27, 0.08, walk, false)
    this.pedHeads.push({ walk, stop })
  }

  private buildSignals() {
    const H = Math.PI / 2
    // 大道东行：杆在南侧人行道，臂伸过车道，灯头朝西（迎着来车）
    this.mast('ave', -12.0, AVE_Z1 + 0.5, -12.0, -0.3, [[-12.0, 3.3], [-12.0, 0.2]], -H)
    // 大道西行：杆在北侧人行道，灯头朝东
    this.mast('ave', 12.0, AVE_Z0 - 0.5, 12.0, -3.0, [[12.0, -6.7], [12.0, -3.4]], H)
    // 十字路南行（车从北来）：灯头朝北；两根杆分在东西两侧
    this.mast('cross', -CROSS_X - 0.4, -9.6, -2.3, -9.6, [[-2.75, -9.6], [-4.4, -9.6]], Math.PI)
    this.mast('cross', CROSS_X + 0.4, -9.6, -0.9, -9.6, [[-0.9, -9.6]], Math.PI)
    // 行人灯：站在对岸、面向等待的行人
    for (const cx of [-9.9, 9.9]) {
      this.pedPole(cx - 1.7, AVE_Z0 - 0.3, 0) // 北岸，面朝南（给南岸等候者）
      this.pedPole(cx + 1.7, AVE_Z1 + 0.3, Math.PI) // 南岸，面朝北（给北岸等候者）
    }
  }

  // ───────── 地铁入口亭 ─────────
  private buildKiosk() {
    const k = new THREE.Group(); this.root.add(k)
    const gl = M.glass(0.18, 0x59a1b3)
    for (const cx of [-25.3, -19.2]) for (const cz of [5.3, 8.7]) this.box(k, 0.22, 3.9, 0.22, cx, 2, cz, this.steel)
    this.box(k, 6.4, 0.2, 3.8, -22.25, 4, 7, this.steel)
    this.box(k, 6, 0.05, 3.4, -22.25, 4.14, 7, M.glass(0.5, 0x26384a), false)
    this.box(k, 0.06, 3, 3.4, -25.3, 2, 7, gl, false)
    this.box(k, 6, 3, 0.06, -22.25, 2, 8.7, gl, false)
    this.box(k, 6.0, 4.0, 0.06, -22.25, 2.0, 5.3, gl, true) // 北侧玻璃墙：挡住月光，避免直射进地下一层
    this.box(k, 3.2, 0.7, 0.14, -22.25, 4.55, 5.2, M.glow(0x268cff, 2.6), false)
    const l = M.labelMesh('METRO', '#ffffff', 2.6)
    l.position.set(-22.25, 4.55, 5.28); k.add(l)
    this.point(k, -22.25, 3.2, 7, 0xc7e5ff, 40, 9)
  }

  // ───────── 护栏：扶梯口、站台边缘、站台端头 ─────────
  /** 沿 (x0,z0)→(x1,z1) 的栏杆：立柱 + 扶手 + 中栏 + 踢脚板，在 y0 平面上。 */
  rail(p: THREE.Object3D, x0: number, z0: number, x1: number, z1: number, y0: number, h = 1.05) {
    const len = Math.hypot(x1 - x0, z1 - z0)
    const yaw = Math.atan2(-(z1 - z0), x1 - x0)
    const g = new THREE.Group()
    g.position.set((x0 + x1) / 2, y0, (z0 + z1) / 2)
    g.rotation.y = yaw
    p.add(g)
    const n = Math.max(1, Math.round(len / 1.4))
    for (let i = 0; i <= n; i++) this.cyl(g, 0.03, 0.03, h, -len / 2 + (len * i) / n, h / 2, 0, this.steel, 8)
    this.box(g, len, 0.05, 0.07, 0, h, 0, this.steel)
    this.box(g, len, 0.025, 0.025, 0, h * 0.55, 0, this.steel)
    this.box(g, len, 0.1, 0.03, 0, 0.05, 0, this.steel)
    return g
  }

  private buildRailings() {
    const r = new THREE.Group(); r.name = 'Railings'; this.root.add(r)
    const GY = 0.12
    // 地面扶梯口：北、南两侧（东侧是入口，西侧是入口亭）
    this.rail(r, -24.5, 5.4, -17.95, 5.4, GY)
    this.rail(r, -24.5, 8.6, -17.95, 8.6, GY)
    // 站厅扶梯口：西、北、南三侧，东侧（x>13.5）是入口
    this.rail(r, 1, 5, 13.5, 5, -5.97)
    this.rail(r, 1, 8.7, 13.5, 8.7, -5.97)
    this.rail(r, 1, 5, 1, 8.7, -5.97)
    // 站台尽头：黄黑警示挡板，防止走进隧道
    const hazard = M.plain(0xf2c71a, 0.6)
    for (const sg of [-1, 1]) {
      this.boxr(r, sg * 33 - 0.15, sg * 33 + 0.15, PLAT_TOP, PLAT_TOP + 1.1, 3.6, CUT_Z, this.steel)
      this.boxr(r, sg * 33 - 0.16, sg * 33 + 0.16, PLAT_TOP + 0.55, PLAT_TOP + 0.75, 3.6, CUT_Z, hazard, false)
      this.boxr(r, sg * 33 - 0.15, sg * 33 + 0.15, PLAT_TOP, PLAT_TOP + 1.1, -7, -4.4, this.steel)
    }
    // B 线（过站车）侧：整面固定玻璃屏蔽墙
    const gl = M.glass(0.22, 0x9cc4dd)
    this.box(r, 66, 0.12, 0.2, 0, PLAT_TOP + 2.15, -4.7, this.steel)
    this.box(r, 66, 0.12, 0.2, 0, PLAT_TOP + 0.05, -4.7, this.steel)
    this.box(r, 66, 2.0, 0.04, 0, PLAT_TOP + 1.1, -4.7, gl, false)
    for (let x = -33; x <= 33; x += 3.3) this.box(r, 0.12, 2.2, 0.2, x, PLAT_TOP + 1.1, -4.7, this.steel)
  }

  // ───────── 地下：站厅、站台、轨道、隧道 ─────────
  private buildStation() {
    const s = new THREE.Group(); s.name = 'Station'; this.root.add(s)
    const conc = M.textured(0x8c8c8a, 0.8, 0, 0.3, 80)
    const floor = M.pavement(0, 0.9, 0x8c8f91)
    const plat = M.pavement(0, 0.8, 0x808080)
    this.boxr(s, -34, 1, -6.8, MEZZ_TOP, -7, CUT_Z, conc)
    this.boxr(s, 13.5, 34, -6.8, MEZZ_TOP, -7, CUT_Z, conc)
    this.boxr(s, 1, 13.5, -6.8, MEZZ_TOP, -7, 5, conc)
    this.boxr(s, 1, 13.5, -6.8, MEZZ_TOP, 8.7, CUT_Z, conc)
    this.boxr(s, -34, 1, MEZZ_TOP, MEZZ_TOP + 0.03, -7, CUT_Z, floor, false)
    this.boxr(s, 13.5, 34, MEZZ_TOP, MEZZ_TOP + 0.03, -7, CUT_Z, floor, false)
    this.boxr(s, 1, 13.5, MEZZ_TOP, MEZZ_TOP + 0.03, -7, 5, floor, false)
    this.boxr(s, -33, 33, -13, PLAT_TOP, 3.6, CUT_Z, conc)
    this.boxr(s, -33, 33, PLAT_TOP, PLAT_TOP + 0.02, 3.6, CUT_Z, plat, false)
    this.boxr(s, -33, 33, -13, PLAT_TOP, -7, -4.4, conc)
    this.boxr(s, -33, 33, PLAT_TOP, PLAT_TOP + 0.02, -7, -4.4, plat, false)
    const tact = M.plain(0xf2c71a, 0.6)
    this.boxr(s, -33, 33, PLAT_TOP, PLAT_TOP + 0.04, 3.6, 4.1, tact, false)
    this.boxr(s, -33, 33, PLAT_TOP, PLAT_TOP + 0.04, -4.9, -4.4, tact, false)
    this.boxr(s, -SLAB_X + 1, SLAB_X - 1, -13, -12.75, -4.4, 3.6, M.textured(0x383838, 0.95, 0, 1.5, 90))
    const rail = M.textured(0x808085, 0.35, 0.95, 1, 91)
    for (const tz of [TRACK_A_Z, TRACK_B_Z]) for (const dz of [-0.72, 0.72]) this.boxr(s, -SLAB_X + 1, SLAB_X - 1, -12.75, -12.6, tz + dz - 0.035, tz + dz + 0.035, rail, false)
    const xs: number[] = []
    for (let x = -SLAB_X + 1.5; x < SLAB_X - 1; x += 0.75) xs.push(x)
    const sl = new THREE.InstancedMesh(new THREE.BoxGeometry(0.26, 0.1, 2.3), M.textured(0x4d4d4d, 0.9, 0, 1, 92), xs.length * 2)
    let n = 0
    const mtx = new THREE.Matrix4()
    for (const tz of [TRACK_A_Z, TRACK_B_Z]) for (const x of xs) { mtx.setPosition(x, -12.7, tz); sl.setMatrixAt(n++, mtx) }
    s.add(sl)
    // 站台背墙与站名
    const wall = M.wallTile(0xe0e3e3)
    this.boxr(s, -33, 33, PLAT_TOP, -6.8, -7.05, -6.95, wall, false)
    for (const x of [-8, 10]) { const l = M.labelMesh('VALLEY STATION', '#ffffff', 5); l.position.set(x, -8.8, -6.9); s.add(l) }
    const strip = M.glow(0xcce9ff, 6)
    for (let x = -30; x < 32; x += 4) {
      this.box(s, 2.4, 0.06, 0.28, x, -6.9, 7.2, strip, false)
      this.box(s, 2.4, 0.06, 0.28, x, -6.9, -0.4, strip, false)
    }
    for (let x = -32; x <= 32; x += 4) {
      this.box(s, 2.4, 0.06, 0.3, x, -1.5, 6.3, strip, false)
      this.box(s, 2.4, 0.06, 0.3, x, -1.5, -2.5, strip, false)
    }
    // 少量真实灯光（其余靠发光面 + 泛光）
    for (const x of [-22, 4, 26]) { this.point(s, x, -7.4, 5.5, 0xc7e0ff, 16, 18); this.point(s, x, -2.2, 3.0, 0xd1ebff, 16, 18) }
    for (const x of [-30, -14, 14, 30]) this.box(s, 0.7, 4.8, 0.7, x, -3.6, 0, wall)
    for (const x of [-16, -2, 18]) {
      this.box(s, 2, 0.07, 0.55, x, MEZZ_TOP + 0.5, 1, M.plain(0x333338, 0.5, 0.5))
      this.box(s, 0.08, 0.5, 0.45, x - 0.9, MEZZ_TOP + 0.25, 1, this.steel); this.box(s, 0.08, 0.5, 0.45, x + 0.9, MEZZ_TOP + 0.25, 1, this.steel)
    }
    for (const x of [-19, 8, 21]) {
      this.box(s, 0.9, 1.9, 0.55, x, MEZZ_TOP + 0.95, -4.5, M.textured(0x1f3357, 0.35, 0.6, 0.8, 95))
      this.box(s, 0.6, 0.45, 0.04, x, MEZZ_TOP + 1.35, -4.2, M.glow(0x80d9ff, 2.6), false)
    }
    const lb = (x: number, c: number) => this.box(s, 0.1, 2, 1.4, x, -4.4, -6.9, M.glow(c, 1.4), false)
    lb(-18, 0x1a99ff); lb(-4, 0xff8033); lb(6, 0x1a99ff); lb(18, 0xff8033)
    // 隧道端黑色封堵（列车从这里"驶出黑暗"）
    const plug = new THREE.MeshBasicMaterial({ color: 0x000000 })
    for (const sg of [-1, 1]) this.boxr(s, sg * 205 - 1.5, sg * 205 + 1.5, -13.2, -6.9, -5.3, CUT_Z + 0.6, plug, false)
    this.boxr(s, -SLAB_X, SLAB_X, -7.5, -7.3, -4.8, -4.3, M.plain(0x1f1f21, 0.7, 0.5), false)
  }
}

export function mulberry32(a: number) {
  return () => {
    a |= 0; a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

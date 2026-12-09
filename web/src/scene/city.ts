import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import * as M from './materials'
import { mulberry32 } from './world'
import { Water } from 'three/examples/jsm/objects/Water.js'
import data from '../../data/fidi.json'

interface Bld { h: number; ring: number[][] }
interface St { n: string; lay: string; pts: number[][] }
const D = data as unknown as { buildings: Bld[]; streets: St[] }

/** 2010 年之后才建成、数据里没有的真实地标（坐标取自真实经纬度换算；只收有把握的）。
 *  Salesforce Tower：415 Mission St，37.7897°N 122.3969°W，高约 326 m；平面尺寸为近似值。 */
const TOWERS = [{ name: 'Salesforce Tower', x: 96.8, z: 298.5, h: 326, w: 56, d: 44 }]

/** 旧金山金融区（SF 开放数据 2010 LiDAR 底面与高度）。坐标：x 东，z 南，原点在 Market 街附近。 */
export class SfCity {
  readonly root = new THREE.Group()
  /** 地标：名称 -> 位置，供相机和校验使用（坐标取自真实经纬度） */
  constructor() {
    this.root.name = 'SfCity'
    this.buildGround()
    this.buildWaterfront()
    this.buildStreets()
    this.buildTrees()
    this.buildBuildings()
  }

  private water?: Water
  private land: number[][] = []

  /** 海岸线取 The Embarcadero 街线（真实走向），向海一侧外推 30 m 作为海堤；其东北侧为旧金山湾。 */
  private buildGround() {
    // 两条行车道线段每 4 m 采样一次，后面按主方向分段取最靠海的点
    let line: number[][] = []
    for (const st of D.streets) {
      if (st.n !== 'THE EMBARCADERO') continue
      for (let i = 1; i < st.pts.length; i++) {
        const [ax, az] = st.pts[i - 1], [bx, bz] = st.pts[i]
        const L = Math.hypot(bx - ax, bz - az), n = Math.max(1, Math.ceil(L / 4))
        for (let k = 0; k <= n; k++) line.push([ax + ((bx - ax) * k) / n, az + ((bz - az) * k) / n])
      }
    }
    line.sort((a, b) => b[1] - a[1]) // 自东南向西北
    // The Embarcadero 有上下行两条线，混排会让多边形自交、出现破洞；
    // 沿主方向每 25 m 一段，只保留最靠海（东北）的点，得到单一的海岸链
    {
      const A = line[0], B = line[line.length - 1]
      const ux = B[0] - A[0], uz = B[1] - A[1], ul = Math.hypot(ux, uz)
      const dx = ux / ul, dz = uz / ul
      const sea = (q: number[]) => (q[0] - A[0]) * -dz + (q[1] - A[1]) * dx // 东北侧为正
      const bins = new Map<number, number[]>()
      for (const q of line) {
        const t = Math.round(((q[0] - A[0]) * dx + (q[1] - A[1]) * dz) / 25)
        const o = bins.get(t)
        if (!o || sea(q) > sea(o)) bins.set(t, q)
      }
      line = [...bins.entries()].sort((a, b) => a[0] - b[0]).map((e) => e[1])
      // 三点滑动平均，去掉残留的小折返
      line = line.map((q, i) => {
        if (i === 0 || i === line.length - 1) return q
        return [(line[i - 1][0] + q[0] * 2 + line[i + 1][0]) / 4, (line[i - 1][1] + q[1] * 2 + line[i + 1][1]) / 4]
      })
    }
    const f = line[0], f2 = line[1], l = line[line.length - 1], l2 = line[line.length - 2]
    const nrm = (a: number[], b: number[]) => { const dx = b[0] - a[0], dz = b[1] - a[1], n = Math.hypot(dx, dz) || 1; return [dx / n, dz / n] }
    const d0 = nrm(f2, f), d1 = nrm(l2, l)
    line = [[f[0] + d0[0] * 2200, f[1] + d0[1] * 2200], ...line, [l[0] + d1[0] * 2200, l[1] + d1[1] * 2200]]
    // 外推 30 m 到海一侧（东北：+x，-z）
    const coast = line.map((q, i) => {
      const a = line[Math.max(0, i - 1)], b = line[Math.min(line.length - 1, i + 1)]
      const [tx, tz] = nrm(a, b)
      return [q[0] + tz * 45, q[1] - tx * 45]
    })
    this.land = [...coast, [-3600, coast[coast.length - 1][1]], [-3600, coast[0][1]]]
    // 陆地：整块大平面，在着色器里按到海岸线的有向距离丢弃海一侧的像素。
    // 不用多边形三角化：海岸点稍有折返就会三角化出破洞，露出下面的海水/天空。
    const landM = M.pavement(0, 4, 0x9a978f)
    const pts = coast.slice(0, 64)
    const uC = { value: Array.from({ length: 64 }, (_, i) => new THREE.Vector2(...(pts[Math.min(i, pts.length - 1)] as [number, number]))) }
    const uN = { value: pts.length }
    const prev = landM.onBeforeCompile
    landM.onBeforeCompile = (sh, r) => {
      prev.call(landM, sh, r)
      sh.uniforms.uCoast = uC
      sh.uniforms.uCoastN = uN
      sh.fragmentShader = sh.fragmentShader
        .replace('#include <common>', '#include <common>\nuniform vec2 uCoast[64]; uniform int uCoastN;')
        .replace('#include <clipping_planes_fragment>', `#include <clipping_planes_fragment>
          {
            vec2 p = vWP.xz; float best = 1e9; float side = -1.0;
            for (int i = 1; i < 64; i++) {
              if (i >= uCoastN) break;
              vec2 a = uCoast[i - 1], b = uCoast[i], d = b - a;
              float t = clamp(dot(p - a, d) / max(dot(d, d), 1e-6), 0.0, 1.0);
              float dist = length(p - (a + d * t));
              if (dist < best) { best = dist; side = d.x * (p.y - a.y) - d.y * (p.x - a.x); }
            }
            if (side > 0.0) discard;
          }`)
    }
    landM.customProgramCacheKey = () => 'sf-land-clip'
    const g = new THREE.Mesh(new THREE.PlaneGeometry(9000, 9000), landM)
    g.rotation.x = -Math.PI / 2
    g.receiveShadow = true
    this.root.add(g)

    // 海湾：程序生成的法线贴图 + three 的 Water（反射、菲涅尔、日光高光）
    const N = 256, c = document.createElement('canvas')
    c.width = c.height = N
    const ctx = c.getContext('2d')!
    const img = ctx.createImageData(N, N)
    const waves: [number, number, number, number][] = []
    const r = mulberry32(5)
    for (let k = 0; k < 14; k++) waves.push([1 + Math.floor(r() * 7), 1 + Math.floor(r() * 7), r() * 6.28, 0.5 / (1 + k * 0.4)])
    const hgt = (x: number, y: number) => { let h = 0; for (const [fx, fy, ph, a] of waves) h += Math.sin(((x * fx + y * fy) / N) * 6.2832 + ph) * a; return h }
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
      const dx = hgt(x + 1, y) - hgt(x - 1, y), dy = hgt(x, y + 1) - hgt(x, y - 1)
      const nx = -dx * 3, ny = -dy * 3, nz = 1, l2n = Math.hypot(nx, ny, nz)
      const o = (y * N + x) * 4
      img.data[o] = (nx / l2n * 0.5 + 0.5) * 255; img.data[o + 1] = (ny / l2n * 0.5 + 0.5) * 255; img.data[o + 2] = (nz / l2n * 0.5 + 0.5) * 255; img.data[o + 3] = 255
    }
    ctx.putImageData(img, 0, 0)
    const nt = new THREE.CanvasTexture(c)
    nt.wrapS = nt.wrapT = THREE.RepeatWrapping
    this.water = new Water(new THREE.PlaneGeometry(9000, 9000), {
      textureWidth: 256, textureHeight: 256, waterNormals: nt,
      sunDirection: new THREE.Vector3(-500, 1500, 380).normalize(), sunColor: 0xfff4e4,
      waterColor: 0x138aa6, distortionScale: 2.6, fog: true,
    })
    this.water.rotation.x = -Math.PI / 2
    this.water.position.set(600, -2.6, -500)
    ;(this.water.material as THREE.ShaderMaterial).uniforms.size.value = 10
    this.root.add(this.water)
  }

  /** 海堤 + 码头：码头平台取旧金山宗地数据里的港务局地块（block 99xx，含 Ferry Building、Pier 1/3 等）真实轮廓 */
  private buildWaterfront() {
    const inside = (r: number[][], x: number, z: number) => {
      let c = false
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) if ((r[i][1] > z) !== (r[j][1] > z) && x < ((r[j][0] - r[i][0]) * (z - r[i][1])) / (r[j][1] - r[i][1]) + r[i][0]) c = !c
      return c
    }
    const coast = this.land.slice(0, this.land.length - 2)
    const concrete = M.plain(0x8f8b83, 0.9)
    // 海堤立面：沿海岸线从水下 3 m 到地面
    {
      const pos: number[] = [], idx: number[] = []
      coast.forEach(([x, z], i) => {
        pos.push(x, 0, z, x, -3.2, z)
        if (i) { const k = (i - 1) * 2; idx.push(k, k + 1, k + 2, k + 2, k + 1, k + 3) }
      })
      const g = new THREE.BufferGeometry()
      g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3))
      g.setIndex(idx)
      g.computeVertexNormals()
      const m = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ color: 0x7d7a73, roughness: 0.95, side: THREE.DoubleSide }))
      m.receiveShadow = true
      this.root.add(m)
    }
    // 码头平台（厚 0.9 m）与桩基
    const T = (data as unknown as { port?: number[][][] }).port ?? []
    const decks: THREE.BufferGeometry[] = []
    const piles: [number, number][] = []
    for (const ring of T) {
      const pts = ring.map(([x, z]) => new THREE.Vector2(x, -z))
      if (THREE.ShapeUtils.isClockWise(pts)) pts.reverse()
      const g = new THREE.ExtrudeGeometry(new THREE.Shape(pts), { depth: 0.9, bevelEnabled: false })
      g.rotateX(-Math.PI / 2)
      g.translate(0, -0.885, 0)
      decks.push(g)
      for (let i = 0; i < ring.length; i++) {
        const [ax, az] = ring[i], [bx, bz] = ring[(i + 1) % ring.length]
        const L = Math.hypot(bx - ax, bz - az)
        for (let d = 0; d < L; d += 7) {
          const x = ax + ((bx - ax) * d) / L, z = az + ((bz - az) * d) / L
          if (!inside(this.land, x, z)) piles.push([x, z])
        }
      }
    }
    if (decks.length) {
      const merged = mergeGeometries(decks.map((g) => g.toNonIndexed()), false)!
      const n = merged.getAttribute('normal')
      for (let i = 0; i < n.count; i++) if (!(n.getX(i) ** 2 + n.getY(i) ** 2 + n.getZ(i) ** 2 > 1e-8)) n.setXYZ(i, 0, 1, 0)
      const m = new THREE.Mesh(merged, concrete)
      m.castShadow = m.receiveShadow = true
      this.root.add(m)
    }
    if (piles.length) {
      const im = new THREE.InstancedMesh(new THREE.CylinderGeometry(0.35, 0.4, 2.6, 8), M.plain(0x3d3833, 0.9), piles.length)
      const mt = new THREE.Matrix4()
      piles.forEach(([x, z], i) => im.setMatrixAt(i, mt.makeTranslation(x, -2.2, z)))
      this.root.add(im)
    }
    // 岸边浪花：沿海堤外侧一条半透明白带
    {
      const pos: number[] = [], idx: number[] = []
      coast.forEach(([x, z], i) => {
        const a = coast[Math.max(0, i - 1)], b = coast[Math.min(coast.length - 1, i + 1)]
        let tx = b[0] - a[0], tz = b[1] - a[1]
        const l = Math.hypot(tx, tz) || 1
        tx /= l; tz /= l
        // 海一侧（东北）
        pos.push(x + tz * 0.3, -2.55, z - tx * 0.3, x + tz * 3.5, -2.55, z - tx * 3.5)
        if (i) { const k = (i - 1) * 2; idx.push(k, k + 2, k + 1, k + 1, k + 2, k + 3) }
      })
      const g = new THREE.BufferGeometry()
      g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3))
      g.setIndex(idx)
      g.computeVertexNormals()
      this.root.add(new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: 0xe8f2f4, transparent: true, opacity: 0.45, depthWrite: false, side: THREE.DoubleSide })))
    }
  }

  update(dt: number) {
    if (this.water) (this.water.material as THREE.ShaderMaterial).uniforms.time.value += dt * 0.5
  }

  private buildStreets() {
    const w = (s: St) => (s.n.startsWith('MARKET') ? 26 : s.lay === 'STREETS_PEDESTRI' ? 7 : /ST|AVE|BLVD|WAY/.test(s.n) ? 15 : 9)
    const ribbon = (list: St[], half: (s: St) => number, y: number, uvScale: number) => {
      const pos: number[] = [], idx: number[] = [], uv: number[] = []
      for (const s of list) {
        const hf = half(s)
        const base = pos.length / 3
        let acc = 0
        for (let i = 0; i < s.pts.length; i++) {
          const [x, z] = s.pts[i]
          const a = s.pts[Math.max(0, i - 1)], b = s.pts[Math.min(s.pts.length - 1, i + 1)]
          let dx = b[0] - a[0], dz = b[1] - a[1]
          const l = Math.hypot(dx, dz) || 1
          dx /= l; dz /= l
          if (i) acc += Math.hypot(x - s.pts[i - 1][0], z - s.pts[i - 1][1])
          pos.push(x - dz * hf, y, z + dx * hf, x + dz * hf, y, z - dx * hf)
          uv.push(0, acc / uvScale, 1, acc / uvScale)
          if (i) { const k = base + (i - 1) * 2; idx.push(k, k + 2, k + 1, k + 1, k + 2, k + 3) }
        }
      }
      const geo = new THREE.BufferGeometry()
      geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3))
      geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2))
      geo.setIndex(idx)
      geo.computeVertexNormals()
      return geo
    }
    const streets = D.streets.filter((s) => s.pts.length > 1)
    // 人行道：比车行道宽 3.5 m，略低；车行道盖在上面
    const sw = new THREE.Mesh(ribbon(streets, (s) => w(s) / 2 + 3.5, 0.03, 4), M.pavement(0, 1, 0xb4b0a6))
    sw.receiveShadow = true
    this.root.add(sw)
    const rd = new THREE.Mesh(ribbon(streets, (s) => w(s) / 2, 0.05, 8), M.plain(0x3b3d41, 0.88))
    rd.receiveShadow = true
    this.root.add(rd)

    // 标线：宽街中线虚线 + 路口斑马线
    const mark: THREE.BufferGeometry[] = []
    const quad = (x: number, z: number, ang: number, len: number, wid: number) => {
      const g = new THREE.PlaneGeometry(len, wid)
      g.rotateX(-Math.PI / 2); g.rotateY(-ang); g.translate(x, 0.08, z)
      mark.push(g)
    }
    for (const s of streets) {
      if (w(s) < 15 || s.lay === 'STREETS_PEDESTRI') continue
      for (let i = 1; i < s.pts.length; i++) {
        const [ax, az] = s.pts[i - 1], [bx, bz] = s.pts[i]
        const L = Math.hypot(bx - ax, bz - az)
        const ang = Math.atan2(bz - az, bx - ax)
        for (let d = 12; d < L - 12; d += 9) {
          const t = d / L
          quad(ax + (bx - ax) * t, az + (bz - az) * t, ang, 3.5, 0.22)
        }
      }
    }
    // 路口：端点重合处出现 ≥3 条街段，则沿每条街段在路口外 7 m 画斑马线
    const nodes = new Map<string, { x: number; z: number; ends: { ang: number; w: number }[] }>()
    for (const s of streets) {
      if (s.lay === 'STREETS_PEDESTRI') continue
      for (const e of [0, 1]) {
        const p = e ? s.pts[s.pts.length - 1] : s.pts[0]
        const q = e ? s.pts[s.pts.length - 2] : s.pts[1]
        const key = `${Math.round(p[0] / 4)},${Math.round(p[1] / 4)}`
        const n = nodes.get(key) ?? { x: p[0], z: p[1], ends: [] }
        n.ends.push({ ang: Math.atan2(q[1] - p[1], q[0] - p[0]), w: w(s) })
        nodes.set(key, n)
      }
    }
    for (const n of nodes.values()) {
      if (n.ends.length < 3) continue
      for (const e of n.ends) {
        const cx = n.x + Math.cos(e.ang) * (e.w / 2 + 4), cz = n.z + Math.sin(e.ang) * (e.w / 2 + 4)
        const px = -Math.sin(e.ang), pz = Math.cos(e.ang)
        for (let k = -3; k <= 3; k++) {
          const off = k * (e.w / 8)
          quad(cx + px * off, cz + pz * off, e.ang, 3.2, 0.7)
        }
      }
    }
    if (mark.length) {
      const m = new THREE.Mesh(mergeGeometries(mark, false)!, M.plain(0xe6e2d6, 0.7))
      m.receiveShadow = true
      this.root.add(m)
    }
  }

  private buildTrees() {
    const T = (data as unknown as { trees?: number[][] }).trees ?? []
    const inside = (r: number[][], x: number, z: number) => {
      let c = false
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) if ((r[i][1] > z) !== (r[j][1] > z) && x < ((r[j][0] - r[i][0]) * (z - r[i][1])) / (r[j][1] - r[i][1]) + r[i][0]) c = !c
      return c
    }
    const pts = T.filter(([x, z]) => !D.buildings.some((b) => inside(b.ring, x, z)))
    const rng = mulberry32(21)
    const crown = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 1), M.foliage(0x4b6a3c, 0x7c9456), pts.length)
    const trunk = new THREE.InstancedMesh(new THREE.CylinderGeometry(0.18, 0.28, 1, 6), M.plain(0x4a3d32, 0.9), pts.length)
    const m = new THREE.Matrix4(), q = new THREE.Quaternion(), sc = new THREE.Vector3(), ps = new THREE.Vector3()
    pts.forEach(([x, z], i) => {
      const h = 6 + rng() * 5, r = 2.6 + rng() * 1.8
      ps.set(x, h * 0.62 + 0.3, z); sc.set(r, r * 0.85, r)
      crown.setMatrixAt(i, m.compose(ps, q, sc))
      ps.set(x, h * 0.3, z); sc.set(1, h * 0.6, 1)
      trunk.setMatrixAt(i, m.compose(ps, q, sc))
    })
    for (const mesh of [crown, trunk]) { mesh.castShadow = mesh.receiveShadow = true; this.root.add(mesh) }
  }

  private buildBuildings() {
    const rng = mulberry32(7)
    const roofM = M.plain(0x5b6470, 0.8)
    const kinds = [
      () => M.facade({ frame: 0xf1ead8, tint: 0x4f7897, panel: 0xe6dec8, cell: [2.0, 3.5], lit: 0, base: 4.2, glassMetal: 0.3 }), // 奶油白石材
      () => M.facade({ frame: 0x39424c, tint: 0x264a6a, panel: 0x59636e, cell: [1.6, 3.8], lit: 0, base: 4.2, glassMetal: 0.3 }), // 深蓝黑玻璃幕墙
      () => M.facade({ frame: 0xc4c0b4, tint: 0x4d6c80, panel: 0xb6b3a6, cell: [2.2, 3.4], lit: 0, base: 4.2, glassMetal: 0.3 }), // 水泥灰
      () => M.facade({ frame: 0xc0523c, tint: 0x3f5466, panel: 0xa8604e, cell: [2.4, 3.2], lit: 0, base: 4.2, glassMetal: 0.3 }), // 砖红
    ]
    const mats = kinds.map((k) => k())
    const walls: THREE.BufferGeometry[][] = mats.map(() => [])
    const roofs: THREE.BufferGeometry[] = []
    const equip: THREE.BufferGeometry[] = []
    const inside = (r: number[][], x: number, z: number) => {
      let c = false
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
        if ((r[i][1] > z) !== (r[j][1] > z) && x < ((r[j][0] - r[i][0]) * (z - r[i][1])) / (r[j][1] - r[i][1]) + r[i][0]) c = !c
      }
      return c
    }
    const edgeD = (r: number[][], x: number, z: number) => {
      let m = 1e9
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
        const [ax, az] = r[j], [bx, bz] = r[i]
        const dx = bx - ax, dz = bz - az
        const t = Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz || 1)))
        m = Math.min(m, Math.hypot(x - (ax + t * dx), z - (az + t * dz)))
      }
      return m
    }
    const put = (g: THREE.BufferGeometry, x: number, y: number, z: number, ry = 0) => {
      g.rotateY(ry); g.translate(x, y, z); equip.push(g)
    }
    // 地标处 2010 年的旧建筑（已拆除）移除
    const lm = TOWERS.map((t) => ({ t, ring: [[t.x, t.z]] }))
    const hit = (r: number[][], x: number, z: number) => {
      let c = false
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) if ((r[i][1] > z) !== (r[j][1] > z) && x < ((r[j][0] - r[i][0]) * (z - r[i][1])) / (r[j][1] - r[i][1]) + r[i][0]) c = !c
      return c
    }
    const blds = D.buildings.filter((b) => !lm.some((l) => hit(b.ring, l.t.x, l.t.z)))
    for (const b of blds) {
      const pts = b.ring.map(([x, z]) => new THREE.Vector2(x, -z))
      if (THREE.ShapeUtils.isClockWise(pts)) pts.reverse()
      const sh = new THREE.Shape(pts)
      const g = new THREE.ExtrudeGeometry(sh, { depth: b.h, bevelEnabled: false })
      g.rotateX(-Math.PI / 2) // shape y -> -z，高度沿 +y
      g.translate(0, 0, 0)
      // 侧面与顶面分组：ExtrudeGeometry 的 group0 是顶/底，group1 是侧面
      const side = g.toNonIndexed()
      const grp = side.groups
      const mk = (g0: { start: number; count: number }) => {
        const out = new THREE.BufferGeometry()
        for (const n of ['position', 'normal', 'uv']) {
          const a = side.getAttribute(n)
          out.setAttribute(n, new THREE.BufferAttribute((a.array as Float32Array).slice(g0.start * a.itemSize, (g0.start + g0.count) * a.itemSize), a.itemSize))
        }
        return out
      }
      const r0 = rng()
      const kind = b.h > 120 ? (r0 < 0.6 ? 1 : 0) : r0 < 0.36 ? 0 : r0 < 0.62 ? 2 : r0 < 0.78 ? 1 : 3
      // 屋顶设备：只放在屋面内部、离边缘一定距离处
      {
        let x0 = 1e9, x1 = -1e9, z0 = 1e9, z1 = -1e9
        for (const [x, z] of b.ring) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); z0 = Math.min(z0, z); z1 = Math.max(z1, z) }
        const area = (x1 - x0) * (z1 - z0)
        const spot = (clear: number) => {
          for (let t = 0; t < 12; t++) {
            const x = x0 + rng() * (x1 - x0), z = z0 + rng() * (z1 - z0)
            if (inside(b.ring, x, z) && edgeD(b.ring, x, z) > clear) return [x, z] as const
          }
          return null
        }
        const ry = rng() < 0.5 ? 0 : Math.PI / 2
        if (b.h > 12 && area > 150) {
          const q = spot(3 + Math.sqrt(area) * 0.08)
          if (q) { const w = 4 + rng() * Math.sqrt(area) * 0.12; const hh = 2.6 + rng() * (b.h > 60 ? 5 : 2.5); put(new THREE.BoxGeometry(w, hh, w * (0.6 + rng() * 0.5)), q[0], b.h + hh / 2, q[1], ry) }
        }
        const nAc = Math.min(14, Math.floor(area / 160) + 1)
        for (let k = 0; k < nAc; k++) {
          const q = spot(1.6); if (!q) continue
          const w = 1.4 + rng() * 1.4
          put(new THREE.BoxGeometry(w, 1.0 + rng() * 0.6, 1.1 + rng() * 0.5), q[0], b.h + 0.6, q[1], ry)
        }
        const nVent = Math.min(6, Math.floor(area / 400))
        for (let k = 0; k < nVent; k++) {
          const q = spot(1.2); if (!q) continue
          put(new THREE.CylinderGeometry(0.35, 0.35, 2.2 + rng() * 1.6, 8), q[0], b.h + 1.3, q[1])
        }
        if (b.h > 18 && b.h < 70 && area > 220 && rng() < 0.4) {
          const q = spot(3.5)
          if (q) {
            put(new THREE.CylinderGeometry(2.0, 2.0, 3.6, 14), q[0], b.h + 3.6, q[1])
            put(new THREE.CylinderGeometry(0.18, 0.18, 1.8, 6), q[0] - 1.2, b.h + 0.9, q[1] - 1.2)
            put(new THREE.CylinderGeometry(0.18, 0.18, 1.8, 6), q[0] + 1.2, b.h + 0.9, q[1] + 1.2)
          }
        }
      }
      if (grp[0]) roofs.push(mk(grp[0]))
      if (grp[1]) walls[kind].push(mk(grp[1]))
    }
    // 塔楼：沿 Mission 街方向放置、逐级收分，顶部为收窄的冠部
    for (const t of TOWERS) {
      let ang = 0, best = 1e9
      for (const st of D.streets) {
        if (!st.n.startsWith('MISSION')) continue
        for (let i = 1; i < st.pts.length; i++) {
          const [ax, az] = st.pts[i - 1], [bx, bz] = st.pts[i]
          const d = Math.hypot((ax + bx) / 2 - t.x, (az + bz) / 2 - t.z)
          if (d < best) { best = d; ang = Math.atan2(bz - az, bx - ax) }
        }
      }
      const N = 16
      for (let i = 0; i < N; i++) {
        const k = i / N
        const sc = k < 0.8 ? 1 - 0.1 * k : 0.92 - (k - 0.8) * 2.2
        const hw = (t.w / 2) * sc, hd = (t.d / 2) * sc, c = Math.min(hw, hd) * 0.28
        const ring: [number, number][] = [[-hw + c, -hd], [hw - c, -hd], [hw, -hd + c], [hw, hd - c], [hw - c, hd], [-hw + c, hd], [-hw, hd - c], [-hw, -hd + c]]
        const sh = new THREE.Shape(ring.map(([x, z]) => new THREE.Vector2(x, z)))
        const g = new THREE.ExtrudeGeometry(sh, { depth: t.h / N + 0.02, bevelEnabled: false })
        g.rotateX(-Math.PI / 2) // 挤出方向 +z → +y
        g.rotateY(-ang)
        g.translate(t.x, i * (t.h / N), t.z)
        const ng = g.toNonIndexed()
        const mkp = (g0: { start: number; count: number }) => {
          const out = new THREE.BufferGeometry()
          for (const n of ['position', 'normal', 'uv']) {
            const a = ng.getAttribute(n)
            out.setAttribute(n, new THREE.BufferAttribute((a.array as Float32Array).slice(g0.start * a.itemSize, (g0.start + g0.count) * a.itemSize), a.itemSize))
          }
          return out
        }
        if (ng.groups[1]) walls[1].push(mkp(ng.groups[1]))
        if (ng.groups[0]) roofs.push(mkp(ng.groups[0]))
      }
    }
    const add = (geos: THREE.BufferGeometry[], mat: THREE.Material) => {
      if (!geos.length) return
      const merged = mergeGeometries(geos, false)!
      // 退化三角形（底面数据里的重复点）会产生零长度法线，着色时 normalize(0) 得到 NaN，
      // 泛光把 NaN 扩散成整块黑色，相机移动时一闪一闪。这里统一修正成朝上/朝下。
      const n = merged.getAttribute('normal')
      for (let i = 0; i < n.count; i++) {
        const x = n.getX(i), y = n.getY(i), z = n.getZ(i)
        if (!(x * x + y * y + z * z > 1e-8)) n.setXYZ(i, 0, 1, 0)
      }
      const m = new THREE.Mesh(merged, mat)
      m.castShadow = m.receiveShadow = true
      this.root.add(m)
    }
    walls.forEach((w, i) => add(w, mats[i]))
    add(roofs, roofM)
    add(equip, M.plain(0x6f7377, 0.7, 0.2))
  }
}

import * as THREE from 'three'
import { mergeDirect } from '../scene/merge'

export interface PedModel {
  root: THREE.Group
  body: THREE.Group
  legs: THREE.Object3D[]
  knees: THREE.Object3D[]
  arms: THREE.Object3D[]
  elbows: THREE.Object3D[]
}

const matCache = new Map<number, THREE.MeshStandardMaterial>()
const cm = (c: number, r = 0.8) => {
  const k = c * 10 + Math.round(r * 9)
  let m = matCache.get(k)
  if (!m) { m = new THREE.MeshStandardMaterial({ color: c, roughness: r }); matCache.set(k, m) }
  return m
}
const capCache = new Map<string, THREE.BufferGeometry>()
function caps(p: THREE.Object3D, r: number, h: number, x: number, y: number, z: number, m: THREE.Material, sx = 1, sy = 1, sz = 1) {
  const key = r + ':' + h
  let g = capCache.get(key)
  if (!g) { g = new THREE.CapsuleGeometry(r, Math.max(h - 2 * r, 0.01), 4, 10); capCache.set(key, g) }
  const k = new THREE.Mesh(g, m)
  k.position.set(x, y, z); k.scale.set(sx, sy, sz); k.castShadow = true
  p.add(k)
  return k
}
const boxG = new Map<string, THREE.BufferGeometry>()
function box(p: THREE.Object3D, sx: number, sy: number, sz: number, x: number, y: number, z: number, m: THREE.Material) {
  const key = `${sx},${sy},${sz}`
  let g = boxG.get(key)
  if (!g) { g = new THREE.BoxGeometry(sx, sy, sz); boxG.set(key, g) }
  const k = new THREE.Mesh(g, m)
  k.position.set(x, y, z); p.add(k)
}
const sphG = new THREE.SphereGeometry(1, 14, 9)
function sph(p: THREE.Object3D, r: number, x: number, y: number, z: number, m: THREE.Material, sx = 1, sy = 1, sz = 1) {
  const k = new THREE.Mesh(sphG, m)
  k.position.set(x, y, z); k.scale.set(r * sx, r * sy, r * sz); k.castShadow = true
  p.add(k)
}
const pick = <T,>(a: T[], rng: () => number) => a[Math.floor(rng() * a.length)]

/** 朝 +x，腿臂绕 z 轴摆动。 */
export function buildPed(rng: () => number): PedModel {
  const skin = pick([0xf2c7a6, 0xd19e75, 0x946647, 0x613f2e, 0xe6b894], rng)
  const shirt = pick([0x1a1f33, 0x8c1f1f, 0x264d73, 0xd9d9d1, 0x333338, 0xd98021, 0x2e6640, 0x998ccc, 0x4d4d57], rng)
  const pant = pick([0x1f212e, 0x333338, 0x4d402e, 0x141419, 0x405280], rng)
  const hair = pick([0x0d0a08, 0x40260f, 0x8c6633, 0x1f1a1a, 0x999999], rng)
  const female = rng() < 0.45, coat = rng() < 0.4
  const dress = female && rng() < 0.4
  const root = new THREE.Group(), body = new THREE.Group()
  body.scale.setScalar((0.93 + rng() * 0.14) * (female ? 0.96 : 1))
  root.add(body)
  const pantM = cm(pant, 0.85), shirtM = cm(shirt, 0.8)
  const coatM = cm(new THREE.Color(shirt).multiplyScalar(0.7).getHex(), 0.85)
  const skinM = cm(skin, 0.55), shoeM = cm(0x0d0d0e, 0.45)
  const legs: THREE.Object3D[] = [], knees: THREE.Object3D[] = []
  for (const z of [-0.095, 0.095]) {
    const hip = new THREE.Group(); hip.position.set(0, 0.93, z); body.add(hip)
    const lm = dress ? skinM : pantM
    caps(hip, 0.078, 0.46, 0, -0.2, 0, lm, 1, 1, 0.95)
    const knee = new THREE.Group(); knee.position.set(0, -0.43, 0); hip.add(knee)
    caps(knee, 0.062, 0.46, 0, -0.2, 0, lm, 1, 1, 0.95)
    const foot = new THREE.Group(); foot.position.set(0, -0.43, 0); knee.add(foot)
    box(foot, 0.27, 0.075, 0.105, 0.06, -0.035, 0, shoeM)
    legs.push(hip); knees.push(knee)
  }
  caps(body, 0.165, 0.2, 0, 0.98, 0, dress ? shirtM : pantM, 0.75, 1, female ? 1.3 : 1.2)
  const chest = new THREE.Mesh(new THREE.CylinderGeometry(female ? 0.15 : 0.17, female ? 0.12 : 0.135, 0.5, 14), coat ? coatM : shirtM)
  chest.position.set(0, 1.28, 0); chest.scale.set(0.72, 1, female ? 1.3 : 1.45); chest.castShadow = true
  body.add(chest)
  if (coat || dress) {
    const sk = new THREE.Mesh(new THREE.CylinderGeometry(coat ? 0.14 : 0.13, coat ? 0.2 : 0.23, coat ? 0.4 : 0.42, 14), coat ? coatM : shirtM)
    sk.position.set(0, coat ? 0.88 : 0.78, 0); sk.scale.set(coat ? 0.75 : 0.9, 1, coat ? 1.35 : 1.15); sk.castShadow = true
    body.add(sk)
  }
  caps(body, 0.05, 0.14, 0, 1.56, 0, skinM)
  const arms: THREE.Object3D[] = [], elbows: THREE.Object3D[] = []
  for (const z of [-0.235, 0.235]) {
    const sh = new THREE.Group(); sh.position.set(0, 1.49, z); body.add(sh)
    caps(sh, 0.05, 0.3, 0, -0.12, 0, coat ? coatM : shirtM)
    const el = new THREE.Group(); el.position.set(0, -0.28, 0); sh.add(el)
    caps(el, 0.042, 0.3, 0, -0.12, 0, coat ? coatM : rng() < 0.3 ? skinM : shirtM)
    sph(el, 0.045, 0, -0.3, 0, skinM)
    arms.push(sh); elbows.push(el)
  }
  sph(body, 0.105, 0.012, 1.7, 0, skinM, 0.95, 1, 0.88)
  sph(body, 0.113, -0.02, 1.745, 0, cm(hair, 0.7), 1, 0.9, 0.95)
  if (female && rng() < 0.6) caps(body, 0.075, 0.3, -0.08, 1.6, 0, cm(hair, 0.7), 0.7, 1, 1.1)
  const bag = rng()
  if (bag < 0.3) box(body, 0.14, 0.36, 0.3, -0.2, 1.25, 0, cm(0x141419, 0.7))
  else if (bag < 0.5) box(body, 0.12, 0.22, 0.3, 0, 0.92, 0.36, cm(0x59331a, 0.6))
  mergeDirect(body) // 躯干、头、发、包等不动的部件按材质合并
  return { root, body, legs, knees, arms, elbows }
}

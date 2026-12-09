import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'

function usable(m: THREE.Object3D): m is THREE.Mesh {
  const me = m as THREE.Mesh
  if (!me.isMesh || (me as unknown as THREE.InstancedMesh).isInstancedMesh) return false
  if (Array.isArray(me.material) || me.userData.keep) return false
  const g = me.geometry
  return !!g.index && !!g.getAttribute('position') && !!g.getAttribute('normal') && !!g.getAttribute('uv')
}

/** 把 root 下所有静态网格按（材质、投影设置）合并成少量大网格，几何变换烘焙进顶点。
 *  需要整棵树不再动：随后移动 root 以外的对象不受影响。 */
export function mergeStatic(root: THREE.Object3D): { before: number; after: number } {
  root.updateWorldMatrix(true, true)
  const inv = new THREE.Matrix4().copy(root.matrixWorld).invert()
  const buckets = new Map<string, { mat: THREE.Material; cast: boolean; recv: boolean; geos: THREE.BufferGeometry[] }>()
  const victims: THREE.Mesh[] = []
  root.traverse((o) => {
    if (o === root || !usable(o)) return
    // 不可见子树中的网格也跳过
    const key = `${(o.material as THREE.Material).uuid}|${o.castShadow ? 1 : 0}${o.receiveShadow ? 1 : 0}|${o.renderOrder}`
    let b = buckets.get(key)
    if (!b) { b = { mat: o.material as THREE.Material, cast: o.castShadow, recv: o.receiveShadow, geos: [] }; buckets.set(key, b) }
    const g = o.geometry.clone()
    g.applyMatrix4(new THREE.Matrix4().multiplyMatrices(inv, o.matrixWorld))
    b.geos.push(g)
    victims.push(o)
  })
  for (const v of victims) v.removeFromParent()
  for (const b of buckets.values()) {
    // 单个网格顶点数不超过 65535 时用 16 位索引，超出则 three 自动用 32 位
    const merged = mergeGeometries(b.geos, false)
    b.geos.forEach((g) => g.dispose())
    if (!merged) continue
    const m = new THREE.Mesh(merged, b.mat)
    m.castShadow = b.cast
    m.receiveShadow = b.recv
    root.add(m)
  }
  return { before: victims.length, after: buckets.size }
}

/** 只合并某个节点下直属的网格（用于行人躯干等“身体不动”的部件） */
export function mergeDirect(parent: THREE.Object3D) {
  const buckets = new Map<THREE.Material, { cast: boolean; geos: THREE.BufferGeometry[] }>()
  const victims: THREE.Mesh[] = []
  for (const c of parent.children) {
    if (!usable(c)) continue
    c.updateMatrix()
    const b = buckets.get(c.material as THREE.Material) ?? { cast: c.castShadow, geos: [] }
    const g = c.geometry.clone()
    g.applyMatrix4(c.matrix)
    b.geos.push(g)
    buckets.set(c.material as THREE.Material, b)
    victims.push(c)
  }
  for (const v of victims) v.removeFromParent()
  for (const [mat, b] of buckets) {
    const merged = mergeGeometries(b.geos, false)
    b.geos.forEach((g) => g.dispose())
    if (!merged) continue
    const m = new THREE.Mesh(merged, mat)
    m.castShadow = b.cast
    parent.add(m)
  }
}

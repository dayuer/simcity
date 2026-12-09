import * as THREE from 'three'

/** 夜空渐变背景 + 用于玻璃/湿路面反射的 PMREM 环境贴图（全部代码生成） */
export function buildEnvironment(scene: THREE.Scene, renderer: THREE.WebGLRenderer) {
  const pm = new THREE.PMREMGenerator(renderer)
  const sky = (stops: [number, string][], lamps: boolean) => {
    const c = document.createElement('canvas')
    c.width = 8; c.height = 512
    const g = c.getContext('2d')!
    const grad = g.createLinearGradient(0, 0, 0, 512)
    for (const [o, col] of stops) grad.addColorStop(o, col)
    g.fillStyle = grad; g.fillRect(0, 0, 8, 512)
    const tex = new THREE.CanvasTexture(c)
    tex.colorSpace = THREE.SRGBColorSpace
    const sc = new THREE.Scene()
    sc.add(new THREE.Mesh(new THREE.SphereGeometry(100, 32, 16), new THREE.MeshBasicMaterial({ map: tex, side: THREE.BackSide })))
    if (lamps) for (let i = 0; i < 40; i++) {
      const m = new THREE.Mesh(new THREE.SphereGeometry(1.6, 6, 4), new THREE.MeshBasicMaterial({ color: new THREE.Color().setHSL(0.08 + 0.5 * Math.random() * Math.random(), 0.8, 0.5).multiplyScalar(6) }))
      const a = Math.random() * Math.PI * 2
      m.position.set(Math.cos(a) * 70, -4 + Math.random() * 14, Math.sin(a) * 70)
      sc.add(m)
    }
    return { bg: tex, env: pm.fromScene(sc, 0.02).texture }
  }
  const night = sky([[0, '#04070f'], [0.45, '#141b2e'], [0.5, '#2a3350'], [0.55, '#10141f'], [1, '#05060a']], true)
  const day = sky([[0, '#2f6fc0'], [0.3, '#5d9be0'], [0.46, '#a9cdf0'], [0.5, '#e4eef6'], [0.52, '#9aa0a4'], [1, '#6e7072']], false) // 正午晴空
  const setDay = (d: boolean) => {
    const s = d ? day : night
    scene.background = s.bg
    scene.environment = s.env
  }
  setDay(false)
  scene.environmentIntensity = 0.4
  scene.backgroundIntensity = 1
  scene.fog = new THREE.FogExp2(0x0b1020, 0.0035)

  const hemi = new THREE.HemisphereLight(0x4a5a90, 0x0a0c14, 0.3)
  scene.add(hemi)
  const moon = new THREE.DirectionalLight(0x8ea8ff, 1.3)
  moon.position.set(30, 70, -60)
  moon.castShadow = true
  moon.shadow.mapSize.set(4096, 4096)
  moon.shadow.bias = -0.0004
  moon.shadow.normalBias = 0.06
  Object.assign(moon.shadow.camera, { left: -75, right: 75, top: 75, bottom: -75, near: 10, far: 220 })
  scene.add(moon)
  // 剖切面补光：只为让土层剖面可读（从南侧、仅较低强度）
  const fill = new THREE.DirectionalLight(0xb3c7ff, 0.3)
  fill.position.set(0, 12, 80)
  scene.add(fill)
  return { hemi, moon, fill, setDay }
}

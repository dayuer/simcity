import * as THREE from 'three'
import { CinemaCamera } from './camera/cinema-camera'
import { mergeStatic } from './scene/merge'
import { SfCity } from './scene/city'
import { CityTraffic } from './scene/city-traffic'
import { Post } from './scene/post'
import { StreetWorld } from './scene/world'
import { buildEnvironment } from './scene/environment'
import { Signals } from './sim/signals'
import { Vehicles } from './sim/vehicles'
import { People } from './sim/people'
import { Escalator } from './scene/escalator'
import { FareGate } from './scene/gate'
import { MetroTrain } from './scene/train'
import { PlatformDoors } from './scene/psd'
import { loadEngine } from './engine/daijia'

const hud = document.getElementById('hud')!
const renderer = new THREE.WebGLRenderer({ antialias: true })
renderer.setPixelRatio(Math.min(devicePixelRatio, 2))
renderer.setSize(innerWidth, innerHeight)
renderer.shadowMap.enabled = true
renderer.shadowMap.type = THREE.PCFSoftShadowMap
renderer.shadowMap.autoUpdate = false // 阴影隔帧更新，车和行人速度慢，肉眼看不出
renderer.toneMapping = THREE.ACESFilmicToneMapping
renderer.toneMappingExposure = 1.55
document.body.appendChild(renderer.domElement)
let glLost = ''
renderer.domElement.addEventListener('webglcontextlost', (e) => { e.preventDefault(); glLost = ' · WebGL 上下文丢失' })
renderer.domElement.addEventListener('webglcontextrestored', () => { glLost = ' · WebGL 已恢复，请刷新' })

const scene = new THREE.Scene()
const env = buildEnvironment(scene, renderer)
const nEnv = scene.children.length
const world = new StreetWorld(scene)
world.build()
const mstat = mergeStatic(world.root)
console.info(`静态合批：${mstat.before} 个网格 → ${mstat.after} 个`)
const signals = new Signals(world)
const vehicles = new Vehicles(scene, signals)
const V3 = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z)
const escs = [
  new Escalator(scene, V3(-19, 0.12, 6.1), V3(-28.4, -5.97, 6.1), true),
  new Escalator(scene, V3(-19, 0.12, 7.6), V3(-28.4, -5.97, 7.6), false),
  new Escalator(scene, V3(13, -5.97, 6.0), V3(4.1, -11.76, 6.0), true),
  new Escalator(scene, V3(13, -5.97, 7.5), V3(4.1, -11.76, 7.5), false),
]
const gates = [[3.6, 0], [5.1, 0], [6.6, Math.PI], [8.1, Math.PI]].map(([z, r]) => new FareGate(scene, V3(-8, -5.97, z), r))
const trainA = new MetroTrain(scene, 1.4, 1, true, 1)
trainA.startIn('arrive', -70, 13)
const psd = new PlatformDoors(scene, trainA)
const trainB = new MetroTrain(scene, -2.2, -1, false, 2)
trainB.timer = 6
const people = new People(scene, world, signals, { dn1: escs[0], up1: escs[1], dn2: escs[2], up2: escs[3], gatesE: [gates[0], gates[1]], gatesW: [gates[2], gates[3]], train: trainA })
people.vehicles = vehicles
// 默认旧金山金融区满幅城市；按 V 切回地铁剖面
const sectionNodes = scene.children.slice(nEnv)
const city = new SfCity()
scene.add(city.root)
const cityTraffic = new CityTraffic()
city.root.add(cityTraffic.root)
const cam = new CinemaCamera(renderer.domElement, innerWidth / innerHeight)
const qp = new URLSearchParams(location.search).get('post')
const post = new Post(renderer, scene, cam.camera, qp === 'off' || qp === 'low' ? qp : 'high')
let cityMode = true
let shadowTick = 0
function setMode(c: boolean) {
  cityMode = c
  city.root.visible = c
  for (const n of sectionNodes) n.visible = !c
  ;(scene.fog as THREE.FogExp2).density = c ? 0.00009 : 0.0035
  cam.camera.near = c ? 200 : 0.1
  cam.camera.far = c ? 14000 : 600
  shadowTick = 0
  cam.camera.fov = c ? 14 : 38
  cam.camera.updateProjectionMatrix()
  cam.lim = c ? { dMin: 900, dMax: 2600, x0: -150, x1: 380, z0: -380, z1: 120 } : { dMin: 9, dMax: 260, x0: -60, x1: 60, z0: -50, z1: 20 }
  // 黄昏到蓝调：低角度暖冷对比光，大范围阴影
  const sun = env.moon
  env.setDay(c)
  post.setCity(c)
  if (c) {
    sun.color.set(0xfff4e4); sun.intensity = 4.4
    sun.position.set(-500, 1500, 380)
    sun.shadow.camera.left = -900; sun.shadow.camera.right = 900; sun.shadow.camera.top = 900; sun.shadow.camera.bottom = -900
    sun.shadow.camera.near = 100; sun.shadow.camera.far = 4200
    sun.shadow.normalBias = 0.9; sun.shadow.bias = -0.0008
    sun.shadow.camera.updateProjectionMatrix()
    env.hemi.color.set(0xa8c8f0); env.hemi.groundColor.set(0x8a8478); env.hemi.intensity = 0.9
    env.fill.color.set(0xc8dcff); env.fill.intensity = 0.5; env.fill.position.set(900, 500, -700)
    scene.fog!.color.set(0xb9d0e8)
    scene.environmentIntensity = 0.75
    renderer.toneMappingExposure = 1.05
  } else {
    sun.color.set(0x8ea8ff); sun.intensity = 1.3; sun.position.set(30, 70, -60)
    sun.shadow.camera.left = -75; sun.shadow.camera.right = 75; sun.shadow.camera.top = 75; sun.shadow.camera.bottom = -75
    sun.shadow.camera.near = 10; sun.shadow.camera.far = 220
    sun.shadow.normalBias = 0.06; sun.shadow.bias = -0.0004
    sun.shadow.camera.updateProjectionMatrix()
    env.hemi.color.set(0x4a5a90); env.hemi.groundColor.set(0x0a0c14); env.hemi.intensity = 0.3
    env.fill.color.set(0xb3c7ff); env.fill.intensity = 0.3; env.fill.position.set(0, 12, 80)
    scene.fog!.color.set(0x0b1020)
    scene.environmentIntensity = 0.4
    renderer.toneMappingExposure = 1.55
  }
  renderer.shadowMap.needsUpdate = true
  if (c) { cam.setView(new THREE.Vector3(150, 30, -130), 2200, -32, 46); cam.autoEnabled = false }
  else cam.autoEnabled = true
}
addEventListener('keydown', (e) => { if (e.key === 'p') post.cycle(); if (e.key === 'v') setMode(!cityMode) })
if (import.meta.env.DEV) (window as unknown as Record<string, unknown>).__sim = { people, trainA, renderer, scene, post, cam, vehicles, signals, cityTraffic }
setMode(new URLSearchParams(location.search).get('mode') !== 'section')
for (const a of new URLSearchParams(location.search).getAll('cam')) { const v = a.split(',').map(Number); cam.setView(new THREE.Vector3(v[0], v[1], v[2]), v[3], v[4], v[5]); cam.autoEnabled = false }

addEventListener('resize', () => {
  renderer.setSize(innerWidth, innerHeight)
  post.setSize(innerWidth, innerHeight)
  cam.camera.aspect = innerWidth / innerHeight
  cam.camera.updateProjectionMatrix()
})

let engineInfo = '引擎未加载（运行 npm run wasm）'
loadEngine().then((e) => { engineInfo = `Rust/WASM 引擎就绪 · 每晚 ${e.ticksPerNight} tick · 配置 ${e.configHash.slice(0, 8)}` }).catch(() => {})

// 动态分辨率：帧率低于目标就降像素比，富余就升回去（?res=fixed 关闭，?fps= 改目标）
const sp = new URLSearchParams(location.search)
const maxPR = Number(sp.get('pr')) || Math.min(devicePixelRatio, 1.25) // ?pr=3 可在 720p 窗口里模拟 4K 输出
let curPR = maxPR
const targetFps = Number(sp.get('fps')) || 60
const adaptive = sp.get('res') === 'auto' // 默认固定分辨率：运行中改缓冲尺寸会重建渲染目标，在部分 GPU 上会出现黑块/闪烁；?res=auto 才开启
post.setPixelRatio(curPR)
let adaptT = 0, adaptFrames = 0, adaptCool = 3, badWin = 0, goodWin = 0, adaptSince = 0, prLevel = 0
const PR_STEPS = [1, 0.85, 0.72, 0.6]
function setPR() { curPR = maxPR * PR_STEPS[prLevel]; post.setPixelRatio(curPR) }
let prev = performance.now(), acc = 0, frames = 0
renderer.setAnimationLoop((t) => {
  const dt = Math.min((t - prev) / 1000, 0.05)
  prev = t
  signals.update(dt)
  vehicles.update(dt)
  trainA.tick(dt)
  psd.tick()
  trainB.tick(dt)
  people.update(dt)
  for (const e of escs) e.tick(dt)
  for (const g of gates) g.tick(dt)
  if (cityMode) {
    cityTraffic.update(dt); city.update(dt)
    // 近远平面随距离收紧：深度精度提高后，共面的路面/人行道/标线不再闪烁
    const n = Math.max(40, cam.dist * 0.35), f = cam.dist * 4 + 1500
    if (Math.abs(n - cam.camera.near) > cam.camera.near * 0.08) { cam.camera.near = n; cam.camera.far = f; cam.camera.updateProjectionMatrix() }
  }
  cam.update(dt)
  const ad = world.root.userData.adMat as THREE.ShaderMaterial | undefined
  if (ad) ad.uniforms.t.value = t / 1000
  renderer.shadowMap.needsUpdate = cityMode ? shadowTick++ < 6 : (shadowTick++ & 1) === 0 // 城市模式阴影是静态的：只在进入时刷新几帧，避免阴影图更新时整片像素跳变
  post.render(t / 1000, cam.dist)
  acc += dt; frames++
  adaptT += dt; adaptFrames++
  if (adaptive && adaptT > 2) {
    // 动态分辨率：量化成 4 档，降档需连续两个 2 s 窗口都低于 80% 目标帧率，升档需连续五个窗口高于 160% 且距上次切换 ≥ 40 s，
    // 避免来回切换造成的整屏跳变（切换一次会重建后期缓冲，肉眼可见）
    const f = adaptFrames / adaptT
    adaptT = adaptFrames = 0
    adaptSince += 2
    if (adaptCool > 0) adaptCool--
    else {
      badWin = f < targetFps * 0.8 ? badWin + 1 : 0
      goodWin = f > targetFps * 1.6 ? goodWin + 1 : 0
      if (badWin >= 2 && prLevel < PR_STEPS.length - 1) { prLevel++; badWin = 0; adaptSince = 0; setPR() }
      else if (goodWin >= 5 && prLevel > 0 && adaptSince >= 40) { prLevel--; goodWin = 0; adaptSince = 0; setPR() }
    }
  }
  if (acc > 0.5) { hud.textContent = `${Math.round(frames / acc)} fps · ${renderer.domElement.width}×${renderer.domElement.height} · 车 ${vehicles.cars.length} · 人 ${people.peds.length} · ${engineInfo}${glLost} · 纹理 ${renderer.info.memory.textures} 几何 ${renderer.info.memory.geometries}`; acc = frames = 0 }
})

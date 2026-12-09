import * as THREE from 'three'

/** 电影镜头：拖拽 360° 环绕（带惯性）、滚轮/双指缩放、右键平移，闲置后缓慢自动环绕。
 *  由 legacy/godot 的 CinemaCam 移植而来。 */
export class CinemaCamera {
  readonly camera: THREE.PerspectiveCamera
  target = new THREE.Vector3(-6, -4, 0)
  yaw = -26
  elev = 19
  dist = 66
  autoEnabled = true
  idleDelay = 4

  private tTarget = this.target.clone()
  private tYaw = this.yaw
  private tElev = this.elev
  private tDist = this.dist
  private velYaw = 0
  private velElev = 0
  private drag = false
  private pan = false
  private idle = 0
  private auto = 0
  private last = { x: 0, y: 0 }
  private pointers = new Map<number, { x: number; y: number }>()
  private pinch0 = 0

  constructor(private el: HTMLElement, aspect: number) {
    this.camera = new THREE.PerspectiveCamera(36, aspect, 0.15, 900)
    el.addEventListener('pointerdown', this.onDown)
    el.addEventListener('pointermove', this.onMove)
    addEventListener('pointerup', this.onUp)
    el.addEventListener('wheel', this.onWheel, { passive: false })
    el.addEventListener('contextmenu', (e) => e.preventDefault())
    this.apply()
  }

  /** 缩放与平移范围；城市模式会改大 */
  lim = { dMin: 9, dMax: 260, x0: -60, x1: 60, z0: -50, z1: 20 }

  setView(t: THREE.Vector3, d: number, yaw: number, elev: number) {
    this.target.copy(t); this.tTarget.copy(t)
    this.dist = this.tDist = d
    this.yaw = this.tYaw = yaw
    this.elev = this.tElev = elev
    this.apply()
  }

  private onDown = (e: PointerEvent) => {
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
    this.el.setPointerCapture(e.pointerId)
    this.last = { x: e.clientX, y: e.clientY }
    this.pan = e.button === 2 || e.button === 1
    this.drag = !this.pan
    this.velYaw = this.velElev = 0
    this.pinch0 = 0
    this.idle = 0
  }

  private onMove = (e: PointerEvent) => {
    if (!this.pointers.has(e.pointerId)) return
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
    this.idle = 0
    if (this.pointers.size >= 2) {
      const [a, b] = [...this.pointers.values()]
      const d = Math.hypot(a.x - b.x, a.y - b.y)
      if (this.pinch0 > 0) this.tDist = clamp(this.tDist * (this.pinch0 / Math.max(d, 1)), this.lim.dMin, this.lim.dMax)
      this.pinch0 = d
      return
    }
    const dx = e.clientX - this.last.x
    const dy = e.clientY - this.last.y
    this.last = { x: e.clientX, y: e.clientY }
    if (this.pan) {
      const s = this.dist * 0.0016
      const y = THREE.MathUtils.degToRad(this.tYaw)
      this.tTarget.x += (-Math.cos(y) * dx - Math.sin(y) * dy) * s
      this.tTarget.z += (Math.sin(y) * dx - Math.cos(y) * dy) * s
      this.tTarget.x = clamp(this.tTarget.x, this.lim.x0, this.lim.x1)
      this.tTarget.z = clamp(this.tTarget.z, this.lim.z0, this.lim.z1)
    } else if (this.drag) {
      const dyaw = -dx * 0.22
      const delev = dy * 0.17
      this.tYaw += dyaw
      this.tElev = clamp(this.tElev + delev, 2, 86)
      this.velYaw = THREE.MathUtils.lerp(this.velYaw, dyaw * 60, 0.4)
      this.velElev = THREE.MathUtils.lerp(this.velElev, delev * 60, 0.4)
    }
  }

  private onUp = (e: PointerEvent) => {
    this.pointers.delete(e.pointerId)
    this.pinch0 = 0
    if (this.pointers.size === 0) { this.drag = false; this.pan = false }
  }

  private onWheel = (e: WheelEvent) => {
    e.preventDefault()
    this.tDist = clamp(this.tDist * Math.pow(1.0012, e.deltaY), this.lim.dMin, this.lim.dMax)
    this.idle = 0
  }

  update(dt: number) {
    this.idle += dt
    if (!this.drag) {
      this.tYaw += this.velYaw * dt
      this.tElev = clamp(this.tElev + this.velElev * dt, 2, 86)
      const k = Math.exp(-3.2 * dt)
      this.velYaw *= k; this.velElev *= k
    }
    const want = this.autoEnabled && this.idle > this.idleDelay && !this.drag && !this.pan ? 1 : 0
    this.auto += Math.sign(want - this.auto) * Math.min(Math.abs(want - this.auto), dt / 3)
    const s = this.auto * this.auto * (3 - 2 * this.auto)
    this.tYaw += 3.2 * s * dt
    const f = 1 - Math.exp(-7 * dt)
    this.yaw += (this.tYaw - this.yaw) * f
    this.elev += (this.tElev - this.elev) * f
    this.dist += (this.tDist - this.dist) * (1 - Math.exp(-6 * dt))
    this.target.lerp(this.tTarget, f)
    this.apply()
  }

  private apply() {
    const y = THREE.MathUtils.degToRad(this.yaw)
    const e = THREE.MathUtils.degToRad(this.elev)
    this.camera.position.set(
      this.target.x + Math.sin(y) * Math.cos(e) * this.dist,
      this.target.y + Math.sin(e) * this.dist,
      this.target.z + Math.cos(y) * Math.cos(e) * this.dist,
    )
    this.camera.lookAt(this.target)
  }
}

const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v))

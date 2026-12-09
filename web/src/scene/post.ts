import * as THREE from 'three'
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js'
import { RenderPass } from 'three/examples/jsm/postprocessing/RenderPass.js'
import { GTAOPass } from 'three/examples/jsm/postprocessing/GTAOPass.js'
import { BokehPass } from 'three/examples/jsm/postprocessing/BokehPass.js'
import { UnrealBloomPass } from 'three/examples/jsm/postprocessing/UnrealBloomPass.js'
import { ShaderPass } from 'three/examples/jsm/postprocessing/ShaderPass.js'
import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js'

export type Quality = 'off' | 'low' | 'high'

const GRADE = {
  uniforms: { tDiffuse: { value: null as THREE.Texture | null }, t: { value: 0 }, vig: { value: 0.42 }, grain: { value: 0.025 }, sat: { value: 1 }, shadowTint: { value: new THREE.Vector3(0.9, 1.0, 1.12) }, lightTint: { value: new THREE.Vector3(1.06, 1.0, 0.92) } },
  vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
  fragmentShader: /* glsl */ `
    uniform sampler2D tDiffuse; uniform float t, vig, grain, sat; uniform vec3 shadowTint, lightTint; varying vec2 vUv;
    float h(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
    void main(){
      vec2 c = vUv - 0.5;
      // 轻微色散，越靠边越强
      float ca = dot(c, c) * 0.004;
      vec3 col = vec3(texture2D(tDiffuse, vUv + c * ca).r, texture2D(tDiffuse, vUv).g, texture2D(tDiffuse, vUv - c * ca).b);
      // 调色：暗部偏冷青，亮部偏暖
      float l = dot(col, vec3(0.2126, 0.7152, 0.0722));
      col = mix(col, col * shadowTint, 1.0 - smoothstep(0.0, 0.35, l));
      col = mix(col, col * lightTint, smoothstep(0.5, 2.0, l));
      col = mix(vec3(l), col, sat);
      col *= 1.0 - vig * smoothstep(0.25, 0.85, length(c) * 1.25);
      col += (h(vUv * 1000.0 + fract(t) * 37.0) - 0.5) * grain;
      gl_FragColor = vec4(max(col, 0.0), 1.0);
    }`,
}

/** 后期链：MSAA 场景 → GTAO → 景深 → 泛光 → 调色/暗角/颗粒 → 色调映射输出。 */
export class Post {
  readonly composer: EffectComposer
  private ao: GTAOPass
  private dof: BokehPass
  private bloom: UnrealBloomPass
  private grade: ShaderPass
  quality: Quality

  constructor(private renderer: THREE.WebGLRenderer, scene: THREE.Scene, private camera: THREE.PerspectiveCamera, quality: Quality = 'high') {
    const w = innerWidth, h = innerHeight
    const pr = renderer.getPixelRatio()
    const rt = new THREE.WebGLRenderTarget(w * pr, h * pr, { type: THREE.HalfFloatType, samples: 4 })
    this.composer = new EffectComposer(renderer, rt)
    this.composer.addPass(new RenderPass(scene, camera))
    // NaN/Inf 防护：任何一个坏像素进了泛光都会被扩散成黑块，所以在泛光之前清掉
    this.composer.addPass(new ShaderPass({
      uniforms: { tDiffuse: { value: null } },
      vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
      fragmentShader: 'uniform sampler2D tDiffuse; varying vec2 vUv; void main(){ vec4 c = texture2D(tDiffuse, vUv); bool bad = any(isnan(c)) || any(isinf(c)); gl_FragColor = bad ? vec4(0.0, 0.0, 0.0, 1.0) : min(c, vec4(64.0)); }',
    }))
    this.ao = new GTAOPass(scene, camera, w, h)
    this.ao.updateGtaoMaterial({ radius: 1.4, distanceExponent: 1.4, thickness: 2.2, scale: 1.2, samples: 12, distanceFallOff: 1, screenSpaceRadius: false })
    this.ao.blendIntensity = 1
    // AO 与景深用半分辨率（内部渲染 + 模糊后上采样），省下大头像素开销
    const aoSet = this.ao.setSize.bind(this.ao)
    this.ao.setSize = (w: number, h: number) => aoSet(Math.max(2, Math.ceil(w / 2)), Math.max(2, Math.ceil(h / 2)))
    this.ao.setSize(w * pr, h * pr)
    this.composer.addPass(this.ao)
    this.dof = new BokehPass(scene, camera, { focus: 60, aperture: 0.00016, maxblur: 0.006 })
    this.composer.addPass(this.dof)
    this.bloom = new UnrealBloomPass(new THREE.Vector2(w, h), 0.5, 0.75, 0.9)
    this.composer.addPass(this.bloom)
    this.grade = new ShaderPass(GRADE)
    this.composer.addPass(this.grade)
    this.composer.addPass(new OutputPass())
    this.quality = quality
    this.setQuality(quality)
  }

  setQuality(q: Quality) {
    this.quality = q
    this.ao.enabled = q === 'high' && !this.cityMode // 远景俯视的 AO 半径远小于像素，却要再渲一遍整个场景，城市模式直接关
    this.dof.enabled = q === 'high' && !this.cityMode
    this.bloom.enabled = q !== 'off'
    this.grade.enabled = q !== 'off'
  }

  /** 城市日景：低饱和复古电影调色、全画面清晰（关景深）、胶片颗粒 */
  setCity(on: boolean) {
    const u = this.grade.uniforms as Record<string, { value: number | THREE.Vector3 }>
    u.sat.value = on ? 0.86 : 1
    ;(u.shadowTint.value as THREE.Vector3).set(...(on ? [0.94, 1.0, 1.05] : [0.9, 1.0, 1.12]) as [number, number, number])
    ;(u.lightTint.value as THREE.Vector3).set(...(on ? [1.04, 1.0, 0.95] : [1.06, 1.0, 0.92]) as [number, number, number])
    u.vig.value = on ? 0.28 : 0.42
    u.grain.value = on ? 0.014 : 0.025
    this.cityMode = on
    this.setQuality(this.quality)
  }
  private cityMode = false

  cycle() { const o: Quality[] = ['high', 'low', 'off']; this.setQuality(o[(o.indexOf(this.quality) + 1) % 3]); return this.quality }

  setSize(w: number, h: number) { this.composer.setSize(w, h) }

  /** 动态分辨率：同时改画布与后期缓冲的像素比 */
  setPixelRatio(pr: number) {
    this.renderer.setPixelRatio(pr)
    this.composer.setPixelRatio(pr)
  }

  /** 焦点跟随镜头目标距离 */
  render(t: number, focus: number) {
    ;(this.dof.uniforms as Record<string, { value: number }>)['focus'].value = focus
    this.grade.uniforms.t.value = this.cityMode ? 0 : Math.floor(t * 8) / 8 // 城市模式颗粒完全静止（整屏颗粒随时间变化会被看成闪烁），剧场模式 8 Hz
    this.composer.render()
  }
}

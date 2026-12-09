import * as THREE from 'three'

/** 全部材质由代码生成：基于世界坐标的 GLSL 噪声给 MeshStandardMaterial 打补丁，不依赖任何图片。 */

const GLSL_LIB = /* glsl */ `
float hash21(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float vnoise(vec2 p){
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash21(i), hash21(i + vec2(1,0)), f.x), mix(hash21(i + vec2(0,1)), hash21(i + vec2(1,1)), f.x), f.y);
}
float fbm(vec2 p){
  float a = 0.5, s = 0.0;
  for (int i = 0; i < 4; i++){ s += a * vnoise(p); p = p * 2.03 + 17.0; a *= 0.5; }
  return s;
}
`

interface Patch {
  decl?: string
  color?: string
  rough?: string
  metal?: string
  emissive?: string
  uniforms?: Record<string, { value: unknown }>
}

export function patched(params: THREE.MeshStandardMaterialParameters, p: Patch): THREE.MeshStandardMaterial {
  const m = new THREE.MeshStandardMaterial(params)
  m.onBeforeCompile = (sh) => {
    Object.assign(sh.uniforms, p.uniforms ?? {})
    sh.vertexShader = sh.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vWP;\nvarying vec3 vWN;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvWP = (modelMatrix * vec4(transformed, 1.0)).xyz;\nvWN = normalize(mat3(modelMatrix) * objectNormal);')
    sh.fragmentShader = sh.fragmentShader
      .replace('#include <common>', `#include <common>\nvarying vec3 vWP;\nvarying vec3 vWN;\n${GLSL_LIB}\n${p.decl ?? ''}`)
      .replace('#include <color_fragment>', `#include <color_fragment>\n${p.color ?? ''}`)
      .replace('#include <roughnessmap_fragment>', `#include <roughnessmap_fragment>\n${p.rough ?? ''}`)
      .replace('#include <metalnessmap_fragment>', `#include <metalnessmap_fragment>\n${p.metal ?? ''}`)
      .replace('#include <emissivemap_fragment>', `#include <emissivemap_fragment>\n${p.emissive ?? ''}`)
  }
  m.customProgramCacheKey = () => (p.color ?? '') + (p.rough ?? '') + (p.emissive ?? '') + (p.decl ?? '')
  return m
}

const v3 = (c: THREE.ColorRepresentation) => { const k = new THREE.Color(c); return new THREE.Vector3(k.r, k.g, k.b) }

export function plain(color: THREE.ColorRepresentation, rough = 0.7, metal = 0): THREE.MeshStandardMaterial {
  return new THREE.MeshStandardMaterial({ color, roughness: rough, metalness: metal })
}

export function glow(color: THREE.ColorRepresentation, intensity = 2): THREE.MeshStandardMaterial {
  return new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: intensity, roughness: 0.5 })
}

export function glass(opacity = 0.3, color: THREE.ColorRepresentation = 0x0c141a): THREE.MeshStandardMaterial {
  return new THREE.MeshStandardMaterial({ color, roughness: 0.04, metalness: 0.2, transparent: true, opacity, depthWrite: false })
}

/** 带噪点明暗的 PBR 材质（混凝土、金属、木材等） */
export function textured(color: THREE.ColorRepresentation, rough: number, metal: number, scale: number, seed = 1): THREE.MeshStandardMaterial {
  return patched({ color, roughness: rough, metalness: metal }, {
    uniforms: { uScale: { value: scale }, uSeed: { value: seed } },
    decl: 'uniform float uScale; uniform float uSeed;',
    color: 'vec3 q = vWP * uScale + uSeed; float n1 = fbm(q.xz + q.y * 1.7); diffuseColor.rgb *= 0.72 + 0.56 * n1;',
    rough: 'roughnessFactor = clamp(roughnessFactor * (0.8 + 0.5 * fbm(q.xz * 3.1 + q.y)), 0.04, 1.0);',
  })
}

export function carPaint(color: THREE.ColorRepresentation): THREE.MeshPhysicalMaterial {
  return new THREE.MeshPhysicalMaterial({ color, roughness: 0.32, metalness: 0.35, clearcoat: 1, clearcoatRoughness: 0.06 })
}

export function road(): THREE.MeshStandardMaterial {
  return patched({ color: 0xffffff, roughness: 0.4, metalness: 0 }, {
    color: `
      float wetN = fbm(vWP.xz * 0.07);
      float wet = smoothstep(0.62, 0.74, wetN);
      float n2 = vnoise(vWP.xz * 0.55); float n3 = vnoise(vWP.xz * 2.3);
      vec3 rc = vec3(0.13, 0.135, 0.145) * (0.7 + 0.7 * n2) * (0.9 + 0.2 * n3);
      diffuseColor.rgb = mix(rc, rc * 0.45, wet);`,
    rough: 'roughnessFactor = mix(0.34 + 0.2 * n3, 0.04, wet);',
  })
}

export function pavement(wetOn = 1, tile = 1.2, base: THREE.ColorRepresentation = 0x585856): THREE.MeshStandardMaterial {
  return patched({ color: 0xffffff, roughness: 0.8 }, {
    uniforms: { uWet: { value: wetOn }, uTile: { value: tile }, uBase: { value: v3(base) } },
    decl: 'uniform float uWet; uniform float uTile; uniform vec3 uBase;',
    color: `
      vec2 g = vWP.xz / uTile; vec2 fg = fract(g);
      float line = clamp(step(fg.x, 0.03) + step(fg.y, 0.03), 0.0, 1.0);
      float wn = fbm(vWP.xz * 0.08);
      float pw = smoothstep(0.64, 0.72, wn) * uWet;
      vec3 pc = uBase * (0.8 + 0.5 * vnoise(vWP.xz * 1.1)) * mix(1.0, 0.55, line);
      diffuseColor.rgb = mix(pc, pc * 0.55, pw);`,
    rough: 'roughnessFactor = mix(0.8, 0.12, pw);',
  })
}

export function soil(): THREE.MeshStandardMaterial {
  return patched({ color: 0xffffff, roughness: 0.96 }, {
    decl: 'varying vec3 vWN2;',
    color: `
      vec2 sp = abs(vWN.x) > 0.5 ? vWP.zy : vWP.xy;
      float sn = fbm(sp * 0.06); float sn2 = vnoise(sp * 0.5); float sn3 = vnoise(sp * 2.2);
      float sy = vWP.y + (sn - 0.5) * 0.35;
      vec3 sc;
      if (sy > -0.18) sc = vec3(0.045, 0.045, 0.05);
      else if (sy > -1.25) sc = vec3(0.62, 0.62, 0.6);
      else if (sy > -6.0) sc = vec3(0.30, 0.2, 0.12);
      else if (sy > -14.0) sc = vec3(0.44, 0.3, 0.16);
      else if (sy > -21.0) sc = vec3(0.36, 0.33, 0.28);
      else sc = vec3(0.23, 0.22, 0.21);
      diffuseColor.rgb = sc * (0.62 + 0.7 * sn2) * (0.85 + 0.3 * sn3);`,
  })
}

export function wallTile(base: THREE.ColorRepresentation = 0xd0d4d6, tile: [number, number] = [0.3, 0.6]): THREE.MeshStandardMaterial {
  return patched({ color: 0xffffff, roughness: 0.3 }, {
    uniforms: { uBase: { value: v3(base) }, uTile: { value: new THREE.Vector2(...tile) } },
    decl: 'uniform vec3 uBase; uniform vec2 uTile;',
    color: `
      vec2 tp = abs(vWN.x) > 0.5 ? vWP.zy : (abs(vWN.z) > 0.5 ? vWP.xy : vWP.xz);
      vec2 tf = fract(tp / uTile);
      float tl = clamp(step(tf.x, 0.04) + step(tf.y, 0.04), 0.0, 1.0);
      diffuseColor.rgb = uBase * mix(0.85 + 0.25 * vnoise(tp * 0.8), 0.45, tl);`,
    rough: 'roughnessFactor = mix(0.18, 0.7, tl);',
  })
}

export interface FacadeOpts { frame?: number; tint?: number; cell?: [number, number]; lit?: number; floorY0?: number; panel?: number; base?: number; glassMetal?: number }

export function facade(o: FacadeOpts = {}): THREE.MeshStandardMaterial {
  const u = {
    uFrame: { value: v3(o.frame ?? 0x0f1117) },
    uTint: { value: v3(o.tint ?? 0x1a2a3d) },
    uPanel: { value: v3(o.panel ?? 0x292b30) },
    uCell: { value: new THREE.Vector2(...(o.cell ?? [1.8, 3.6])) },
    uLit: { value: o.lit ?? 0.35 },
    uY0: { value: o.floorY0 ?? 4.8 },
    uBase: { value: o.base ?? 0 },
    uGM: { value: o.glassMetal ?? 0.8 },
  }
  return patched({ color: 0xffffff, roughness: 0.1, metalness: 0.8 }, {
    uniforms: u,
    decl: 'uniform vec3 uFrame; uniform vec3 uTint; uniform vec3 uPanel; uniform vec2 uCell; uniform float uLit; uniform float uY0; uniform float uBase; uniform float uGM;',
    color: `
      bool roof = abs(vWN.y) > 0.5;
      float fu = abs(vWN.x) > 0.5 ? vWP.z : vWP.x;
      vec2 fuv = vec2(fu, vWP.y - uY0) / uCell;
      vec2 ff = fract(fuv); vec2 fid = floor(fuv);
      float mull = step(abs(ff.x - 0.5), 0.012);
      float edge = step(ff.x, 0.045) + step(0.955, ff.x) + step(0.93, ff.y);
      float spandrel = step(ff.y, 0.24);
      float sill = step(abs(ff.y - 0.24), 0.018);
      float fr = clamp(edge + mull + sill, 0.0, 1.0);
      float fh = hash21(fid + vec2(3.0, 5.0));
      float flit = step(1.0 - uLit, fh);
      float side = step(0.5, ff.x);
      float curtain = step(0.55, hash21(fid + side * 7.0 + 11.0));
      vec3 warm = mix(vec3(1.0, 0.72, 0.4), vec3(0.7, 0.86, 1.0), step(0.65, hash21(fid + 7.3)));
      float sky = 0.35 + 0.65 * smoothstep(0.0, 1.0, ff.y);
      vec3 glassC = uTint * (0.5 + 0.6 * hash21(fid)) + mix(vec3(0.03, 0.04, 0.08), vec3(0.2, 0.26, 0.42), sky) * 0.6;
      vec3 room = warm * (0.35 + 0.5 * hash21(fid + 1.7)) * mix(1.0, 0.45, curtain * step(0.5, hash21(fid + 2.2)));
      room *= 0.8 + 0.4 * smoothstep(0.24, 1.0, ff.y);
      float isGlass = (roof || spandrel > 0.5 || fr > 0.5) ? 0.0 : 1.0;
      vec3 fc = glassC;
      if (roof) fc = vec3(0.1, 0.105, 0.11);
      else if (spandrel > 0.5) fc = uPanel * (0.7 + 0.5 * hash21(floor(fuv * 4.0)));
      else if (fr > 0.5) fc = uFrame;
      // 远处窗格小于像素：按屏幕footprint淡出到平均色，消除闪烁
      // 底层商铺带：深色大玻璃 + 竖框 + 顶部腰线
      if (uBase > 0.0 && !roof) {
        float bay = fract(fu / 3.4);
        float inB = step(vWP.y, uBase);
        float belt = step(abs(vWP.y - uBase), 0.35);
        vec3 sf = mix(vec3(0.07, 0.09, 0.11) + vec3(0.12, 0.14, 0.16) * smoothstep(0.0, uBase, vWP.y), uFrame * 0.8, step(bay, 0.05) + step(0.95, bay));
        fc = mix(fc, sf, inB);
        fc = mix(fc, uFrame * 0.9, belt);
        isGlass = isGlass * (1.0 - inB) * (1.0 - belt);
      }
      vec2 fwv = fwidth(fuv);
      float lod = roof ? 0.0 : smoothstep(0.1, 0.4, max(fwv.x, fwv.y));
      vec3 avgC = mix(uTint * 0.9 + vec3(0.025, 0.03, 0.05), uFrame, 0.45);
      fc = mix(fc, avgC, lod);
      diffuseColor.rgb = fc;`,
    rough: 'roughnessFactor = roof ? 0.9 : (spandrel > 0.5 ? 0.55 : (fr > 0.5 ? 0.3 : 0.06));',
    metal: 'metalnessFactor = roof ? 0.0 : (spandrel > 0.5 ? 0.3 : uGM);',
    emissive: 'totalEmissiveRadiance += mix(isGlass * flit * room * 1.15, uLit * vec3(0.5, 0.34, 0.2) * 0.55, lod);',
  })
}

export function storefront(warm: THREE.ColorRepresentation, seed = 1): THREE.MeshStandardMaterial {
  return patched({ color: 0x0c0c0c, roughness: 0.08 }, {
    uniforms: { uWarm: { value: v3(warm) }, uSeed2: { value: seed } },
    decl: 'uniform vec3 uWarm; uniform float uSeed2;',
    emissive: `
      vec2 sp2 = abs(vWN.x) > 0.5 ? vec2(vWP.z, vWP.y) : vec2(vWP.x, vWP.y);
      float shelf = step(fract(sp2.y * 1.3), 0.06);
      float back = 1.0 - clamp(sp2.y / 3.6, 0.0, 1.0) * 0.6;
      float items = step(0.55, hash21(floor(sp2 * vec2(4.0, 2.2)) + uSeed2));
      vec3 sc = uWarm * (0.35 + 0.65 * back) + shelf * vec3(0.4) + items * uWarm.zyx * 0.4;
      totalEmissiveRadiance += sc * 1.4;`,
  })
}

export function foliage(c1: THREE.ColorRepresentation, c2: THREE.ColorRepresentation): THREE.MeshStandardMaterial {
  const m = patched({ color: 0xffffff, roughness: 0.85, side: THREE.DoubleSide }, {
    uniforms: { uC1: { value: v3(c1) }, uC2: { value: v3(c2) } },
    decl: 'uniform vec3 uC1; uniform vec3 uC2;',
    color: `
      vec2 lu = vWP.xz * 2.0 + vWP.y * vec2(1.1, 1.6);
      float ln = fbm(lu * 1.3); float ln2 = fbm(lu * 3.1 + 3.1);
      if (ln * 0.55 + ln2 * 0.45 < 0.5) discard;
      diffuseColor.rgb = mix(uC1, uC2, ln2) * clamp(0.55 + (vWP.y - 3.0) * 0.12, 0.35, 1.2);`,
  })
  return m
}

/** 画布生成的招牌文字，作为发光面片 */
export function labelMesh(text: string, color: string, width: number): THREE.Mesh {
  const c = document.createElement('canvas')
  c.width = 1024; c.height = 160
  const g = c.getContext('2d')!
  g.font = '700 110px system-ui, sans-serif'
  g.textAlign = 'center'; g.textBaseline = 'middle'
  g.lineWidth = 12; g.strokeStyle = 'rgba(0,0,0,0.85)'
  g.strokeText(text, 512, 84)
  g.fillStyle = color
  g.fillText(text, 512, 84)
  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 8
  const m = new THREE.MeshBasicMaterial({ map: tex, transparent: true, toneMapped: false, depthWrite: false })
  return new THREE.Mesh(new THREE.PlaneGeometry(width, width * 160 / 1024), m)
}

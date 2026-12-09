class_name Gfx
extends RefCounted
## 全部材质、纹理、着色器都在代码里生成：噪声纹理 + 程序化着色器，不依赖任何外部图片。

static var _noise_cache := {}

static func noise_tex(freq: float, seed_v: int, normal := false, bump := 4.0, lo := 0.0, size := 512) -> NoiseTexture2D:
	var key := "%s_%s_%s_%s_%s" % [freq, seed_v, normal, bump, lo]
	if _noise_cache.has(key):
		return _noise_cache[key]
	var n := FastNoiseLite.new()
	n.noise_type = FastNoiseLite.TYPE_SIMPLEX_SMOOTH
	n.frequency = freq
	n.seed = seed_v
	n.fractal_octaves = 4
	var t := NoiseTexture2D.new()
	t.noise = n
	t.width = size
	t.height = size
	t.seamless = true
	t.as_normal_map = normal
	t.bump_strength = bump
	if lo > 0.0 and not normal:
		var g := Gradient.new()
		g.set_color(0, Color(lo, lo, lo))
		g.set_color(1, Color.WHITE)
		t.color_ramp = g
	_noise_cache[key] = t
	return t

static func mat(c: Color, rough := 0.7, metal := 0.0) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.albedo_color = c
	m.roughness = rough
	m.metallic = metal
	return m

static func glow(c: Color, e := 2.0) -> StandardMaterial3D:
	var m := mat(c, 0.5)
	m.emission_enabled = true
	m.emission = c
	m.emission_energy_multiplier = e
	return m

## 带程序化法线/粗糙度/明暗噪声的 PBR 材质（混凝土、金属、砖、树皮等）
static func textured(c: Color, rough: float, metal: float, uv_scale: float, bump := 3.0, seed_v := 1) -> StandardMaterial3D:
	var m := mat(c, rough, metal)
	m.uv1_triplanar = true
	m.uv1_scale = Vector3.ONE * uv_scale
	m.normal_enabled = true
	m.normal_texture = noise_tex(0.03, seed_v, true, bump)
	m.normal_scale = 0.8
	m.roughness_texture = noise_tex(0.05, seed_v + 9, false, 1.0, 0.55)
	m.roughness_texture_channel = BaseMaterial3D.TEXTURE_CHANNEL_RED
	m.albedo_texture = noise_tex(0.02, seed_v + 3, false, 1.0, 0.7)
	return m

static func car_paint(c: Color) -> StandardMaterial3D:
	var m := mat(c, 0.32, 0.35)
	m.clearcoat_enabled = true
	m.clearcoat = 1.0
	m.clearcoat_roughness = 0.06
	return m

static func glass(c := Color(0.1, 0.16, 0.2, 0.55)) -> StandardMaterial3D:
	var m := mat(c, 0.04, 0.0)
	m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	m.metallic_specular = 0.9
	return m

static func shader_mat(code: String) -> ShaderMaterial:
	var sh := Shader.new()
	sh.code = code
	var m := ShaderMaterial.new()
	m.shader = sh
	return m

# ─────────────────────────── 着色器 ───────────────────────────

const FACADE_SRC := """
shader_type spatial;
uniform vec3 frame_color : source_color = vec3(0.06, 0.07, 0.09);
uniform vec3 glass_tint : source_color = vec3(0.10, 0.17, 0.24);
uniform vec2 cell = vec2(1.8, 3.6);
uniform float lit_ratio = 0.35;
uniform float floor_y0 = 4.6;
uniform vec3 panel_color : source_color = vec3(0.16, 0.17, 0.19);
varying vec3 wpos;
varying vec3 wnrm;
float hash(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
void vertex(){
	wpos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wnrm = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}
void fragment(){
	if (abs(wnrm.y) > 0.5) {
		ALBEDO = vec3(0.1, 0.105, 0.11);
		ROUGHNESS = 0.9;
	} else {
	float u = abs(wnrm.x) > 0.5 ? wpos.z : wpos.x;
	vec2 uv = vec2(u, wpos.y - floor_y0) / cell;
	vec2 f = fract(uv);
	vec2 id = floor(uv);
	// 窗框：四周 + 竖向中梃；窗下 24% 为实心窗下墙
	float mull = step(abs(f.x - 0.5), 0.012);
	float edge = step(f.x, 0.045) + step(0.955, f.x) + step(0.93, f.y);
	float spandrel = step(f.y, 0.24);
	float sill = step(abs(f.y - 0.24), 0.018);
	float fr = clamp(edge + mull + sill, 0.0, 1.0);
	float h = hash(id + vec2(3.0, 5.0));
	float lit = step(1.0 - lit_ratio, h);
	float half_side = step(0.5, f.x);
	float curtain = step(0.55, hash(id + half_side * 7.0 + 11.0));
	vec3 warm = mix(vec3(1.0, 0.72, 0.4), vec3(0.7, 0.86, 1.0), step(0.65, hash(id + 7.3)));
	vec3 vdir = normalize(VIEW);
	float fres = pow(1.0 - clamp(dot(normalize(NORMAL), vdir), 0.0, 1.0), 3.0);
	float sky = 0.35 + 0.65 * smoothstep(0.0, 1.0, f.y);
	vec3 refl = mix(vec3(0.03, 0.04, 0.08), vec3(0.22, 0.28, 0.45), sky) * (0.8 + 1.2 * fres);
	vec3 glass = glass_tint * (0.5 + 0.6 * hash(id)) + refl;
	vec3 room = warm * (0.35 + 0.5 * hash(id + 1.7)) * mix(1.0, 0.45, curtain * step(0.5, hash(id + 2.2)));
	room *= 0.8 + 0.4 * smoothstep(0.24, 1.0, f.y);
	vec3 base;
	float rough = 0.06;
	float met = 0.85;
	if (spandrel > 0.5) { base = panel_color * (0.7 + 0.5 * hash(floor(uv * 4.0))); rough = 0.55; met = 0.3; }
	else if (fr > 0.5) { base = frame_color; rough = 0.3; met = 0.8; }
	else { base = glass; }
	ALBEDO = base;
	ROUGHNESS = rough;
	METALLIC = met;
	SPECULAR = 0.8;
	if (spandrel < 0.5 && fr < 0.5) {
		EMISSION = lit * room * 1.15;
	}
	}
}
"""

const ROAD_SRC := """
shader_type spatial;
uniform sampler2D noise_tex : repeat_enable, filter_linear_mipmap;
uniform sampler2D noise_tex2 : repeat_enable, filter_linear_mipmap;
uniform float puddle = 0.60;
uniform vec3 base_col : source_color = vec3(0.075, 0.08, 0.085);
uniform float scale = 1.0;
varying vec3 wpos;
void vertex(){ wpos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz; }
void fragment(){
	float n = texture(noise_tex, wpos.xz * 0.07).r;
	float n2 = texture(noise_tex2, wpos.xz * 0.55 * scale).r;
	float n3 = texture(noise_tex2, wpos.xz * 2.3).r;
	float wet = smoothstep(puddle + 0.02, puddle + 0.12, n);
	vec3 c = base_col * (0.7 + 0.7 * n2) * (0.9 + 0.2 * n3);
	ALBEDO = mix(c, c * 0.45, wet);
	ROUGHNESS = mix(0.34 + 0.2 * n3, 0.04, wet);
	SPECULAR = 0.7;
	NORMAL_MAP = vec3(0.5 + (n3 - 0.5) * 0.35, 0.5 + (n2 - 0.5) * 0.35, 1.0);
	NORMAL_MAP_DEPTH = 0.6;
}
"""

const PAVE_SRC := """
shader_type spatial;
uniform sampler2D noise_tex : repeat_enable, filter_linear_mipmap;
uniform sampler2D noise_tex2 : repeat_enable, filter_linear_mipmap;
uniform vec3 base_col : source_color = vec3(0.34, 0.34, 0.33);
uniform float tile = 1.2;
uniform float wet_on = 1.0;
varying vec3 wpos;
void vertex(){ wpos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz; }
void fragment(){
	vec2 g = wpos.xz / tile;
	vec2 f = fract(g);
	float line = clamp(step(f.x, 0.03) + step(f.y, 0.03), 0.0, 1.0);
	float n = texture(noise_tex, wpos.xz * 0.04).r;
	float n2 = texture(noise_tex2, wpos.xz * 1.1).r;
	float wet = smoothstep(0.64, 0.7, n) * wet_on;
	vec3 c = base_col * (0.8 + 0.5 * n2) * mix(1.0, 0.55, line);
	ALBEDO = mix(c, c * 0.55, wet);
	ROUGHNESS = mix(0.8, 0.12, wet);
	SPECULAR = 0.5;
}
"""

const SOIL_SRC := """
shader_type spatial;
uniform sampler2D noise_tex : repeat_enable, filter_linear_mipmap;
uniform sampler2D noise_tex2 : repeat_enable, filter_linear_mipmap;
varying vec3 wp;
varying vec3 wn;
void vertex(){
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}
void fragment(){
	vec2 p = abs(wn.x) > 0.5 ? wp.zy : wp.xy;
	float n = texture(noise_tex, p * 0.06).r;
	float n2 = texture(noise_tex2, p * 0.5).r;
	float n3 = texture(noise_tex2, p * 2.2).r;
	float y = wp.y + (n - 0.5) * 0.35;
	vec3 c;
	if (y > -0.18) c = vec3(0.045, 0.045, 0.05);
	else if (y > -1.25) c = vec3(0.62, 0.62, 0.6);
	else if (y > -6.0) c = vec3(0.30, 0.2, 0.12);
	else if (y > -14.0) c = vec3(0.44, 0.3, 0.16);
	else if (y > -21.0) c = vec3(0.36, 0.33, 0.28);
	else c = vec3(0.23, 0.22, 0.21);
	float line = smoothstep(0.0, 0.05, abs(fract(y * 0.5) - 0.5)) ;
	c *= (0.62 + 0.7 * n2) * (0.85 + 0.3 * n3);
	ALBEDO = c;
	ROUGHNESS = 0.96;
}
"""

const TILE_SRC := """
shader_type spatial;
uniform sampler2D noise_tex2 : repeat_enable, filter_linear_mipmap;
uniform vec3 base_col : source_color = vec3(0.82, 0.84, 0.85);
uniform vec2 tile = vec2(0.3, 0.6);
varying vec3 wp;
varying vec3 wn;
void vertex(){
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}
void fragment(){
	vec2 p = abs(wn.x) > 0.5 ? wp.zy : (abs(wn.z) > 0.5 ? wp.xy : wp.xz);
	vec2 f = fract(p / tile);
	float line = clamp(step(f.x, 0.04) + step(f.y, 0.04), 0.0, 1.0);
	float n = texture(noise_tex2, p * 0.8).r;
	ALBEDO = base_col * mix(0.85 + 0.25 * n, 0.45, line);
	ROUGHNESS = mix(0.18, 0.7, line);
	SPECULAR = 0.6;
}
"""

const STORE_SRC := """
shader_type spatial;
uniform vec3 warm : source_color = vec3(1.0, 0.72, 0.4);
uniform float strength = 2.2;
uniform float seed = 1.0;
varying vec2 uvp;
float hash(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
void vertex(){ uvp = UV; }
void fragment(){
	vec2 uv = uvp;
	float shelf = step(fract(uv.y * 4.0), 0.06);
	float back = smoothstep(0.0, 1.0, 1.0 - uv.y);
	float items = step(0.55, hash(floor(uv * vec2(14.0, 8.0)) + seed));
	vec3 col = warm * (0.35 + 0.65 * back) + shelf * vec3(0.4) + items * warm.zyx * 0.4 * step(0.07, fract(uv.y * 4.0)) ;
	ALBEDO = vec3(0.05);
	ROUGHNESS = 0.08;
	METALLIC = 0.0;
	EMISSION = col * strength * (0.6 + 0.4 * sin(uv.x * 3.14159));
}
"""

static func facade(frame := Color(0.06, 0.07, 0.09), tint := Color(0.10, 0.17, 0.24), cell := Vector2(1.8, 3.6), lit := 0.35) -> ShaderMaterial:
	var m := shader_mat(FACADE_SRC)
	m.set_shader_parameter("frame_color", Vector3(frame.r, frame.g, frame.b))
	m.set_shader_parameter("glass_tint", Vector3(tint.r, tint.g, tint.b))
	m.set_shader_parameter("cell", cell)
	m.set_shader_parameter("lit_ratio", lit)
	return m

static func road() -> ShaderMaterial:
	var m := shader_mat(ROAD_SRC)
	m.set_shader_parameter("noise_tex", noise_tex(0.012, 11, false, 1.0))
	m.set_shader_parameter("noise_tex2", noise_tex(0.06, 12, false, 1.0, 0.1))
	return m

static func pavement() -> ShaderMaterial:
	var m := shader_mat(PAVE_SRC)
	m.set_shader_parameter("noise_tex", noise_tex(0.012, 21, false, 1.0))
	m.set_shader_parameter("noise_tex2", noise_tex(0.06, 22, false, 1.0, 0.1))
	return m

static func soil() -> ShaderMaterial:
	var m := shader_mat(SOIL_SRC)
	m.set_shader_parameter("noise_tex", noise_tex(0.012, 31, false, 1.0))
	m.set_shader_parameter("noise_tex2", noise_tex(0.06, 32, false, 1.0, 0.1))
	return m

static func wall_tile(c := Color(0.82, 0.84, 0.85), tile := Vector2(0.3, 0.6)) -> ShaderMaterial:
	var m := shader_mat(TILE_SRC)
	m.set_shader_parameter("noise_tex2", noise_tex(0.06, 42, false, 1.0, 0.1))
	m.set_shader_parameter("base_col", Vector3(c.r, c.g, c.b))
	m.set_shader_parameter("tile", tile)
	return m

static func storefront(warm := Color(1.0, 0.72, 0.4), seed_v := 1.0) -> ShaderMaterial:
	var m := shader_mat(STORE_SRC)
	m.set_shader_parameter("warm", Vector3(warm.r, warm.g, warm.b))
	m.set_shader_parameter("seed", seed_v)
	return m

const FOLIAGE_SRC := """
shader_type spatial;
render_mode cull_disabled;
uniform sampler2D noise : repeat_enable, filter_linear_mipmap;
uniform vec3 c1 : source_color = vec3(0.07, 0.22, 0.06);
uniform vec3 c2 : source_color = vec3(0.28, 0.45, 0.12);
varying vec3 lp;
varying vec3 wp;
void vertex(){
	lp = VERTEX;
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float w = texture(noise, wp.xz * 0.2 + vec2(TIME * 0.03, 0.0)).r - 0.5;
	VERTEX += NORMAL * w * 0.1;
	VERTEX.x += sin(TIME * 1.3 + wp.x + wp.z) * 0.015 * (VERTEX.y + 1.0);
}
void fragment(){
	vec2 uv = lp.xz * 1.5 + lp.y * vec2(1.1, 1.6);
	float n = texture(noise, uv * 0.22).r;
	float n2 = texture(noise, uv * 0.7 + 3.1).r;
	if (n * 0.55 + n2 * 0.45 < 0.5) discard;
	float shade = clamp(0.55 + lp.y * 0.55, 0.3, 1.2);
	ALBEDO = mix(c1, c2, n2) * shade;
	ROUGHNESS = 0.85;
	SPECULAR = 0.2;
	SSS_STRENGTH = 0.0;
}
"""

static func foliage(c1 := Color(0.07, 0.22, 0.06), c2 := Color(0.3, 0.46, 0.12)) -> ShaderMaterial:
	var m := shader_mat(FOLIAGE_SRC)
	m.set_shader_parameter("noise", noise_tex(0.09, 77, false, 1.0, 0.0, 256))
	m.set_shader_parameter("c1", Vector3(c1.r, c1.g, c1.b))
	m.set_shader_parameter("c2", Vector3(c2.r, c2.g, c2.b))
	return m

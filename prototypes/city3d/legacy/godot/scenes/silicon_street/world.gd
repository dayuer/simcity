class_name StreetWorld
extends RefCounted
## 硅谷街区静态世界：地块切面（土层 + 地下车站空腔）、道路、人行道、建筑、门面、路灯、红绿灯灯头、站厅/站台/隧道结构。
## 坐标：Y 向上；地面 Y=0；大道沿 X，十字路口在原点附近；南侧 z=9 为剖切面（相机从南侧看到地下剖面）。

const AVE_Z0 := -8.4
const AVE_Z1 := 5.0
const AVE_ZC := -1.7
const CROSS_X := 5.5
const CUT_Z := 9.0
const SLAB_X := 250.0
const SLAB_Z0 := -52.0
const MEZZ_TOP := -6.0
const PLAT_TOP := -11.8
const TRACK_A_Z := 1.4
const TRACK_B_Z := -2.2

var root: Node3D
var doors: Array = []          # {out: Vector3, inside: Vector3, face: Vector3}
var lamp_lights: Array = []
var signal_heads: Dictionary = {}   # group -> Array[Dictionary{red,yel,grn: StandardMaterial3D}]
var ped_heads: Array = []           # Array[Dictionary{walk,stop: StandardMaterial3D}]
var ad_screens: Array = []
var mat_concrete: StandardMaterial3D
var mat_steel: StandardMaterial3D
var mat_dark: StandardMaterial3D

func _init(parent: Node3D) -> void:
	root = Node3D.new()
	root.name = "World"
	parent.add_child(root)
	mat_concrete = Gfx.textured(Color(0.5, 0.5, 0.49), 0.85, 0.0, 0.25, 3.0, 5)
	mat_steel = Gfx.textured(Color(0.55, 0.57, 0.6), 0.38, 0.9, 0.5, 1.5, 7)
	mat_dark = Gfx.mat(Color(0.03, 0.03, 0.035), 0.6, 0.2)

# ─────────────────────────── 通用建模工具 ───────────────────────────

func box(p: Node3D, size: Vector3, pos: Vector3, m: Material, shadow := true) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var bm := BoxMesh.new()
	bm.size = size
	mi.mesh = bm
	mi.position = pos
	mi.material_override = m
	if not shadow:
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	p.add_child(mi)
	return mi

func boxr(p: Node3D, x0: float, x1: float, y0: float, y1: float, z0: float, z1: float, m: Material, shadow := true) -> MeshInstance3D:
	return box(p, Vector3(x1 - x0, y1 - y0, z1 - z0), Vector3((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5), m, shadow)

func cyl(p: Node3D, r_top: float, r_bot: float, h: float, pos: Vector3, m: Material, seg := 16, rot := Vector3.ZERO) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var cm := CylinderMesh.new()
	cm.top_radius = r_top
	cm.bottom_radius = r_bot
	cm.height = h
	cm.radial_segments = seg
	cm.rings = 1
	mi.mesh = cm
	mi.position = pos
	mi.rotation_degrees = rot
	mi.material_override = m
	p.add_child(mi)
	return mi

func sphere(p: Node3D, r: float, pos: Vector3, m: Material, sy := 1.0) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var sm := SphereMesh.new()
	sm.radius = r
	sm.height = r * 2.0
	sm.radial_segments = 20
	sm.rings = 10
	mi.mesh = sm
	mi.position = pos
	mi.scale = Vector3(1, sy, 1)
	mi.material_override = m
	p.add_child(mi)
	return mi

func omni(p: Node3D, pos: Vector3, col: Color, energy: float, rng: float, shadow := false) -> OmniLight3D:
	var l := OmniLight3D.new()
	l.position = pos
	l.light_color = col
	l.light_energy = energy
	l.omni_range = rng
	l.omni_attenuation = 1.6
	l.shadow_enabled = shadow
	p.add_child(l)
	return l

func spot(p: Node3D, pos: Vector3, col: Color, energy: float, rng: float, angle: float, rot := Vector3(-90, 0, 0), shadow := false) -> SpotLight3D:
	var l := SpotLight3D.new()
	l.position = pos
	l.rotation_degrees = rot
	l.light_color = col
	l.light_energy = energy
	l.spot_range = rng
	l.spot_angle = angle
	l.spot_attenuation = 1.2
	l.shadow_enabled = shadow
	p.add_child(l)
	return l

func label(p: Node3D, text: String, pos: Vector3, size: float, col: Color, rot_y := 0.0, outline := 6) -> Label3D:
	var l := Label3D.new()
	l.text = text
	l.position = pos
	l.rotation_degrees.y = rot_y
	l.font_size = 96
	l.pixel_size = size / 96.0
	l.modulate = col
	l.outline_size = outline
	l.outline_modulate = Color(0, 0, 0, 0.85)
	l.shaded = false
	l.double_sided = false
	p.add_child(l)
	return l

# ─────────────────────────── 总装 ───────────────────────────

func build() -> void:
	_build_slab()
	_build_surface()
	_build_blocks()
	_build_gatehouses()
	_build_street_furniture()
	_build_signal_heads()
	_build_kiosk()
	_build_station_interior()

# ─────────────────────────── 土层剖面（CSG 减去站厅与隧道空腔） ───────────────────────────

func _cut(csg: CSGCombiner3D, x0: float, x1: float, y0: float, y1: float, z0: float, z1: float, m: Material) -> void:
	var c := CSGBox3D.new()
	c.operation = CSGShape3D.OPERATION_SUBTRACTION
	c.size = Vector3(x1 - x0, y1 - y0, z1 - z0)
	c.position = Vector3((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5)
	c.material = m
	csg.add_child(c)

func _build_slab() -> void:
	var csg := CSGCombiner3D.new()
	csg.use_collision = false
	csg.name = "Slab"
	csg.layers = 3
	var soil := CSGBox3D.new()
	soil.size = Vector3(SLAB_X * 2.0, 30.0, CUT_Z - SLAB_Z0)
	soil.position = Vector3(0, -15.0, (CUT_Z + SLAB_Z0) * 0.5)
	soil.material = Gfx.soil()
	csg.add_child(soil)
	var lining := Gfx.wall_tile(Color(0.78, 0.8, 0.82), Vector2(0.3, 0.6))
	var tunnel_m := Gfx.textured(Color(0.32, 0.33, 0.34), 0.9, 0.0, 0.3, 4.0, 15)
	_cut(csg, -34.0, 34.0, -13.0, -1.2, -7.0, CUT_Z + 0.5, lining)            # 站厅
	_cut(csg, -SLAB_X + 1.0, -33.0, -13.0, -7.0, -5.2, CUT_Z + 0.5, tunnel_m)  # 西隧道
	_cut(csg, 33.0, SLAB_X - 1.0, -13.0, -7.0, -5.2, CUT_Z + 0.5, tunnel_m)    # 东隧道
	_cut(csg, -24.5, -17.0, -1.3, 0.3, 5.4, 8.6, lining)                       # 扶梯口
	root.add_child(csg)

# ─────────────────────────── 地表：路面 / 人行道 / 标线 ───────────────────────────

func _build_surface() -> void:
	var road := Gfx.road()
	boxr(root, -48.0, 48.0, -0.04, 0.02, AVE_Z0, AVE_Z1, road, false)
	boxr(root, -CROSS_X, CROSS_X, -0.04, 0.02, SLAB_Z0, AVE_Z0, road, false)
	var pave := Gfx.pavement()
	# 北侧人行道（被十字路分成两段）与十字路两侧人行道
	boxr(root, -48.0, -CROSS_X, -0.04, 0.12, -12.4, AVE_Z0, pave)
	boxr(root, CROSS_X, 48.0, -0.04, 0.12, -12.4, AVE_Z0, pave)
	boxr(root, -9.5, -CROSS_X, -0.04, 0.12, SLAB_Z0, -12.4, pave)
	boxr(root, CROSS_X, 9.5, -0.04, 0.12, SLAB_Z0, -12.4, pave)
	# 南侧人行道（扶梯口处留洞）
	boxr(root, -48.0, -24.5, -0.04, 0.12, AVE_Z1, CUT_Z, pave)
	boxr(root, -17.0, 48.0, -0.04, 0.12, AVE_Z1, CUT_Z, pave)
	boxr(root, -24.5, -17.0, -0.04, 0.12, AVE_Z1, 5.4, pave)
	boxr(root, -24.5, -17.0, -0.04, 0.12, 8.6, CUT_Z, pave)
	# 路缘石（比人行道略亮）
	var curb := Gfx.textured(Color(0.62, 0.62, 0.6), 0.7, 0.0, 0.4, 2.0, 9)
	boxr(root, -48.0, -CROSS_X, 0.0, 0.14, AVE_Z0 - 0.15, AVE_Z0, curb)
	boxr(root, CROSS_X, 48.0, 0.0, 0.14, AVE_Z0 - 0.15, AVE_Z0, curb)
	boxr(root, -48.0, 48.0, 0.0, 0.14, AVE_Z1, AVE_Z1 + 0.15, curb)
	boxr(root, -CROSS_X - 0.15, -CROSS_X, 0.0, 0.14, SLAB_Z0, AVE_Z0, curb)
	boxr(root, CROSS_X, CROSS_X + 0.15, 0.0, 0.14, SLAB_Z0, AVE_Z0, curb)
	# 标线：中心双黄线、车道虚线、停止线、斑马线
	var white := Gfx.mat(Color(0.5, 0.5, 0.48), 0.5)
	var yellow := Gfx.mat(Color(0.86, 0.66, 0.1), 0.45)
	for seg in [[-38.0, -13.0], [13.0, 38.0]]:
		boxr(root, seg[0], seg[1], 0.015, 0.03, AVE_ZC - 0.12, AVE_ZC - 0.05, yellow, false)
		boxr(root, seg[0], seg[1], 0.015, 0.03, AVE_ZC + 0.05, AVE_ZC + 0.12, yellow, false)
		for lz in [AVE_ZC + 3.35, AVE_ZC - 3.35]:
			var x: float = seg[0]
			while x < seg[1] - 3.0:
				boxr(root, x, x + 3.0, 0.015, 0.03, lz - 0.07, lz + 0.07, white, false)
				x += 7.0
	boxr(root, -12.9, -12.4, 0.015, 0.03, AVE_ZC, AVE_Z1, white, false)
	boxr(root, 12.4, 12.9, 0.015, 0.03, AVE_Z0, AVE_ZC, white, false)
	boxr(root, -CROSS_X, 0.0, 0.015, 0.03, -10.5, -10.0, white, false)
	var zl := AVE_Z0 + 0.5
	for cx in [-9.9, 9.9]:
		zl = AVE_Z0 + 0.45
		while zl < AVE_Z1 - 0.3:
			boxr(root, cx - 1.75, cx + 1.75, 0.015, 0.03, zl, zl + 0.5, white, false)
			zl += 1.0
	# 十字路口中线
	var zc := -48.0
	while zc < -14.0:
		boxr(root, -0.07, 0.07, 0.015, 0.03, zc, zc + 3.0, white, false)
		zc += 7.0

# ─────────────────────────── 建筑 ───────────────────────────

func _build_blocks() -> void:
	# 临街沿大道的商铺/办公楼（朝南）
	building(-38.0, -29.0, -26.4, -12.4, 15.0, "S", "brick", "NOODLE LAB", Color(1.0, 0.35, 0.22), 1)
	building(-29.0, -20.0, -26.4, -12.4, 36.0, "S", "glass", "STARTUP HUB", Color(0.2, 0.75, 1.0), 2)
	building(-20.0, -9.5, -26.4, -12.4, 24.0, "S", "mid", "VALLEY COFFEE", Color(1.0, 0.7, 0.2), 3)
	building(9.5, 19.0, -26.4, -12.4, 20.0, "S", "mid", "BYTE BURGER", Color(1.0, 0.25, 0.25), 4)
	building(19.0, 28.0, -26.4, -12.4, 42.0, "S", "glass", "CLOUD LABS", Color(0.6, 0.4, 1.0), 5)
	building(28.0, 38.0, -26.4, -12.4, 17.0, "S", "brick", "GARAGE BOOKS", Color(0.25, 1.0, 0.6), 6)
	# 后排高楼，面向十字路
	building(-24.0, -9.5, -40.0, -26.4, 46.0, "E", "glass", "ORBIT AI", Color(0.3, 0.85, 1.0), 7)
	building(-38.0, -24.0, -40.0, -26.4, 60.0, "X", "glass", "", Color.WHITE, 8)
	building(9.5, 24.0, -40.0, -26.4, 52.0, "W", "glass", "NEXA BANK", Color(1.0, 0.75, 0.3), 9)
	building(24.0, 38.0, -40.0, -26.4, 64.0, "X", "glass", "", Color.WHITE, 10)
	# 填充街区其余部分，保证从任何角度看都是完整城区
	building(-48.0, -38.0, -52.0, -12.4, 28.0, "X", "mid", "", Color.WHITE, 11)
	building(-38.0, -9.5, -52.0, -40.0, 36.0, "X", "mid", "", Color.WHITE, 12)
	building(38.0, 48.0, -52.0, -12.4, 30.0, "X", "mid", "", Color.WHITE, 13)
	building(9.5, 38.0, -52.0, -40.0, 40.0, "X", "mid", "", Color.WHITE, 14)

func building(x0: float, x1: float, z0: float, z1: float, h: float, front: String, kind: String, title: String, accent: Color, seed_v: int) -> void:
	var w := x1 - x0
	var d := z1 - z0
	var b := Node3D.new()
	root.add_child(b)
	var fr := Node3D.new()      # 局部坐标：+z 为门面方向，建筑向 -z 延伸
	b.add_child(fr)
	var span := w
	match front:
		"S":
			fr.position = Vector3((x0 + x1) * 0.5, 0, z1)
		"E":
			fr.position = Vector3(x1, 0, (z0 + z1) * 0.5)
			fr.rotation_degrees.y = 90.0
			span = d
		"W":
			fr.position = Vector3(x0, 0, (z0 + z1) * 0.5)
			fr.rotation_degrees.y = -90.0
			span = d
		_:
			fr.position = Vector3((x0 + x1) * 0.5, 0, z1)
	var depth := d if front in ["S", "X"] else w
	var gh := 4.8
	var base_m: Material
	var up: ShaderMaterial
	match kind:
		"brick":
			base_m = Gfx.textured(Color(0.42, 0.2, 0.15), 0.9, 0.0, 0.5, 5.0, 20 + seed_v)
			up = Gfx.facade(Color(0.2, 0.1, 0.09), Color(0.16, 0.2, 0.24), Vector2(2.2, 3.4), 0.5)
		"mid":
			base_m = Gfx.textured(Color(0.55, 0.52, 0.48), 0.85, 0.0, 0.4, 3.0, 20 + seed_v)
			up = Gfx.facade(Color(0.5, 0.5, 0.5), Color(0.1, 0.16, 0.2), Vector2(2.0, 3.5), 0.4)
		_:
			base_m = Gfx.textured(Color(0.25, 0.26, 0.28), 0.5, 0.3, 0.4, 2.0, 20 + seed_v)
			up = Gfx.facade(Color(0.05, 0.06, 0.08), Color(0.09, 0.16, 0.24), Vector2(1.6, 3.8), 0.32)
	up.set_shader_parameter("floor_y0", gh)
	box(fr, Vector3(span if front != "X" else w, gh, depth), Vector3(0, gh * 0.5, -depth * 0.5), base_m)
	box(fr, Vector3(span if front != "X" else w, h - gh, depth), Vector3(0, gh + (h - gh) * 0.5, -depth * 0.5), up)
	if front != "X":
		var fin_m := Gfx.textured(Color(0.12, 0.13, 0.15), 0.4, 0.7, 0.4, 1.5, 33 + seed_v)
		var nf := int(span / (up.get_shader_parameter("cell") as Vector2).x)
		for i in range(nf + 1):
			var fx := -span * 0.5 + float(i) * span / float(nf)
			box(fr, Vector3(0.14, h - gh, 0.28), Vector3(fx, gh + (h - gh) * 0.5, 0.1), fin_m)
		for fl in range(int((h - gh) / 14.0)):
			box(fr, Vector3(span + 0.2, 0.22, 0.45), Vector3(0, gh + 14.0 * float(fl + 1), 0.15), mat_concrete)
	if h > 30.0 and front != "X":
		box(fr, Vector3(span * 0.66, 3.2, depth * 0.66), Vector3(0, h + 2.1, -depth * 0.5), Gfx.facade(Color(0.05, 0.06, 0.08), Color(0.09, 0.16, 0.24), Vector2(1.6, 3.2), 0.5))
	# 屋顶：女儿墙 + 设备 + 航空障碍灯
	var rw := (span if front != "X" else w)
	box(fr, Vector3(rw + 0.2, 0.5, depth + 0.2), Vector3(0, h + 0.25, -depth * 0.5), mat_concrete)
	for i in range(3):
		box(fr, Vector3(rw * 0.2, 1.6 + float(i % 2), depth * 0.22), Vector3((float(i) - 1.0) * rw * 0.28, h + 1.2, -depth * 0.5), Gfx.textured(Color(0.6, 0.62, 0.65), 0.5, 0.7, 0.6, 2.0, 30 + i))
	if h > 30.0:
		cyl(fr, 0.05, 0.08, 6.0, Vector3(rw * 0.25, h + 3.5, -depth * 0.4), mat_steel, 8)
		var beacon := Gfx.glow(Color(1.0, 0.1, 0.1), 5.0)
		sphere(fr, 0.22, Vector3(rw * 0.25, h + 6.5, -depth * 0.4), beacon)
		omni(fr, Vector3(rw * 0.25, h + 6.8, -depth * 0.4), Color(1, 0.15, 0.1), 2.0, 14.0)
	if front == "X":
		return
	# 一楼橱窗、立柱、招牌、雨棚、门
	var bays := maxi(2, int(floor(span / 3.4)))
	var bw := span / float(bays)
	var door_bay := bays / 2
	for i in range(bays):
		var cx := -span * 0.5 + (float(i) + 0.5) * bw
		var tint := accent.lerp(Color(1.0, 0.78, 0.5), 0.55)
		if i == door_bay:
			var dm := Gfx.mat(Color(0.04, 0.05, 0.06), 0.1, 0.1)
			dm.emission_enabled = true
			dm.emission = tint
			dm.emission_energy_multiplier = 0.9
			box(fr, Vector3(1.6, 3.0, 0.08), Vector3(cx, 1.5, 0.02), dm)
			box(fr, Vector3(1.8, 0.05, 0.9), Vector3(cx, 0.03, 0.45), Gfx.mat(Color(0.05, 0.05, 0.05), 0.9))
			var wp: Vector3 = fr.to_global(Vector3(cx, 0, 0.0))
			var out_p: Vector3 = fr.to_global(Vector3(cx, 0, 0.9))
			var in_p: Vector3 = fr.to_global(Vector3(cx, 0, -1.4))
			doors.append({"out": out_p, "inside": in_p, "face": (out_p - wp).normalized(), "root": fr})
		else:
			var sf := box(fr, Vector3(bw - 0.35, 3.4, 0.06), Vector3(cx, 2.0, 0.02), Gfx.storefront(tint, float(seed_v * 7 + i)))
			sf.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			box(fr, Vector3(bw - 0.2, 0.5, 0.12), Vector3(cx, 0.25, 0.04), mat_dark)
			omni(fr, Vector3(cx, 2.4, 1.1), tint, 0.9, 5.0)
		box(fr, Vector3(0.18, gh, 0.22), Vector3(cx - bw * 0.5, gh * 0.5, 0.06), mat_steel)
		# 雨棚
		var aw := box(fr, Vector3(bw - 0.1, 0.08, 1.3), Vector3(cx, 3.9, 0.65), Gfx.mat(accent * 0.55, 0.7), true)
		aw.rotation_degrees.x = 10.0
	box(fr, Vector3(span, 0.8, 0.3), Vector3(0, gh - 0.4, 0.12), Gfx.mat(Color(0.03, 0.03, 0.04), 0.5, 0.3))
	var neon := Gfx.glow(accent, 3.2)
	box(fr, Vector3(span * 0.9, 0.06, 0.06), Vector3(0, gh - 0.78, 0.3), neon, false)
	label(fr, title, Vector3(0, gh - 0.4, 0.3), 0.62, accent * 1.8, 0.0, 10)
	omni(fr, Vector3(0, gh - 0.4, 1.4), accent, 1.2, 6.5)

# ─────────────────────────── 隧道口大楼 ───────────────────────────

func _build_gatehouses() -> void:
	var m := Gfx.textured(Color(0.36, 0.37, 0.4), 0.8, 0.2, 0.3, 3.0, 40)
	var inner := Gfx.mat(Color(0.015, 0.015, 0.02), 0.9)
	for sgn in [-1.0, 1.0]:
		var c := CSGCombiner3D.new()
		c.use_collision = false
		var b := CSGBox3D.new()
		b.size = Vector3(10.0, 10.0, CUT_Z + 12.4)
		b.position = Vector3(sgn * 43.0, 5.0, (CUT_Z - 12.4) * 0.5)
		b.material = m
		c.add_child(b)
		var o := CSGBox3D.new()
		o.operation = CSGShape3D.OPERATION_SUBTRACTION
		o.size = Vector3(9.0, 5.4, AVE_Z1 - AVE_Z0 + 0.4)
		o.position = Vector3(sgn * 42.5, 2.7, (AVE_Z0 + AVE_Z1) * 0.5)
		o.material = inner
		c.add_child(o)
		root.add_child(c)
		label(root, "PARKING", Vector3(sgn * 38.2, 6.2, -1.7), 0.8, Color(0.3, 0.8, 1.0), -90.0 * sgn, 6)
	var cx := CSGCombiner3D.new()
	cx.use_collision = false
	var b2 := CSGBox3D.new()
	b2.size = Vector3(19.0, 10.0, 12.0)
	b2.position = Vector3(0, 5.0, -46.0)
	b2.material = m
	cx.add_child(b2)
	var o2 := CSGBox3D.new()
	o2.operation = CSGShape3D.OPERATION_SUBTRACTION
	o2.size = Vector3(11.4, 5.4, 11.0)
	o2.position = Vector3(0, 2.7, -45.0)
	o2.material = inner
	cx.add_child(o2)
	root.add_child(cx)

# ─────────────────────────── 街道设施：路灯、树、长椅、广告 ───────────────────────────

func lamp(pos: Vector3, face_z := 1.0) -> void:
	var p := Node3D.new()
	p.position = pos
	root.add_child(p)
	cyl(p, 0.06, 0.1, 7.0, Vector3(0, 3.5, 0), mat_steel, 10)
	box(p, Vector3(0.1, 0.1, 2.0), Vector3(0, 7.0, face_z * 1.0), mat_steel)
	var head := box(p, Vector3(0.45, 0.14, 0.9), Vector3(0, 6.92, face_z * 1.9), Gfx.glow(Color(1.0, 0.75, 0.42), 6.0), false)
	head.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	var s := spot(p, Vector3(0, 6.85, face_z * 1.9), Color(1.0, 0.7, 0.38), 38.0, 15.0, 62.0, Vector3(-90, 0, 0), false)
	lamp_lights.append(s)

func tree(pos: Vector3, h: float, seed_v: int) -> void:
	var p := Node3D.new()
	p.position = pos
	root.add_child(p)
	var rng := RandomNumberGenerator.new()
	rng.seed = seed_v
	var bark := Gfx.textured(Color(0.2, 0.14, 0.1), 0.95, 0.0, 1.2, 8.0, 50)
	var trunk_h := h * 0.55
	cyl(p, 0.1, 0.2, trunk_h, Vector3(0, trunk_h * 0.5, 0), bark, 10)
	var foliage := Gfx.foliage(Color(0.06 + 0.04 * rng.randf(), 0.2, 0.05), Color(0.26 + 0.1 * rng.randf(), 0.44, 0.1))
	# 分枝 + 叶团
	var nb := 5
	for i in range(nb):
		var ang := TAU * float(i) / float(nb) + rng.randf() * 0.6
		var out := Vector3(cos(ang), 0.0, sin(ang))
		var base_y := trunk_h * rng.randf_range(0.65, 0.95)
		var tip := Vector3(out.x * rng.randf_range(0.8, 1.3), base_y + rng.randf_range(0.7, 1.4), out.z * rng.randf_range(0.8, 1.3))
		var mid := Vector3(0, base_y, 0).lerp(tip, 0.5)
		var br := cyl(p, 0.03, 0.06, Vector3(0, base_y, 0).distance_to(tip), mid, bark, 6)
		br.look_at_from_position(mid, tip, Vector3.UP)
		br.rotate_object_local(Vector3.RIGHT, PI * 0.5)
		for k in range(3):
			var o := tip + Vector3(rng.randf_range(-0.4, 0.4), rng.randf_range(-0.2, 0.5), rng.randf_range(-0.4, 0.4))
			sphere(p, rng.randf_range(0.55, 0.85), o, foliage, 0.85)
	sphere(p, 1.15, Vector3(0, trunk_h + 1.1, 0), foliage, 0.8)

func _build_street_furniture() -> void:
	var xs := [-35.0, -26.0, -17.0, 17.0, 26.0, 35.0]
	for x in xs:
		lamp(Vector3(x, 0.0, -9.0), 1.0)
		tree(Vector3(x + 4.0, 0.12, -10.6), 5.5, int(x) + 100)
	for x in [-34.0, -29.0, -14.0, 14.0, 29.0, 34.0]:
		lamp(Vector3(x, 0.0, 8.2), -1.0)
	for x in [-31.0, -13.0, 13.0, 31.0]:
		tree(Vector3(x, 0.12, 7.6), 5.0, int(x) + 300)
	for z in [-20.0, -32.0, -44.0]:
		lamp(Vector3(-8.2, 0.0, z), 1.0)
		lamp(Vector3(8.2, 0.0, z), 1.0)
	# 长椅、垃圾桶
	for x in [-22.0, -12.0, 12.0, 22.0]:
		var bn := Node3D.new()
		bn.position = Vector3(x, 0.12, 6.0)
		root.add_child(bn)
		box(bn, Vector3(1.8, 0.07, 0.5), Vector3(0, 0.5, 0), Gfx.textured(Color(0.35, 0.22, 0.12), 0.8, 0.0, 1.5, 3.0, 70))
		box(bn, Vector3(1.8, 0.45, 0.07), Vector3(0, 0.78, 0.24), Gfx.textured(Color(0.35, 0.22, 0.12), 0.8, 0.0, 1.5, 3.0, 70))
		box(bn, Vector3(0.07, 0.5, 0.45), Vector3(-0.8, 0.25, 0), mat_steel)
		box(bn, Vector3(0.07, 0.5, 0.45), Vector3(0.8, 0.25, 0), mat_steel)
	# 巨幅数字广告牌：硅谷氛围
	var ad := Gfx.shader_mat("""
shader_type spatial;
uniform float t;
void fragment(){
	vec2 uv = UV;
	float w = 0.5 + 0.5 * sin(uv.x * 9.0 + TIME * 0.8);
	vec3 c = mix(vec3(0.1, 0.35, 1.0), vec3(1.0, 0.3, 0.7), uv.y + 0.2 * w);
	ALBEDO = vec3(0.02);
	EMISSION = c * (1.6 + 0.6 * sin(TIME * 0.7 + uv.x * 3.0));
}
""")
	var scr := box(root, Vector3(9.0, 4.5, 0.4), Vector3(-14.5, 11.5, -12.2), ad, false)
	scr.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	label(root, "SHIP IT.", Vector3(-14.5, 11.5, -11.95), 1.7, Color(1, 1, 1) * 2.0, 0.0, 12)
	omni(root, Vector3(-14.5, 11.0, -9.0), Color(0.5, 0.45, 1.0), 6.0, 18.0)

# ─────────────────────────── 红绿灯灯头（亮灭由 TrafficSignals 控制） ───────────────────────────

func _head(p: Node3D, pos: Vector3, rot_y: float) -> Dictionary:
	var h := Node3D.new()
	h.position = pos
	h.rotation_degrees.y = rot_y
	p.add_child(h)
	box(h, Vector3(0.38, 1.1, 0.32), Vector3(0, 0, 0), Gfx.mat(Color(0.02, 0.02, 0.02), 0.5, 0.3))
	var r := Gfx.glow(Color(1, 0.05, 0.03), 0.0)
	var y := Gfx.glow(Color(1, 0.65, 0.05), 0.0)
	var g := Gfx.glow(Color(0.1, 1, 0.3), 0.0)
	var lamp_y := [0.34, 0.0, -0.34]
	var mats := [r, y, g]
	var lights: Array = []
	for i in range(3):
		var s := sphere(h, 0.12, Vector3(0, lamp_y[i], 0.14), mats[i], 0.6)
		s.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	for i in range(3):
		var cols := [Color(1, 0.1, 0.05), Color(1, 0.65, 0.1), Color(0.2, 1, 0.4)]
		var l := omni(h, Vector3(0, lamp_y[i], 0.5), cols[i], 0.0, 6.0)
		lights.append(l)
	return {"red": r, "yel": y, "grn": g, "lights": lights}

func _signal_pole(pos: Vector3, rot_y: float, group: String, ped_pos: Vector3, ped_rot: float) -> void:
	var p := Node3D.new()
	p.position = pos
	p.rotation_degrees.y = rot_y
	root.add_child(p)
	cyl(p, 0.07, 0.09, 5.0, Vector3(0, 2.5, 0), mat_steel, 10)
	box(p, Vector3(0.08, 0.08, 3.4), Vector3(0, 5.0, 1.7), mat_steel)
	if not signal_heads.has(group):
		signal_heads[group] = []
	signal_heads[group].append(_head(p, Vector3(0, 4.85, 3.2), 0.0))
	signal_heads[group].append(_head(p, Vector3(0, 4.85, 1.3), 0.0))
	# 行人灯
	var pp := Node3D.new()
	pp.position = ped_pos
	pp.rotation_degrees.y = ped_rot
	root.add_child(pp)
	cyl(pp, 0.05, 0.06, 2.6, Vector3(0, 1.3, 0), mat_steel, 8)
	box(pp, Vector3(0.4, 0.55, 0.14), Vector3(0, 2.4, 0), Gfx.mat(Color(0.02, 0.02, 0.02), 0.5, 0.3))
	var stop := Gfx.glow(Color(1, 0.1, 0.05), 0.0)
	var walk := Gfx.glow(Color(0.5, 1, 0.7), 0.0)
	box(pp, Vector3(0.26, 0.2, 0.04), Vector3(0, 2.52, 0.08), stop, false)
	box(pp, Vector3(0.26, 0.2, 0.04), Vector3(0, 2.27, 0.08), walk, false)
	ped_heads.append({"walk": walk, "stop": stop})

func _build_signal_heads() -> void:
	# 大道东行(ave)：灯杆在路口东北侧；大道西行：路口西南；十字路南行(cross)：路口西北
	_signal_pole(Vector3(-12.8, 0.1, AVE_Z1 + 0.5), 0.0, "ave", Vector3(-11.9, 0.1, AVE_Z1 + 0.3), 0.0)
	_signal_pole(Vector3(12.8, 0.1, AVE_Z0 - 0.5), 180.0, "ave", Vector3(11.9, 0.1, AVE_Z0 - 0.3), 180.0)
	_signal_pole(Vector3(-CROSS_X - 0.4, 0.1, -10.6), 90.0, "cross", Vector3(-8.4, 0.1, AVE_Z0 - 0.3), 180.0)
	_signal_pole(Vector3(CROSS_X + 0.4, 0.1, -10.6), -90.0, "cross", Vector3(8.4, 0.1, AVE_Z1 + 0.3), 0.0)

# ─────────────────────────── 地铁入口亭 ───────────────────────────

func _build_kiosk() -> void:
	var k := Node3D.new()
	root.add_child(k)
	var glass_m := Gfx.glass(Color(0.35, 0.55, 0.65, 0.22))
	for cx in [-25.3, -19.2]:
		for cz in [5.3, 8.7]:
			box(k, Vector3(0.22, 3.9, 0.22), Vector3(cx, 2.0, cz), mat_steel)
	box(k, Vector3(6.4, 0.2, 3.8), Vector3(-22.25, 4.0, 7.0), mat_steel)
	box(k, Vector3(6.0, 0.05, 3.4), Vector3(-22.25, 4.14, 7.0), Gfx.mat(Color(0.15, 0.22, 0.28, 0.45), 0.05, 0.3), false)
	box(k, Vector3(0.06, 3.0, 3.4), Vector3(-25.3, 2.0, 7.0), glass_m, false)
	box(k, Vector3(6.0, 3.0, 0.06), Vector3(-22.25, 2.0, 8.7), glass_m, false)
	var sign_b := box(k, Vector3(3.2, 0.7, 0.14), Vector3(-22.25, 4.55, 5.2), Gfx.glow(Color(0.15, 0.55, 1.0), 2.6), false)
	sign_b.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	label(k, "METRO", Vector3(-22.25, 4.55, 5.1), 0.5, Color(1, 1, 1) * 2.0, 180.0, 4)
	omni(k, Vector3(-22.25, 3.2, 7.0), Color(0.78, 0.9, 1.0), 4.0, 9.0)

# ─────────────────────────── 地下：站厅、站台、轨道、隧道 ───────────────────────────

func _build_station_interior() -> void:
	var s := Node3D.new()
	s.name = "Station"
	root.add_child(s)
	var conc := Gfx.textured(Color(0.55, 0.55, 0.54), 0.8, 0.0, 0.3, 3.0, 80)
	var floor_m := Gfx.pavement()
	floor_m.set_shader_parameter("base_col", Vector3(0.55, 0.56, 0.57))
	floor_m.set_shader_parameter("tile", 0.9)
	floor_m.set_shader_parameter("wet_on", 0.0)
	# 站厅层楼板（带扶梯洞口）：厚度清晰可见
	boxr(s, -34.0, 1.0, -6.8, MEZZ_TOP, -7.0, CUT_Z, conc)
	boxr(s, 13.5, 34.0, -6.8, MEZZ_TOP, -7.0, CUT_Z, conc)
	boxr(s, 1.0, 13.5, -6.8, MEZZ_TOP, -7.0, 5.0, conc)
	boxr(s, 1.0, 13.5, -6.8, MEZZ_TOP, 8.7, CUT_Z, conc)
	boxr(s, -34.0, 1.0, MEZZ_TOP, MEZZ_TOP + 0.03, -7.0, CUT_Z, floor_m, false)
	boxr(s, 13.5, 34.0, MEZZ_TOP, MEZZ_TOP + 0.03, -7.0, CUT_Z, floor_m, false)
	boxr(s, 1.0, 13.5, MEZZ_TOP, MEZZ_TOP + 0.03, -7.0, 5.0, floor_m, false)
	# 站台与轨道
	var plat := Gfx.pavement()
	plat.set_shader_parameter("base_col", Vector3(0.5, 0.5, 0.5))
	plat.set_shader_parameter("tile", 0.8)
	plat.set_shader_parameter("wet_on", 0.0)
	boxr(s, -33.0, 33.0, -13.0, PLAT_TOP, 3.6, CUT_Z, conc)
	boxr(s, -33.0, 33.0, PLAT_TOP, PLAT_TOP + 0.02, 3.6, CUT_Z, plat, false)
	boxr(s, -33.0, 33.0, -13.0, PLAT_TOP, -7.0, -4.4, conc)
	boxr(s, -33.0, 33.0, PLAT_TOP, PLAT_TOP + 0.02, -7.0, -4.4, plat, false)
	var tactile := Gfx.mat(Color(0.95, 0.78, 0.1), 0.6)
	boxr(s, -33.0, 33.0, PLAT_TOP, PLAT_TOP + 0.04, 3.6, 4.1, tactile, false)
	boxr(s, -33.0, 33.0, PLAT_TOP, PLAT_TOP + 0.04, -4.9, -4.4, tactile, false)
	var ballast := Gfx.textured(Color(0.22, 0.22, 0.22), 0.95, 0.0, 1.5, 8.0, 90)
	boxr(s, -SLAB_X + 1.0, SLAB_X - 1.0, -13.0, -12.75, -4.4, 3.6, ballast)
	var rail := Gfx.textured(Color(0.5, 0.5, 0.52), 0.35, 0.95, 1.0, 1.0, 91)
	for tz in [TRACK_A_Z, TRACK_B_Z]:
		for dz in [-0.72, 0.72]:
			boxr(s, -SLAB_X + 1.0, SLAB_X - 1.0, -12.75, -12.6, tz + dz - 0.035, tz + dz + 0.035, rail)
	var sleeper_m := Gfx.textured(Color(0.3, 0.3, 0.3), 0.9, 0.0, 1.0, 3.0, 92)
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	var bm := BoxMesh.new()
	bm.size = Vector3(0.26, 0.1, 2.3)
	mm.mesh = bm
	var count := 0
	var xs: Array = []
	var x := -SLAB_X + 1.5
	while x < SLAB_X - 1.0:
		xs.append(x)
		x += 0.75
	mm.instance_count = xs.size() * 2
	for tz in [TRACK_A_Z, TRACK_B_Z]:
		for xv in xs:
			mm.set_instance_transform(count, Transform3D(Basis(), Vector3(xv, -12.7, tz)))
			count += 1
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.material_override = sleeper_m
	s.add_child(mmi)
	# 站台背墙 + 站名 + 站台灯
	var wall := Gfx.wall_tile(Color(0.88, 0.9, 0.9), Vector2(0.3, 0.6))
	boxr(s, -33.0, 33.0, PLAT_TOP, -6.8, -7.05, -6.95, wall, false)
	label(s, "VALLEY STATION", Vector3(-8.0, -8.8, -6.88), 0.9, Color(1, 1, 1) * 1.5, 0.0, 6)
	label(s, "VALLEY STATION", Vector3(10.0, -8.8, -6.88), 0.9, Color(1, 1, 1) * 1.5, 0.0, 6)
	var strip := Gfx.glow(Color(0.8, 0.92, 1.0), 6.0)
	for xv in range(-30, 32, 4):
		var xf := float(xv)
		box(s, Vector3(2.4, 0.06, 0.28), Vector3(xf, -6.9, 7.2), strip, false)
		box(s, Vector3(2.4, 0.06, 0.28), Vector3(xf, -6.9, -0.4), strip, false)
		box(s, Vector3(2.4, 0.06, 0.28), Vector3(xf, -6.9, -5.8), strip, false)
		omni(s, Vector3(xf, -7.4, 6.5), Color(0.78, 0.9, 1.0), 2.6, 8.5)
	for xv in range(-30, 32, 8):
		omni(s, Vector3(float(xv) + 3.0, -7.6, -0.2), Color(0.75, 0.88, 1.0), 2.2, 9.0)
	# 站厅：灯带、立柱、长椅、售票机、广告灯箱
	for xv in range(-32, 33, 4):
		var xf := float(xv)
		box(s, Vector3(2.4, 0.06, 0.3), Vector3(xf, -1.5, 6.3), strip, false)
		box(s, Vector3(2.4, 0.06, 0.3), Vector3(xf, -1.5, -2.5), strip, false)
		omni(s, Vector3(xf, -2.2, 5.0), Color(0.82, 0.92, 1.0), 2.3, 8.0)
	for xv in [-30.0, -14.0, 14.0, 30.0]:
		box(s, Vector3(0.7, 4.8, 0.7), Vector3(xv, -3.6, 0.0), wall)
	for xv in [-18.0, -4.0, 6.0, 18.0]:
		var lb := Gfx.shader_mat("""
shader_type spatial;
void fragment(){
	vec2 uv = UV;
	vec3 c = mix(vec3(0.1, 0.6, 1.0), vec3(1.0, 0.5, 0.2), uv.x + 0.3 * sin(TIME * 0.4 + uv.y * 4.0));
	ALBEDO = vec3(0.02);
	EMISSION = c * 1.3;
}
""")
		var ad := box(s, Vector3(0.1, 2.0, 1.4), Vector3(xv, -4.4, -6.9), lb, false)
		ad.rotation_degrees.y = 0.0
	for xv in [-16.0, -2.0, 18.0]:
		box(s, Vector3(2.0, 0.07, 0.55), Vector3(xv, MEZZ_TOP + 0.5, 1.0), Gfx.mat(Color(0.2, 0.2, 0.22), 0.5, 0.5))
		box(s, Vector3(0.08, 0.5, 0.45), Vector3(xv - 0.9, MEZZ_TOP + 0.25, 1.0), mat_steel)
		box(s, Vector3(0.08, 0.5, 0.45), Vector3(xv + 0.9, MEZZ_TOP + 0.25, 1.0), mat_steel)
	for xv in [-19.0, 8.0, 21.0]:
		var tm := box(s, Vector3(0.9, 1.9, 0.55), Vector3(xv, MEZZ_TOP + 0.95, -4.5), Gfx.textured(Color(0.12, 0.2, 0.34), 0.35, 0.6, 0.8, 2.0, 95))
		box(s, Vector3(0.6, 0.45, 0.04), Vector3(xv, MEZZ_TOP + 1.35, -4.2), Gfx.glow(Color(0.5, 0.85, 1.0), 2.6), false)
		omni(s, Vector3(xv, MEZZ_TOP + 1.6, -3.4), Color(0.5, 0.85, 1.0), 0.8, 3.5)
	# 隧道灯与线缆
	for xv in [-44.0, -40.0, 40.0, 44.0]:
		var tl := Gfx.glow(Color(1.0, 0.82, 0.55), 3.0)
		box(s, Vector3(0.9, 0.08, 0.14), Vector3(xv, -7.2, 0.0), tl, false)
		omni(s, Vector3(xv, -7.6, 0.0), Color(1.0, 0.82, 0.55), 0.0, 8.0)
	var plug := Gfx.mat(Color(0.0, 0.0, 0.0), 1.0)
	plug.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	for sg in [-1.0, 1.0]:
		boxr(s, sg * 205.0 - 1.5, sg * 205.0 + 1.5, -13.2, -6.9, -5.3, CUT_Z + 0.6, plug, false)
	for tz in [-4.8, 3.0]:
		box(s, Vector3(255.0, 0.1, 0.5), Vector3(0, -7.4, tz), Gfx.mat(Color(0.12, 0.12, 0.13), 0.7, 0.5))

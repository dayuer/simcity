class_name Models
extends RefCounted
## 程序化建模：车辆（侧视轮廓挤出）、行人（胶囊关节）、地铁车厢（中空，含车门、座椅、乘客）。

static var _mat_cache := {}
static var _glass: StandardMaterial3D
static var _tire: StandardMaterial3D
static var _hub: StandardMaterial3D
static var _black: StandardMaterial3D

static func cmat(c: Color, rough := 0.7, metal := 0.0) -> StandardMaterial3D:
	var k := "%s_%s_%s" % [c.to_html(), rough, metal]
	if not _mat_cache.has(k):
		_mat_cache[k] = Gfx.mat(c, rough, metal)
	return _mat_cache[k]

static func _init_shared() -> void:
	if _glass != null:
		return
	_glass = Gfx.mat(Color(0.03, 0.05, 0.07, 0.72), 0.03, 0.2)
	_glass.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	_tire = Gfx.mat(Color(0.025, 0.025, 0.027), 0.85, 0.0)
	_hub = Gfx.mat(Color(0.62, 0.64, 0.68), 0.25, 1.0)
	_black = Gfx.mat(Color(0.02, 0.02, 0.022), 0.5, 0.2)

# 侧视轮廓沿 z 挤出（x 前进，y 向上），两面渲染
static func extrude(profile: Array, width: float, mat: Material) -> MeshInstance3D:
	var pts := PackedVector2Array()
	for p in profile:
		pts.append(Vector2(p[0], p[1]))
	var idx := Geometry2D.triangulate_polygon(pts)
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var hz := width * 0.5
	for i in range(0, idx.size(), 3):
		for k in [0, 1, 2]:
			var p := pts[idx[i + k]]
			st.add_vertex(Vector3(p.x, p.y, hz))
		for k in [2, 1, 0]:
			var p := pts[idx[i + k]]
			st.add_vertex(Vector3(p.x, p.y, -hz))
	var n := pts.size()
	for i in range(n):
		var a := pts[i]
		var b := pts[(i + 1) % n]
		st.add_vertex(Vector3(a.x, a.y, hz))
		st.add_vertex(Vector3(b.x, b.y, hz))
		st.add_vertex(Vector3(b.x, b.y, -hz))
		st.add_vertex(Vector3(a.x, a.y, hz))
		st.add_vertex(Vector3(b.x, b.y, -hz))
		st.add_vertex(Vector3(a.x, a.y, -hz))
	st.generate_normals()
	var mi := MeshInstance3D.new()
	mi.mesh = st.commit()
	var m := mat.duplicate() as Material
	if m is BaseMaterial3D:
		(m as BaseMaterial3D).cull_mode = BaseMaterial3D.CULL_DISABLED
	mi.material_override = m
	return mi

static func paint_mirror(c: Color) -> Material:
	return Gfx.car_paint(c)

static func _box(p: Node3D, size: Vector3, pos: Vector3, m: Material, shadow := true) -> MeshInstance3D:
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

static func _cyl(p: Node3D, r: float, h: float, pos: Vector3, m: Material, rot := Vector3.ZERO, seg := 20) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var c := CylinderMesh.new()
	c.top_radius = r
	c.bottom_radius = r
	c.height = h
	c.radial_segments = seg
	c.rings = 1
	mi.mesh = c
	mi.position = pos
	mi.rotation_degrees = rot
	mi.material_override = m
	p.add_child(mi)
	return mi

static func _wheel(p: Node3D, pos: Vector3, r: float, w: float) -> Node3D:
	var pivot := Node3D.new()
	pivot.position = pos
	p.add_child(pivot)
	_cyl(pivot, r, w, Vector3.ZERO, _tire, Vector3(90, 0, 0), 24)
	_cyl(pivot, r * 0.62, w + 0.01, Vector3.ZERO, _hub, Vector3(90, 0, 0), 16)
	_box(pivot, Vector3(r * 1.1, r * 0.12, w + 0.02), Vector3.ZERO, _hub, false)
	_box(pivot, Vector3(r * 0.12, r * 1.1, w + 0.02), Vector3.ZERO, _hub, false)
	return pivot

# ─────────────────────────── 车辆 ───────────────────────────
## kind: sedan / suv / taxi / bus；局部 +x 为车头
static func car(kind: String, color: Color) -> Dictionary:
	_init_shared()
	var root := Node3D.new()
	var wheels: Array = []
	var tail_mat := Gfx.glow(Color(1.0, 0.04, 0.02), 0.6)
	var head_mat := Gfx.glow(Color(1.0, 0.93, 0.78), 5.0)
	var length := 4.6
	var wid := 1.82
	if kind == "bus":
		length = 8.4
		wid = 2.5
		var paint := Gfx.car_paint(color)
		_box(root, Vector3(length, 1.0, wid), Vector3(0, 0.78, 0), paint)
		_box(root, Vector3(length - 0.1, 1.55, wid - 0.1), Vector3(0, 2.05, 0), cmat(Color(0.04, 0.05, 0.06), 0.1, 0.1))
		var inside := Gfx.glow(Color(1.0, 0.92, 0.75), 1.1)
		_box(root, Vector3(length - 0.3, 1.2, wid - 0.06), Vector3(0, 2.1, 0), inside, false)
		for i in range(6):
			var xx := -3.3 + float(i) * 1.32
			_box(root, Vector3(0.1, 1.4, wid + 0.02), Vector3(xx, 2.08, 0), paint, false)
		_box(root, Vector3(length, 0.18, wid), Vector3(0, 2.95, 0), paint)
		_box(root, Vector3(1.8, 0.28, 1.2), Vector3(-2.0, 3.2, 0), cmat(Color(0.75, 0.77, 0.8), 0.5, 0.6))
		_box(root, Vector3(0.1, 0.36, 1.7), Vector3(length * 0.5 + 0.02, 2.75, 0), Gfx.glow(Color(1.0, 0.6, 0.1), 3.0), false)
		for xw in [2.7, -2.6]:
			for zw in [-1.1, 1.1]:
				wheels.append(_wheel(root, Vector3(xw, 0.5, zw * 1.0), 0.5, 0.3))
		for z in [-0.9, 0.9]:
			_box(root, Vector3(0.08, 0.2, 0.34), Vector3(length * 0.5, 0.95, z), head_mat, false)
			_box(root, Vector3(0.08, 0.2, 0.34), Vector3(-length * 0.5, 0.95, z), tail_mat, false)
	else:
		var paint_c := color
		if kind == "taxi":
			paint_c = Color(0.95, 0.68, 0.05)
		var paint := Gfx.car_paint(paint_c)
		var low: Array
		var cab: Array
		if kind == "suv":
			length = 4.9
			wid = 1.95
			low = [[-2.4, 0.34], [2.4, 0.34], [2.46, 0.7], [2.2, 1.0], [1.2, 1.08], [-2.3, 1.1], [-2.46, 0.8]]
			cab = [[-2.25, 1.08], [-2.2, 1.78], [0.65, 1.8], [1.4, 1.08]]
		else:
			low = [[-2.28, 0.32], [2.28, 0.32], [2.34, 0.62], [2.06, 0.88], [0.95, 0.96], [-1.7, 0.98], [-2.26, 0.9], [-2.34, 0.62]]
			cab = [[-1.5, 0.96], [-0.95, 1.48], [0.55, 1.48], [1.2, 0.96]]
		root.add_child(extrude(low, wid, paint))
		var gl := extrude(cab, wid * 0.9, _glass)
		root.add_child(gl)
		var cab_in := extrude(cab, wid * 0.8, cmat(Color(0.03, 0.03, 0.035), 0.9))
		root.add_child(cab_in)
		# 车顶漆面
		var rt: float = cab[1][1]
		_box(root, Vector3(cab[2][0] - cab[1][0] + 0.05, 0.05, wid * 0.88), Vector3((cab[1][0] + cab[2][0]) * 0.5, rt + 0.02, 0), paint)
		if kind == "taxi":
			_box(root, Vector3(0.6, 0.2, 0.28), Vector3(0, rt + 0.14, 0), Gfx.glow(Color(1.0, 0.9, 0.5), 3.0), false)
		var hl: float = low[1][0]
		for z in [-0.62, 0.62]:
			_box(root, Vector3(0.08, 0.13, 0.4), Vector3(hl + 0.02, 0.72, z * wid / 1.82), head_mat, false)
			_box(root, Vector3(0.08, 0.13, 0.4), Vector3(-hl - 0.02, 0.8, z * wid / 1.82), tail_mat, false)
		_box(root, Vector3(0.08, 0.2, wid * 0.52), Vector3(hl + 0.03, 0.46, 0), _black, false)
		for xw in [hl - 0.95, -hl + 0.95]:
			for zw in [-1, 1]:
				wheels.append(_wheel(root, Vector3(xw, 0.33, zw * (wid * 0.5 - 0.1)), 0.33, 0.24))
	var trim := cmat(Color(0.02, 0.02, 0.025), 0.5, 0.2)
	if kind != "bus":
		var hl2: float = length * 0.5
		_box(root, Vector3(length * 0.92, 0.3, wid * 0.9), Vector3(0, 0.3, 0), trim, false)
		_box(root, Vector3(0.14, 0.2, wid * 0.97), Vector3(hl2 - 0.02, 0.4, 0), trim)
		_box(root, Vector3(0.14, 0.2, wid * 0.97), Vector3(-hl2 + 0.02, 0.4, 0), trim)
		_box(root, Vector3(0.02, 0.12, 0.42), Vector3(-hl2 - 0.05, 0.55, 0), cmat(Color(0.9, 0.9, 0.85), 0.4), false)
		for sgn in [-1.0, 1.0]:
			_box(root, Vector3(length * 0.78, 0.07, 0.05), Vector3(0, 0.36, sgn * (wid * 0.5 - 0.0)), trim, false)
			_box(root, Vector3(0.015, 0.4, 0.015), Vector3(0.45, 0.72, sgn * (wid * 0.5 + 0.005)), trim, false)
			_box(root, Vector3(0.015, 0.4, 0.015), Vector3(-0.85, 0.72, sgn * (wid * 0.5 + 0.005)), trim, false)
			_box(root, Vector3(0.14, 0.09, 0.2), Vector3(0.95, 1.0, sgn * (wid * 0.5 + 0.1)), paint_mirror(color if kind != "taxi" else Color(0.95, 0.68, 0.05)), false)
			for xw in [hl2 - 0.95, -hl2 + 0.95]:
				_cyl(root, 0.4, 0.04, Vector3(xw, 0.33, sgn * (wid * 0.5 - 0.02)), trim, Vector3(90, 0, 0), 20)
	else:
		for sgn in [-1.0, 1.0]:
			_box(root, Vector3(0.02, 1.9, 0.9), Vector3(length * 0.5 - 1.6, 1.5, sgn * (wid * 0.5 + 0.01)), trim, false)
			_box(root, Vector3(length * 0.9, 0.06, 0.04), Vector3(0, 1.0, sgn * (wid * 0.5 + 0.01)), Gfx.glow(Color(1, 1, 1), 0.6), false)
	var shadow_blob := MeshInstance3D.new()
	shadow_blob.visible = false
	root.add_child(shadow_blob)
	var hl_spot := SpotLight3D.new()
	hl_spot.position = Vector3(length * 0.5 - 0.1, 0.8 if kind != "bus" else 1.0, 0)
	hl_spot.rotation = Vector3(deg_to_rad(-5.0), deg_to_rad(-90.0), 0)
	hl_spot.spot_range = 24.0
	hl_spot.spot_angle = 30.0
	hl_spot.spot_attenuation = 1.0
	hl_spot.light_energy = 7.0
	hl_spot.light_color = Color(1.0, 0.92, 0.78)
	hl_spot.shadow_enabled = false
	root.add_child(hl_spot)
	return {"root": root, "wheels": wheels, "tail": tail_mat, "length": length, "kind": kind, "width": wid}

# ─────────────────────────── 行人 ───────────────────────────
static func _caps(p: Node3D, r: float, h: float, pos: Vector3, m: Material, sc := Vector3.ONE) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var cm := CapsuleMesh.new()
	cm.radius = r
	cm.height = maxf(h, r * 2.0)
	cm.radial_segments = 12
	cm.rings = 4
	mi.mesh = cm
	mi.position = pos
	mi.scale = sc
	mi.material_override = m
	p.add_child(mi)
	return mi

static func ped(rng: RandomNumberGenerator) -> Dictionary:
	_init_shared()
	var skins := [Color(0.95, 0.78, 0.65), Color(0.82, 0.62, 0.46), Color(0.58, 0.4, 0.28), Color(0.38, 0.25, 0.18), Color(0.9, 0.72, 0.58)]
	var shirts := [Color(0.1, 0.12, 0.2), Color(0.55, 0.12, 0.12), Color(0.15, 0.3, 0.45), Color(0.85, 0.85, 0.82), Color(0.2, 0.2, 0.22), Color(0.82, 0.5, 0.12), Color(0.18, 0.4, 0.25), Color(0.6, 0.55, 0.8), Color(0.3, 0.3, 0.34)]
	var pants := [Color(0.12, 0.13, 0.18), Color(0.2, 0.2, 0.22), Color(0.3, 0.25, 0.18), Color(0.08, 0.08, 0.1), Color(0.25, 0.32, 0.5)]
	var hairs := [Color(0.05, 0.04, 0.03), Color(0.25, 0.15, 0.08), Color(0.55, 0.4, 0.2), Color(0.12, 0.1, 0.1), Color(0.6, 0.6, 0.6)]
	var skin: Color = skins[rng.randi() % skins.size()]
	var shirt: Color = shirts[rng.randi() % shirts.size()]
	var pant: Color = pants[rng.randi() % pants.size()]
	var hair: Color = hairs[rng.randi() % hairs.size()]
	var female := rng.randf() < 0.45
	var coat := rng.randf() < 0.4
	var root := Node3D.new()
	var body := Node3D.new()
	var sc := rng.randf_range(0.93, 1.07) * (0.96 if female else 1.0)
	body.scale = Vector3.ONE * sc
	root.add_child(body)
	var pant_m := cmat(pant, 0.85)
	var shirt_m := cmat(shirt, 0.8)
	var coat_m := cmat(shirt.darkened(0.25), 0.85)
	var skin_m := cmat(skin, 0.55)
	var shoe_m := cmat(Color(0.05, 0.05, 0.055), 0.45)
	var dress := female and rng.randf() < 0.4
	var legs: Array = []
	var knees: Array = []
	for z in [-0.095, 0.095]:
		var hip := Node3D.new()
		hip.position = Vector3(0, 0.93, z)
		body.add_child(hip)
		var leg_m: Material = skin_m if dress else pant_m
		_caps(hip, 0.078, 0.46, Vector3(0, -0.2, 0), leg_m, Vector3(1, 1, 0.95))
		var knee := Node3D.new()
		knee.position = Vector3(0, -0.43, 0)
		hip.add_child(knee)
		_caps(knee, 0.062, 0.46, Vector3(0, -0.2, 0), leg_m, Vector3(1, 1, 0.95))
		var foot := Node3D.new()
		foot.position = Vector3(0, -0.43, 0)
		knee.add_child(foot)
		_box(foot, Vector3(0.27, 0.075, 0.105), Vector3(0.06, -0.035, 0), shoe_m, false)
		legs.append(hip)
		knees.append(knee)
	# 骨盆 / 腰 / 胸
	_caps(body, 0.165, 0.2, Vector3(0, 0.98, 0), (cmat(shirt, 0.8) if dress else pant_m), Vector3(0.75, 1.0, 1.2 if not female else 1.3))
	var chest := MeshInstance3D.new()
	var cc := CylinderMesh.new()
	cc.top_radius = 0.17 if not female else 0.15
	cc.bottom_radius = 0.135 if not female else 0.12
	cc.height = 0.5
	cc.radial_segments = 14
	cc.rings = 1
	chest.mesh = cc
	chest.position = Vector3(0, 1.28, 0)
	chest.scale = Vector3(0.72, 1.0, 1.45 if not female else 1.3)
	chest.material_override = coat_m if coat else shirt_m
	body.add_child(chest)
	if coat:
		var skirt := MeshInstance3D.new()
		var sk := CylinderMesh.new()
		sk.top_radius = 0.14
		sk.bottom_radius = 0.2
		sk.height = 0.4
		sk.radial_segments = 14
		skirt.mesh = sk
		skirt.position = Vector3(0, 0.88, 0)
		skirt.scale = Vector3(0.75, 1.0, 1.35)
		skirt.material_override = coat_m
		body.add_child(skirt)
	elif dress:
		var sk2 := MeshInstance3D.new()
		var sk3 := CylinderMesh.new()
		sk3.top_radius = 0.13
		sk3.bottom_radius = 0.23
		sk3.height = 0.42
		sk3.radial_segments = 14
		sk2.mesh = sk3
		sk2.position = Vector3(0, 0.78, 0)
		sk2.scale = Vector3(0.9, 1.0, 1.15)
		sk2.material_override = shirt_m
		body.add_child(sk2)
	_caps(body, 0.05, 0.14, Vector3(0, 1.56, 0), skin_m)
	var arms: Array = []
	var elbows: Array = []
	for z in [-0.235, 0.235]:
		var sh := Node3D.new()
		sh.position = Vector3(0, 1.49, z)
		body.add_child(sh)
		_caps(sh, 0.05, 0.3, Vector3(0, -0.12, 0), coat_m if coat else shirt_m)
		var el := Node3D.new()
		el.position = Vector3(0, -0.28, 0)
		sh.add_child(el)
		_caps(el, 0.042, 0.3, Vector3(0, -0.12, 0), coat_m if coat else skin_m if rng.randf() < 0.3 else shirt_m)
		var hand := MeshInstance3D.new()
		var hm := SphereMesh.new()
		hm.radius = 0.045
		hm.height = 0.09
		hm.radial_segments = 8
		hm.rings = 4
		hand.mesh = hm
		hand.position = Vector3(0, -0.3, 0)
		hand.material_override = skin_m
		el.add_child(hand)
		arms.append(sh)
		elbows.append(el)
	var head := MeshInstance3D.new()
	var sm := SphereMesh.new()
	sm.radius = 0.105
	sm.height = 0.24
	sm.radial_segments = 16
	sm.rings = 10
	head.mesh = sm
	head.position = Vector3(0.012, 1.7, 0)
	head.scale = Vector3(0.95, 1.0, 0.88)
	head.material_override = skin_m
	body.add_child(head)
	var eye_m := cmat(Color(0.03, 0.03, 0.03), 0.3)
	for ez in [-0.038, 0.038]:
		_box(body, Vector3(0.012, 0.02, 0.022), Vector3(0.105, 1.715, ez), eye_m, false)
	_box(body, Vector3(0.02, 0.025, 0.03), Vector3(0.108, 1.68, 0), skin_m, false)
	var hr := MeshInstance3D.new()
	var hrm := SphereMesh.new()
	hrm.radius = 0.113
	hrm.height = 0.2
	hrm.radial_segments = 16
	hrm.rings = 6
	hr.mesh = hrm
	hr.position = Vector3(-0.02, 1.745, 0)
	hr.scale = Vector3(1.0, 1.0, 0.95)
	hr.material_override = cmat(hair, 0.7)
	body.add_child(hr)
	if female and rng.randf() < 0.6:
		_caps(body, 0.075, 0.3, Vector3(-0.08, 1.6, 0), cmat(hair, 0.7), Vector3(0.7, 1, 1.1))
	var bag := rng.randf()
	if bag < 0.3:
		_box(body, Vector3(0.14, 0.36, 0.3), Vector3(-0.2, 1.25, 0), cmat(Color(0.08, 0.08, 0.1), 0.7), false)
	elif bag < 0.5:
		_box(body, Vector3(0.12, 0.22, 0.3), Vector3(0.0, 0.92, 0.36), cmat(Color(0.35, 0.2, 0.1), 0.6), false)
	return {"root": root, "body": body, "legs": legs, "knees": knees, "arms": arms, "elbows": elbows, "scale": sc}

# ─────────────────────────── 地铁车厢（中空） ───────────────────────────
const CAR_LEN := 10.0
const CAR_W := 2.9
const FLOOR_Y := 0.85
const DOOR_X := [-3.0, 3.0]

static func train_car(is_head: bool, is_tail: bool, rng: RandomNumberGenerator) -> Dictionary:
	_init_shared()
	var root := Node3D.new()
	var silver := Gfx.textured(Color(0.74, 0.76, 0.79), 0.32, 0.85, 0.4, 1.0, 120)
	var blue := Gfx.glow(Color(0.1, 0.45, 0.95), 0.9)
	var floor_m := cmat(Color(0.32, 0.33, 0.35), 0.5)
	var seat_m := cmat(Color(0.1, 0.25, 0.55), 0.7)
	var hw := CAR_W * 0.5
	var lenh := CAR_LEN * 0.5
	var leaves: Array = []
	# 底盘、转向架
	_box(root, Vector3(CAR_LEN, 0.2, CAR_W - 0.3), Vector3(0, FLOOR_Y - 0.2, 0), cmat(Color(0.08, 0.08, 0.09), 0.6, 0.4))
	_box(root, Vector3(CAR_LEN - 0.1, 0.1, CAR_W - 0.06), Vector3(0, FLOOR_Y - 0.05, 0), floor_m)
	for bx in [-3.4, 3.4]:
		_box(root, Vector3(2.4, 0.38, 1.8), Vector3(bx, 0.4, 0), cmat(Color(0.05, 0.05, 0.06), 0.5, 0.6))
		for dz in [-0.72, 0.72]:
			for dx in [-0.6, 0.6]:
				_cyl(root, 0.4, 0.12, Vector3(bx + dx, 0.4, dz * 1.0), cmat(Color(0.35, 0.35, 0.38), 0.4, 0.9), Vector3(90, 0, 0), 16)
	# 车顶
	_box(root, Vector3(CAR_LEN, 0.15, CAR_W - 0.1), Vector3(0, 3.55, 0), silver)
	_box(root, Vector3(CAR_LEN, 0.1, CAR_W - 0.5), Vector3(0, 3.67, 0), silver)
	for ax in [-2.8, 2.8]:
		_box(root, Vector3(1.8, 0.28, 1.3), Vector3(ax, 3.84, 0), cmat(Color(0.55, 0.57, 0.6), 0.5, 0.7))
	# 两侧墙 + 窗 + 门洞
	var segs := [[-lenh, -3.7], [-2.3, 2.3], [3.7, lenh]]
	for sgn in [-1.0, 1.0]:
		var zc: float = sgn * (hw - 0.05)
		for sg in segs:
			var x0: float = sg[0]
			var x1: float = sg[1]
			var xc := (x0 + x1) * 0.5
			var wl := x1 - x0
			_box(root, Vector3(wl, 0.62, 0.1), Vector3(xc, FLOOR_Y + 0.31, zc), silver)
			_box(root, Vector3(wl, 0.18, 0.12), Vector3(xc, FLOOR_Y + 0.36, zc + sgn * 0.01), blue, false)
			_box(root, Vector3(wl, 0.72, 0.1), Vector3(xc, 3.15, zc), silver)
			_box(root, Vector3(wl, 1.2, 0.04), Vector3(xc, 2.1, zc), _glass, false)
			var wx := x0 + 0.0
			while wx <= x1 + 0.01:
				_box(root, Vector3(0.1, 1.25, 0.11), Vector3(wx, 2.1, zc), silver, false)
				wx += wl / 3.0 if wl > 3.0 else wl
		for dx in DOOR_X:
			_box(root, Vector3(1.4, 0.7, 0.1), Vector3(dx, 3.15, zc), silver)
			_box(root, Vector3(1.4, 0.12, 0.13), Vector3(dx, 3.55 - 0.02, zc), Gfx.glow(Color(0.2, 1.0, 0.4), 1.2), false)
			for ls in [-1.0, 1.0]:
				var leaf := Node3D.new()
				leaf.position = Vector3(dx + ls * 0.35, 0, zc + sgn * 0.075)
				root.add_child(leaf)
				_box(leaf, Vector3(0.7, 2.05, 0.05), Vector3(0, FLOOR_Y + 1.05, 0), silver)
				_box(leaf, Vector3(0.5, 1.25, 0.055), Vector3(0, FLOOR_Y + 1.35, 0), _glass, false)
				leaves.append({"node": leaf, "dir": ls, "side": sgn, "x": dx, "x0": dx + ls * 0.35})
	# 端墙
	for ex in [-1.0, 1.0]:
		var xe: float = ex * (lenh - 0.05)
		var front: bool = (ex > 0.0 and is_head) or (ex < 0.0 and is_tail)
		_box(root, Vector3(0.1, 2.7, CAR_W - 0.1), Vector3(xe, 2.2, 0), silver)
		if front:
			_box(root, Vector3(0.05, 0.9, CAR_W - 0.8), Vector3(xe + ex * 0.06, 2.5, 0), cmat(Color(0.015, 0.02, 0.03), 0.05, 0.3))
			for z in [-0.9, 0.9]:
				_box(root, Vector3(0.08, 0.2, 0.32), Vector3(xe + ex * 0.08, 1.4, z), Gfx.glow(Color(1.0, 0.95, 0.85) if is_head and ex > 0.0 else Color(1.0, 0.05, 0.03), 6.0), false)
		else:
			_box(root, Vector3(0.05, 1.3, 1.2), Vector3(xe + ex * 0.06, 2.0, 0), cmat(Color(0.02, 0.02, 0.03), 0.5))
	# 内装：顶灯、座椅、扶手
	var strip := Gfx.glow(Color(0.85, 0.95, 1.0), 3.4)
	for sx in [-3.0, 0.0, 3.0]:
		_box(root, Vector3(2.2, 0.04, 0.3), Vector3(sx, 3.42, 0), strip, false)
	for sgn in [-1.0, 1.0]:
		_box(root, Vector3(3.9, 0.12, 0.5), Vector3(0, FLOOR_Y + 0.46, sgn * (hw - 0.45)), seat_m)
		_box(root, Vector3(3.9, 0.5, 0.08), Vector3(0, FLOOR_Y + 0.75, sgn * (hw - 0.17)), seat_m)
		_box(root, Vector3(3.9, 0.36, 0.5), Vector3(0, FLOOR_Y + 0.22, sgn * (hw - 0.45)), cmat(Color(0.08, 0.08, 0.1), 0.6))
	_cyl(root, 0.025, 8.0, Vector3(0, 3.0, 0), cmat(Color(0.8, 0.82, 0.85), 0.3, 1.0), Vector3(0, 0, 90), 8)
	for px in [-3.0, 3.0, 0.0]:
		for pz in [-0.5, 0.5]:
			_cyl(root, 0.025, 2.2, Vector3(px, FLOOR_Y + 1.1, pz), cmat(Color(0.8, 0.82, 0.85), 0.3, 1.0), Vector3.ZERO, 8)
	var light := OmniLight3D.new()
	light.position = Vector3(0, 3.0, 0)
	light.light_color = Color(0.85, 0.94, 1.0)
	light.light_energy = 2.6
	light.omni_range = 8.5
	light.omni_attenuation = 1.3
	light.shadow_enabled = false
	root.add_child(light)
	# 车内站立乘客（静态，透过车窗可见）
	var n := rng.randi_range(2, 5)
	for i in range(n):
		var pd := ped(rng)
		var pr: Node3D = pd["root"]
		pr.position = Vector3(rng.randf_range(-4.0, 4.0), FLOOR_Y, rng.randf_range(-0.5, 0.5))
		pr.rotation.y = rng.randf_range(-PI, PI)
		_pose_idle(pd)
		root.add_child(pr)
	return {"root": root, "leaves": leaves}

static func _pose_idle(pd: Dictionary) -> void:
	for l in pd["legs"]:
		(l as Node3D).rotation.z = 0.0
	for a in pd["arms"]:
		(a as Node3D).rotation.z = 0.05
	for k in pd["knees"]:
		(k as Node3D).rotation.z = 0.0
	for e in pd["elbows"]:
		(e as Node3D).rotation.z = 0.15

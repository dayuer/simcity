class_name Escalator
extends Node3D
## 真实运动的台阶：每级踏板沿斜线移动，端部潜入梳齿板下；乘客的位置用同一个 s 参数，所以与台阶严格同步。

var top: Vector3
var bottom: Vector3
var down := true
var wid := 0.95
var speed := 0.5
var L := 1.0
var cosT := 1.0
var sinT := 0.0
var d := 0.4
var tw := 0.36
var n := 0
var phase := 0.0
var _tread: MultiMesh
var _riser: MultiMesh
var _lip: MultiMesh

func setup(t: Vector3, b: Vector3, is_down: bool, w := 0.95) -> void:
	top = t
	bottom = b
	down = is_down
	wid = w
	var hv := Vector3(b.x - t.x, 0.0, b.z - t.z)
	var horiz := hv.length()
	var drop := t.y - b.y
	L = sqrt(horiz * horiz + drop * drop)
	cosT = horiz / L
	sinT = drop / L
	var hd := hv.normalized()
	position = t
	basis = Basis(hd, Vector3.UP, hd.cross(Vector3.UP))
	d = tw / cosT
	n = int(ceil(L / d)) + 4
	_build()

func point_at(s: float) -> Vector3:
	return to_global(Vector3(s * cosT, -s * sinT, 0.0))

func _bx(p: Node3D, size: Vector3, pos: Vector3, m: Material, shadow := true) -> MeshInstance3D:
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

func _mm(mesh_size: Vector3, m: Material) -> MultiMesh:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	var bm := BoxMesh.new()
	bm.size = mesh_size
	mm.mesh = bm
	mm.instance_count = n
	var mi := MultiMeshInstance3D.new()
	mi.multimesh = mm
	mi.material_override = m
	add_child(mi)
	return mm

func _build() -> void:
	var steel := Gfx.textured(Color(0.55, 0.57, 0.6), 0.35, 0.9, 0.6, 1.0, 130)
	var dark := Gfx.textured(Color(0.1, 0.1, 0.11), 0.5, 0.7, 1.5, 3.0, 131)
	var rubber := Gfx.mat(Color(0.015, 0.015, 0.017), 0.35, 0.0)
	var yellow := Gfx.mat(Color(0.95, 0.75, 0.05), 0.5)
	_tread = _mm(Vector3(tw, 0.035, wid), dark)
	_riser = _mm(Vector3(0.03, tw * tan(asin(sinT)), wid), dark)
	_lip = _mm(Vector3(0.03, 0.036, wid), yellow)
	var inc := Node3D.new()
	inc.rotation.z = -asin(sinT)
	add_child(inc)
	_bx(inc, Vector3(L + 0.9, 0.5, wid + 0.55), Vector3(L * 0.5, -0.56, 0), dark)
	var glass := Gfx.glass(Color(0.55, 0.7, 0.8, 0.14))
	for sg in [-1.0, 1.0]:
		var zz: float = sg * (wid * 0.5 + 0.12)
		_bx(inc, Vector3(L + 0.6, 0.3, 0.22), Vector3(L * 0.5, 0.0, zz), steel)
		_bx(inc, Vector3(L + 0.5, 0.78, 0.03), Vector3(L * 0.5, 0.56, zz), glass, false)
		_bx(inc, Vector3(L + 0.7, 0.075, 0.11), Vector3(L * 0.5, 1.0, zz), rubber)
		_bx(inc, Vector3(L, 0.025, 0.03), Vector3(L * 0.5, -0.05, sg * (wid * 0.5 + 0.0)), Gfx.glow(Color(0.35, 0.8, 1.0), 3.0), false)
	for f in [0.3, 0.7]:
		var l := OmniLight3D.new()
		l.position = Vector3(L * f, 0.5, 0)
		l.light_color = Color(0.45, 0.8, 1.0)
		l.light_energy = 0.9
		l.omni_range = 3.2
		l.shadow_enabled = false
		inc.add_child(l)
	# 梳齿板
	var plate := Gfx.textured(Color(0.6, 0.6, 0.62), 0.4, 0.8, 1.0, 2.0, 132)
	_bx(self, Vector3(1.1, 0.05, wid + 0.55), Vector3(-0.55 + 0.05, -0.025 + 0.004, 0), plate)
	_bx(self, Vector3(0.04, 0.052, wid), Vector3(0.52, -0.024 + 0.004, 0), yellow, false)
	var bxp := L * cosT
	var byp := -L * sinT
	_bx(self, Vector3(1.1, 0.05, wid + 0.55), Vector3(bxp + 0.55 - 0.05, byp - 0.025 + 0.004, 0), plate)
	_bx(self, Vector3(0.04, 0.052, wid), Vector3(bxp - 0.52, byp - 0.024 + 0.004, 0), yellow, false)
	update_steps()

func _sink(s: float) -> float:
	var off := -0.12 * smoothstep(L - 0.25, L + 0.2, s) - 0.65 * smoothstep(L + 0.15, L + 0.8, s)
	off += -0.65 * (1.0 - smoothstep(0.0, 0.28, s)) if s < 0.5 else 0.0
	return off

func update_steps() -> void:
	var lc := float(n) * d
	var rise := tw * (sinT / cosT)
	for i in range(n):
		var s := fposmod(phase + float(i) * d, lc)
		var x := s * cosT
		var y := -s * sinT + _sink(s)
		if s > L + 0.9:
			y = -L * sinT - 0.7
			x = minf(x, L * cosT)
		_tread.set_instance_transform(i, Transform3D(Basis(), Vector3(x, y - 0.0175, 0)))
		_riser.set_instance_transform(i, Transform3D(Basis(), Vector3(x + tw * 0.5 - 0.015, y - rise * 0.5 - 0.035, 0)))
		_lip.set_instance_transform(i, Transform3D(Basis(), Vector3(x + tw * 0.5 + 0.0, y - 0.018, 0)))

func tick(dt: float) -> void:
	var lc := float(n) * d
	phase = fposmod(phase + (speed if down else -speed) * dt, lc)
	update_steps()


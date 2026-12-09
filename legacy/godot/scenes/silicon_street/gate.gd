class_name FareGate
extends Node3D
## 闸机：有人靠近时挡板收进机身，指示灯由红叉变绿箭头；通过后延迟关闭。

var open_amt := 0.0
var _req := 0.0
var _flaps: Array = []
var _red: StandardMaterial3D
var _green: StandardMaterial3D
var center := Vector3.ZERO

func build(pos: Vector3, rot_y: float) -> void:
	position = pos
	rotation.y = rot_y
	center = pos
	var steel := Gfx.textured(Color(0.7, 0.72, 0.75), 0.3, 0.9, 0.6, 1.0, 140)
	var body := Gfx.mat(Color(0.12, 0.14, 0.18), 0.35, 0.5)
	_red = Gfx.glow(Color(1, 0.1, 0.05), 3.0)
	_green = Gfx.glow(Color(0.2, 1.0, 0.45), 0.0)
	for sg in [-1.0, 1.0]:
		_b(Vector3(1.3, 1.0, 0.2), Vector3(0, 0.5, sg * 0.55), body)
		_b(Vector3(1.32, 0.05, 0.22), Vector3(0, 1.02, sg * 0.55), steel)
		_b(Vector3(0.22, 0.01, 0.1), Vector3(0.3, 1.056, sg * 0.55), _red, false)
		_b(Vector3(0.22, 0.01, 0.1), Vector3(0.3, 1.058, sg * 0.55), _green, false)
		_b(Vector3(0.3, 0.2, 0.02), Vector3(-0.1, 0.8, sg * 0.445), Gfx.glow(Color(0.5, 0.85, 1.0), 2.0), false)
		var piv := Node3D.new()
		piv.position = Vector3(0.05, 0.0, sg * 0.45)
		add_child(piv)
		var f := _b(Vector3(0.03, 0.85, 0.43), Vector3(0, 0.62, -sg * 0.215), Gfx.glow(Color(1.0, 0.6, 0.15), 0.8), false, piv)
		f.material_override = Gfx.glass(Color(1.0, 0.65, 0.2, 0.42))
		_flaps.append({"pivot": piv, "sg": sg})
	var l := OmniLight3D.new()
	l.position = Vector3(0, 1.3, 0)
	l.light_color = Color(0.4, 1.0, 0.6)
	l.light_energy = 0.0
	l.omni_range = 2.5
	l.name = "L"
	add_child(l)

func _b(size: Vector3, pos: Vector3, m: Material, shadow := true, parent: Node3D = null) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var bm := BoxMesh.new()
	bm.size = size
	mi.mesh = bm
	mi.position = pos
	mi.material_override = m
	if not shadow:
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	(parent if parent != null else self).add_child(mi)
	return mi

func request() -> void:
	_req = 0.9

func tick(dt: float) -> void:
	_req = maxf(0.0, _req - dt)
	var tgt := 1.0 if _req > 0.0 else 0.0
	open_amt = move_toward(open_amt, tgt, dt * 3.2)
	var e := smoothstep(0.0, 1.0, open_amt)
	for f in _flaps:
		(f["pivot"] as Node3D).scale.z = lerpf(1.0, 0.04, e)
	_red.emission_energy_multiplier = 3.0 * (1.0 - e)
	_green.emission_energy_multiplier = 4.0 * e
	(get_node("L") as OmniLight3D).light_energy = 0.7 * e

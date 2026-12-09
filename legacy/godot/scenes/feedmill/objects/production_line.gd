class_name ProductionLineObject
extends Node3D
## 8道工业流水线独立 3D Object：按真实机械原理驱动（振动/旋转/指针摆动/蒸汽/回流），严禁整体闪动缩放

var running: bool = false
var _t: float = 0.0

var _sieve_tray: Node3D
var _mag_roller: Node3D
var _mill_pulley: Node3D
var _scale_needle: Node3D
var _belt_pellets: Array[Node3D] = []
var _mixer_shaft: Node3D
var _pellet_die: Node3D
var _steam_puffs: Array[Node3D] = []
var _cooler_fan: Node3D
var _cooler_tray: Node3D
var _recycle_crumbs: Array[Node3D] = []

func _ready() -> void:
	_build_8_stage_line()

func _build_8_stage_line() -> void:
	var steel := LowPolyBuilder.matte(Color("#52667a"), 0.55, 0.3)
	var teal := LowPolyBuilder.matte(Color("#2f7a6d"), 0.65, 0.2)
	var dark := LowPolyBuilder.matte(Color("#363d45"), 0.75, 0.2)
	var pipe_mat := LowPolyBuilder.matte(Color("#aeb8c2"), 0.45, 0.35)
	var corn_mat := LowPolyBuilder.matte(Color("#eab839"), 0.9)
	var steam_mat := LowPolyBuilder.matte(Color("#eef5fa"), 0.95)

	# ① 清理筛 (X=-6.2, Z=-1.6) —— 筛箱水平往复振动
	var m1 := Node3D.new()
	m1.position = Vector3(-6.2, 0.0, -1.6)
	add_child(m1)
	LowPolyBuilder.add_box(m1, Vector3(1.5, 0.6, 1.2), Vector3(0, 0.3, 0), dark)
	_sieve_tray = Node3D.new()
	_sieve_tray.position = Vector3(0, 0.85, 0)
	LowPolyBuilder.add_box(_sieve_tray, Vector3(1.4, 0.38, 1.1), Vector3.ZERO, teal)
	m1.add_child(_sieve_tray)
	m1.add_child(LowPolyBuilder.create_floating_label("①清理筛", Vector3(0, 1.75, 0)))

	# ② 磁选机 (X=-4.2, Z=-1.6) —— 磁辊绕 Z 轴匀速旋转
	var m2 := Node3D.new()
	m2.position = Vector3(-4.2, 0.0, -1.6)
	add_child(m2)
	LowPolyBuilder.add_box(m2, Vector3(1.1, 0.9, 1.1), Vector3(0, 0.45, 0), steel)
	_mag_roller = Node3D.new()
	_mag_roller.position = Vector3(0, 1.02, 0)
	LowPolyBuilder.add_cylinder(_mag_roller, 0.34, 0.34, 0.95, Vector3.ZERO, pipe_mat, Vector3(90, 0, 0))
	LowPolyBuilder.add_box(_mag_roller, Vector3(0.72, 0.08, 0.98), Vector3.ZERO, dark)
	m2.add_child(_mag_roller)
	m2.add_child(LowPolyBuilder.create_floating_label("②磁选机", Vector3(0, 1.75, 0)))

	# ③ 锤片粉碎机 (X=-2.1, Z=-1.6) —— 侧面皮带轮高速旋转
	var m3 := Node3D.new()
	m3.position = Vector3(-2.1, 0.0, -1.6)
	add_child(m3)
	LowPolyBuilder.add_box(m3, Vector3(1.45, 1.35, 1.25), Vector3(0, 0.68, 0), teal)
	_mill_pulley = Node3D.new()
	_mill_pulley.position = Vector3(0, 0.72, 0.68)
	LowPolyBuilder.add_cylinder(_mill_pulley, 0.36, 0.36, 0.14, Vector3.ZERO, dark, Vector3(90, 0, 0))
	LowPolyBuilder.add_box(_mill_pulley, Vector3(0.66, 0.1, 0.18), Vector3.ZERO, pipe_mat)
	m3.add_child(_mill_pulley)
	m3.add_child(LowPolyBuilder.create_floating_label("③锤片粉碎机", Vector3(0, 1.95, 0)))

	# ④ 大小配料秤 (X=-2.1, Z=1.35) + 2.2m 高架管路汇入 ⑤
	var m4 := Node3D.new()
	m4.position = Vector3(-2.1, 0.0, 1.35)
	add_child(m4)
	LowPolyBuilder.add_box(m4, Vector3(1.5, 1.1, 1.1), Vector3(0, 0.55, 0), steel)
	LowPolyBuilder.add_box(m4, Vector3(0.55, 0.55, 0.1), Vector3(0, 1.25, 0.56), LowPolyBuilder.matte(Color("#eef2f5")))
	_scale_needle = Node3D.new()
	_scale_needle.position = Vector3(0, 1.25, 0.63)
	LowPolyBuilder.add_box(_scale_needle, Vector3(0.05, 0.24, 0.04), Vector3(0, 0.08, 0), LowPolyBuilder.matte(Color("#d9483b")))
	m4.add_child(_scale_needle)
	# 2.2m 高架输料管跨过通道连向 ⑤
	LowPolyBuilder.add_cylinder(self, 0.14, 0.14, 2.2, Vector3(-2.1, 1.1, 1.35), pipe_mat)
	LowPolyBuilder.add_box(self, Vector3(2.2, 0.22, 0.22), Vector3(-1.05, 2.25, 0.4), pipe_mat, Vector3(0, 38, 0))
	m4.add_child(LowPolyBuilder.create_floating_label("④配料秤", Vector3(0, 1.9, 0)))

	# ⑤ 封闭输送带 (X=0.0, Z=-1.6) —— 物料块沿 +X 匀速流转
	var m5 := Node3D.new()
	m5.position = Vector3(0.0, 0.0, -1.6)
	add_child(m5)
	LowPolyBuilder.add_box(m5, Vector3(2.0, 0.55, 0.85), Vector3(0, 0.65, 0), dark)
	for i in range(4):
		var pellet := Node3D.new()
		pellet.position = Vector3(-0.8 + i * 0.5, 1.02, 0.0)
		LowPolyBuilder.add_box(pellet, Vector3(0.26, 0.18, 0.42), Vector3.ZERO, corn_mat)
		m5.add_child(pellet)
		_belt_pellets.append(pellet)
	m5.add_child(LowPolyBuilder.create_floating_label("⑤封闭输送带", Vector3(0, 1.65, 0)))

	# ⑥ 卧式混合机 (X=2.2, Z=-1.6) —— 内部桨叶主轴旋转
	var m6 := Node3D.new()
	m6.position = Vector3(2.2, 0.0, -1.6)
	add_child(m6)
	LowPolyBuilder.add_box(m6, Vector3(1.6, 1.2, 1.25), Vector3(0, 0.6, 0), steel)
	_mixer_shaft = Node3D.new()
	_mixer_shaft.position = Vector3(0, 1.28, 0)
	LowPolyBuilder.add_cylinder(_mixer_shaft, 0.14, 0.14, 1.35, Vector3.ZERO, pipe_mat, Vector3(0, 0, 90))
	LowPolyBuilder.add_box(_mixer_shaft, Vector3(1.1, 0.08, 0.58), Vector3.ZERO, corn_mat)
	m6.add_child(_mixer_shaft)
	m6.add_child(LowPolyBuilder.create_floating_label("⑥卧式混合机", Vector3(0, 1.9, 0)))

	# ⑦ 蒸汽制粒机 (X=4.3, Z=-1.6) —— 环模旋转 + 顶部蒸汽缓慢上升
	var m7 := Node3D.new()
	m7.position = Vector3(4.3, 0.0, -1.6)
	add_child(m7)
	LowPolyBuilder.add_box(m7, Vector3(1.4, 1.55, 1.3), Vector3(0, 0.78, 0), teal)
	_pellet_die = Node3D.new()
	_pellet_die.position = Vector3(0, 0.9, 0.7)
	LowPolyBuilder.add_cylinder(_pellet_die, 0.34, 0.34, 0.14, Vector3.ZERO, pipe_mat, Vector3(90, 0, 0))
	LowPolyBuilder.add_box(_pellet_die, Vector3(0.6, 0.08, 0.18), Vector3.ZERO, dark)
	m7.add_child(_pellet_die)
	for i in range(3):
		var puff := Node3D.new()
		puff.position = Vector3(0.0, 1.7 + i * 0.45, 0.0)
		LowPolyBuilder.add_box(puff, Vector3(0.32, 0.24, 0.32), Vector3.ZERO, steam_mat)
		m7.add_child(puff)
		_steam_puffs.append(puff)
	m7.add_child(LowPolyBuilder.create_floating_label("⑦蒸汽制粒机", Vector3(0, 2.35, 0)))

	# ⑧ 冷却分级筛 (X=6.3, Z=-1.6) —— 顶部风机旋转 + 筛床微振 + 碎屑回流管回接 ⑦
	var m8 := Node3D.new()
	m8.position = Vector3(6.3, 0.0, -1.6)
	add_child(m8)
	LowPolyBuilder.add_box(m8, Vector3(1.45, 1.0, 1.25), Vector3(0, 0.5, 0), steel)
	_cooler_tray = Node3D.new()
	_cooler_tray.position = Vector3(0, 1.12, 0)
	LowPolyBuilder.add_box(_cooler_tray, Vector3(1.3, 0.24, 1.1), Vector3.ZERO, teal)
	m8.add_child(_cooler_tray)
	_cooler_fan = Node3D.new()
	_cooler_fan.position = Vector3(0, 1.48, 0)
	LowPolyBuilder.add_box(_cooler_fan, Vector3(0.9, 0.06, 0.16), Vector3.ZERO, dark)
	LowPolyBuilder.add_box(_cooler_fan, Vector3(0.16, 0.06, 0.9), Vector3.ZERO, dark)
	m8.add_child(_cooler_fan)
	m8.add_child(LowPolyBuilder.create_floating_label("⑧冷却分级筛", Vector3(0, 2.1, 0)))

	# 碎屑回流管（⑧ 底部 -> ⑦ 顶部）
	LowPolyBuilder.add_box(self, Vector3(2.05, 0.16, 0.16), Vector3(5.3, 2.05, -2.25), pipe_mat)
	for i in range(3):
		var c := Node3D.new()
		c.position = Vector3(6.1 - i * 0.65, 2.05, -2.25)
		LowPolyBuilder.add_box(c, Vector3(0.18, 0.18, 0.18), Vector3.ZERO, corn_mat)
		add_child(c)
		_recycle_crumbs.append(c)

func _process(delta: float) -> void:
	if not running:
		return
	_t += delta

	# ① 清理筛往复振动
	if _sieve_tray:
		_sieve_tray.position.x = sin(_t * 32.0) * 0.06
	# ② 磁选滚筒旋转
	if _mag_roller:
		_mag_roller.rotate_z(-delta * 4.5)
	# ③ 粉碎机皮带轮旋转
	if _mill_pulley:
		_mill_pulley.rotate_z(-delta * 11.0)
	# ④ 配料秤指针摆动
	if _scale_needle:
		_scale_needle.rotation.z = sin(_t * 2.8) * 0.55
	# ⑤ 输送带物料匀速前进
	for p in _belt_pellets:
		p.position.x += delta * 1.15
		if p.position.x > 0.85:
			p.position.x = -0.85
	# ⑥ 混合机桨叶翻转
	if _mixer_shaft:
		_mixer_shaft.rotate_x(delta * 4.2)
	# ⑦ 制粒机环模旋转 + 蒸汽上飘
	if _pellet_die:
		_pellet_die.rotate_z(delta * 6.0)
	for i in range(_steam_puffs.size()):
		var puff := _steam_puffs[i]
		puff.position.y += delta * 0.75
		if puff.position.y > 3.1:
			puff.position.y = 1.65
		var s := 0.7 + (puff.position.y - 1.65) * 0.35
		puff.scale = Vector3(s, s * 0.8, s)
	# ⑧ 冷却风机旋转 + 筛床振动 + 碎屑回流向 ⑦ 移动
	if _cooler_fan:
		_cooler_fan.rotate_y(delta * 9.0)
	if _cooler_tray:
		_cooler_tray.position.z = sin(_t * 26.0) * 0.04
	for c in _recycle_crumbs:
		c.position.x -= delta * 1.1
		if c.position.x < 4.35:
			c.position.x = 6.25

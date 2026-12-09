class_name People
extends Node3D
## 行人系统：路径点状态机。过街等红绿灯、扶梯随台阶移动、过闸机（闸机自动开合）、站台候车、上下车。
## 站厅→站台→列车→站台→站厅→街道构成闭环，进出口都在建筑内部（门/车厢），不会凭空出现或消失。

const GY := 0.12
const MY := -5.97
const PY := -11.76
const MAX_PEDS := 120

var world: StreetWorld
var traffic: TrafficSignals
var train: MetroTrain
var esc_dn1: Escalator   # 地面 -> 站厅
var esc_up1: Escalator   # 站厅 -> 地面
var esc_dn2: Escalator   # 站厅 -> 站台
var esc_up2: Escalator   # 站台 -> 站厅
var gates_e: Array = []
var gates_w: Array = []
var peds: Array = []
var rng := RandomNumberGenerator.new()
var _spawn_t := 1.0
var _grid := {}
var _riders_spawned := false
var _door_open_prev := false

func _ready() -> void:
	rng.seed = 21

func W(p: Vector3, v := 0.0) -> Dictionary:
	return {"k": "walk", "p": p, "v": v}

func _lane(dx: float, tx: float) -> float:
	return -10.6 if tx > dx else -9.4

func _gp(x: float, z: float) -> Vector3:
	return Vector3(x, GY, z)

# ───────────── 路线片段 ─────────────

func _exit_door(d: Dictionary, tx: float) -> Array:
	var o: Vector3 = d["out"]
	var f: Vector3 = d["face"]
	var lz := _lane(o.x, tx)
	var a: Array = [W(_gp(o.x, o.z), 1.2)]
	if absf(f.x) > 0.5:
		var sx := signf(o.x) * 7.0
		a.append(W(_gp(sx, o.z)))
		a.append(W(_gp(sx, lz)))
	else:
		a.append(W(_gp(o.x, lz)))
	return a

func _enter_door(d: Dictionary, from_x: float) -> Array:
	var o: Vector3 = d["out"]
	var f: Vector3 = d["face"]
	var ins: Vector3 = d["inside"]
	var lz := _lane(from_x, o.x)
	var a: Array = []
	if absf(f.x) > 0.5:
		var sx := signf(o.x) * 7.0
		a.append(W(_gp(sx, lz)))
		a.append(W(_gp(sx, o.z)))
	else:
		a.append(W(_gp(o.x, lz)))
	a.append(W(_gp(o.x, o.z), 1.2))
	a.append(W(_gp(ins.x, ins.z), 1.2))
	a.append({"k": "hide"})
	return a

func _cross_north_to_south(cx: float, x_from: float) -> Array:
	var lx := cx + (0.8 if rng.randf() < 0.5 else -0.8)
	var a: Array = []
	a.append(W(_gp(lx, _lane(x_from, lx)), 0.0))
	a.append({"k": "curb", "p": _gp(lx, -9.1)})
	a.append(W(_gp(lx, 5.7), 1.7))
	return a

func _cross_south_to_north(cx: float) -> Array:
	var lx := cx + (0.8 if rng.randf() < 0.5 else -0.8)
	return [{"k": "curb", "p": _gp(lx, 5.75)}, W(_gp(lx, -9.0), 1.7)]

func _esc(e: Escalator, from_top: bool) -> Dictionary:
	return {"k": "esc", "e": e, "top": from_top}

func _plan_metro_in(d: Dictionary) -> Array:
	var o: Vector3 = d["out"]
	var west := o.x < 0.0
	var cx := -9.9 if west else 9.9
	var a: Array = _exit_door(d, cx)
	a.append_array(_cross_north_to_south(cx, o.x))
	if not west:
		a.append(W(_gp(8.0, 6.8)))
	a.append(W(_gp(-13.5, 6.8)))
	a.append(W(_gp(-18.2, 6.3)))
	var tp := esc_dn1.point_at(0.0)
	a.append(W(Vector3(tp.x, tp.y, tp.z), 1.0))
	a.append(_esc(esc_dn1, true))
	var gl: FareGate = gates_e[rng.randi() % gates_e.size()]
	a.append(W(Vector3(-26.5, MY, 6.1)))
	a.append(W(Vector3(-11.5, MY, gl.center.z)))
	a.append({"k": "walk", "p": Vector3(-8.0, MY, gl.center.z), "v": 1.2, "gate": gl})
	a.append(W(Vector3(-5.5, MY, gl.center.z)))
	a.append(W(Vector3(10.5, MY, 6.0)))
	var tp2 := esc_dn2.point_at(0.0)
	a.append(W(Vector3(tp2.x, tp2.y, tp2.z), 1.0))
	a.append(_esc(esc_dn2, true))
	var k := rng.randi() % 6
	a.append({"k": "wait_train", "door": k, "p": Vector3(0, PY, 0)})
	return a

func _plan_street_walk(d: Dictionary) -> Array:
	var o: Vector3 = d["out"]
	var same: Array = []
	for dd in world.doors:
		if (dd["out"] as Vector3) != o and signf((dd["out"] as Vector3).x) == signf(o.x):
			same.append(dd)
	var d2: Dictionary = same[rng.randi() % same.size()] if same.size() > 0 else d
	var a: Array = _exit_door(d, (d2["out"] as Vector3).x)
	a.append_array(_enter_door(d2, o.x))
	return a

func _plan_alight(door_k: int) -> Array:
	var dx := train.door_x(door_k)
	var a: Array = [W(Vector3(dx, PY, 3.45), 1.1), W(Vector3(dx, PY, 5.0), 1.3)]
	var bp := esc_up2.point_at(esc_up2.L)
	a.append(W(Vector3(bp.x - 0.3, bp.y, bp.z), 1.3))
	a.append(W(Vector3(bp.x, bp.y, bp.z), 1.0))
	a.append(_esc(esc_up2, false))
	var gl: FareGate = gates_w[rng.randi() % gates_w.size()]
	a.append(W(Vector3(11.0, MY, 7.5)))
	a.append(W(Vector3(-4.5, MY, gl.center.z)))
	a.append({"k": "walk", "p": Vector3(-8.0, MY, gl.center.z), "v": 1.2, "gate": gl})
	a.append(W(Vector3(-11.0, MY, gl.center.z)))
	a.append(W(Vector3(-26.5, MY, 7.6)))
	var bp1 := esc_up1.point_at(esc_up1.L)
	a.append(W(Vector3(bp1.x, bp1.y, bp1.z), 1.0))
	a.append(_esc(esc_up1, false))
	a.append(W(_gp(-16.5, 7.0)))
	# 去某家店
	var west := rng.randf() < 0.55
	var cands: Array = []
	for dd in world.doors:
		if (signf((dd["out"] as Vector3).x) < 0.0) == west:
			cands.append(dd)
	if cands.size() == 0:
		cands = world.doors
	var dd2: Dictionary = cands[rng.randi() % cands.size()]
	var cx := -9.9 if west else 9.9
	if not west:
		a.append(W(_gp(8.0, 6.8)))
	else:
		a.append(W(_gp(-12.0, 6.6)))
	a.append_array(_cross_south_to_north(cx))
	a.append_array(_enter_door(dd2, cx))
	return a

# ───────────── 生成 ─────────────

func _new_ped(pos: Vector3, yaw: float, wps: Array) -> Dictionary:
	var m := Models.ped(rng)
	var node: Node3D = m["root"]
	add_child(node)
	var p := {"node": node, "body": m["body"], "legs": m["legs"], "knees": m["knees"], "elbows": m["elbows"], "arms": m["arms"], "pos": pos, "yaw": yaw, "sp": 0.0, "phase": rng.randf() * 6.28,
		"wps": wps, "state": "walk", "base": rng.randf_range(1.2, 1.5), "wait": 0.0, "go": 0.0, "off": rng.randf_range(-0.25, 0.25)}
	peds.append(p)
	_apply(p)
	return p

func _spawn_street() -> void:
	if world.doors.size() == 0:
		return
	var d: Dictionary = world.doors[rng.randi() % world.doors.size()]
	var ins: Vector3 = d["inside"]
	var f: Vector3 = d["face"]
	var plan: Array = _plan_metro_in(d) if rng.randf() < 0.7 else _plan_street_walk(d)
	_new_ped(Vector3(ins.x, GY, ins.z), atan2(-f.z, f.x), plan)

func _spawn_riders() -> void:
	# 列车尚在隧道里时，就把要下车的乘客放进车厢，随车移动，开门后下车
	for k in range(6):
		var n := rng.randi_range(0, 2)
		for i in range(n):
			var ci := k / 2
			var dxl: float = [-3.0, 3.0][k % 2]
			var local := Vector3(dxl + rng.randf_range(-0.5, 0.5), Models.FLOOR_Y, rng.randf_range(0.5, 1.0))
			var p := _new_ped(Vector3(0, PY, 0), 0.0, _plan_alight(k))
			p["state"] = "train"
			p["car"] = train.cars[ci]
			p["loff"] = local
			p["alight"] = true
			p["yoff"] = -PI * 0.5

# ───────────── 更新 ─────────────

func _process(dt: float) -> void:
	step(minf(dt, 0.05))

func step(dt: float) -> void:
	if world == null or train == null:
		return
	_spawn_t -= dt
	if _spawn_t <= 0.0:
		_spawn_t = rng.randf_range(0.45, 1.1)
		if peds.size() < MAX_PEDS:
			_spawn_street()
	if train.state == "arrive" and not _riders_spawned:
		_riders_spawned = true
		_spawn_riders()
	if train.state == "wait":
		_riders_spawned = false
	var open_now := train.door_open()
	var dead: Array = []
	_build_grid()
	for p in peds:
		_update(p, dt, dead)
	for p in dead:
		(p["node"] as Node3D).queue_free()
		for i in range(peds.size()):
			if is_same(peds[i], p):
				peds.remove_at(i)
				break
	_door_open_prev = open_now

func _build_grid() -> void:
	_grid.clear()
	for p in peds:
		if p["state"] != "walk":
			continue
		var pos: Vector3 = p["pos"]
		var key := Vector3i(floori(pos.x / 1.0), floori(pos.z / 1.0), _level(pos.y))
		if not _grid.has(key):
			_grid[key] = []
		_grid[key].append(p)

func _level(y: float) -> int:
	return 0 if y > -3.0 else (1 if y > -9.0 else 2)

func _separation(p: Dictionary, dt: float) -> Vector3:
	var pos: Vector3 = p["pos"]
	var cx := floori(pos.x)
	var cz := floori(pos.z)
	var lv := _level(pos.y)
	var push := Vector3.ZERO
	for ix in range(-1, 2):
		for iz in range(-1, 2):
			var key := Vector3i(cx + ix, cz + iz, lv)
			if not _grid.has(key):
				continue
			for o in _grid[key]:
				if is_same(o, p):
					continue
				var d: Vector3 = pos - (o["pos"] as Vector3)
				d.y = 0.0
				var l := d.length()
				if l < 0.55 and l > 0.001:
					push += d / l * (0.55 - l)
	return push * 1.6 * dt

func _update(p: Dictionary, dt: float, dead: Array) -> void:
	var st: String = p["state"]
	if st == "train":
		_update_train(p, dt)
		return
	if st == "esc":
		_update_esc(p, dt)
		return
	if p["wps"].size() == 0:
		dead.append(p)
		return
	var wp: Dictionary = p["wps"][0]
	var k: String = wp["k"]
	if k == "hide":
		dead.append(p)
		return
	if k == "esc":
		var e: Escalator = wp["e"]
		p["state"] = "esc"
		p["esc"] = e
		p["s"] = 0.0 if wp["top"] else e.L
		p["wps"].pop_front()
		return
	if k == "curb":
		var cp: Vector3 = wp["p"]
		if not wp.has("arrived"):
			if _walk_to(p, cp, dt, p["base"], 0.2, null):
				wp["arrived"] = true
			return
		_idle(p, dt)
		var hold: float = p["wait"] + dt
		p["wait"] = hold
		if traffic.phase == 4 and traffic.t < 3.0:
			p["wps"].pop_front()
			p["wait"] = 0.0
		return
	if k == "wait_train":
		_update_wait_train(p, wp, dt)
		return
	if k == "board":
		_update_board(p, wp, dt)
		return
	var tgt: Vector3 = wp["p"]
	var spd: float = wp["v"] if wp["v"] > 0.0 else p["base"]
	var g: FareGate = wp.get("gate", null)
	if _walk_to(p, tgt, dt, spd, 0.3, g):
		p["wps"].pop_front()

func _walk_to(p: Dictionary, tgt: Vector3, dt: float, spd: float, rad: float, gate: FareGate) -> bool:
	var pos: Vector3 = p["pos"]
	var to := Vector3(tgt.x - pos.x, 0.0, tgt.z - pos.z)
	var dist := to.length()
	if dist < rad:
		p["sp"] = move_toward(p["sp"], 0.0, 4.0 * dt)
		return true
	var want := spd
	if gate != null:
		var gd := Vector2(pos.x - gate.center.x, pos.z - gate.center.z).length()
		if gd < 2.6:
			gate.request()
		if gd < 1.0 and gate.open_amt < 0.85 and (tgt - gate.center).dot(Vector3(tgt.x - pos.x, 0, tgt.z - pos.z)) > 0.0:
			want = 0.0
	if dist < 1.2 and rad < 0.25:
		want = minf(want, 0.4 + dist * 0.9)
	p["sp"] = move_toward(p["sp"], want, 2.2 * dt)
	var dir := to / dist
	var sep := _separation(p, dt)
	pos += dir * p["sp"] * dt + sep
	pos.y = move_toward(pos.y, tgt.y, 5.0 * dt)
	p["pos"] = pos
	var ty := atan2(-dir.z, dir.x)
	p["yaw"] = lerp_angle(p["yaw"], ty, 1.0 - exp(-9.0 * dt))
	_anim(p, dt)
	_apply(p)
	return false

func _idle(p: Dictionary, dt: float) -> void:
	p["sp"] = move_toward(p["sp"], 0.0, 4.0 * dt)
	_anim(p, dt)
	_apply(p)

func _update_wait_train(p: Dictionary, wp: Dictionary, dt: float) -> void:
	var k: int = wp["door"]
	if not wp.has("spot"):
		var dx := train.door_x(k) + rng.randf_range(-0.7, 0.7)
		wp["spot"] = Vector3(dx, PY, rng.randf_range(4.75, 5.6))
	var sp: Vector3 = wp["spot"]
	if not wp.has("arrived"):
		if _walk_to(p, sp, dt, p["base"], 0.2, null):
			wp["arrived"] = true
		return
	p["yaw"] = lerp_angle(p["yaw"], PI * 0.5, 1.0 - exp(-4.0 * dt))
	_idle(p, dt)
	if train.boarding_ok() and train.timer > 4.5:
		p["go"] += dt
		if p["go"] > rng.randf_range(0.2, 1.6) * 0.5 + float(k % 3) * 0.2:
			p["wps"].pop_front()
			p["wps"].push_front({"k": "board", "door": k, "stage": 0})

func _update_board(p: Dictionary, wp: Dictionary, dt: float) -> void:
	var k: int = wp["door"]
	var dx := train.door_x(k)
	var stage: int = wp["stage"]
	if stage == 0:
		if _walk_to(p, Vector3(dx, PY, 3.4), dt, 1.3, 0.2, null):
			wp["stage"] = 1
	elif stage == 1:
		if _walk_to(p, Vector3(dx + rng.randf_range(-0.3, 0.3) * 0.0, PY, 1.9), dt, 1.1, 0.25, null):
			var car: Node3D = train.cars[k / 2]
			p["state"] = "train"
			p["car"] = car
			p["loff"] = car.to_local(Vector3(p["pos"].x + rng.randf_range(-0.5, 0.5), p["pos"].y, p["pos"].z + rng.randf_range(0.0, 0.5)))
			p["alight"] = false
			p["yoff"] = rng.randf_range(0.0, PI)
			p["wps"] = []
			wp["stage"] = 2

func _update_train(p: Dictionary, dt: float) -> void:
	var car: Node3D = p["car"]
	var gp: Vector3 = car.to_global(p["loff"])
	p["pos"] = gp
	var base_yaw: float = car.global_rotation.y
	p["yaw"] = base_yaw + p["yoff"]
	p["sp"] = 0.0
	_anim(p, dt)
	_apply(p)
	if p["alight"]:
		if train.door_open() and train.state == "dwell":
			p["go"] += dt
			if p["go"] > p["off"] + 0.45 + 0.6:
				p["state"] = "walk"
				p["pos"].y = PY
		return
	if train.head > 150.0 or train.state == "wait":
		p["wps"] = [{"k": "hide"}]
		p["state"] = "walk"

func _update_esc(p: Dictionary, dt: float) -> void:
	var e: Escalator = p["esc"]
	var dirs := 1.0 if e.down else -1.0
	p["s"] += e.speed * dirs * dt
	var s: float = p["s"]
	var done := (s >= e.L) if e.down else (s <= 0.0)
	var pp := e.point_at(clampf(s, 0.0, e.L))
	var side: Vector3 = e.global_transform.basis.z * p["off"]
	pp += side * 0.8
	p["pos"] = pp
	var hd: Vector3 = e.global_transform.basis.x
	var face := hd if e.down else -hd
	p["yaw"] = lerp_angle(p["yaw"], atan2(-face.z, face.x), 1.0 - exp(-6.0 * dt))
	p["sp"] = 0.0
	_anim(p, dt)
	_apply(p)
	if done:
		p["state"] = "walk"

func _anim(p: Dictionary, dt: float) -> void:
	var sp: float = p["sp"]
	p["phase"] += sp * dt * 4.2
	var amp := clampf(sp / 1.4, 0.0, 1.0)
	var ph: float = p["phase"]
	var legs: Array = p["legs"]
	var arms: Array = p["arms"]
	(legs[0] as Node3D).rotation.z = sin(ph) * 0.62 * amp
	(legs[1] as Node3D).rotation.z = -sin(ph) * 0.62 * amp
	(arms[0] as Node3D).rotation.z = -sin(ph) * 0.5 * amp + 0.04
	(arms[1] as Node3D).rotation.z = sin(ph) * 0.5 * amp + 0.04
	var kn: Array = p["knees"]
	var el: Array = p["elbows"]
	(kn[0] as Node3D).rotation.z = -maxf(0.0, -cos(ph)) * 0.95 * amp
	(kn[1] as Node3D).rotation.z = -maxf(0.0, cos(ph)) * 0.95 * amp
	(el[0] as Node3D).rotation.z = -(0.15 + maxf(0.0, sin(ph)) * 0.5 * amp)
	(el[1] as Node3D).rotation.z = -(0.15 + maxf(0.0, -sin(ph)) * 0.5 * amp)
	(p["body"] as Node3D).position.y = absf(sin(ph)) * 0.03 * amp

func _apply(p: Dictionary) -> void:
	var n: Node3D = p["node"]
	n.position = p["pos"]
	n.rotation.y = p["yaw"]

class_name Vehicles
extends Node3D
## 车流：路径 + IDM 跟驰 + 红绿灯停止线；加速度做 jerk 限制，刹车时车头下沉、刹车灯点亮。

var traffic: TrafficSignals
var routes: Array = []
var cars: Array = []
var rng := RandomNumberGenerator.new()
var _spawn_t: Array = []
const MAX_CARS := 44

func _ready() -> void:
	rng.seed = 7
	_build_routes()
	for i in range(routes.size()):
		_spawn_t.append(rng.randf_range(0.0, 3.0))
	# 预热：让街上一开始就有车流
	for k in range(40):
		_step(0.25)

func _bez(p0: Vector3, p1: Vector3, p2: Vector3, n := 14) -> Array:
	var a: Array = []
	for i in range(1, n + 1):
		var t := float(i) / float(n)
		a.append(p0.lerp(p1, t).lerp(p1.lerp(p2, t), t))
	return a

func _mk(name: String, pts: Array, group: String, stop_s: float, weight: float, turn := Vector2(-1, -1)) -> Dictionary:
	var cum: Array = [0.0]
	for i in range(1, pts.size()):
		cum.append(cum[i - 1] + (pts[i] - pts[i - 1]).length())
	return {"name": name, "pts": pts, "cum": cum, "len": cum[cum.size() - 1], "group": group, "stop": stop_s, "w": weight, "turn": turn}

func _build_routes() -> void:
	var y := 0.02
	var X := 43.0
	routes.append(_mk("E1", [Vector3(-X, y, 0.0), Vector3(X, y, 0.0)], "ave", X - 12.9, 22.0))
	routes.append(_mk("E2", [Vector3(-X, y, 3.3), Vector3(X, y, 3.3)], "ave", X - 12.9, 18.0))
	routes.append(_mk("W1", [Vector3(X, y, -3.4), Vector3(-X, y, -3.4)], "ave", X - 12.9, 22.0))
	routes.append(_mk("W2", [Vector3(X, y, -6.7), Vector3(-X, y, -6.7)], "ave", X - 12.9, 12.0))
	var pts: Array = [Vector3(X, y, -6.7), Vector3(7.0, y, -6.7)]
	pts.append_array(_bez(Vector3(7.0, y, -6.7), Vector3(2.75, y, -6.7), Vector3(2.75, y, -11.0)))
	pts.append(Vector3(2.75, y, -43.0))
	routes.append(_mk("W2T", pts, "ave", X - 12.9, 12.0, Vector2(X - 7.0 - 8.0, X - 7.0 + 8.0)))
	var pts2: Array = [Vector3(-2.75, y, -43.0), Vector3(-2.75, y, -10.0)]
	pts2.append_array(_bez(Vector3(-2.75, y, -10.0), Vector3(-2.75, y, -6.7), Vector3(-7.0, y, -6.7)))
	pts2.append(Vector3(-X, y, -6.7))
	routes.append(_mk("ST", pts2, "cross", 43.0 - 10.3, 14.0, Vector2(32.0, 44.0)))

func _pos_at(r: Dictionary, s: float) -> Array:
	var cum: Array = r["cum"]
	var pts: Array = r["pts"]
	var i := 1
	while i < cum.size() - 1 and cum[i] < s:
		i += 1
	var seg: float = cum[i] - cum[i - 1]
	var t := 0.0 if seg <= 0.0001 else clampf((s - cum[i - 1]) / seg, 0.0, 1.0)
	var p: Vector3 = (pts[i - 1] as Vector3).lerp(pts[i], t)
	var d: Vector3 = ((pts[i] as Vector3) - (pts[i - 1] as Vector3)).normalized()
	return [p, d]

func _pick_kind() -> String:
	var r := rng.randf()
	if r < 0.08:
		return "bus"
	if r < 0.26:
		return "taxi"
	if r < 0.48:
		return "suv"
	return "sedan"

func _spawn(ri: int) -> void:
	var r: Dictionary = routes[ri]
	var p0: Vector3 = r["pts"][0]
	for c in cars:
		if (c["pos"] as Vector3).distance_to(p0) < 13.0:
			return
	var kind := _pick_kind()
	var colors := [Color(0.14, 0.15, 0.18), Color(0.82, 0.83, 0.85), Color(0.5, 0.52, 0.55), Color(0.6, 0.1, 0.1), Color(0.1, 0.28, 0.5), Color(0.14, 0.34, 0.24), Color(0.9, 0.9, 0.92), Color(0.28, 0.28, 0.31)]
	var col: Color = colors[rng.randi() % colors.size()]
	if kind == "bus":
		col = Color(0.12, 0.42, 0.78)
	var m := Models.car(kind, col)
	var node: Node3D = m["root"]
	add_child(node)
	var c := {"node": node, "route": ri, "s": 0.0, "v": 7.0 + rng.randf() * 3.0, "a": 0.0, "len": m["length"], "wid": m["width"], "wheels": m["wheels"], "tail": m["tail"],
		"v0": rng.randf_range(10.0, 13.0) * (0.8 if kind == "bus" else 1.0), "pos": p0, "fwd": Vector3.RIGHT, "kind": kind, "wr": 0.33 if kind != "bus" else 0.5}
	cars.append(c)
	_place(c)

func _place(c: Dictionary) -> void:
	var r: Dictionary = routes[c["route"]]
	var pd := _pos_at(r, c["s"])
	var p: Vector3 = pd[0]
	var d: Vector3 = pd[1]
	c["pos"] = p
	c["fwd"] = d
	var yaw := atan2(-d.z, d.x)
	var pitch: float = clampf(c["a"] * 0.012, -0.05, 0.03)
	(c["node"] as Node3D).transform = Transform3D(Basis(Vector3.UP, yaw) * Basis(Vector3(0, 0, 1), pitch), p)

func _process(dt: float) -> void:
	_step(minf(dt, 0.05))

func _step(dt: float) -> void:
	for i in range(routes.size()):
		_spawn_t[i] -= dt
		if _spawn_t[i] <= 0.0:
			_spawn_t[i] = rng.randf_range(0.7, 2.4) * (100.0 / (routes[i]["w"] * 4.5))
			if cars.size() < MAX_CARS:
				_spawn(i)
	var dead: Array = []
	for c in cars:
		var r: Dictionary = routes[c["route"]]
		var v: float = c["v"]
		var fwd: Vector3 = c["fwd"]
		var right := fwd.cross(Vector3.UP)
		var half_len: float = c["len"] * 0.5
		# 前车
		var gap := 1000.0
		var vlead := v
		for o in cars:
			if is_same(o, c):
				continue
			var d: Vector3 = (o["pos"] as Vector3) - (c["pos"] as Vector3)
			var al := d.dot(fwd)
			if al <= 0.0 or al > 40.0:
				continue
			var lat := absf(d.dot(right))
			if lat > (c["wid"] + o["wid"]) * 0.5 * 0.92:
				continue
			var g: float = al - half_len - (o["len"] as float) * 0.5
			if g < gap:
				gap = g
				vlead = (o["v"] as float)
		# 停止线
		var stop_s: float = r["stop"]
		var dist_stop: float = stop_s - (c["s"] + half_len)
		if dist_stop > -0.3 and dist_stop < 60.0 and traffic != null:
			var st := traffic.group_state(r["group"])
			var must_stop := st == 0 or (st == 1 and v * v / (2.0 * 3.4) <= dist_stop - 0.5)
			if must_stop:
				var g2 := maxf(dist_stop - 0.2, 0.01)
				if g2 < gap:
					gap = g2
					vlead = 0.0
		var v0: float = c["v0"]
		var turn: Vector2 = r["turn"]
		if turn.x >= 0.0 and c["s"] > turn.x - 9.0 and c["s"] < turn.y:
			v0 = minf(v0, 5.2)
		var s_star: float = 2.0 + maxf(0.0, v * 1.25 + v * (v - vlead) / (2.0 * sqrt(2.4 * 2.6)))
		var acc_free := 1.0 - pow(v / maxf(v0, 0.1), 4.0)
		var acc_int := 0.0 if gap > 900.0 else pow(s_star / maxf(gap, 0.3), 2.0)
		var a_target := 2.3 * (acc_free - acc_int)
		a_target = clampf(a_target, -7.0, 2.3)
		var a: float = c["a"]
		a += clampf(a_target - a, -6.0 * dt, 3.2 * dt)
		v = maxf(0.0, v + a * dt)
		if v == 0.0 and a < 0.0:
			a = 0.0
		c["a"] = a
		c["v"] = v
		c["s"] = c["s"] + v * dt
		_place(c)
		for w in c["wheels"]:
			(w as Node3D).rotation.z -= v * dt / c["wr"]
		(c["tail"] as StandardMaterial3D).emission_energy_multiplier = 7.0 if (a < -0.6 or (v < 0.4 and gap < 6.0)) else 0.7
		if c["s"] >= r["len"]:
			dead.append(c)
	for c in dead:
		(c["node"] as Node3D).queue_free()
		for i in range(cars.size()):
			if is_same(cars[i], c):
				cars.remove_at(i)
				break

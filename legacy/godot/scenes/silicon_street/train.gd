class_name MetroTrain
extends Node3D
## 三节编组列车。停靠车：按恒定减速度曲线进站（带 jerk 限制）→ 开门 → 停站 → 关门 → 平稳加速出站。
## 过站车：不停，恒速通过，前灯照亮隧道。

const TRACK_A := 1.4
const TRACK_B := -2.2
const RAIL_Y := -12.6
const CAR_STEP := 10.3
const HEAD_X0 := -206.0

var stops := true
var dir := 1.0
var track_z := 1.4
var stop_head := 15.0
var cruise := 17.0
var state := "wait"
var timer := 0.0
var head := -206.0
var v := 0.0
var a := 0.0
var door_amt := 0.0
var dwell_left := 0.0
var cars: Array = []
var leaves: Array = []     # 站台侧车门叶
var rng := RandomNumberGenerator.new()
var spawned_riders := false
var arrive_signal := false  # 进站时通知乘客系统

func setup(z: float, d: float, does_stop: bool, seed_v: int) -> void:
	track_z = z
	dir = d
	stops = does_stop
	rng.seed = seed_v
	for i in range(3):
		var m := Models.train_car(i == 0, i == 2, rng)
		var car: Node3D = m["root"]
		car.position = Vector3(-(5.0 + CAR_STEP * float(i)), 0.0, 0.0)
		add_child(car)
		cars.append(car)
		for lf in m["leaves"]:
			if lf["side"] > 0.0:
				leaves.append(lf)
	rotation.y = 0.0 if d > 0.0 else PI
	# 前灯
	var hl := SpotLight3D.new()
	hl.position = Vector3(0.3, 1.5, 0)
	hl.rotation = Vector3(deg_to_rad(-2.0), deg_to_rad(-90.0), 0)
	hl.spot_range = 90.0
	hl.spot_angle = 20.0
	hl.spot_attenuation = 0.8
	hl.light_energy = 40.0
	hl.light_color = Color(1.0, 0.95, 0.85)
	hl.shadow_enabled = false
	add_child(hl)
	var hl2 := SpotLight3D.new()
	hl2.position = Vector3(0.3, 1.2, 0)
	hl2.rotation = Vector3(deg_to_rad(-8.0), deg_to_rad(-90.0), 0)
	hl2.spot_range = 30.0
	hl2.spot_angle = 55.0
	hl2.light_energy = 6.0
	hl2.light_color = Color(1.0, 0.95, 0.85)
	hl2.shadow_enabled = false
	add_child(hl2)
	var tl := OmniLight3D.new()
	tl.position = Vector3(-30.5, 1.3, 0)
	tl.light_color = Color(1.0, 0.1, 0.05)
	tl.light_energy = 1.2
	tl.omni_range = 6.0
	add_child(tl)
	_apply()

func start_in(st: String, head_x: float, speed: float) -> void:
	state = st
	head = head_x
	v = speed
	_apply()

func _apply() -> void:
	visible = state != "wait"
	position = Vector3(head, RAIL_Y, track_z)
	if dir < 0.0:
		position.x = head
	for lf in leaves:
		var e := smoothstep(0.0, 1.0, door_amt)
		(lf["node"] as Node3D).position.x = lf["x0"] + lf["dir"] * 0.72 * e * 1.0

## 车门 k（0..5）的世界 x（站台侧）。0..5 对应 3 节车各 2 个门
func door_x(k: int) -> float:
	var car := k / 2
	var dxs := [-3.0, 3.0]
	return head - (5.0 + CAR_STEP * float(car)) + dxs[k % 2]

func door_open() -> bool:
	return door_amt > 0.92

func boarding_ok() -> bool:
	return state == "dwell" and door_amt > 0.92 and dwell_left > 5.0

func tick(dt: float) -> void:
	match state:
		"wait":
			timer -= dt
			if timer <= 0.0:
				head = HEAD_X0 if dir > 0.0 else -HEAD_X0
				v = cruise
				state = "arrive" if stops else "pass"
				spawned_riders = false
		"pass":
			head += dir * v * dt
			if absf(head) > 245.0 and head * dir > 0.0:
				state = "wait"
				timer = rng.randf_range(20.0, 40.0)
		"arrive":
			var dist := stop_head - head
			var a_cmd := 0.0
			var brake_dist := v * v / (2.0 * 1.05)
			if dist <= brake_dist + 2.0:
				a_cmd = -(v * v) / (2.0 * maxf(dist, 0.4))
				a_cmd = clampf(a_cmd, -1.5, 0.0)
			else:
				a_cmd = clampf((cruise - v) * 0.6, -0.5, 0.9)
			a += clampf(a_cmd - a, -0.9 * dt, 0.9 * dt)
			v = maxf(0.0, v + a * dt)
			head += v * dt
			if dist < 0.08 or (v < 0.05 and dist < 0.8):
				v = 0.0
				a = 0.0
				head = stop_head
				state = "dwell"
				timer = 0.0
				dwell_left = 20.0
		"dwell":
			timer += dt
			if timer > 1.0 and timer < 21.0:
				door_amt = move_toward(door_amt, 1.0, dt / 2.4)
			dwell_left = 21.0 - timer
			if dwell_left < 2.5:
				door_amt = move_toward(door_amt, 0.0, dt / 2.4)
			if timer >= 24.0:
				state = "depart"
		"depart":
			a += clampf(clampf((cruise - v) * 0.5, 0.0, 1.0) - a, -0.8 * dt, 0.8 * dt)
			v = minf(cruise, v + a * dt)
			head += v * dt
			if head > 245.0:
				state = "wait"
				timer = rng.randf_range(12.0, 20.0)
				v = 0.0
	_apply()
	_lights_on_state()

func _lights_on_state() -> void:
	pass

## 车厢局部点 -> 世界
func car_to_world(car_idx: int, local: Vector3) -> Vector3:
	return (cars[car_idx] as Node3D).to_global(local)

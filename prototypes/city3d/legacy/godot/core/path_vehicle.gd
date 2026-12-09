class_name PathVehicle
extends Node3D
## 物理行车基类：沿单向路点行驶，车头平滑转向对齐速度矢量，轮胎按位移弧长精确滚转

@export var move_speed: float = 4.2
@export var wheel_radius: float = 0.36
@export var turn_speed: float = 9.0

var wheels: Array[Node3D] = []
var _waypoints: Array[Vector3] = []
var _wp_index: int = 0
var _active: bool = false
var _on_arrive: Callable

func drive_along(points: Array[Vector3], on_arrive: Callable = Callable()) -> void:
	_waypoints = points
	_wp_index = 0
	_on_arrive = on_arrive
	_active = points.size() > 0

func stop_now() -> void:
	_active = false

func is_moving() -> bool:
	return _active

func _process(delta: float) -> void:
	if not _active or _wp_index >= _waypoints.size():
		return

	var target := _waypoints[_wp_index]
	var to_target := Vector3(target.x - position.x, 0.0, target.z - position.z)
	var dist := to_target.length()
	var step := move_speed * delta

	if dist <= step + 0.02:
		position.x = target.x
		position.z = target.z
		_spin_wheels(dist)
		_wp_index += 1
		if _wp_index >= _waypoints.size():
			_active = false
			if _on_arrive.is_valid():
				_on_arrive.call()
		return

	var dir := to_target / dist
	position.x += dir.x * step
	position.z += dir.z * step

	# 车头朝向本地 +Z，对齐行驶方向
	var desired_yaw := atan2(dir.x, dir.z)
	rotation.y = lerp_angle(rotation.y, desired_yaw, clampf(turn_speed * delta, 0.0, 1.0))

	# 严格按弧长滚转所有车轮（ds / r）
	_spin_wheels(step)

func _spin_wheels(distance: float) -> void:
	var angle := distance / maxf(wheel_radius, 0.05)
	for w in wheels:
		w.rotate_x(angle)

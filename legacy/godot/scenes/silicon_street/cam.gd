class_name CinemaCam
extends Node3D
## 电影镜头：鼠标拖拽 360° 环绕 / 滚轮缩放 / 右键平移；触屏单指旋转、双指缩放；松手带惯性；
## 闲置数秒后自动缓慢环绕（速度渐入渐出），任何输入立即平滑交还控制权。

var cam: Camera3D
var attrs: CameraAttributesPractical
var target := Vector3(-6.0, -4.0, 0.0)
var yaw := -28.0
var elev := 20.0
var dist := 62.0
var _t_target := Vector3(-6.0, -4.0, 0.0)
var _t_yaw := -28.0
var _t_elev := 20.0
var _t_dist := 62.0
var _vel_yaw := 0.0
var _vel_elev := 0.0
var _drag := false
var _pan := false
var _idle := 0.0
var _auto := 0.0
var auto_enabled := true
var idle_delay := 4.0
var _touches := {}
var _pinch0 := 0.0
var _pinch_dist0 := 0.0

func _ready() -> void:
	cam = Camera3D.new()
	cam.fov = 36.0
	cam.near = 0.15
	cam.far = 900.0
	attrs = CameraAttributesPractical.new()
	attrs.dof_blur_far_enabled = true
	attrs.dof_blur_far_distance = 150.0
	attrs.dof_blur_far_transition = 90.0
	attrs.dof_blur_near_enabled = true
	attrs.dof_blur_near_distance = 4.0
	attrs.dof_blur_near_transition = 3.0
	attrs.dof_blur_amount = 0.05
	cam.attributes = attrs
	add_child(cam)
	cam.current = true
	_apply()

func set_view(t: Vector3, d: float, y: float, e: float) -> void:
	target = t
	_t_target = t
	dist = d
	_t_dist = d
	yaw = y
	_t_yaw = y
	elev = e
	_t_elev = e
	_apply()

func _touch_input() -> void:
	_idle = 0.0

var locked := false

func _unhandled_input(ev: InputEvent) -> void:
	if locked:
		return
	if ev is InputEventMouseButton:
		var mb := ev as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_LEFT:
			_drag = mb.pressed
			if mb.pressed:
				_vel_yaw = 0.0
				_vel_elev = 0.0
			_touch_input()
		elif mb.button_index == MOUSE_BUTTON_RIGHT or mb.button_index == MOUSE_BUTTON_MIDDLE:
			_pan = mb.pressed
			_touch_input()
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_UP:
			_t_dist = clampf(_t_dist * 0.9, 9.0, 260.0)
			_touch_input()
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			_t_dist = clampf(_t_dist / 0.9, 9.0, 260.0)
			_touch_input()
	elif ev is InputEventMouseMotion:
		var mm := ev as InputEventMouseMotion
		if _drag:
			_rotate(mm.relative)
			_touch_input()
		elif _pan:
			_pan_by(mm.relative)
			_touch_input()
	elif ev is InputEventMagnifyGesture:
		_t_dist = clampf(_t_dist / (ev as InputEventMagnifyGesture).factor, 9.0, 260.0)
		_touch_input()
	elif ev is InputEventPanGesture:
		_rotate((ev as InputEventPanGesture).delta * -6.0)
		_touch_input()
	elif ev is InputEventScreenTouch:
		var st := ev as InputEventScreenTouch
		if st.pressed:
			_touches[st.index] = st.position
		else:
			_touches.erase(st.index)
		_pinch0 = 0.0
		_touch_input()
	elif ev is InputEventScreenDrag:
		var sd := ev as InputEventScreenDrag
		_touches[sd.index] = sd.position
		if _touches.size() == 1:
			_rotate(sd.relative)
		elif _touches.size() >= 2:
			var ks := _touches.keys()
			var d: float = (_touches[ks[0]] as Vector2).distance_to(_touches[ks[1]])
			if _pinch0 > 0.0:
				_t_dist = clampf(_t_dist * (_pinch0 / maxf(d, 1.0)), 9.0, 260.0)
			_pinch0 = d
		_touch_input()

func _rotate(rel: Vector2) -> void:
	var dy := -rel.x * 0.22
	var de := rel.y * 0.17
	_t_yaw += dy
	_t_elev = clampf(_t_elev + de, 2.0, 86.0)
	var dt := maxf(get_process_delta_time(), 0.001)
	_vel_yaw = lerpf(_vel_yaw, dy / dt, 0.4)
	_vel_elev = lerpf(_vel_elev, de / dt, 0.4)

func _pan_by(rel: Vector2) -> void:
	var s := dist * 0.0016
	var right := Vector3(cos(deg_to_rad(_t_yaw)), 0.0, -sin(deg_to_rad(_t_yaw)))
	var fwd := Vector3(-sin(deg_to_rad(_t_yaw)), 0.0, -cos(deg_to_rad(_t_yaw)))
	_t_target += (-right * rel.x + fwd * rel.y) * s
	_t_target.x = clampf(_t_target.x, -60.0, 60.0)
	_t_target.z = clampf(_t_target.z, -50.0, 20.0)

func _process(dt: float) -> void:
	_idle += dt
	if not _drag:
		_t_yaw += _vel_yaw * dt
		_t_elev = clampf(_t_elev + _vel_elev * dt, 2.0, 86.0)
		var k := exp(-3.2 * dt)
		_vel_yaw *= k
		_vel_elev *= k
	var want_auto := 1.0 if (auto_enabled and _idle > idle_delay and not _drag and not _pan) else 0.0
	_auto = move_toward(_auto, want_auto, dt / 3.0)
	_t_yaw += 3.2 * smoothstep(0.0, 1.0, _auto) * dt
	var f := 1.0 - exp(-7.0 * dt)
	yaw = lerp_angle(deg_to_rad(yaw), deg_to_rad(_t_yaw), f)
	yaw = rad_to_deg(yaw)
	elev = lerpf(elev, _t_elev, f)
	dist = lerpf(dist, _t_dist, 1.0 - exp(-6.0 * dt))
	target = target.lerp(_t_target, f)
	_apply()

func _apply() -> void:
	var y := deg_to_rad(yaw)
	var e := deg_to_rad(elev)
	var off := Vector3(sin(y) * cos(e), sin(e), cos(y) * cos(e)) * dist
	global_position = target + off
	look_at(target, Vector3.UP)
	if attrs:
		attrs.dof_blur_far_distance = dist * 1.9
		attrs.dof_blur_far_transition = dist * 1.2
		attrs.dof_blur_near_distance = maxf(dist * 0.12, 1.5)

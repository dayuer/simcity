class_name IsoCameraRig
extends Node3D
## 45° 等轴测正交相机控制器：支持单指平移、滚轮/双指缩放、边界限位

@export var ortho_size: float = 22.0
@export var min_size: float = 10.0
@export var max_size: float = 36.0
@export var pan_bounds: Vector2 = Vector2(20.0, 20.0)
@export var yaw_deg: float = 45.0
@export var pitch_deg: float = -35.264

var _camera: Camera3D
var _dragging: bool = false
var _last_pos: Vector2 = Vector2.ZERO
var _touches: Dictionary = {}
var _prev_pinch_dist: float = 0.0

func _ready() -> void:
	rotation_degrees = Vector3(pitch_deg, yaw_deg, 0.0)
	_camera = Camera3D.new()
	_camera.projection = Camera3D.PROJECTION_ORTHOGONAL
	_camera.size = ortho_size
	_camera.near = 0.5
	_camera.far = 220.0
	_camera.position = Vector3(0.0, 0.0, 55.0)
	add_child(_camera)
	_camera.current = true

func focus_on(target: Vector3, target_size: float = -1.0) -> void:
	position = Vector3(
		clampf(target.x, -pan_bounds.x, pan_bounds.x),
		0.0,
		clampf(target.z, -pan_bounds.y, pan_bounds.y)
	)
	if target_size > 0.0:
		ortho_size = clampf(target_size, min_size, max_size)
		if _camera:
			_camera.size = ortho_size

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_WHEEL_UP and mb.pressed:
			_zoom(-1.8)
		elif mb.button_index == MOUSE_BUTTON_WHEEL_DOWN and mb.pressed:
			_zoom(1.8)
		elif mb.button_index == MOUSE_BUTTON_LEFT or mb.button_index == MOUSE_BUTTON_RIGHT:
			_dragging = mb.pressed
			_last_pos = mb.position
	elif event is InputEventMouseMotion and _dragging:
		var mm := event as InputEventMouseMotion
		_pan(mm.relative)
	elif event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if st.pressed:
			_touches[st.index] = st.position
		else:
			_touches.erase(st.index)
			_prev_pinch_dist = 0.0
	elif event is InputEventScreenDrag:
		var sd := event as InputEventScreenDrag
		_touches[sd.index] = sd.position
		if _touches.size() == 1:
			_pan(sd.relative)
		elif _touches.size() == 2:
			var pts := _touches.values()
			var dist: float = (pts[0] as Vector2).distance_to(pts[1] as Vector2)
			if _prev_pinch_dist > 0.0:
				_zoom((_prev_pinch_dist - dist) * 0.05)
			_prev_pinch_dist = dist

func _pan(delta_px: Vector2) -> void:
	var vp_h := maxf(get_viewport().get_visible_rect().size.y, 1.0)
	var world_per_px := ortho_size / vp_h
	var right := Vector3(global_basis.x.x, 0.0, global_basis.x.z).normalized()
	var forward := Vector3(-global_basis.z.x, 0.0, -global_basis.z.z).normalized()
	var move := (-right * delta_px.x + forward * delta_px.y) * world_per_px * 1.15
	position.x = clampf(position.x + move.x, -pan_bounds.x, pan_bounds.x)
	position.z = clampf(position.z + move.z, -pan_bounds.y, pan_bounds.y)

func _zoom(delta: float) -> void:
	ortho_size = clampf(ortho_size + delta, min_size, max_size)
	if _camera:
		_camera.size = ortho_size

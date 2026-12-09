class_name OrbitCamera3D
extends Node3D
## 360° 自由环绕旋转 + 俯仰 + 平移 + 缩放轨道相机（微缩城市专用，支持射线点击拾取 3D 建筑）

signal clicked_collider(collider: Object)

@export var distance: float = 46.0
@export var min_distance: float = 14.0
@export var max_distance: float = 88.0
@export var yaw_deg: float = 38.0
@export var pitch_deg: float = -34.0
@export var min_pitch_deg: float = -72.0
@export var max_pitch_deg: float = -18.0
@export var pan_limit: float = 32.0
@export var auto_orbit: bool = false
@export var auto_orbit_speed: float = 10.0

var camera: Camera3D
var _target_pos: Vector3 = Vector3.ZERO
var _target_yaw: float = 38.0
var _target_pitch: float = -34.0
var _target_dist: float = 46.0

var _left_down: bool = false
var _right_down: bool = false
var _drag_dist: float = 0.0
var _touches: Dictionary = {}
var _prev_pinch: float = 0.0

func _ready() -> void:
	_target_pos = position
	_target_yaw = yaw_deg
	_target_pitch = pitch_deg
	_target_dist = distance

	camera = Camera3D.new()
	# 使用窄 FOV (26°) 营造《硅谷》片头标志性的微缩模型长焦压缩感，同时保留真实 3D 透视
	camera.projection = Camera3D.PROJECTION_PERSPECTIVE
	camera.fov = 26.0
	camera.near = 0.5
	camera.far = 360.0
	add_child(camera)
	camera.current = true
	_apply_transform()

func focus_on(pos: Vector3, dist: float = 46.0, yaw: float = 38.0, pitch: float = -34.0) -> void:
	_target_pos = pos
	_target_dist = clampf(dist, min_distance, max_distance)
	_target_yaw = yaw
	_target_pitch = clampf(pitch, min_pitch_deg, max_pitch_deg)
	position = _target_pos
	distance = _target_dist
	yaw_deg = _target_yaw
	pitch_deg = _target_pitch
	_apply_transform()

func _process(delta: float) -> void:
	if auto_orbit and not _right_down and not _left_down:
		_target_yaw += auto_orbit_speed * delta

	var k := clampf(delta * 10.0, 0.0, 1.0)
	position = position.lerp(_target_pos, k)
	yaw_deg = lerpf(yaw_deg, _target_yaw, k)
	pitch_deg = lerpf(pitch_deg, _target_pitch, k)
	distance = lerpf(distance, _target_dist, k)
	_apply_transform()

func _apply_transform() -> void:
	rotation_degrees = Vector3(pitch_deg, yaw_deg, 0.0)
	if camera:
		camera.position = Vector3(0.0, 0.0, distance)

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_WHEEL_UP and mb.pressed:
			_target_dist = clampf(_target_dist * 0.90, min_distance, max_distance)
		elif mb.button_index == MOUSE_BUTTON_WHEEL_DOWN and mb.pressed:
			_target_dist = clampf(_target_dist * 1.11, min_distance, max_distance)
		elif mb.button_index == MOUSE_BUTTON_LEFT:
			if mb.pressed:
				_left_down = true
				_drag_dist = 0.0
			else:
				var is_click := _left_down and _drag_dist < 6.0
				_left_down = false
				if is_click:
					_raycast_click(mb.position)
		elif mb.button_index == MOUSE_BUTTON_RIGHT:
			_right_down = mb.pressed
	elif event is InputEventMouseMotion:
		var mm := event as InputEventMouseMotion
		if _right_down:
			# 右键自由 360° 环绕旋转 + 俯仰调节
			_target_yaw -= mm.relative.x * 0.32
			_target_pitch = clampf(_target_pitch - mm.relative.y * 0.24, min_pitch_deg, max_pitch_deg)
		elif _left_down:
			_drag_dist += mm.relative.length()
			# 左键按住 Shift 时旋转，否则沿水平面平移
			if Input.is_key_pressed(KEY_SHIFT):
				_target_yaw -= mm.relative.x * 0.32
				_target_pitch = clampf(_target_pitch - mm.relative.y * 0.24, min_pitch_deg, max_pitch_deg)
			else:
				_pan_ground(mm.relative)
	elif event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if st.pressed:
			_touches[st.index] = st.position
			_drag_dist = 0.0
		else:
			if _touches.size() == 1 and _drag_dist < 8.0:
				_raycast_click(st.position)
			_touches.erase(st.index)
			_prev_pinch = 0.0
	elif event is InputEventScreenDrag:
		var sd := event as InputEventScreenDrag
		_touches[sd.index] = sd.position
		_drag_dist += sd.relative.length()
		if _touches.size() == 1:
			_target_yaw -= sd.relative.x * 0.32
			_target_pitch = clampf(_target_pitch - sd.relative.y * 0.22, min_pitch_deg, max_pitch_deg)
		elif _touches.size() == 2:
			var pts := _touches.values()
			var d: float = (pts[0] as Vector2).distance_to(pts[1] as Vector2)
			if _prev_pinch > 0.0:
				_target_dist = clampf(_target_dist + (_prev_pinch - d) * 0.08, min_distance, max_distance)
			_prev_pinch = d

func _pan_ground(delta_px: Vector2) -> void:
	var scale_f := _target_dist * 0.00145
	var right := Vector3(global_basis.x.x, 0.0, global_basis.x.z).normalized()
	var forward := Vector3(-global_basis.z.x, 0.0, -global_basis.z.z).normalized()
	var move := (-right * delta_px.x + forward * delta_px.y) * scale_f
	_target_pos.x = clampf(_target_pos.x + move.x, -pan_limit, pan_limit)
	_target_pos.z = clampf(_target_pos.z + move.z, -pan_limit, pan_limit)

func _raycast_click(screen_pos: Vector2) -> void:
	if not camera:
		return
	var origin := camera.project_ray_origin(screen_pos)
	var dir := camera.project_ray_normal(screen_pos)
	var query := PhysicsRayQueryParameters3D.create(origin, origin + dir * 240.0)
	var hit := get_world_3d().direct_space_state.intersect_ray(query)
	if hit.has("collider"):
		clicked_collider.emit(hit["collider"])

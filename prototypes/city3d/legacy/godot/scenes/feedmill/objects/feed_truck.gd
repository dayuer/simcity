class_name FeedTruckObject
extends PathVehicle
## 饲料厂独立 3D 卡车 Object：驾驶室 + 可液压举升货箱 + 玉米/成品袋载荷 + 一体化物理滚转车轮

var bed_pivot: Node3D
var cargo_corn: Node3D
var cargo_pallets: Array[Node3D] = []
var status_label: Label3D
var _dump_angle: float = 0.0
var _target_dump_angle: float = 0.0

static func create(truck_name: String, cab_color: Color, is_shipping: bool = false) -> FeedTruckObject:
	var t := FeedTruckObject.new()
	t.name = truck_name
	t.move_speed = 4.4
	t.wheel_radius = 0.36
	t._build_mesh(cab_color, is_shipping)
	return t

func _build_mesh(cab_color: Color, is_shipping: bool) -> void:
	var chassis_mat := LowPolyBuilder.matte(Color("#32383e"), 0.85)
	var cab_mat := LowPolyBuilder.matte(cab_color, 0.72)
	var glass_mat := LowPolyBuilder.matte(Color("#4f738a"), 0.25, 0.15)
	var bed_mat := LowPolyBuilder.matte(Color("#8c96a0"), 0.75, 0.2)
	var lamp_mat := LowPolyBuilder.emissive(Color("#ffe28a"), 1.3)
	var corn_mat := LowPolyBuilder.matte(Color("#e6b83c"), 0.92)
	var bag_mat := LowPolyBuilder.matte(Color("#d9be8a"), 0.9)

	# 底盘大梁
	LowPolyBuilder.add_box(self, Vector3(1.5, 0.22, 3.6), Vector3(0.0, 0.44, 0.0), chassis_mat)
	# 驾驶室（位于 +Z 车头方向）
	LowPolyBuilder.add_box(self, Vector3(1.62, 1.15, 1.15), Vector3(0.0, 1.12, 1.22), cab_mat)
	LowPolyBuilder.add_box(self, Vector3(1.44, 0.48, 0.12), Vector3(0.0, 1.28, 1.78), glass_mat)
	LowPolyBuilder.add_box(self, Vector3(0.24, 0.16, 0.08), Vector3(-0.56, 0.72, 1.81), lamp_mat)
	LowPolyBuilder.add_box(self, Vector3(0.24, 0.16, 0.08), Vector3(0.56, 0.72, 1.81), lamp_mat)

	# 货箱枢轴（位于车尾，支持液压抬升卸料）
	bed_pivot = Node3D.new()
	bed_pivot.position = Vector3(0.0, 0.56, -1.65)
	add_child(bed_pivot)

	# 货箱底板与围栏（相对枢轴向 +Z 延伸）
	LowPolyBuilder.add_box(bed_pivot, Vector3(1.68, 0.14, 2.25), Vector3(0.0, 0.07, 1.12), bed_mat)
	LowPolyBuilder.add_box(bed_pivot, Vector3(0.1, 0.58, 2.25), Vector3(-0.79, 0.36, 1.12), bed_mat)
	LowPolyBuilder.add_box(bed_pivot, Vector3(0.1, 0.58, 2.25), Vector3(0.79, 0.36, 1.12), bed_mat)
	LowPolyBuilder.add_box(bed_pivot, Vector3(1.68, 0.58, 0.1), Vector3(0.0, 0.36, 2.20), bed_mat)
	LowPolyBuilder.add_box(bed_pivot, Vector3(1.68, 0.48, 0.1), Vector3(0.0, 0.31, 0.05), bed_mat)

	# 散装玉米载荷（进料车用）
	cargo_corn = Node3D.new()
	LowPolyBuilder.add_box(cargo_corn, Vector3(1.46, 0.46, 2.02), Vector3(0.0, 0.42, 1.12), corn_mat)
	LowPolyBuilder.add_box(cargo_corn, Vector3(1.16, 0.24, 1.62), Vector3(0.0, 0.72, 1.12), corn_mat)
	cargo_corn.visible = not is_shipping
	bed_pivot.add_child(cargo_corn)

	# 4 托盘成品颗粒袋（出货车装车 1/4..4/4 逐一显现）
	var pallet_offsets := [
		Vector3(-0.36, 0.38, 1.56),
		Vector3(0.36, 0.38, 1.56),
		Vector3(-0.36, 0.38, 0.68),
		Vector3(0.36, 0.38, 0.68),
	]
	for p in pallet_offsets:
		var slot := Node3D.new()
		slot.position = p
		LowPolyBuilder.add_box(slot, Vector3(0.62, 0.48, 0.72), Vector3.ZERO, bag_mat)
		slot.visible = false
		bed_pivot.add_child(slot)
		cargo_pallets.append(slot)

	# 4 个独立 3D 一体化车轮（轮胎+轮毂+辐条严格同轴绑定）
	for wp in [
		Vector3(-0.82, 0.36, 1.18),
		Vector3(0.82, 0.36, 1.18),
		Vector3(-0.82, 0.36, -0.95),
		Vector3(0.82, 0.36, -0.95),
	]:
		var w := LowPolyBuilder.create_wheel(wheel_radius, 0.26)
		w.position = wp
		add_child(w)
		wheels.append(w)

	status_label = LowPolyBuilder.create_floating_label("", Vector3(0.0, 2.45, 0.0))
	add_child(status_label)

func set_corn_visible(v: bool) -> void:
	if cargo_corn:
		cargo_corn.visible = v

func set_pallet_count(count: int) -> void:
	for i in range(cargo_pallets.size()):
		cargo_pallets[i].visible = i < count

func set_dumping(active: bool) -> void:
	_target_dump_angle = deg_to_rad(-34.0) if active else 0.0

func set_status(text: String) -> void:
	if status_label:
		status_label.text = text

func _process(delta: float) -> void:
	super._process(delta)
	if bed_pivot and not is_equal_approx(_dump_angle, _target_dump_angle):
		_dump_angle = move_toward(_dump_angle, _target_dump_angle, delta * 1.4)
		bed_pivot.rotation.x = _dump_angle

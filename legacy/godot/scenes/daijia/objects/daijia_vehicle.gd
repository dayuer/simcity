class_name DaijiaVehicleObject
extends PathVehicle
## 夜鹰代驾独立 3D 车辆 Object：支持「代驾电动车赴单」与「代驾开客人轿车送客」两种形态切换

var _scooter_body: Node3D
var _sedan_body: Node3D
var _status_label: Label3D
var driver_name: String = "司机"
var is_busy: bool = false

static func create(d_name: String, sedan_color: Color) -> DaijiaVehicleObject:
	var v := DaijiaVehicleObject.new()
	v.driver_name = d_name
	v.wheel_radius = 0.28
	v._build_visuals(sedan_color)
	return v

func _build_visuals(sedan_color: Color) -> void:
	# 形态 1：代驾折叠电动车 + 穿荧光背心代驾员
	_scooter_body = Node3D.new()
	LowPolyBuilder.add_box(_scooter_body, Vector3(0.32, 0.25, 1.05), Vector3(0, 0.36, 0), LowPolyBuilder.matte(Color("#252a30")))
	LowPolyBuilder.add_cylinder(_scooter_body, 0.16, 0.18, 0.62, Vector3(0, 0.78, -0.1), LowPolyBuilder.emissive(Color("#7cf048"), 0.8))
	LowPolyBuilder.add_cylinder(_scooter_body, 0.14, 0.14, 0.28, Vector3(0, 1.22, -0.1), LowPolyBuilder.matte(Color("#f2c8a2")))
	add_child(_scooter_body)

	# 形态 2：客人轿车（含车灯与尾灯）
	_sedan_body = Node3D.new()
	LowPolyBuilder.add_box(_sedan_body, Vector3(1.25, 0.48, 2.25), Vector3(0, 0.46, 0), LowPolyBuilder.matte(sedan_color, 0.6))
	LowPolyBuilder.add_box(_sedan_body, Vector3(1.06, 0.4, 1.15), Vector3(0, 0.86, -0.1), LowPolyBuilder.matte(Color("#88b2d0"), 0.3))
	LowPolyBuilder.add_box(_sedan_body, Vector3(0.24, 0.14, 0.08), Vector3(-0.42, 0.48, 1.14), LowPolyBuilder.emissive(Color("#fff2b2"), 2.0))
	LowPolyBuilder.add_box(_sedan_body, Vector3(0.24, 0.14, 0.08), Vector3(0.42, 0.48, 1.14), LowPolyBuilder.emissive(Color("#fff2b2"), 2.0))
	LowPolyBuilder.add_box(_sedan_body, Vector3(0.26, 0.12, 0.08), Vector3(-0.42, 0.48, -1.14), LowPolyBuilder.emissive(Color("#ff4242"), 1.6))
	LowPolyBuilder.add_box(_sedan_body, Vector3(0.26, 0.12, 0.08), Vector3(0.42, 0.48, -1.14), LowPolyBuilder.emissive(Color("#ff4242"), 1.6))
	_sedan_body.visible = false
	add_child(_sedan_body)

	# 4 个独立 3D 轮胎+轮毂+辐条
	for wp in [
		Vector3(-0.62, 0.28, 0.72),
		Vector3(0.62, 0.28, 0.72),
		Vector3(-0.62, 0.28, -0.72),
		Vector3(0.62, 0.28, -0.72),
	]:
		var w := LowPolyBuilder.create_wheel(wheel_radius, 0.2)
		w.position = wp
		add_child(w)
		wheels.append(w)

	_status_label = LowPolyBuilder.create_floating_label(driver_name + " · 待命", Vector3(0, 1.9, 0))
	add_child(_status_label)

func set_driving_customer_car(driving_car: bool, status_text: String) -> void:
	_scooter_body.visible = not driving_car
	_sedan_body.visible = driving_car
	_status_label.text = "%s · %s" % [driver_name, status_text]
	var bike_spd := float(SimConfig.city.get("travel", {}).get("bike_speed", 2.4))
	var car_spd := float(SimConfig.city.get("travel", {}).get("car_speed", 4.0))
	move_speed = (car_spd * 1.45) if driving_car else (bike_spd * 1.45)

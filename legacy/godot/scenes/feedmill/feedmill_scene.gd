extends Node3D
## 饲料加工坊主场景：严格顺时针单向车流 + 统一剖切3D厂房 + 东北办公室避让车道 + 8道流水线无缝联动
## 流程：西南地磅(入口) → 右转西门卸玉米 → 办公室取样测水分 → 8道产线加工 → 东大门装车4/4 → 东南大门(出口)离场

var _rig: IsoCameraRig
var _roof_node: Node3D
var _line: ProductionLineObject
var _intake_truck: FeedTruckObject
var _ship_truck: FeedTruckObject
var _boss: Node3D
var _weigh_label: Label3D
var _office_label: Label3D
var _hud_info: Label
var _hud_stage: Label
var _cutaway: bool = true
var _stage_text: String = "准备就绪：进料车排队入场"
var _ship_pallets_loaded: int = 0
var _producing_timer: float = 0.0
var _is_producing: bool = false

func _ready() -> void:
	_setup_lighting()
	_rig = IsoCameraRig.new()
	_rig.ortho_size = 19.0
	_rig.pan_bounds = Vector2(20.0, 16.0)
	add_child(_rig)
	_rig.focus_on(Vector3(0.0, 0.0, 1.5), 18.5)

	_build_yard_and_roads()
	_build_unified_workshop_and_office()
	_build_weighbridge_and_silo()

	_line = ProductionLineObject.new()
	add_child(_line)

	_boss = _build_boss()
	add_child(_boss)

	_intake_truck = FeedTruckObject.create("IntakeTruck", Color("#f2f4f7"), false)
	add_child(_intake_truck)

	_ship_truck = FeedTruckObject.create("ShipTruck", Color("#3b82c4"), true)
	add_child(_ship_truck)

	_build_hud()
	_start_intake_cycle()
	_start_shipping_cycle()

func _setup_lighting() -> void:
	var env := WorldEnvironment.new()
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = Color("#8cb8cf")
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = Color("#f4f6f8")
	e.ambient_light_energy = 0.78
	env.environment = e
	add_child(env)

	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-46.0, 38.0, 0.0)
	sun.light_energy = 1.15
	sun.shadow_enabled = true
	add_child(sun)

func _build_yard_and_roads() -> void:
	var grass := LowPolyBuilder.matte(Color("#79a952"), 0.94)
	var yard := LowPolyBuilder.matte(Color("#b8b3a6"), 0.92)
	var road := LowPolyBuilder.matte(Color("#525860"), 0.9)
	var wall_mat := LowPolyBuilder.matte(Color("#d8d3c8"), 0.9)
	var gate_mat := LowPolyBuilder.matte(Color("#2d6e5d"), 0.75)

	# 厂区底板 + 混凝土场地（足够宽敞，东外侧单向车道设在 X=12.2，彻底避开办公室 X=9.2）
	LowPolyBuilder.add_box(self, Vector3(42.0, 0.6, 34.0), Vector3(0, -0.3, 1.0), grass)
	LowPolyBuilder.add_box(self, Vector3(31.0, 0.08, 22.0), Vector3(0.5, 0.04, 1.0), yard)

	# 厂区外南侧市政公路 (Z=13.5)
	LowPolyBuilder.add_box(self, Vector3(42.0, 0.09, 3.6), Vector3(0, 0.045, 13.5), road)
	# 厂内顺时针单向环形车道：南进(X=-11.8) → 西侧卸料(X=-11.8) → 北侧横道(Z=-7.4) → 东外侧出货/离场(X=12.2) → 东南门出口
	LowPolyBuilder.add_box(self, Vector3(3.2, 0.1, 19.6), Vector3(-11.8, 0.05, 2.2), road)
	LowPolyBuilder.add_box(self, Vector3(27.2, 0.1, 3.0), Vector3(0.2, 0.05, -7.4), road)
	LowPolyBuilder.add_box(self, Vector3(3.2, 0.1, 19.6), Vector3(12.2, 0.05, 2.2), road)

	# 厂区围墙与两座大门标识（西南门=唯一入口，东南门=唯一出口）
	LowPolyBuilder.add_box(self, Vector3(19.0, 1.4, 0.35), Vector3(0.2, 0.7, 11.4), wall_mat)
	# 西南入口门柱
	LowPolyBuilder.add_box(self, Vector3(0.45, 2.4, 0.45), Vector3(-13.8, 1.2, 11.4), gate_mat)
	LowPolyBuilder.add_box(self, Vector3(0.45, 2.4, 0.45), Vector3(-9.8, 1.2, 11.4), gate_mat)
	add_child(LowPolyBuilder.create_floating_label("西南地磅入口(只进)", Vector3(-11.8, 3.0, 11.4)))
	# 东南出口门柱
	LowPolyBuilder.add_box(self, Vector3(0.45, 2.4, 0.45), Vector3(10.2, 1.2, 11.4), gate_mat)
	LowPolyBuilder.add_box(self, Vector3(0.45, 2.4, 0.45), Vector3(14.2, 1.2, 11.4), gate_mat)
	add_child(LowPolyBuilder.create_floating_label("东南出口大门(只出)", Vector3(12.2, 3.0, 11.4)))

func _build_unified_workshop_and_office() -> void:
	var floor_mat := LowPolyBuilder.matte(Color("#9aa0a6"), 0.9)
	var corridor_mat := LowPolyBuilder.matte(Color("#6b8c73"), 0.9)
	var wall_mat := LowPolyBuilder.matte(Color("#e2ddd2"), 0.88)
	var trim_mat := LowPolyBuilder.matte(Color("#2f6f5e"), 0.75)

	# 统一主厂房地坪 (X: -8.2..+8.2, Z: -4.2..+4.2)
	LowPolyBuilder.add_box(self, Vector3(16.4, 0.12, 8.4), Vector3(0.0, 0.06, 0.0), floor_mat)
	# 2.2m 工人安全主通道（严格按平面图位于设备线与配料区之间）
	LowPolyBuilder.add_box(self, Vector3(15.6, 0.14, 1.8), Vector3(0.0, 0.07, 0.0), corridor_mat)

	# 厂房外墙（西墙留进料大门，东墙留装车大门）
	LowPolyBuilder.add_box(self, Vector3(16.4, 2.6, 0.3), Vector3(0.0, 1.3, -4.15), wall_mat)
	LowPolyBuilder.add_box(self, Vector3(16.4, 1.2, 0.3), Vector3(0.0, 0.6, 4.15), wall_mat)
	# 西侧进料大门门框
	LowPolyBuilder.add_box(self, Vector3(0.32, 2.6, 2.4), Vector3(-8.15, 1.3, -2.9), wall_mat)
	LowPolyBuilder.add_box(self, Vector3(0.32, 2.6, 2.4), Vector3(-8.15, 1.3, 2.9), wall_mat)
	add_child(LowPolyBuilder.create_floating_label("西门·进料卸货口", Vector3(-8.2, 3.1, 0.0)))
	# 东侧装车大门门框
	LowPolyBuilder.add_box(self, Vector3(0.32, 2.6, 2.4), Vector3(8.15, 1.3, -2.9), wall_mat)
	LowPolyBuilder.add_box(self, Vector3(0.32, 2.6, 2.4), Vector3(8.15, 1.3, 2.9), wall_mat)
	add_child(LowPolyBuilder.create_floating_label("东门·成品装车口", Vector3(8.2, 3.1, 0.0)))

	# 东北办公室附楼（位于 X: +4.8..+8.0, Z: +4.3..+7.3，远离 X=12.2 的东外侧车道，绝不挡路）
	LowPolyBuilder.add_box(self, Vector3(3.4, 0.14, 3.0), Vector3(6.4, 0.07, 5.8), LowPolyBuilder.matte(Color("#d4c8b4")))
	LowPolyBuilder.add_box(self, Vector3(3.4, 2.0, 0.22), Vector3(6.4, 1.0, 7.25), wall_mat)
	LowPolyBuilder.add_box(self, Vector3(0.22, 2.0, 3.0), Vector3(8.05, 1.0, 5.8), wall_mat)
	LowPolyBuilder.add_box(self, Vector3(0.22, 2.0, 3.0), Vector3(4.75, 1.0, 5.8), wall_mat)
	# 办公桌 + 电脑 + 水分测定仪
	LowPolyBuilder.add_box(self, Vector3(1.5, 0.65, 0.75), Vector3(6.4, 0.38, 6.2), LowPolyBuilder.matte(Color("#8c5e3c")))
	LowPolyBuilder.add_box(self, Vector3(0.42, 0.36, 0.36), Vector3(6.9, 0.88, 6.2), LowPolyBuilder.matte(Color("#e8eef2")))
	_office_label = LowPolyBuilder.create_floating_label("质检办公室 · 待取样", Vector3(6.4, 2.8, 5.8))
	add_child(_office_label)

	# 可切换剖切的统一屋顶
	_roof_node = Node3D.new()
	LowPolyBuilder.add_box(_roof_node, Vector3(16.8, 0.35, 8.8), Vector3(0.0, 2.85, 0.0), trim_mat)
	LowPolyBuilder.add_box(_roof_node, Vector3(3.8, 0.28, 3.3), Vector3(6.4, 2.2, 5.8), trim_mat)
	_roof_node.visible = not _cutaway
	add_child(_roof_node)

func _build_weighbridge_and_silo() -> void:
	# 地磅（严格对齐西南入口车道 X=-11.8, Z=6.5）
	var wb_mat := LowPolyBuilder.matte(Color("#6b747d"), 0.6, 0.35)
	var post_mat := LowPolyBuilder.matte(Color("#ebb931"), 0.8)
	LowPolyBuilder.add_box(self, Vector3(2.4, 0.14, 5.4), Vector3(-11.8, 0.12, 6.5), wb_mat)
	for p in [Vector3(-13.1, 0.5, 4.0), Vector3(-10.5, 0.5, 4.0), Vector3(-13.1, 0.5, 9.0), Vector3(-10.5, 0.5, 9.0)]:
		LowPolyBuilder.add_cylinder(self, 0.1, 0.1, 1.0, p, post_mat)
	_weigh_label = LowPolyBuilder.create_floating_label("地磅 · 待车", Vector3(-11.8, 2.4, 6.5))
	add_child(_weigh_label)

	# 东北侧立式玉米筒仓（独立 3D Object，带压力表）
	var silo := Node3D.new()
	silo.position = Vector3(-9.0, 0.0, -5.0)
	add_child(silo)
	LowPolyBuilder.add_cylinder(silo, 1.35, 1.35, 4.5, Vector3(0, 2.25, 0), LowPolyBuilder.matte(Color("#b0bac4"), 0.45, 0.35))
	LowPolyBuilder.add_cylinder(silo, 0.15, 1.4, 0.9, Vector3(0, 4.95, 0), LowPolyBuilder.matte(Color("#8c98a4"), 0.45, 0.35))
	silo.add_child(LowPolyBuilder.create_floating_label("玉米原粮仓", Vector3(0, 5.8, 0)))

func _build_boss() -> Node3D:
	var b := Node3D.new()
	b.position = Vector3(6.2, 0.0, 5.4)
	LowPolyBuilder.add_cylinder(b, 0.24, 0.28, 0.85, Vector3(0, 0.52, 0), LowPolyBuilder.matte(Color("#2d5a4c")))
	LowPolyBuilder.add_cylinder(b, 0.22, 0.22, 0.42, Vector3(0, 1.15, 0), LowPolyBuilder.matte(Color("#f0c8a0")))
	b.add_child(LowPolyBuilder.create_floating_label("厂长(质检)", Vector3(0, 1.85, 0)))
	return b

## 进料车全流程：西南门入场 → 地磅称重 → 右转西门卸玉米 → 办公室测水分+开产线 → 顺时针绕北/东道从东南门离场
func _start_intake_cycle() -> void:
	_intake_truck.position = Vector3(-18.0, 0.0, 13.5)
	_intake_truck.rotation.y = PI * 0.5
	_intake_truck.set_corn_visible(true)
	_intake_truck.set_dumping(false)
	_intake_truck.set_status("玉米进料车 · 入场过磅")
	_stage_text = "1/5 进料车经西南入口驶上地磅"
	_refresh_hud()

	_intake_truck.drive_along([
		Vector3(-11.8, 0.0, 13.5),
		Vector3(-11.8, 0.0, 6.5),
	], _on_intake_weighed)

func _on_intake_weighed() -> void:
	var base_tons := float(SimConfig.feedmill.get("economy", {}).get("truck_base_tons", 28.4))
	_weigh_label.text = "地磅 · %.1f 吨" % base_tons
	_intake_truck.set_status("称重 %.1ft · 右转卸料" % base_tons)
	_stage_text = "2/5 过磅完成 %.1ft，右转驶向西门卸料" % base_tons
	CityState.feedmill_stats["trucks_weighed"] += 1
	_refresh_hud()

	get_tree().create_timer(1.2).timeout.connect(func():
		_weigh_label.text = "地磅 · 待车"
		_intake_truck.drive_along([
			Vector3(-11.8, 0.0, 0.0),
			Vector3(-9.6, 0.0, 0.0),
		], _on_intake_dump)
	)

func _on_intake_dump() -> void:
	_intake_truck.set_dumping(true)
	_intake_truck.set_status("液压举升 · 卸玉米中")
	_stage_text = "3/5 西门卸玉米，厂长取样测水分"
	_refresh_hud()

	# 厂长走向西侧取样再回办公室测水
	var tw := create_tween()
	tw.tween_property(_boss, "position", Vector3(-6.2, 0.0, 0.0), 1.4)
	tw.tween_interval(0.5)
	tw.tween_property(_boss, "position", Vector3(6.2, 0.0, 5.4), 1.4)
	tw.tween_callback(_on_moisture_tested)

	get_tree().create_timer(2.0).timeout.connect(func():
		_intake_truck.set_corn_visible(false)
		_intake_truck.set_dumping(false)
		_intake_truck.set_status("空车 · 顺时针离场")
		_intake_truck.drive_along([
			Vector3(-11.8, 0.0, 0.0),
			Vector3(-11.8, 0.0, -7.4),
			Vector3(12.2, 0.0, -7.4),
			Vector3(12.2, 0.0, 13.5),
			Vector3(20.0, 0.0, 13.5),
		], func(): get_tree().create_timer(1.5).timeout.connect(_start_intake_cycle))
	)

func _on_moisture_tested() -> void:
	var moisture := 13.2 + randf() * 0.7
	CityState.feedmill_stats["last_moisture"] = snappedf(moisture, 0.1)
	_office_label.text = "水分 %.1f%% · 合格排产" % moisture
	_stage_text = "4/5 水分 %.1f%% 合格，8道流水线全速运转" % moisture
	_line.running = true
	_is_producing = true
	_producing_timer = 7.5
	_refresh_hud()

## 出货车全流程：严格从西南门(入口)进场 → 顺时针绕北道至东门装车 4/4 → 经东南门(出口)发运离场，绝不逆行
func _start_shipping_cycle() -> void:
	_ship_pallets_loaded = 0
	_ship_truck.set_pallet_count(0)
	_ship_truck.position = Vector3(-19.5, 0.0, 13.5)
	_ship_truck.rotation.y = PI * 0.5
	_ship_truck.set_status("成品出货车 · 西南入口进场")

	_ship_truck.drive_along([
		Vector3(-11.8, 0.0, 13.5),
		Vector3(-11.8, 0.0, -7.4),
		Vector3(12.2, 0.0, -7.4),
		Vector3(12.2, 0.0, 0.0),
		Vector3(9.8, 0.0, 0.0),
	], _on_ship_arrived_dock)

func _on_ship_arrived_dock() -> void:
	_ship_truck.set_status("东门装车 0/4")
	_load_next_pallet()

func _load_next_pallet() -> void:
	if _ship_pallets_loaded >= 4:
		CityState.feedmill_stats["trucks_shipped"] += 1
		CityState.add_cash(3600)
		_ship_truck.set_status("满载 4/4 · 东南门发车")
		_stage_text = "5/5 东门装车满载 4/4，货车出东南门发运 +¥3600"
		_refresh_hud()
		_ship_truck.drive_along([
			Vector3(12.2, 0.0, 0.0),
			Vector3(12.2, 0.0, 13.5),
			Vector3(21.0, 0.0, 13.5),
		], func(): get_tree().create_timer(1.8).timeout.connect(_start_shipping_cycle))
		return

	get_tree().create_timer(1.6).timeout.connect(func():
		_ship_pallets_loaded += 1
		_ship_truck.set_pallet_count(_ship_pallets_loaded)
		_ship_truck.set_status("东门装车 %d/4" % _ship_pallets_loaded)
		_load_next_pallet()
	)

func _process(delta: float) -> void:
	if _is_producing:
		_producing_timer -= delta
		CityState.feedmill_stats["pellet_tons"] += delta * 1.8
		if _producing_timer <= 0.0:
			_is_producing = false
			_line.running = false
			_office_label.text = "质检办公室 · 待下批取样"

func _build_hud() -> void:
	var layer := CanvasLayer.new()
	add_child(layer)

	var top := PanelContainer.new()
	top.anchor_left = 0.02
	top.anchor_right = 0.56
	top.anchor_top = 0.02
	top.offset_bottom = 76.0
	layer.add_child(top)

	var vbox := VBoxContainer.new()
	top.add_child(vbox)

	_hud_info = Label.new()
	vbox.add_child(_hud_info)
	_hud_stage = Label.new()
	vbox.add_child(_hud_stage)

	var bar := HBoxContainer.new()
	bar.anchor_left = 0.58
	bar.anchor_right = 0.98
	bar.anchor_top = 0.02
	bar.offset_bottom = 62.0
	bar.add_theme_constant_override("separation", 10)
	layer.add_child(bar)

	var btn_back := Button.new()
	btn_back.text = "返回主城"
	btn_back.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_back.pressed.connect(func(): CityState.goto_scene("city_hub"))
	bar.add_child(btn_back)

	var btn_roof := Button.new()
	btn_roof.text = "透视/屋顶"
	btn_roof.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_roof.pressed.connect(func():
		_cutaway = not _cutaway
		_roof_node.visible = not _cutaway
	)
	bar.add_child(btn_roof)

	var btn_dj := Button.new()
	btn_dj.text = "去夜鹰代驾"
	btn_dj.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_dj.pressed.connect(func(): CityState.goto_scene("daijia"))
	bar.add_child(btn_dj)

	_refresh_hud()

func _refresh_hud() -> void:
	if _hud_info:
		_hud_info.text = "  饲料加工坊 | 资金 ¥%d | 过磅 %d车 | 发运 %d车" % [
			CityState.cash,
			CityState.feedmill_stats["trucks_weighed"],
			CityState.feedmill_stats["trucks_shipped"],
		]
	if _hud_stage:
		_hud_stage.text = "  %s" % _stage_text

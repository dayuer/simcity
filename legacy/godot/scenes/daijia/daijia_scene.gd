extends Node3D
## 夜鹰代驾 · 澜城 3D 夜景重建场景
## 复用 daijia-sim 的 city.jsonc + daijia.jsonc 业务参数，场景完全重建为 45° Low-Poly 夜景沙盘

var _rig: IsoCameraRig
var _drivers: Array[DaijiaVehicleObject] = []
var _hud_top: Label
var _hud_log: Label
var _order_timer: float = 1.5
var _zones: Dictionary = {}

func _ready() -> void:
	_setup_night_lighting()
	_rig = IsoCameraRig.new()
	_rig.ortho_size = 19.5
	_rig.pan_bounds = Vector2(18.0, 16.0)
	add_child(_rig)
	_rig.focus_on(Vector3(0.0, 0.0, 0.0), 19.0)

	_build_lancheng_night_map()
	_spawn_initial_fleet()
	_build_hud()
	_refresh_hud("夜班开张：等待酒吧街 / 餐饮街 / CBD 叫单")

func _setup_night_lighting() -> void:
	var env := WorldEnvironment.new()
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = Color("#131b2b")
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = Color("#4a5f85")
	e.ambient_light_energy = 0.65
	env.environment = e
	add_child(env)

	var moon := DirectionalLight3D.new()
	moon.rotation_degrees = Vector3(-52.0, 28.0, 0.0)
	moon.light_color = Color("#b8d4ff")
	moon.light_energy = 0.85
	moon.shadow_enabled = true
	add_child(moon)

func _build_lancheng_night_map() -> void:
	var base := LowPolyBuilder.matte(Color("#1f2735"), 0.92)
	var river := LowPolyBuilder.matte(Color("#183754"), 0.35, 0.2)
	var road := LowPolyBuilder.matte(Color("#2d333d"), 0.9)
	var yellow_line := LowPolyBuilder.emissive(Color("#e8b944"), 0.7)

	# 城市地盘 + 澜江水系 + 跨江大桥
	LowPolyBuilder.add_box(self, Vector3(36.0, 0.6, 36.0), Vector3(0, -0.3, 0), base)
	LowPolyBuilder.add_box(self, Vector3(36.0, 0.12, 4.4), Vector3(0, 0.02, 0.0), river)

	# 纵横夜景主干道（南北 X=-8, X=0, X=8；东西 Z=-8, Z=8）
	for x in [-8.0, 0.0, 8.0]:
		LowPolyBuilder.add_box(self, Vector3(2.8, 0.16, 32.0), Vector3(x, 0.08, 0.0), road)
		LowPolyBuilder.add_box(self, Vector3(0.12, 0.18, 30.0), Vector3(x, 0.09, 0.0), yellow_line)
	for z in [-8.0, 8.0]:
		LowPolyBuilder.add_box(self, Vector3(32.0, 0.16, 2.8), Vector3(0.0, 0.08, z), road)
		LowPolyBuilder.add_box(self, Vector3(30.0, 0.18, 0.12), Vector3(0.0, 0.09, z), yellow_line)

	# 四大业务热区（直接对齐 daijia-sim 商圈语义）
	_zones = {
		"bar": Vector3(-8.0, 0.0, -8.0),
		"food": Vector3(8.0, 0.0, -8.0),
		"cbd": Vector3(8.0, 0.0, 8.0),
		"home": Vector3(-8.0, 0.0, 8.0),
	}

	_build_district("酒吧街(高单量)", Vector3(-12.5, 0, -12.5), Color("#ff4fd8"), 3.2)
	_build_district("餐饮美食街", Vector3(12.5, 0, -12.5), Color("#ff9838"), 2.8)
	_build_district("CBD 商务区", Vector3(12.5, 0, 12.5), Color("#38c6ff"), 5.6)
	_build_district("江畔居民区(送客终点)", Vector3(-12.5, 0, 12.5), Color("#80e88e"), 3.8)

func _build_district(title: String, center: Vector3, neon: Color, height: float) -> void:
	var block := Node3D.new()
	block.position = center
	add_child(block)
	var wall := LowPolyBuilder.matte(Color("#2a3447"), 0.85)
	var glow := LowPolyBuilder.emissive(neon, 1.9)
	LowPolyBuilder.add_box(block, Vector3(5.4, height, 4.8), Vector3(0, height * 0.5, 0), wall)
	LowPolyBuilder.add_box(block, Vector3(5.55, 0.24, 4.95), Vector3(0, height - 0.35, 0), glow)
	block.add_child(LowPolyBuilder.create_floating_label(title, Vector3(0, height + 1.2, 0)))

func _spawn_initial_fleet() -> void:
	var count: int = int(CityState.daijia_stats.get("drivers", 3))
	for i in range(count):
		_add_driver("夜鹰%d号" % (i + 1))

func _add_driver(d_name: String) -> void:
	var palette := [Color("#e05347"), Color("#3e8ef7"), Color("#f2c14e"), Color("#a66bff")]
	var drv := DaijiaVehicleObject.create(d_name, palette[_drivers.size() % palette.size()])
	drv.position = Vector3(0.0, 0.0, -8.0)
	drv.set_driving_customer_car(false, "候单")
	add_child(drv)
	_drivers.append(drv)

func _process(delta: float) -> void:
	_order_timer -= delta
	if _order_timer <= 0.0:
		_order_timer = 2.6
		_dispatch_next_order()

func _dispatch_next_order() -> void:
	var free_drv: DaijiaVehicleObject = null
	for d in _drivers:
		if not d.is_busy:
			free_drv = d
			break
	if free_drv == null:
		return

	var pickup_keys := ["bar", "food", "cbd"]
	var pk: String = pickup_keys[randi() % pickup_keys.size()]
	var pickup_pos: Vector3 = _zones[pk]
	var dropoff_pos: Vector3 = _zones["home"]

	free_drv.is_busy = true
	free_drv.set_driving_customer_car(false, "骑车赴单")
	_refresh_hud("派单：%s 骑电动车前往 %s 接驾" % [free_drv.driver_name, pk.to_upper()])

	# 第 1 段：骑折叠电动车沿主干道赴单
	free_drv.drive_along([
		Vector3(free_drv.position.x, 0.0, pickup_pos.z),
		pickup_pos,
	], func():
		# 第 2 段：接到客人，驾驶客人轿车跨江送客回居民区
		free_drv.set_driving_customer_car(true, "送客中")
		free_drv.drive_along([
			Vector3(0.0, 0.0, pickup_pos.z),
			Vector3(0.0, 0.0, dropoff_pos.z),
			dropoff_pos,
		], func():
			var info_fee := int(SimConfig.daijia.get("economy", {}).get("info_fee", 5))
			var fare := 68 + randi() % 35
			var company_cut := int(fare * 0.15) + info_fee
			CityState.daijia_stats["orders_done"] += 1
			CityState.daijia_stats["night_income"] += company_cut
			CityState.add_cash(company_cut)
			free_drv.is_busy = false
			free_drv.set_driving_customer_car(false, "完单 +¥%d" % company_cut)
			_refresh_hud("%s 完单！车费 ¥%d，公司抽成+信息费 +¥%d" % [free_drv.driver_name, fare, company_cut])
		)
	)

func _on_hire_driver() -> void:
	var cost := int(SimConfig.daijia.get("economy", {}).get("hire_cost", 600))
	if CityState.cash < cost:
		_refresh_hud("资金不足 ¥%d，无法招募新司机" % cost)
		return
	CityState.add_cash(-cost)
	CityState.daijia_stats["drivers"] += 1
	_add_driver("夜鹰%d号" % _drivers.size())
	_refresh_hud("招募成功！扣除 ¥%d，当前车队 %d 人" % [cost, _drivers.size()])

func _on_settle_night() -> void:
	var rent := int(SimConfig.daijia.get("economy", {}).get("rent_per_night", 215))
	CityState.add_cash(-rent)
	CityState.advance_day()
	_refresh_hud("夜班结算：扣除门面房租 ¥%d，进入第 %d 天（%s）" % [rent, CityState.day, CityState.weather])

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
	_hud_top = Label.new()
	vbox.add_child(_hud_top)
	_hud_log = Label.new()
	vbox.add_child(_hud_log)

	var bar := HBoxContainer.new()
	bar.anchor_left = 0.58
	bar.anchor_right = 0.98
	bar.anchor_top = 0.02
	bar.offset_bottom = 62.0
	bar.add_theme_constant_override("separation", 8)
	layer.add_child(bar)

	var btn_back := Button.new()
	btn_back.text = "返回主城"
	btn_back.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_back.pressed.connect(func(): CityState.goto_scene("city_hub"))
	bar.add_child(btn_back)

	var btn_hire := Button.new()
	btn_hire.text = "招司机(¥600)"
	btn_hire.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_hire.pressed.connect(_on_hire_driver)
	bar.add_child(btn_hire)

	var btn_settle := Button.new()
	btn_settle.text = "结算夜班"
	btn_settle.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_settle.pressed.connect(_on_settle_night)
	bar.add_child(btn_settle)

func _refresh_hud(msg: String) -> void:
	if _hud_top:
		_hud_top.text = "  夜鹰代驾 · 澜城 | 资金 ¥%d | 司机 %d | 完单 %d" % [
			CityState.cash,
			_drivers.size(),
			CityState.daijia_stats["orders_done"],
		]
	if _hud_log:
		_hud_log.text = "  %s" % msg

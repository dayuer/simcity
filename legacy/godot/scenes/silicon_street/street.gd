extends Node3D
## 硅谷街区主场景：Forward+ 渲染（SDFGI / SSAO / SSIL / SSR / 体积雾 / DOF / ACES），所有内容程序化生成。

var world: StreetWorld
var traffic: TrafficSignals
var vehicles: Vehicles
var people: People
var train_a: MetroTrain
var train_b: MetroTrain
var escs: Array = []
var gates: Array = []
var cam: CinemaCam
var _lbl_info: Label
var _lbl_cash: Label
var _lbl_fps: Label
var _moon: DirectionalLight3D
var _fps_t := 0.0

func _ready() -> void:
	_setup_environment()
	world = StreetWorld.new(self)
	world.build()
	traffic = TrafficSignals.new()
	traffic.world = world
	add_child(traffic)
	_build_metro()
	vehicles = Vehicles.new()
	vehicles.traffic = traffic
	add_child(vehicles)
	people = People.new()
	people.world = world
	people.traffic = traffic
	people.train = train_a
	people.esc_dn1 = escs[0]
	people.esc_up1 = escs[1]
	people.esc_dn2 = escs[2]
	people.esc_up2 = escs[3]
	people.gates_e = [gates[0], gates[1]]
	people.gates_w = [gates[2], gates[3]]
	add_child(people)
	cam = CinemaCam.new()
	add_child(cam)
	cam.set_view(Vector3(-6.0, -4.0, 0.0), 66.0, -26.0, 19.0)
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--cam="):
			var v := arg.substr(6).split(",")
			cam.set_view(Vector3(float(v[0]), float(v[1]), float(v[2])), float(v[3]), float(v[4]), float(v[5]))
			cam.auto_enabled = false
		elif arg == "--shot":
			cam.locked = true
		elif arg == "--noauto":
			cam.auto_enabled = false
	_build_probes()
	if not OS.get_cmdline_user_args().has("--shot"):
		_build_hud()
	_warm_up(75.0)
	if _lbl_info:
		CityState.state_changed.connect(_refresh_hud)
		_refresh_hud()

func _warm_up(sec: float) -> void:
	var dt := 0.1
	var n := int(sec / dt)
	for i in range(n):
		traffic._process(dt)
		vehicles._step(dt)
		for e in escs:
			e.tick(dt)
		for g in gates:
			g.tick(dt)
		train_a.tick(dt)
		train_b.tick(dt)
		people.step(dt)

func _process(dt: float) -> void:
	for e in escs:
		e.tick(dt)
	for g in gates:
		g.tick(dt)
	train_a.tick(dt)
	train_b.tick(dt)
	_fps_t += dt
	if _fps_t > 1.0:
		_fps_t = 0.0
		if OS.get_cmdline_user_args().has("--fps"):
			var lv := [0, 0, 0]
			var esc := 0
			var tr := 0
			for p in people.peds:
				lv[people._level(p["pos"].y)] += 1
				if p["state"] == "esc":
					esc += 1
				if p["state"] == "train":
					tr += 1
			print("FPS ", Engine.get_frames_per_second(), " cars ", vehicles.cars.size(), " peds ", people.peds.size(), " lv ", lv, " esc ", esc, " train ", tr, " tstate ", train_a.state)
		if _lbl_fps != null:
			_lbl_fps.text = "%d fps · 车 %d · 人 %d" % [Engine.get_frames_per_second(), vehicles.cars.size(), people.peds.size()]

func _build_metro() -> void:
	var GY := People.GY
	var MY := People.MY
	var PY := People.PY
	var defs := [
		[Vector3(-19.0, GY, 6.1), Vector3(-28.4, MY, 6.1), true],
		[Vector3(-19.0, GY, 7.6), Vector3(-28.4, MY, 7.6), false],
		[Vector3(13.0, MY, 6.0), Vector3(4.1, PY, 6.0), true],
		[Vector3(13.0, MY, 7.5), Vector3(4.1, PY, 7.5), false],
	]
	for d in defs:
		var e := Escalator.new()
		add_child(e)
		e.setup(d[0], d[1], d[2])
		e.phase = randf() * 3.0
		escs.append(e)
	var lanes := [[3.6, 0.0], [5.1, 0.0], [6.6, PI], [8.1, PI]]
	for l in lanes:
		var g := FareGate.new()
		add_child(g)
		g.build(Vector3(-8.0, MY, l[0]), l[1])
		gates.append(g)
	train_a = MetroTrain.new()
	add_child(train_a)
	train_a.setup(MetroTrain.TRACK_A, 1.0, true, 1)
	train_a.start_in("arrive", -70.0, 13.0)
	train_b = MetroTrain.new()
	add_child(train_b)
	train_b.setup(MetroTrain.TRACK_B, -1.0, false, 2)
	train_b.state = "wait"
	train_b.timer = 6.0
	train_b.visible = false

func _setup_environment() -> void:
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	var sky_m := ProceduralSkyMaterial.new()
	sky_m.sky_top_color = Color(0.012, 0.022, 0.06)
	sky_m.sky_horizon_color = Color(0.13, 0.16, 0.26)
	sky_m.ground_horizon_color = Color(0.09, 0.1, 0.15)
	sky_m.ground_bottom_color = Color(0.012, 0.014, 0.022)
	sky_m.sky_curve = 0.12
	sky_m.sun_angle_max = 0.0
	var sky := Sky.new()
	sky.sky_material = sky_m
	env.sky = sky
	env.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	env.ambient_light_sky_contribution = 1.0
	env.ambient_light_energy = 0.9
	env.reflected_light_source = Environment.REFLECTION_SOURCE_SKY
	env.tonemap_mode = Environment.TONE_MAPPER_ACES
	env.tonemap_exposure = 1.1
	env.tonemap_white = 6.0
	env.ssao_enabled = true
	env.ssao_radius = 1.6
	env.ssao_intensity = 2.2
	env.ssao_power = 1.6
	env.ssao_detail = 0.6
	env.ssil_enabled = true
	env.ssil_radius = 4.0
	env.ssil_intensity = 1.0
	env.sdfgi_enabled = true
	env.sdfgi_use_occlusion = true
	env.sdfgi_bounce_feedback = 0.45
	env.sdfgi_cascades = 4
	env.sdfgi_min_cell_size = 0.5
	env.sdfgi_energy = 1.0
	env.ssr_enabled = true
	env.ssr_max_steps = 96
	env.ssr_fade_in = 0.1
	env.ssr_fade_out = 2.0
	env.ssr_depth_tolerance = 0.25
	env.glow_enabled = true
	env.glow_intensity = 0.5
	env.glow_strength = 1.1
	env.glow_bloom = 0.08
	env.glow_hdr_threshold = 1.1
	env.glow_hdr_scale = 1.8
	env.glow_blend_mode = Environment.GLOW_BLEND_MODE_SCREEN
	env.fog_enabled = true
	env.fog_light_color = Color(0.09, 0.11, 0.18)
	env.fog_density = 0.0009
	env.fog_aerial_perspective = 0.5
	env.fog_sky_affect = 0.7
	env.volumetric_fog_enabled = true
	env.volumetric_fog_density = 0.011
	env.volumetric_fog_albedo = Color(0.6, 0.66, 0.8)
	env.volumetric_fog_emission = Color(0.0, 0.0, 0.0)
	env.volumetric_fog_length = 140.0
	env.volumetric_fog_detail_spread = 2.0
	env.volumetric_fog_gi_inject = 1.0
	env.volumetric_fog_ambient_inject = 0.3
	env.volumetric_fog_temporal_reprojection_enabled = true
	env.adjustment_enabled = true
	env.adjustment_contrast = 1.1
	env.adjustment_saturation = 1.12
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	_moon = DirectionalLight3D.new()
	_moon.rotation_degrees = Vector3(-46.0, 158.0, 0.0)
	_moon.light_color = Color(0.55, 0.66, 1.0)
	_moon.light_energy = 0.55
	_moon.shadow_enabled = true
	_moon.shadow_bias = 0.03
	_moon.shadow_normal_bias = 1.0
	_moon.shadow_blur = 1.6
	_moon.light_angular_distance = 1.2
	_moon.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_4_SPLITS
	_moon.directional_shadow_max_distance = 200.0
	_moon.light_volumetric_fog_energy = 0.6
	add_child(_moon)
	var fill := DirectionalLight3D.new()
	fill.rotation_degrees = Vector3(-18.0, 0.0, 0.0)
	fill.light_color = Color(0.7, 0.78, 1.0)
	fill.light_energy = 0.38
	fill.light_cull_mask = 2
	fill.shadow_enabled = false
	fill.light_volumetric_fog_energy = 0.0
	add_child(fill)

func _build_probes() -> void:
	var p := ReflectionProbe.new()
	p.position = Vector3(0, 8, -2)
	p.size = Vector3(110, 30, 70)
	p.origin_offset = Vector3.ZERO
	p.intensity = 1.0
	p.update_mode = ReflectionProbe.UPDATE_ONCE
	p.box_projection = true
	p.max_distance = 0.0
	add_child(p)
	var q := ReflectionProbe.new()
	q.position = Vector3(0, -8, 2)
	q.size = Vector3(70, 12, 18)
	q.intensity = 1.0
	q.update_mode = ReflectionProbe.UPDATE_ONCE
	q.box_projection = true
	add_child(q)

func _build_hud() -> void:
	var layer := CanvasLayer.new()
	add_child(layer)
	var top := PanelContainer.new()
	top.anchor_left = 0.015
	top.anchor_right = 0.985
	top.anchor_top = 0.018
	top.offset_bottom = 54.0
	top.modulate = Color(1, 1, 1, 0.88)
	layer.add_child(top)
	var hb := HBoxContainer.new()
	hb.add_theme_constant_override("separation", 14)
	top.add_child(hb)
	_lbl_info = Label.new()
	_lbl_info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_lbl_info.add_theme_font_size_override("font_size", 16)
	hb.add_child(_lbl_info)
	_lbl_fps = Label.new()
	_lbl_fps.add_theme_font_size_override("font_size", 13)
	_lbl_fps.add_theme_color_override("font_color", Color("#9fb4d0"))
	hb.add_child(_lbl_fps)
	_lbl_cash = Label.new()
	_lbl_cash.add_theme_font_size_override("font_size", 17)
	_lbl_cash.add_theme_color_override("font_color", Color("#ffd449"))
	hb.add_child(_lbl_cash)
	var b_auto := Button.new()
	b_auto.text = "自动环绕:开"
	b_auto.pressed.connect(func():
		cam.auto_enabled = not cam.auto_enabled
		b_auto.text = "自动环绕:开" if cam.auto_enabled else "自动环绕:关"
	)
	hb.add_child(b_auto)
	var b_reset := Button.new()
	b_reset.text = "复位视角"
	b_reset.pressed.connect(func(): cam.set_view(Vector3(-6.0, -4.0, 0.0), 66.0, -26.0, 19.0))
	hb.add_child(b_reset)
	var bot := HBoxContainer.new()
	bot.anchor_left = 0.24
	bot.anchor_right = 0.76
	bot.anchor_top = 0.9
	bot.anchor_bottom = 0.97
	bot.add_theme_constant_override("separation", 18)
	layer.add_child(bot)
	var b1 := Button.new()
	b1.text = "进入 饲料加工坊"
	b1.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b1.pressed.connect(func(): CityState.goto_scene("feedmill"))
	bot.add_child(b1)
	var b2 := Button.new()
	b2.text = "进入 夜鹰代驾"
	b2.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b2.pressed.connect(func(): CityState.goto_scene("daijia"))
	bot.add_child(b2)
	var hint := Label.new()
	hint.text = "左键拖拽 360° 环绕 · 滚轮缩放 · 右键平移 · 触屏单指旋转/双指缩放 · 闲置自动环绕"
	hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	hint.anchor_left = 0.1
	hint.anchor_right = 0.9
	hint.anchor_top = 0.875
	hint.add_theme_font_size_override("font_size", 12)
	hint.add_theme_color_override("font_color", Color("#d8e2f0"))
	hint.add_theme_color_override("font_outline_color", Color("#0a0e14"))
	hint.add_theme_constant_override("outline_size", 4)
	layer.add_child(hint)

func _refresh_hud() -> void:
	_lbl_info.text = "  硅谷街区 · 实景夜景  |  Lv.%d  |  人口 %d  |  第 %d 天 · %s" % [CityState.city_level, CityState.population, CityState.day, CityState.weather]
	_lbl_cash.text = "模拟币 ¥%d  " % CityState.cash

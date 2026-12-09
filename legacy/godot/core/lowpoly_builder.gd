class_name LowPolyBuilder
extends RefCounted
## 45° Low-Poly 3D 哑光构造工具：所有物体均为独立 3D Object，严禁 2D 贴纸叠轮毂

static func matte(color: Color, roughness: float = 0.85, metallic: float = 0.05) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.albedo_color = color
	m.roughness = roughness
	m.metallic = metallic
	return m

static func emissive(color: Color, energy: float = 1.6) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.albedo_color = color
	m.emission_enabled = true
	m.emission = color
	m.emission_energy_multiplier = energy
	m.roughness = 0.4
	return m

static func add_box(parent: Node3D, size: Vector3, pos: Vector3, mat: Material, rot_deg: Vector3 = Vector3.ZERO) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var box := BoxMesh.new()
	box.size = size
	mi.mesh = box
	mi.material_override = mat
	mi.position = pos
	mi.rotation_degrees = rot_deg
	parent.add_child(mi)
	return mi

static func add_cylinder(parent: Node3D, top_r: float, bot_r: float, height: float, pos: Vector3, mat: Material, rot_deg: Vector3 = Vector3.ZERO, radial_segments: int = 16) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	var cyl := CylinderMesh.new()
	cyl.top_radius = top_r
	cyl.bottom_radius = bot_r
	cyl.height = height
	cyl.radial_segments = radial_segments
	mi.mesh = cyl
	mi.material_override = mat
	mi.position = pos
	mi.rotation_degrees = rot_deg
	parent.add_child(mi)
	return mi

## 构建一体化 3D 车轮节点：轮胎橡胶 + 轮毂 + 十字辐条绑定在同一车轴 Node3D 下，绕本地 X 轴滚转
static func create_wheel(radius: float = 0.36, width: float = 0.24) -> Node3D:
	var axle := Node3D.new()
	var tire_mat := matte(Color("#262b30"), 0.92, 0.0)
	var rim_mat := matte(Color("#cfd6dc"), 0.45, 0.35)
	var spoke_mat := matte(Color("#5a646e"), 0.55, 0.25)

	# 轮胎圆柱（绕 Z 转 90° 使轴线沿 X）
	add_cylinder(axle, radius, radius, width, Vector3.ZERO, tire_mat, Vector3(0.0, 0.0, 90.0), 18)
	# 轮毂
	add_cylinder(axle, radius * 0.56, radius * 0.56, width + 0.02, Vector3.ZERO, rim_mat, Vector3(0.0, 0.0, 90.0), 14)
	# 十字辐条（贴合在轮毂外端面，随轮胎同轴旋转，肉眼清晰可见滚动）
	add_box(axle, Vector3(width + 0.04, radius * 1.02, radius * 0.16), Vector3.ZERO, spoke_mat)
	add_box(axle, Vector3(width + 0.04, radius * 0.16, radius * 1.02), Vector3.ZERO, spoke_mat)
	return axle

## 构建 Low-Poly 风格小树（圆锥冠 + 树干）
static func create_tree(pos: Vector3, scale_factor: float = 1.0) -> Node3D:
	var root := Node3D.new()
	root.position = pos
	var trunk := matte(Color("#6b4c35"), 0.9)
	var leaf1 := matte(Color("#4f8f41"), 0.88)
	var leaf2 := matte(Color("#62a84f"), 0.88)
	add_cylinder(root, 0.14 * scale_factor, 0.18 * scale_factor, 0.9 * scale_factor, Vector3(0, 0.45 * scale_factor, 0), trunk, Vector3.ZERO, 8)
	add_cylinder(root, 0.05 * scale_factor, 0.72 * scale_factor, 1.3 * scale_factor, Vector3(0, 1.35 * scale_factor, 0), leaf1, Vector3.ZERO, 8)
	add_cylinder(root, 0.02 * scale_factor, 0.52 * scale_factor, 0.95 * scale_factor, Vector3(0, 2.05 * scale_factor, 0), leaf2, Vector3.ZERO, 8)
	return root

## 构建 3D 头顶悬浮状态标签（清晰无白边）
static func create_floating_label(text: String, pos: Vector3, bg_color: Color = Color(0.08, 0.12, 0.16, 0.85)) -> Label3D:
	var lbl := Label3D.new()
	lbl.text = text
	lbl.position = pos
	lbl.billboard = BaseMaterial3D.BILLBOARD_ENABLED
	lbl.no_depth_test = true
	lbl.font_size = 34
	lbl.pixel_size = 0.015
	lbl.modulate = Color("#f4f7fa")
	lbl.outline_size = 8
	lbl.outline_modulate = bg_color
	return lbl

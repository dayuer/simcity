extends Node
## 模拟城市全局状态：跨场景共享资金、日期、天气与产业切换

signal state_changed

var cash: int = 48500
var simcash: int = 24
var city_level: int = 12
var population: int = 18640
var happiness: int = 98
var day: int = 1
var weather: String = "晴"
var time_mode: int = 1 # 0=晴日, 1=黄金日落(默认对标模拟城市暖光), 2=霓虹夜景
var active_scene: String = "city_hub"

var feedmill_stats: Dictionary = {
	"trucks_weighed": 0,
	"trucks_shipped": 0,
	"pellet_tons": 0.0,
	"last_moisture": 13.4,
}

var daijia_stats: Dictionary = {
	"drivers": 3,
	"orders_done": 0,
	"night_income": 0,
	"reputation": 4.85,
}

func add_cash(delta: int) -> void:
	cash += delta
	state_changed.emit()

func advance_day() -> void:
	day += 1
	var pool := ["晴", "多云", "微风", "小雨"]
	weather = pool[day % pool.size()]
	state_changed.emit()

func goto_scene(scene_id: String) -> void:
	active_scene = scene_id
	var paths := {
		"city_hub": "res://scenes/silicon_street/street.tscn",
		"feedmill": "res://scenes/feedmill/feedmill_scene.tscn",
		"daijia": "res://scenes/daijia/daijia_scene.tscn",
	}
	if paths.has(scene_id):
		get_tree().change_scene_to_file(paths[scene_id])

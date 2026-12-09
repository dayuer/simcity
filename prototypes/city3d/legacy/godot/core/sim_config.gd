extends Node
## 单一来源 JSONC 配置加载器：优先读取仓库根目录 config/，移动端导出回落到 res://config/

var city: Dictionary = {}
var feedmill: Dictionary = {}
var daijia: Dictionary = {}

func _ready() -> void:
	city = _load_jsonc("city.jsonc")
	feedmill = _load_jsonc("games/feedmill.jsonc")
	daijia = _load_jsonc("games/daijia.jsonc")

func _load_jsonc(rel_path: String) -> Dictionary:
	var candidates := [
		ProjectSettings.globalize_path("res://../config/" + rel_path),
		"res://config/" + rel_path,
	]
	for p in candidates:
		if FileAccess.file_exists(p):
			var raw := FileAccess.get_file_as_string(p)
			var cleaned := _strip_comments(raw)
			var parsed: Variant = JSON.parse_string(cleaned)
			if typeof(parsed) == TYPE_DICTIONARY:
				return parsed
			push_warning("JSONC 解析失败: %s" % p)
	push_warning("未找到配置文件: %s" % rel_path)
	return {}

func _strip_comments(text: String) -> String:
	var out := PackedStringArray()
	for line in text.split("\n"):
		var trimmed := line.strip_edges(true, false)
		if trimmed.begins_with("//"):
			continue
		out.append(line)
	return "\n".join(out)

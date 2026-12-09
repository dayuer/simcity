class_name TrafficSignals
extends Node
## 信号相位：0 大道绿 1 大道黄 2 十字路绿 3 十字路黄 4 行人专属（所有车辆红灯）5 全红
## 车辆和行人都读同一个相位，所以过街、停车线、转弯永远同步。

const DUR := [16.0, 2.5, 9.0, 2.5, 11.0, 1.5]
var phase := 0
var t := 0.0
var world: StreetWorld

func group_state(group: String) -> int:   # 0 红 1 黄 2 绿
	if group == "ave":
		return 2 if phase == 0 else (1 if phase == 1 else 0)
	return 2 if phase == 2 else (1 if phase == 3 else 0)

func ped_walk() -> bool:
	return phase == 4 and t < DUR[4] - 4.0

func ped_flashing() -> bool:
	return phase == 4 and t >= DUR[4] - 4.0

func _process(dt: float) -> void:
	t += dt
	if t >= DUR[phase]:
		t = 0.0
		phase = (phase + 1) % DUR.size()
	if world == null:
		return
	for g in world.signal_heads.keys():
		var st := group_state(g)
		for h in world.signal_heads[g]:
			_lamp(h["red"], h["lights"][0], st == 0)
			_lamp(h["yel"], h["lights"][1], st == 1)
			_lamp(h["grn"], h["lights"][2], st == 2)
	var walk := ped_walk()
	var blink := ped_flashing() and int(t * 3.0) % 2 == 0
	for p in world.ped_heads:
		(p["walk"] as StandardMaterial3D).emission_energy_multiplier = 5.0 if (walk or blink) else 0.0
		(p["stop"] as StandardMaterial3D).emission_energy_multiplier = 5.0 if (not walk and not ped_flashing()) else 0.0

func _lamp(m: StandardMaterial3D, l: OmniLight3D, on: bool) -> void:
	m.emission_energy_multiplier = 7.0 if on else 0.02
	l.light_energy = 1.6 if on else 0.0

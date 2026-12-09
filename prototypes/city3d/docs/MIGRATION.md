# 从 Godot 原型移植到网页

`legacy/godot/` 是原型的 GDScript 源码（Forward+，约 58 fps），只留作参考，已不能直接在 Godot 里打开运行（编辑器缓存和重复的 `config/` 已删除，配置以仓库根目录 `config/` 为准）。
Godot 网页导出只支持 Compatibility 渲染器，SDFGI/SSAO/体积雾等写实特性会丢失，所以改用 Three.js 重写表现层，引擎与配置原样复用。

| Godot 模块（`legacy/godot/scenes/silicon_street/`） | 网页对应 | 状态 |
|---|---|---|
| `cam.gd` | `web/src/camera/cinema-camera.ts` | 已移植 |
| `world.gd`（路面、建筑、站厅、隧道） | `web/src/scene/world.ts` | 已移植 |
| `gfx.gd`（程序化材质/着色器） | `web/src/scene/materials.ts`（`onBeforeCompile` 世界坐标着色器） | 已移植 |
| `models.gd`（车、人、车厢） | `web/src/sim/car-model.ts`、`web/src/sim/ped-model.ts` | 已移植 |
| `traffic.gd` / `vehicles.gd` | `web/src/sim/signals.ts`、`web/src/sim/vehicles.ts`（红绿灯相位 + IDM 跟驰） | 已移植 |
| `people.gd` | `web/src/sim/people.ts` | 已移植 |
| `escalator.gd` / `gate.gd` / `train.gd` | `web/src/scene/escalator.ts`、`gate.ts`、`train.ts` | 已移植 |

`core/`、`scenes/daijia/`、`scenes/feedmill/` 是早期 3D 场景，城市改为 2D 等距精灵后不再移植。

渲染差距要接受：全局光照需改为探针/烘焙，SSAO、景深、泛光用后处理链实现。

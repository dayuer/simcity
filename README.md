# SimCity · 多产业模拟城市（网页版）

一座城市，每家店是一个可购买的"经营场景包"（代驾、饲料加工……），由同一个主角的人生层串起来。
目标：浏览器里运行，写实夜景 3D 街区 + 确定性模拟引擎。

## 技术栈

| 层 | 选型 |
|---|---|
| 渲染 | TypeScript + Three.js（Vite 构建） |
| 模拟引擎 | Rust 确定性引擎，编译为 WASM（wasm-bindgen） |
| 配置 | `config/` 下带注释的 JSONC，Rust 编译期内嵌，单一来源 |

## 目录

- `web/` 网页前端（Vite + TS + Three.js）
  - `src/camera/` 电影镜头（拖拽环绕、惯性、闲置自动环绕、双指缩放）
  - `src/scene/` 街区场景（目前只是骨架）
  - `src/engine/` WASM 引擎入口
- `engine/` Rust workspace：`simcore`（RNG、状态哈希）、`city`（地图/日历/天气/寻路）、`daijia`、`feedmill`
- `config/` 城市与各经营剧本的数值配置
- `scripts/build-wasm.sh` 编译 Rust → WASM 到 `web/src/wasm/`
- `docs/` 设计文档
- `legacy/godot/` 旧的 Godot 4 原型 GDScript 源码，仅作参考（街区部分已全部移植），见 [docs/MIGRATION.md](docs/MIGRATION.md)

## 运行

```bash
cd web && npm install
npm run wasm     # 需要 rustup target add wasm32-unknown-unknown 和 wasm-bindgen-cli 0.2.130
npm run dev
```

验证引擎：`cd engine && cargo test --workspace --offline`

## 状态

早期阶段。Godot 原型的街区（镜头、路面建筑、材质、车流、行人、扶梯、闸机、地铁）已移植到网页端。

## 许可证

代码以 [MIT](LICENSE) 协议发布。视觉内容都用代码生成，不含第三方美术素材。

`web/data/fidi.json` 的建筑数据来自旧金山市政府开放数据（2010 年 LiDAR 建筑轮廓、SF Parcels 地块），版权与许可归原数据方，不在 MIT 范围内。

# SimCity · 多产业经营模拟

一个平台，多个"经营副本"（代驾、饲料加工……），配一个内部运营中台。目标平台：网页版和原生 app 版。

## 目录

```
platform/    共享层：simcore（确定性底座）、city（江城地图/日历/天气/寻路）、前端共享层、城市配置
games/       经营副本，每个一个目录：daijia（完整）、feedmill（骨架）
apps/        server（axum 服务端）、web（Vite 壳与首页）、loadtest
ops/         运营中台：hub（服务端）、web（前端）、protocol（GM 协议）、replay-worker
deploy/      sim/、ops/ 两套发布与运维脚本
prototypes/  city3d：旧的 Three.js 街区与 Godot 原型，只作参考
docs/        设计与计划，新增副本见 docs/ADDING_A_GAME.md
scripts/     check.sh 总入口、check-boundaries 分层检查
```

依赖方向 `apps → games → platform`，副本之间互不引用。

## 常用命令

```bash
scripts/check.sh --fast              # 边界 + 编译 + 单测
cargo test --workspace --exclude balance --exclude loadtest
cd apps/web && npm ci && npm run dev # 网页版开发服务器
cargo test -p ops-hub -p ops-protocol  # 运营中台
```

发布：`deploy/sim/release.sh`、`deploy/ops/release.sh`（只从 `main` 发布）。

## 许可证

代码以 [MIT](LICENSE) 协议发布。`prototypes/city3d/web/data/fidi.json` 的建筑数据来自旧金山市政府开放数据，版权与许可归原数据方，不在 MIT 范围内。

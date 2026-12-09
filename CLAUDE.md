# simcity 协作约定

多个"经营副本"共用一个平台，加一个运营中台。详见 `README.md` 和 `docs/superpowers/specs/2026-12-10-monorepo-layout-design.md`。

## 目录与依赖方向

```
platform/   共享层：Rust crates（simcore、city）、前端共享层、城市配置
games/<id>/ 副本：crate、web、config、docs、scripts、tools（daijia；feedmill 为骨架）
apps/       产品形态：server（axum）、web（Vite 壳 + 首页）、loadtest
ops/        运营中台：hub、protocol、web、replay-worker（独立 workspace，第二步并入根）
deploy/     sim/ 与 ops/ 各一套发布脚本
prototypes/ 归档，仅供参考（3D 街区原型、Godot 源码）
```

依赖只能往下：`apps → games → platform`。`platform` 不出现业务词、不引用任何副本；副本之间互不引用；`ops` 不依赖 `games`，游戏差异只来自 GM 清单。`scripts/check-boundaries.mjs` 检查，副本从 `games/` 自动发现。

## 工作约定

- **cargo 命令在仓库根跑**（`.cargo/config.toml`、`rust-toolchain.toml` 在这里）；`ops/` 暂时是独立 workspace，要进 `ops/` 下跑。
- 新增副本按 `docs/ADDING_A_GAME.md`。
- 合并前跑 `scripts/check.sh`（日常用 `--fast`）；发布脚本在 `deploy/<sim|ops>/release.sh`，只从 `main` 发布。
- 各项目自己的约定见 `games/daijia/CLAUDE.md`、`ops/CLAUDE.md`。
- 平台是网页版加原生 app 版；原生 app 的位置预留为 `apps/native/`，目前没有代码。微信小游戏不再发布。

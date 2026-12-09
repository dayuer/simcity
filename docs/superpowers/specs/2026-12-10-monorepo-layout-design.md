# 单仓目录重组设计（2026-12-10）

## 目标

把 simcity 整理成"共享平台 + 多个游戏副本 + 运营中台"的单仓，让以后新增副本只是新增一个目录，而不是复制一套工程。

## 决定

- 根目录原有的 `engine/{simcore,city,daijia}` 和 `config/city.jsonc` 与 `daijia-sim` 里的同名内容逐文件一致，是重复。以 `daijia-sim` 为蓝本去重，不改写代码。
- `daijia-sim` 作为第一个副本 `games/daijia`；`feedmill` 保留骨架，作为第二个副本占位。
- `sim-ops` 作为运营中台，放进 `ops/`。
- **不再发布微信小游戏**：`apps/minigame` 整体删除，连同 `check.sh` 里的相关步骤、web 里为小游戏保留的共享约束。只做网页版和原生 app 版。
- 原生 app 版目前仓库里没有任何代码，**只在文档里预留 `apps/native/` 位置，不建空目录**。
- 根目录的 Three.js 3D 街区原型、`legacy/godot`、`web/data/fidi.json` 整体归档到 `prototypes/city3d/`，只作参考。

## 目标结构

```
simcity/
├─ Cargo.toml                # 单一 Rust workspace，统一 target 与 Cargo.lock
├─ platform/
│  ├─ crates/{simcore,city}
│  ├─ web/                   # 共享前端层：platform base ui gfx audio city
│  └─ config/city.jsonc
├─ games/
│  ├─ daijia/{crate,balance,web,config,docs,tools}
│  └─ feedmill/{crate,config}
├─ apps/
│  ├─ server/                # axum 服务端（含 loadtest），路由 /api/<game>/*
│  └─ web/                   # Vite 壳：首页、实验页，按 games/* 注册副本
├─ ops/{hub,protocol,web,replay-worker}
├─ deploy/{sim,ops}/
├─ prototypes/city3d/
├─ docs/                     # 总览、ADDING_A_GAME.md、各项目文档
└─ scripts/                  # check.sh 总入口、check-boundaries
```

## 依赖规则

`apps → games → platform`。`platform` 不出现业务词；`games` 之间不互相引用；`ops` 不依赖 `games`，游戏差异只来自 GM 清单（manifest）。`scripts/check-boundaries` 按这条规则检查。

## 新增副本的规矩

1. `games/<id>/` 按 `games/daijia` 的结构建 `crate/ web/ config/ docs/`。
2. workspace 用 `games/*/crate` 通配收录，无需改根 `Cargo.toml`。
3. `apps/web` 注册副本一行，`apps/server` 挂路由，ops 通过 manifest 接入。
4. 清单写在 `docs/ADDING_A_GAME.md`。

## 实施步骤（两步，每步都验证）

**第一步：纯搬迁与路径修复，行为不变。** 目录搬迁（`git mv` 保留历史）；删除重复的 `engine` crate 和 `config`，删除 `apps/minigame`；修 `include_str!`、`rust-embed`、`check.sh`、`release.sh`、各 `CLAUDE.md` 路径；`cargo build/test`、`tsc`、`vite build` 通过。

**第二步：workspace 统一。** 合并为根 `Cargo.toml`；`ops-protocol` 从 GitHub tag 依赖改为本地 path 依赖；统一 toolchain 版本；`check.sh` 汇总为单一入口。

## 风险

- 两个项目的 Rust toolchain 与 `.cargo/config.toml` 不同，统一时先看是否兼容。
- `ops-protocol` 改 path 依赖后，旧的 tag 发布不再需要，生产机部署流程要同步核对。
- `check.sh` 全量含 25–30 分钟的平衡探针，验证时按需跑子集，最终再跑一次全量。

# 新增一个副本

副本 = `games/<id>/` 下一个自包含目录。依赖方向 `apps → games → platform`，副本之间互不引用。

## 目录

```
games/<id>/
├─ crate/      Rust 玩法内核（实现 simcore 的 Game 接口；cdylib 编译成 wasm）
├─ web/        前端：界面、逻辑、wasm 产物；入口 meta.ts 导出副本元信息
├─ config/     玩法数值 <id>.jsonc（城市事实在 platform/config/city.jsonc）
├─ docs/  scripts/  tools/  CLAUDE.md
```

可参照 `games/daijia`（完整副本）和 `games/feedmill`（最小骨架）。

## 步骤

1. 建 `games/<id>/crate/Cargo.toml`：包名取 `<id>`，依赖 `simcore`、`city`（path 指向 `platform/crates/`）。根 `Cargo.toml` 用 `games/*/crate` 通配收录，不用改。
2. 配置放 `games/<id>/config/<id>.jsonc`，crate 里 `include_str!` 编译期内嵌。数值不写死在代码里。
3. 前端放 `games/<id>/web/`，导出 `meta.ts`（首页只允许引用它）。共享的 UI、音频、渲染、城市从 `platform/web/src/` 引用。
4. 接入 `apps/web`：在 `apps/web/src/home/games.ts` 登记 meta；接入 `apps/server`：挂 `/api/<id>/*` 路由并注册副本（参照 `apps/server/src/games/daijia`）。
5. 运营中台：副本向中台提供 GM 清单（manifest），中台不写副本专属代码。
6. 跑 `node scripts/check-boundaries.mjs`（自动发现新副本并检查边界），再跑 `scripts/check.sh --fast`。
7. 副本自己的检查脚本放 `games/<id>/scripts/check.sh`，需要时挂进根 `scripts/check.sh`。

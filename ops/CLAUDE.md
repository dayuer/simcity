# sim-ops 协作约定

## 目录结构

本项目是 simcity 单仓里的 `ops/`（见根 `CLAUDE.md`）。`hub`、`protocol` 是根 Cargo workspace 的成员，cargo 命令在仓库根跑（用 `-p ops-hub -p ops-protocol` 限定范围）。`apps/server` 通过 path 依赖 `ops/protocol`。

- `protocol/`：中台与游戏共用的 GM 协议（请求/响应/清单类型及请求签名与验签）。
- `hub/`：运营中台服务端（Rust 1.94 + Axum 0.8 + sqlx 0.8 + Postgres 17）。
- `web/`：运营中台前端（React 18 + TypeScript + Vite + Ant Design 5）。
- `replay-worker/`：离线回放工作进程（Node 22 + TypeScript）。
- 仓库根的 `deploy/ops/`：Docker Compose 编排与发布、回滚、备份脚本。
- `scripts/check.sh`：中台验收脚本。

## 核心约定

1. **语言与注释**：交流和注释用中文（git 提交信息、分支名、标签名、代码标识符等保持英文）。
2. **优先成熟库**：动手前先查成熟产品和已有依赖能不能做，优先成熟、有人维护的第三方库，不自己重写。
3. **简单但不凑合**：做最简单的方案，但不做临时方案；不做预防性抽象。
4. **不保留向后兼容**：过时的代码、字段、接口直接删，不加兼容层、不写迁移脚本。
5. **游戏无关**：中台不写任何专属某个游戏的代码，游戏差异全部来自 GM 清单（manifest）。
6. **无外部通知平台**：不接飞书或任何外部协作/通知平台。
7. **内部工具边界**：中台是内部工具；AI 生成的内容不能到达玩家。
8. **合并前检查**：合并前跑 `ops/scripts/check.sh`，全过才算完成。
9. **发布只从 main**：`deploy/ops/release.sh` 会检查当前提交在 `origin/main` 上（`origin` 即 simcity 仓库，只检查 `ops/` 与 `deploy/ops/` 是否干净）。功能分支做完开 PR 到 `main`。

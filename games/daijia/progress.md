# Progress Log

## Milestone 29: 后期竞争：对手降价、抢司机、平台烧钱大战

- 2026-11-24:
  - 读取任务说明与规格文档 `docs/superpowers/specs/2026-11-22-late-competition.md`。
  - 创建 `task_plan.md` 与 `progress.md`。
  - DS-291: 为 `rivals`、`platform` 添加威胁度、价格战、挖角潮、平台轮次与退潮、新对手、被收购结局的所有数值配置字段、启动合法性校验，并在 `config/README.md` 中补充文档。单测全部通过。
  - DS-292: 实现威胁度计算与对手出招随份额/排名强化（最高 0.95）。当 threat >= 0.6 时针对玩家最赚钱商圈抢签与蹲点，挑最高薪/星级司机挖角。`State` 增加 `threat` 与 `slot_fares`，`SIM_VERSION` 升至 62 并更新 golden，单测全部通过。

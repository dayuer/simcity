-- cmd_log 同时作为白天命令历史使用：保留期由环境变量 CMD_HISTORY_DAYS 控制（默认 30 天），
-- 幂等窗口仍为 24 小时（由查询条件控制）。
ALTER TABLE cmd_log
    ADD COLUMN cmd JSONB,
    ADD COLUMN base_version BIGINT;

CREATE INDEX cmd_log_player_created_idx ON cmd_log (player_id, created_at);

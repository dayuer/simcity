-- 0021_games.sql：存档、局、命令日志、流水按剧本分开（规格 §5.3）。
-- 直接改表，不留兼容：先加默认值 'daijia' 填旧行，再去掉默认值——新代码哪里漏写
-- game，插入时就报错，测试能抓到。约束名以 0001/0018 的实际名字为准。

ALTER TABLE saves ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE saves DROP CONSTRAINT saves_pkey;
ALTER TABLE saves ADD PRIMARY KEY (player_id, game);
ALTER TABLE saves ALTER COLUMN game DROP DEFAULT;

ALTER TABLE nights RENAME TO runs;
ALTER TABLE runs ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE runs ALTER COLUMN game DROP DEFAULT;
DROP INDEX nights_one_running_per_player;
CREATE UNIQUE INDEX runs_one_running_per_player_game ON runs (player_id, game) WHERE status = 'running';

ALTER TABLE cmd_log ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE cmd_log DROP CONSTRAINT cmd_log_pkey;
ALTER TABLE cmd_log ADD PRIMARY KEY (player_id, game, cmd_id);
ALTER TABLE cmd_log ALTER COLUMN game DROP DEFAULT;

ALTER TABLE ledger ADD COLUMN game TEXT NOT NULL DEFAULT 'daijia';
ALTER TABLE ledger ALTER COLUMN game DROP DEFAULT;
ALTER TABLE ledger RENAME COLUMN night_id TO run_id;

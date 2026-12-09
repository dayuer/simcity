-- DS-100：全服城市改为江城（jiangcheng）。
-- 0001_init.sql 已执行过不可修改，用新迁移更新默认值并迁移已有行。

ALTER TABLE players
    ALTER COLUMN city SET DEFAULT 'jiangcheng';

UPDATE players
SET city = 'jiangcheng'
WHERE city <> 'jiangcheng';

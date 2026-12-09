-- DS-93：删掉司机端相关的表和列（规格第 6 版：首发独立 H5，不接入司机端）。
-- 票据登录、吊销、接单状态回调都没有了，相应的表和列一起删除。
-- 匿名账号（account_source = 'anon'）本来就没有 driver_id，删除不影响它们。

DROP TABLE IF EXISTS used_tickets;

ALTER TABLE players
    DROP CONSTRAINT IF EXISTS players_source_matches_identity,
    DROP CONSTRAINT IF EXISTS anon_only_has_recovery_code;

ALTER TABLE players
    DROP COLUMN IF EXISTS driver_id,
    DROP COLUMN IF EXISTS account_source,
    DROP COLUMN IF EXISTS accepting_orders,
    DROP COLUMN IF EXISTS busy_ts,
    DROP COLUMN IF EXISTS revoked_before_iat;

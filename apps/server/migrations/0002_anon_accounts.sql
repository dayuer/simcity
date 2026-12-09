-- 匿名设备账号 + 恢复码（DS-79，决定 login-anon）。
-- 票据登录的玩家 account_source = 'ticket' 且有 driver_id；匿名账号 account_source = 'anon' 且没有 driver_id。

ALTER TABLE players ALTER COLUMN driver_id DROP NOT NULL;

ALTER TABLE players ADD COLUMN account_source TEXT NOT NULL DEFAULT 'ticket'
    CHECK (account_source IN ('ticket', 'anon'));

-- 恢复码的 SHA-256（只存哈希，不存明文）。
ALTER TABLE players ADD COLUMN recovery_hash BYTEA UNIQUE
    CHECK (recovery_hash IS NULL OR octet_length(recovery_hash) = 32);

ALTER TABLE players ADD CONSTRAINT players_source_matches_identity
    CHECK ((account_source = 'ticket') = (driver_id IS NOT NULL));

-- 票据账号没有恢复码（DS-80 审查：否则可以用恢复码绕过吊销）。
ALTER TABLE players ADD CONSTRAINT anon_only_has_recovery_code
    CHECK (account_source = 'anon' OR recovery_hash IS NULL);

-- 吊销时间（Unix 秒）：iat 不晚于它的票据不能再换会话（DS-32 审查）。
ALTER TABLE players ADD COLUMN revoked_before_iat BIGINT;

-- 最后一次接单状态回调的时间戳（Unix 秒）：更早的回调被丢弃（DS-32 审查）。
ALTER TABLE players ADD COLUMN busy_ts BIGINT;

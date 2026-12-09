-- M3：微信小游戏登录。玩家表加 wx_openid（jscode2session 换来的 openid，唯一，可空）。
-- 唯一约束允许多个 NULL，所以匿名账号和 H5 账号不受影响（wx_openid 为 NULL）。
-- 小游戏账号没有恢复码（recovery_hash 为 NULL），换设备靠微信登录找回。

ALTER TABLE players ADD COLUMN IF NOT EXISTS wx_openid TEXT UNIQUE
    CHECK (wx_openid IS NULL OR wx_openid <> '');

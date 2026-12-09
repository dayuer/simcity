-- 看广告补一晚：记录每位玩家这一次开始看广告的时间（服务器计时，满 30 秒才发一晚）。
-- 每人至多一行；领取后删除。
CREATE TABLE IF NOT EXISTS ad_views (
    player_id  BIGINT PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    started_at TIMESTAMPTZ NOT NULL
);

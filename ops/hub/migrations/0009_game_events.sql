-- 游戏业务事件表（长期保留，不自动清理）

CREATE TABLE game_events (
    game      TEXT NOT NULL,
    source_id BIGINT NOT NULL,
    player_id BIGINT NOT NULL,
    kind      TEXT NOT NULL,
    data      JSONB NOT NULL DEFAULT '{}'::jsonb,
    at        TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (game, source_id)
);

CREATE INDEX game_events_game_kind_at_idx
    ON game_events (game, kind, at);

CREATE INDEX game_events_game_player_at_idx
    ON game_events (game, player_id, at);

-- 为同步游标补充最近同步时间，供 /events/status 查询
ALTER TABLE sync_cursors
    ADD COLUMN updated_at TIMESTAMPTZ NOT NULL DEFAULT now();

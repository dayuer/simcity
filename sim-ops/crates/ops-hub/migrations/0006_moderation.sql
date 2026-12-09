-- 公司名审核队列表

CREATE TABLE moderation_items (
    id         BIGSERIAL PRIMARY KEY,
    game       TEXT NOT NULL,
    source_id  BIGINT NOT NULL,
    player_id  BIGINT NOT NULL,
    old_name   TEXT,
    new_name   TEXT NOT NULL,
    source     TEXT NOT NULL CHECK (source IN ('player', 'gm')),
    verdict    TEXT NOT NULL CHECK (verdict IN ('pass', 'risky', 'unchecked')),
    status     TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'renamed', 'banned', 'logged')),
    audit_id   BIGINT REFERENCES audit_log(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (game, source_id)
);

CREATE INDEX moderation_items_game_status_idx
    ON moderation_items (game, status, created_at DESC, id DESC);

CREATE INDEX moderation_items_game_verdict_idx
    ON moderation_items (game, verdict, created_at DESC, id DESC);

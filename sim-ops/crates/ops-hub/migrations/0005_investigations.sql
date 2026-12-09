-- 同步游标与哈希不一致排查队列

CREATE TABLE sync_cursors (
    game   TEXT NOT NULL,
    stream TEXT NOT NULL,
    cursor TEXT NOT NULL,
    PRIMARY KEY (game, stream)
);

CREATE TABLE investigations (
    id          BIGSERIAL PRIMARY KEY,
    game        TEXT NOT NULL,
    night_id    BIGINT NOT NULL,
    player_id   BIGINT NOT NULL,
    sim_version INTEGER NOT NULL DEFAULT 0,
    job_id      BIGINT REFERENCES replay_jobs(id) ON DELETE SET NULL,
    divergence  JSONB,
    conclusion  TEXT NOT NULL DEFAULT 'open'
                CHECK (conclusion IN ('open', 'code_bug', 'client_env', 'compensated')),
    link        TEXT,
    note        TEXT,
    audit_id    BIGINT REFERENCES audit_log(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (game, night_id)
);

CREATE INDEX investigations_game_conclusion_idx
    ON investigations (game, conclusion, created_at DESC, id DESC);

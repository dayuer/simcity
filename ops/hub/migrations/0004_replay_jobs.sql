-- 离线回放任务队列表（由 ops-hub 写入，replay-worker 领取消耗）

CREATE TABLE replay_jobs (
    id          BIGSERIAL PRIMARY KEY,
    game        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('single', 'locate', 'compare')),
    params      JSONB NOT NULL,
    status      TEXT NOT NULL DEFAULT 'queued'
                CHECK (status IN ('queued', 'running', 'done', 'failed')),
    result_path TEXT,
    summary     JSONB,
    error       TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at  TIMESTAMPTZ,
    finished_at TIMESTAMPTZ
);

CREATE INDEX replay_jobs_status_created_idx ON replay_jobs (status, created_at ASC, id ASC);
CREATE INDEX replay_jobs_game_created_idx ON replay_jobs (game, created_at DESC, id DESC);

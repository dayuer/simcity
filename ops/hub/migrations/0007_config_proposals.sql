-- 玩法数值配置 PR 提案记录表

CREATE TABLE config_proposals (
    id            BIGSERIAL PRIMARY KEY,
    game          TEXT NOT NULL,
    base_sha      TEXT NOT NULL,
    branch        TEXT NOT NULL,
    pr_url        TEXT NOT NULL,
    impact_job_id BIGINT REFERENCES replay_jobs(id) ON DELETE SET NULL,
    audit_id      BIGINT REFERENCES audit_log(id) ON DELETE SET NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX config_proposals_game_created_idx
    ON config_proposals (game, created_at DESC, id DESC);

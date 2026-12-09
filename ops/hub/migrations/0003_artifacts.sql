-- 发布归档（sim wasm）与玩法配置索引表

CREATE TABLE artifacts (
    game               TEXT NOT NULL,
    build_sha          TEXT NOT NULL,
    sim_version        INTEGER NOT NULL,
    config_hash        TEXT NOT NULL,
    dir                TEXT NOT NULL,
    has_install_config BOOLEAN NOT NULL,
    has_state_hash_now BOOLEAN NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (game, build_sha)
);

CREATE INDEX artifacts_game_sim_version_idx
    ON artifacts (game, sim_version DESC, created_at ASC);

CREATE TABLE configs (
    game        TEXT NOT NULL,
    config_hash TEXT NOT NULL,
    path        TEXT NOT NULL,
    PRIMARY KEY (game, config_hash)
);

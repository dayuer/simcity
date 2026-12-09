CREATE TABLE name_changes (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    player_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    old_name    TEXT,
    new_name    TEXT NOT NULL,
    source      TEXT NOT NULL CHECK (source IN ('player', 'gm')),
    verdict     TEXT NOT NULL CHECK (verdict IN ('pass', 'risky', 'unchecked')),
    operator    TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX name_changes_player_idx ON name_changes (player_id, id);

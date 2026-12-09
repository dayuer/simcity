-- DS-46：阶段 D 片区竞争表结构与已有玩家回填（规格 §3、路线图 §3）。
-- 注意大表加列：district_id / season_title / season_boost_until 均为可空列（元数据操作，不重写表），
-- 外键使用 NOT VALID + VALIDATE CONSTRAINT，避免长时间锁表。

CREATE TABLE IF NOT EXISTS districts (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    city       TEXT NOT NULL,
    name       TEXT NOT NULL,
    is_merged  BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS districts_city_idx ON districts (city, id) WHERE NOT is_merged;

ALTER TABLE players ADD COLUMN IF NOT EXISTS district_id BIGINT;
ALTER TABLE players ADD COLUMN IF NOT EXISTS season_title TEXT;
ALTER TABLE players ADD COLUMN IF NOT EXISTS season_boost_until TIMESTAMPTZ;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'players_district_id_fkey'
    ) THEN
        ALTER TABLE players
            ADD CONSTRAINT players_district_id_fkey
            FOREIGN KEY (district_id) REFERENCES districts(id) ON DELETE SET NULL NOT VALID;
    END IF;
END $$;
ALTER TABLE players VALIDATE CONSTRAINT players_district_id_fkey;

CREATE INDEX IF NOT EXISTS players_district_idx ON players (district_id);

CREATE TABLE IF NOT EXISTS turfs (
    district_id  BIGINT NOT NULL REFERENCES districts(id) ON DELETE CASCADE,
    slot         SMALLINT NOT NULL CHECK (slot >= 0 AND slot < 12),
    owner_id     BIGINT REFERENCES players(id) ON DELETE SET NULL,
    claimed_at   TIMESTAMPTZ,
    shield_until TIMESTAMPTZ,
    PRIMARY KEY (district_id, slot)
);
CREATE INDEX IF NOT EXISTS turfs_owner_idx ON turfs (owner_id) WHERE owner_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS challenges (
    id             BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    district_id    BIGINT NOT NULL REFERENCES districts(id) ON DELETE CASCADE,
    slot           SMALLINT NOT NULL CHECK (slot >= 0 AND slot < 12),
    attacker_id    BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    defender_id    BIGINT REFERENCES players(id) ON DELETE SET NULL,
    attacker_power BIGINT NOT NULL,
    defender_power BIGINT NOT NULL,
    won            BOOLEAN NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS challenges_cooldown_idx
    ON challenges (attacker_id, district_id, slot, created_at DESC)
    WHERE NOT won;
CREATE INDEX IF NOT EXISTS challenges_district_idx ON challenges (district_id, created_at DESC);

CREATE TABLE IF NOT EXISTS reports (
    id            BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    player_id     BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    district_id   BIGINT NOT NULL REFERENCES districts(id) ON DELETE CASCADE,
    slot          SMALLINT NOT NULL CHECK (slot >= 0 AND slot < 12),
    attacker_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    attacker_name TEXT NOT NULL,
    won           BOOLEAN NOT NULL,
    read_at       TIMESTAMPTZ,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS reports_unread_idx
    ON reports (player_id, created_at DESC)
    WHERE read_at IS NULL;

CREATE TABLE IF NOT EXISTS seasons (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    week_key     TEXT NOT NULL UNIQUE,
    starts_at    TIMESTAMPTZ NOT NULL,
    offseason_at TIMESTAMPTZ NOT NULL,
    ends_at      TIMESTAMPTZ NOT NULL,
    status       TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'offseason', 'finished')),
    settled_at   TIMESTAMPTZ,
    merged_at    TIMESTAMPTZ,
    cleared_at   TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS season_scores (
    season_id   BIGINT NOT NULL REFERENCES seasons(id) ON DELETE CASCADE,
    district_id BIGINT NOT NULL REFERENCES districts(id) ON DELETE CASCADE,
    player_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    minutes     BIGINT NOT NULL DEFAULT 0 CHECK (minutes >= 0),
    PRIMARY KEY (season_id, player_id)
);
CREATE INDEX IF NOT EXISTS season_scores_rank_idx
    ON season_scores (season_id, district_id, minutes DESC, player_id ASC);

CREATE INDEX IF NOT EXISTS saves_earned_idx ON saves (cumulative_earned DESC, player_id ASC);

-- 幂等回填：将所有尚未分配片区的已有玩家按城市分入不超过 40 人的片区，并为新建片区初始化 12 个商圈。
DO $$
DECLARE
    v_city TEXT;
    v_district_id BIGINT;
    v_count INTEGER;
    v_player_id BIGINT;
    v_seq INTEGER;
BEGIN
    FOR v_city IN
        SELECT DISTINCT city FROM players WHERE district_id IS NULL ORDER BY city
    LOOP
        v_district_id := NULL;
        v_count := 0;
        v_seq := 0;

        SELECT d.id, COUNT(p.id)::INTEGER
        INTO v_district_id, v_count
        FROM districts d
        LEFT JOIN players p ON p.district_id = d.id
        WHERE d.city = v_city AND NOT d.is_merged
        GROUP BY d.id
        HAVING COUNT(p.id) < 40
        ORDER BY d.id
        LIMIT 1;

        SELECT COUNT(*)::INTEGER INTO v_seq FROM districts WHERE city = v_city;

        FOR v_player_id IN
            SELECT id FROM players WHERE city = v_city AND district_id IS NULL ORDER BY id
        LOOP
            IF v_district_id IS NULL OR v_count >= 40 THEN
                v_seq := v_seq + 1;
                INSERT INTO districts (city, name)
                VALUES (
                    v_city,
                    CASE WHEN v_city = 'jiangcheng' THEN '江城·' || v_seq || '区'
                         ELSE v_city || '·' || v_seq || '区'
                    END
                )
                RETURNING id INTO v_district_id;

                INSERT INTO turfs (district_id, slot)
                SELECT v_district_id, s FROM generate_series(0, 11) AS s;

                v_count := 0;
            END IF;

            UPDATE players SET district_id = v_district_id WHERE id = v_player_id;
            v_count := v_count + 1;
        END LOOP;
    END LOOP;
END $$;

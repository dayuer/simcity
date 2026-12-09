-- 阶段 B 的 7 张表（规格 §3）。金额为整数元（bigint），时间为 timestamptz。

CREATE TABLE players (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    driver_id       TEXT NOT NULL UNIQUE,           -- 司机端票据里的 sub
    company_name    TEXT,                           -- 公司名，首次登录后可改
    city            TEXT NOT NULL DEFAULT '澜城',
    accepting_orders BOOLEAN NOT NULL DEFAULT FALSE, -- 接单中：busy 回调置位，开新夜返回 423
    banned          BOOLEAN NOT NULL DEFAULT FALSE, -- 封号：revoke 回调置位
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE saves (
    player_id         BIGINT PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    data              JSONB NOT NULL,               -- 存档 JSON（sim 的状态）
    cumulative_earned BIGINT NOT NULL DEFAULT 0 CHECK (cumulative_earned >= 0),
    version           BIGINT NOT NULL DEFAULT 1,    -- 乐观并发版本号，写回时递增
    charges           INTEGER NOT NULL DEFAULT 0 CHECK (charges >= 0),  -- 夜晚储备
    charges_at        TIMESTAMPTZ NOT NULL DEFAULT now(),               -- 上次按时间补充的时刻
    tokens            INTEGER NOT NULL DEFAULT 0 CHECK (tokens >= 0),   -- 出车令
    tokens_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
    token_hash  BYTEA PRIMARY KEY CHECK (octet_length(token_hash) = 32), -- Cookie 值的 SHA-256
    player_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL
);
CREATE INDEX sessions_player_idx ON sessions (player_id);
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

CREATE TABLE used_tickets (
    jti         TEXT PRIMARY KEY,                   -- 票据一次性：插入冲突即重放
    player_id   BIGINT REFERENCES players(id) ON DELETE CASCADE,
    expires_at  TIMESTAMPTZ NOT NULL                -- 过期后可清理
);
CREATE INDEX used_tickets_expires_idx ON used_tickets (expires_at);

CREATE TABLE cmd_log (
    player_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    cmd_id      TEXT NOT NULL,                      -- 客户端生成的幂等键
    response    JSONB NOT NULL,                     -- 首次执行的响应，重发时原样返回
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(), -- 保留 24 小时
    PRIMARY KEY (player_id, cmd_id)
);
CREATE INDEX cmd_log_created_idx ON cmd_log (created_at);

CREATE TABLE nights (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    player_id       BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    status          TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'finished', 'expired')),
    sim_version     INTEGER NOT NULL,
    seed            BIGINT NOT NULL,                -- 本晚的 PRNG 种子（u32 或 i64 范围内）
    start_snapshot  JSONB NOT NULL,                 -- 开始时冻结的存档、NightCtx、商圈归属
    input_log       JSONB,                          -- 客户端提交的操作日志
    client_hash     TEXT,                           -- 客户端报告的状态哈希（仅用于监控）
    server_hash     TEXT,                           -- 服务器重算的哈希
    hash_match      BOOLEAN,                        -- 客户端哈希与服务器一致与否
    result          JSONB,                          -- 结算结果
    started_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    settled_at      TIMESTAMPTZ,
    CONSTRAINT nights_settled_at_matches_status CHECK ((status = 'running') = (settled_at IS NULL))
);
-- 每人最多一晚在跑：部分唯一索引，并发插入第二条时由数据库拒绝。
CREATE UNIQUE INDEX nights_one_running_per_player ON nights (player_id) WHERE status = 'running';
CREATE INDEX nights_player_started_idx ON nights (player_id, started_at);

CREATE TABLE ledger (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    player_id   BIGINT NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    amount      BIGINT NOT NULL,                    -- 元，正数为进账
    kind        TEXT NOT NULL,                      -- 如 turf_fee、season_reward
    night_id    BIGINT REFERENCES nights(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    applied_at  TIMESTAMPTZ                         -- 夜与夜之间入账后填入
);
CREATE INDEX ledger_pending_idx ON ledger (player_id) WHERE applied_at IS NULL;

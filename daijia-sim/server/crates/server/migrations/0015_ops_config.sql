CREATE TABLE ops_config (
    key         TEXT PRIMARY KEY,
    value       JSONB NOT NULL,
    version     BIGINT NOT NULL DEFAULT 1,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO ops_config (key, value) VALUES
    ('maintenance', '{"on":false,"until":null,"text":""}'::jsonb),
    ('notice', '{"id":null,"text":"","until":null}'::jsonb),
    ('blockedWords', '{"words":["官方","客服","管理员","admin","official"]}'::jsonb);

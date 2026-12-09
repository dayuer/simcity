-- Prometheus 告警事件与 7 天历史表

CREATE TABLE alert_events (
    id          BIGSERIAL PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    alertname   TEXT NOT NULL,
    severity    TEXT NOT NULL,
    summary     TEXT NOT NULL,
    labels      JSONB NOT NULL DEFAULT '{}'::jsonb,
    value       TEXT NOT NULL DEFAULT '',
    started_at  TIMESTAMPTZ NOT NULL,
    resolved_at TIMESTAMPTZ
);

-- 同指纹的未恢复告警只保留一条活动记录
CREATE UNIQUE INDEX alert_events_active_fingerprint_uidx
    ON alert_events (fingerprint)
    WHERE resolved_at IS NULL;

CREATE INDEX alert_events_resolved_at_idx
    ON alert_events (resolved_at DESC, id DESC)
    WHERE resolved_at IS NOT NULL;

CREATE INDEX alert_events_started_at_idx
    ON alert_events (started_at DESC, id DESC);

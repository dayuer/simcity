-- 游戏注册表与只追加不可变审计日志表

CREATE TABLE games (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    gm_base_url TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE audit_log (
    id         BIGSERIAL PRIMARY KEY,
    at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    operator   TEXT NOT NULL,
    game       TEXT NOT NULL,
    action     TEXT NOT NULL,
    target     TEXT NOT NULL,
    request_id UUID NOT NULL UNIQUE,
    gm_method  TEXT NOT NULL,
    gm_path    TEXT NOT NULL,
    request    JSONB NOT NULL,
    before     JSONB,
    after      JSONB,
    status     TEXT NOT NULL CHECK (status IN ('pending', 'ok', 'failed')),
    error      TEXT
);

CREATE INDEX audit_log_game_id_idx ON audit_log (game, id DESC);
CREATE INDEX audit_log_action_idx ON audit_log (action);
CREATE INDEX audit_log_target_idx ON audit_log (target);

CREATE FUNCTION audit_log_forbid_delete() RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'audit_log 不允许删除记录';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER audit_log_no_delete
    BEFORE DELETE ON audit_log
    FOR EACH ROW
    EXECUTE FUNCTION audit_log_forbid_delete();

CREATE FUNCTION audit_log_restrict_update() RETURNS TRIGGER AS $$
BEGIN
    IF OLD.status <> 'pending' THEN
        RAISE EXCEPTION 'audit_log 终态记录不可修改 (id=%, status=%)', OLD.id, OLD.status;
    END IF;
    IF NEW.status NOT IN ('ok', 'failed') THEN
        RAISE EXCEPTION 'audit_log 状态只能从 pending 转为 ok 或 failed';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id
       OR NEW.at IS DISTINCT FROM OLD.at
       OR NEW.operator IS DISTINCT FROM OLD.operator
       OR NEW.game IS DISTINCT FROM OLD.game
       OR NEW.action IS DISTINCT FROM OLD.action
       OR NEW.target IS DISTINCT FROM OLD.target
       OR NEW.request_id IS DISTINCT FROM OLD.request_id
       OR NEW.gm_method IS DISTINCT FROM OLD.gm_method
       OR NEW.gm_path IS DISTINCT FROM OLD.gm_path
       OR NEW.request IS DISTINCT FROM OLD.request
       OR NEW.before IS DISTINCT FROM OLD.before
    THEN
        RAISE EXCEPTION 'audit_log 除 status/after/error 外的字段不可修改';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER audit_log_only_finalize
    BEFORE UPDATE ON audit_log
    FOR EACH ROW
    EXECUTE FUNCTION audit_log_restrict_update();

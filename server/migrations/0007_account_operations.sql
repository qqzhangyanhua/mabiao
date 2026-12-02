ALTER TABLE devices ADD COLUMN revoked_at TIMESTAMPTZ;

CREATE TABLE service_keys (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL,
    key_hash BYTEA NOT NULL UNIQUE CHECK (octet_length(key_hash) = 32),
    created_by BIGINT NOT NULL REFERENCES remote_accounts(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ
);

CREATE TABLE audit_logs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    action TEXT NOT NULL,
    actor_account_id BIGINT REFERENCES remote_accounts(id),
    target TEXT NOT NULL,
    client_address TEXT
);

CREATE INDEX audit_logs_recent_idx ON audit_logs (occurred_at DESC, id DESC);
CREATE INDEX audit_logs_login_account_idx ON audit_logs (target, occurred_at)
    WHERE action = 'login_failed';
CREATE INDEX audit_logs_login_address_idx ON audit_logs (client_address, occurred_at)
    WHERE action = 'login_failed';

CREATE FUNCTION prevent_audit_log_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_logs is append-only';
END
$$;

CREATE TRIGGER audit_logs_append_only
    BEFORE UPDATE OR DELETE OR TRUNCATE ON audit_logs
    FOR EACH STATEMENT EXECUTE FUNCTION prevent_audit_log_mutation();

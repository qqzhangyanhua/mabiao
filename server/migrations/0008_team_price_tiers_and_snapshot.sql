ALTER TABLE team_prices
    ADD COLUMN cache_creation_1h DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (cache_creation_1h >= 0),
    ADD COLUMN input_above_200k DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (input_above_200k >= 0),
    ADD COLUMN output_above_200k DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (output_above_200k >= 0),
    ADD COLUMN cache_read_above_200k DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (cache_read_above_200k >= 0),
    ADD COLUMN cache_creation_above_200k DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (cache_creation_above_200k >= 0),
    ADD COLUMN cache_creation_1h_above_200k DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (cache_creation_1h_above_200k >= 0);

ALTER TABLE usage_records
    ADD COLUMN decode_ms BIGINT CHECK (decode_ms IS NULL OR decode_ms > 0);

CREATE TABLE price_snapshot (
    id SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    as_of TEXT NOT NULL,
    source TEXT NOT NULL,
    entries JSONB NOT NULL,
    refreshed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    refreshed_by BIGINT REFERENCES remote_accounts (id)
);

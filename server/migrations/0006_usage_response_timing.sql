ALTER TABLE usage_records
    ADD COLUMN ttft_ms BIGINT CHECK (ttft_ms > 0 AND ttft_ms <= 600000),
    ADD COLUMN tokens_per_second DOUBLE PRECISION
        CHECK (tokens_per_second > 0 AND tokens_per_second <= 10000);

CREATE INDEX usage_records_session_timing_idx
    ON usage_records (account_id, device_pk, source, session_id)
    WHERE ttft_ms IS NOT NULL OR tokens_per_second IS NOT NULL;

-- 性能优化索引（ADR 0026：已有迁移不改，只新增迁移）。
-- 覆盖管理员全局时间范围、项目明细/预算、单会话用量、未定价统计、响应耗时、
-- 以及会话有效结束时间排序与可选 pg_trgm 子串搜索加速。

CREATE INDEX IF NOT EXISTS usage_records_time_id_idx
    ON usage_records (occurred_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS usage_records_project_time_idx
    ON usage_records (project_id, occurred_at DESC, id DESC)
    WHERE project_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS usage_records_session_full_idx
    ON usage_records (account_id, device_pk, source, session_id);

CREATE INDEX IF NOT EXISTS usage_records_project_account_idx
    ON usage_records (project_id, account_id)
    WHERE project_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS usage_records_model_lower_id_idx
    ON usage_records (lower(model), id);

CREATE INDEX IF NOT EXISTS usage_records_unpriced_time_idx
    ON usage_records (occurred_at)
    WHERE unified_cost_source = 'none';

CREATE INDEX IF NOT EXISTS usage_records_timing_time_idx
    ON usage_records (occurred_at)
    WHERE ttft_ms IS NOT NULL OR decode_ms IS NOT NULL OR tokens_per_second IS NOT NULL;

CREATE INDEX IF NOT EXISTS sessions_project_account_idx
    ON sessions (project_id, account_id)
    WHERE project_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS sessions_effective_ended_idx
    ON sessions ((COALESCE(ended_at, started_at, pushed_at)) DESC, id DESC);

CREATE INDEX IF NOT EXISTS sessions_account_effective_ended_idx
    ON sessions (account_id, (COALESCE(ended_at, started_at, pushed_at)) DESC, id DESC);

-- 尝试启用 pg_trgm 并为 search_text 建 GIN 三元组索引；无建扩展权限时静默跳过，查询仍回退顺序匹配。
DO $$
BEGIN
    CREATE EXTENSION IF NOT EXISTS pg_trgm;
EXCEPTION
    WHEN insufficient_privilege OR undefined_file THEN
        NULL;
END $$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_trgm') THEN
        EXECUTE 'CREATE INDEX IF NOT EXISTS sessions_search_trgm_idx ON sessions USING GIN (lower(search_text) gin_trgm_ops)';
    END IF;
END $$;

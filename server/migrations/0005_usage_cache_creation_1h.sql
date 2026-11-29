-- 1 小时缓存拆分。它是缓存写的一部分，不是新的 token 口径，不参与指纹。
-- 已入库的行保持 0，直到某次推送带上这个字段。不回填。
ALTER TABLE usage_records
    ADD COLUMN cache_creation_1h_tokens BIGINT NOT NULL DEFAULT 0;

-- 加速档位。空串是标准档。旧客户端省略该字段：新行写标准档，冲突不覆盖已存值。
-- 显式传值（含空串）才更新这一列并重算统一费用。不回填历史行，也不改本机费用快照。
ALTER TABLE usage_records
    ADD COLUMN service_tier TEXT NOT NULL DEFAULT ''
        CHECK (service_tier IN ('', 'priority', 'fast', 'ultrafast', 'flex'));

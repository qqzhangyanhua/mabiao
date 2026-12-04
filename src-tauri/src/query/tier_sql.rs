//! 价目行按 `(model, provider, service_tier)` 连接。`pe` / `pf` 是实收行，`*_base` 是标准价。

macro_rules! price_joins {
    ($row:literal) => {
        concat!(
            "\n    LEFT JOIN price_rows pe_base ON pe_base.model = ",
            $row,
            ".model AND pe_base.provider = lower(",
            $row,
            ".provider) AND pe_base.service_tier = ''",
            "\n    LEFT JOIN price_rows pe_tier ON pe_tier.model = ",
            $row,
            ".model AND pe_tier.provider = lower(",
            $row,
            ".provider) AND pe_tier.service_tier = ",
            $row,
            ".service_tier AND ",
            $row,
            ".service_tier != ''",
            "\n    LEFT JOIN price_rows pe ON pe.model = ",
            $row,
            ".model AND pe.provider = lower(",
            $row,
            ".provider) AND pe.service_tier = CASE WHEN pe_tier.model IS NOT NULL THEN ",
            $row,
            ".service_tier ELSE '' END",
            "\n    LEFT JOIN price_rows pf_base ON pf_base.model = ",
            $row,
            ".model AND pf_base.provider IS NULL AND pf_base.service_tier = ''",
            "\n    LEFT JOIN price_rows pf_tier ON pf_tier.model = ",
            $row,
            ".model AND pf_tier.provider IS NULL AND pf_tier.service_tier = ",
            $row,
            ".service_tier AND ",
            $row,
            ".service_tier != ''",
            "\n    LEFT JOIN price_rows pf ON pf.model = ",
            $row,
            ".model AND pf.provider IS NULL AND pf.service_tier = CASE WHEN pf_tier.model IS NOT NULL THEN ",
            $row,
            ".service_tier ELSE '' END"
        )
    };
}

/// 键在 `install_prices` 里已折成 ASCII 小写，与 `cost::model_matches` 一致。
/// 模型列不套 `lower()`：写入时已归一化。`provider` 仍要 `lower()`，历史值有混合大小写。
pub(crate) const PRICE_JOINS: &str = price_joins!("r");
pub(crate) const ROLLUP_PRICE_JOINS: &str = price_joins!("d");

/// 精确条目优先。只有精确标准行不存在时，才认兜底行的档位。
pub(crate) const ROLLUP_TIER_HIT: &str = "
    CASE
        WHEN d.service_tier IN ('priority', 'fast', 'ultrafast', 'flex')
         AND (
            (pe_base.model IS NOT NULL AND pe_tier.model IS NOT NULL)
            OR (pe_base.model IS NULL AND pf_base.model IS NOT NULL AND pf_tier.model IS NOT NULL)
         ) THEN 1
        ELSE 0
    END";

/// 规范档位没有对应单价（含 fast 没有 priority 可回退）。自带费用不算未命中。
pub(crate) const ROLLUP_SPEED_TIER_UNMET_EXPR: &str = "
    CASE
        WHEN d.has_native = 1 THEN 0
        WHEN d.service_tier IN ('priority', 'fast', 'ultrafast', 'flex')
         AND (
            (pe_base.model IS NOT NULL AND pe_tier.model IS NULL)
            OR (pe_base.model IS NULL AND pf_base.model IS NOT NULL AND pf_tier.model IS NULL)
         ) THEN d.record_count
        ELSE 0
    END";

pub(crate) fn premium_sql(native: &str, tier_hit: &str, charged: &str, standard: &str) -> String {
    format!(
        "
    CASE
        WHEN {native} THEN 0
        WHEN ({tier_hit}) = 1 AND ({charged}) > ({standard}) THEN ({charged}) - ({standard})
        ELSE 0
    END"
    )
}

/// 弹性档更便宜时四档用实收分量，否则用标准基准。自带费用不进四档。
pub(crate) fn bucket_sql(
    native: &str,
    tier_hit: &str,
    charged: &str,
    standard: &str,
    tier_component: &str,
    standard_component: &str,
) -> String {
    format!(
        "
    CASE
        WHEN {native} THEN NULL
        WHEN COALESCE(pe.input, pf.input) IS NULL THEN NULL
        WHEN ({tier_hit}) = 1 AND ({charged}) < ({standard}) THEN ({tier_component})
        ELSE ({standard_component})
    END"
    )
}

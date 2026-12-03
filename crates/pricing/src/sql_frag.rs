//! SQL 片段。数字只读 `apply` 的阈值和 1 小时倍率，逐行求值仍在 SQL。

use crate::apply::{CACHE_CREATE_1H_MULTIPLIER, LONG_CONTEXT_THRESHOLD};

pub const fn long_context_threshold() -> i64 {
    LONG_CONTEXT_THRESHOLD
}

pub const fn cache_create_1h_multiplier() -> f64 {
    CACHE_CREATE_1H_MULTIPLIER
}

pub fn one_hour_tokens_sql(cache_1h: &str, cache_creation: &str) -> String {
    format!("MIN(MAX({cache_1h}, 0), MAX({cache_creation}, 0))")
}

pub fn five_minute_tokens_sql(cache_1h: &str, cache_creation: &str) -> String {
    format!(
        "(MAX({cache_creation}, 0) - {})",
        one_hour_tokens_sql(cache_1h, cache_creation)
    )
}

/// 未配置 above 单价（`above_rate` 不大于 0）时整段走基价，与 `apply::tiered` 相同。
pub fn tiered_sql(tokens: &str, base_rate: &str, above_rate: &str) -> String {
    let threshold = long_context_threshold();
    format!(
        "(CASE WHEN ({above_rate}) > 0 AND ({tokens}) > {threshold} THEN {threshold}.0 * ({base_rate}) + (({tokens}) - {threshold}) * ({above_rate}) ELSE ({base_rate}) * ({tokens}) END)"
    )
}

/// `above_tokens` 已是逐行超出阈值部分的和，这里不再写阈值。
pub fn tiered_preaggregated_sql(
    tokens: &str,
    above_tokens: &str,
    base_rate: &str,
    above_rate: &str,
) -> String {
    format!(
        "(CASE WHEN ({above_rate}) > 0 THEN ({base_rate}) * (({tokens}) - ({above_tokens})) + ({above_rate}) * ({above_tokens}) ELSE ({base_rate}) * ({tokens}) END)"
    )
}

pub fn one_hour_rate_sql(configured_1h: &str, input_rate: &str) -> String {
    rate_or_multiple(configured_1h, input_rate)
}

pub fn one_hour_above_rate_sql(configured_above: &str, input_above: &str) -> String {
    rate_or_multiple(configured_above, input_above)
}

/// 缓存读取省钱 SQL 片段，与 `apply::cache_savings_usd` 同口径。
pub fn cache_savings_sql(
    cache_read_tokens: &str,
    input_rate: &str,
    cache_read_rate: &str,
) -> String {
    format!("(MAX({cache_read_tokens}, 0) * MAX(0.0, ({input_rate}) - ({cache_read_rate})))")
}

fn rate_or_multiple(configured: &str, fallback: &str) -> String {
    let multiplier = sql_f64(cache_create_1h_multiplier());
    format!("(CASE WHEN {configured} > 0 THEN {configured} ELSE {fallback} * {multiplier} END)")
}

fn sql_f64(value: f64) -> String {
    let text = value.to_string();
    if text.contains('.') || text.contains('e') || text.contains('E') {
        text
    } else {
        format!("{text}.0")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cache_create_1h_multiplier, five_minute_tokens_sql, long_context_threshold,
        one_hour_above_rate_sql, one_hour_rate_sql, one_hour_tokens_sql, sql_f64,
        tiered_preaggregated_sql, tiered_sql,
    };

    #[test]
    fn accessors_publish_the_apply_constants() {
        assert_eq!(long_context_threshold(), crate::LONG_CONTEXT_THRESHOLD);
        assert_eq!(
            cache_create_1h_multiplier(),
            crate::CACHE_CREATE_1H_MULTIPLIER
        );
    }

    #[test]
    fn one_hour_tokens_are_clamped_to_cache_creation() {
        assert_eq!(one_hour_tokens_sql("h", "c"), "MIN(MAX(h, 0), MAX(c, 0))");
        assert_eq!(
            five_minute_tokens_sql("h", "c"),
            "(MAX(c, 0) - MIN(MAX(h, 0), MAX(c, 0)))"
        );
    }

    #[test]
    fn tiered_sql_splits_on_the_apply_threshold() {
        let boundary = crate::LONG_CONTEXT_THRESHOLD.to_string();
        assert_eq!(
            tiered_sql("tokens", "base", "above"),
            format!(
                "(CASE WHEN (above) > 0 AND (tokens) > {boundary} THEN {boundary}.0 * (base) + ((tokens) - {boundary}) * (above) ELSE (base) * (tokens) END)"
            )
        );
    }

    #[test]
    fn preaggregated_tier_prices_base_band_and_already_split_above_tokens() {
        assert_eq!(
            tiered_preaggregated_sql("tokens", "above_tokens", "base", "above"),
            "(CASE WHEN (above) > 0 THEN (base) * ((tokens) - (above_tokens)) + (above) * (above_tokens) ELSE (base) * (tokens) END)"
        );
    }

    #[test]
    fn one_hour_rates_fall_back_to_the_apply_multiplier() {
        let multiplier = sql_f64(crate::CACHE_CREATE_1H_MULTIPLIER);
        assert_eq!(
            one_hour_rate_sql("configured", "input_rate"),
            format!(
                "(CASE WHEN configured > 0 THEN configured ELSE input_rate * {multiplier} END)"
            )
        );
        assert_eq!(
            one_hour_above_rate_sql("configured_above", "input_above"),
            format!(
                "(CASE WHEN configured_above > 0 THEN configured_above ELSE input_above * {multiplier} END)"
            )
        );
    }

    #[test]
    fn cache_savings_sql_clamps_tokens_and_rate_difference_at_zero() {
        assert_eq!(
            super::cache_savings_sql("r.cache_read_tokens", "pe.input", "pe.cache_read"),
            "(MAX(r.cache_read_tokens, 0) * MAX(0.0, (pe.input) - (pe.cache_read)))"
        );
    }
}

//! 模型别名。合并用户价目与快照之后，在查找时把 `alias_of` 解析成目标单价。
//!
//! 别名行只在自身 provider 作用域内命中。目标只在价目表里 `provider` 为空的条目中查找，
//! 用户条目优先于快照。最多 8 跳，visited 防环。目标缺失或成环是未定价，不是 $0。

use std::collections::HashSet;

use crate::{PriceEntry, PriceTable};

/// 沿 `alias_of` 最多跟着走这么多次。第 9 跳不再展开。
pub const MAX_ALIAS_HOPS: usize = 8;

pub fn normalize_user_prices(table: &mut PriceTable) {
    for entry in &mut table.prices {
        let Some(raw) = entry.alias_of.clone() else {
            continue;
        };
        clear_hand_written_rates(entry);
        entry.alias_of = Some(raw.trim().to_string());
    }
}

pub fn concrete_targets(table: &PriceTable) -> Vec<PriceEntry> {
    table
        .prices
        .iter()
        .filter(|entry| entry.provider.is_none() && entry.alias_of.is_none())
        .cloned()
        .collect()
}

pub(crate) enum AliasResolution<'a> {
    Rates(&'a PriceEntry),
    Unpriced,
}

/// 别名行解析到带数字单价的目标。普通行原样返回。
pub(crate) fn resolve_alias<'a>(
    start: &'a PriceEntry,
    prices: &'a PriceTable,
) -> AliasResolution<'a> {
    if start.alias_of.is_none() {
        return AliasResolution::Rates(start);
    }
    let mut visited = HashSet::new();
    visited.insert(normalize_key(&start.model));
    let mut next = start.alias_of.as_deref().unwrap_or("").to_string();
    for _hop in 0..MAX_ALIAS_HOPS {
        let key = normalize_key(&next);
        if key.is_empty() || !visited.insert(key) {
            return AliasResolution::Unpriced;
        }
        let Some(target) = find_provider_none(&next, prices) else {
            return AliasResolution::Unpriced;
        };
        if target.alias_of.is_none() {
            return AliasResolution::Rates(target);
        }
        next = target.alias_of.clone().unwrap_or_default();
    }
    AliasResolution::Unpriced
}

fn clear_hand_written_rates(entry: &mut PriceEntry) {
    entry.input = 0.0;
    entry.output = 0.0;
    entry.cache_read = 0.0;
    entry.cache_creation = 0.0;
    entry.cache_creation_1h = 0.0;
    entry.input_above_200k = 0.0;
    entry.output_above_200k = 0.0;
    entry.cache_read_above_200k = 0.0;
    entry.cache_creation_above_200k = 0.0;
    entry.cache_creation_1h_above_200k = 0.0;
    entry.service_tiers = None;
    entry.max_input_tokens = None;
}

/// 目标只认 provider 为空的行。同一模型有用户行时不再落到快照，即使用户行自己也是别名。
fn find_provider_none<'a>(name: &str, prices: &'a PriceTable) -> Option<&'a PriceEntry> {
    let name = name.trim();
    let mut snapshot = None;
    for entry in &prices.prices {
        if entry.provider.is_some() || !model_matches(&entry.model, name) {
            continue;
        }
        if entry.origin.is_user() {
            return Some(entry);
        }
        if snapshot.is_none() {
            snapshot = Some(entry);
        }
    }
    snapshot
}

fn model_matches(entry_model: &str, record_model: &str) -> bool {
    entry_model == record_model || entry_model.eq_ignore_ascii_case(record_model)
}

fn normalize_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        find_price, merge_preferred, price_usage, CostSource, PriceOrigin, PricedUsage,
        PricingBasis, ServiceTierRate, ServiceTiers,
    };

    fn target(origin: PriceOrigin, input: f64) -> PriceEntry {
        PriceEntry {
            model: "gpt-4o".into(),
            provider: None,
            input,
            output: 10e-6,
            cache_read: 1.25e-6,
            cache_creation: 3.75e-6,
            cache_creation_1h: 5e-6,
            input_above_200k: 6e-6,
            output_above_200k: 15e-6,
            cache_read_above_200k: 2.5e-6,
            cache_creation_above_200k: 7e-6,
            cache_creation_1h_above_200k: 8e-6,
            service_tiers: Some(ServiceTiers {
                fast: Some(ServiceTierRate {
                    input: 5e-6,
                    output: 3e-5,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            max_input_tokens: Some(128_000),
            origin,
            ..Default::default()
        }
    }

    fn alias(model: &str, provider: Option<&str>, alias_of: &str) -> PriceEntry {
        PriceEntry {
            model: model.into(),
            provider: provider.map(str::to_string),
            input: 9.0,
            output: 9.0,
            cache_creation_1h: 9.0,
            input_above_200k: 9.0,
            max_input_tokens: Some(1),
            alias_of: Some(alias_of.into()),
            origin: PriceOrigin::User,
            service_tiers: Some(ServiceTiers {
                priority: Some(ServiceTierRate {
                    input: 9.0,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn usage<'a>(model: &'a str, provider: &'a str, input_tokens: i64) -> PricedUsage<'a> {
        PricedUsage {
            model,
            provider,
            input_tokens,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            cache_creation_1h_tokens: 0,
            native_cost: None,
            service_tier: "",
        }
    }

    fn table(prices: Vec<PriceEntry>) -> PriceTable {
        PriceTable { prices }
    }

    #[test]
    fn alias_inherits_target_rates_only_inside_its_provider() {
        let prices = table(vec![
            target(PriceOrigin::Snapshot, 2.5e-6),
            alias("my-gpt", Some("OpenRouter"), " GPT-4o "),
        ]);

        let priced = price_usage(usage("my-gpt", "openrouter", 1_000_000), &prices, false);
        // 200_000 * 2.5e-6 + 800_000 * 6e-6
        assert_eq!(priced.derived.amount, Some(5.3));
        assert!(!priced.derived.unpriced);
        assert_eq!(priced.derived.cost_source, CostSource::Snapshot);
        assert_eq!(priced.basis, PricingBasis::Exact);

        let found = find_price("my-gpt", "openrouter", &prices).unwrap();
        assert_eq!(found.input, 2.5e-6);
        assert_eq!(found.output, 10e-6);
        assert_eq!(found.cache_read, 1.25e-6);
        assert_eq!(found.cache_creation, 3.75e-6);
        assert_eq!(found.cache_creation_1h, 5e-6);
        assert_eq!(found.input_above_200k, 6e-6);
        assert_eq!(found.output_above_200k, 15e-6);
        assert_eq!(found.cache_read_above_200k, 2.5e-6);
        assert_eq!(found.cache_creation_above_200k, 7e-6);
        assert_eq!(found.cache_creation_1h_above_200k, 8e-6);
        assert_eq!(found.max_input_tokens, Some(128_000));
        assert_eq!(
            found
                .service_tiers
                .as_ref()
                .unwrap()
                .fast
                .as_ref()
                .unwrap()
                .output,
            3e-5
        );

        let other = price_usage(usage("my-gpt", "anthropic", 1_000_000), &prices, false);
        assert_eq!(other.basis, PricingBasis::Unpriced);
        assert!(other.derived.unpriced);
        assert_eq!(other.derived.amount, None);
    }

    #[test]
    fn provider_none_alias_is_fallback_and_user_target_beats_snapshot() {
        let prices = table(vec![
            target(PriceOrigin::Snapshot, 1e-6),
            target(PriceOrigin::User, 4e-6),
            alias("my-gpt", None, "gpt-4o"),
        ]);
        let priced = price_usage(usage("my-gpt", "anywhere", 1_000_000), &prices, false);
        // 用户基价 4e-6，不是快照的 1e-6：200_000 * 4e-6 + 800_000 * 6e-6
        assert_eq!(priced.derived.amount, Some(5.6));
        assert_eq!(priced.derived.cost_source, CostSource::User);
        assert_eq!(priced.basis, PricingBasis::Fallback);
    }

    #[test]
    fn provider_specific_row_is_not_an_alias_target() {
        let prices = table(vec![
            PriceEntry {
                model: "gpt-4o".into(),
                provider: Some("azure".into()),
                input: 2.5e-6,
                output: 10e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            alias("my-gpt", Some("openrouter"), "gpt-4o"),
        ]);
        let priced = price_usage(usage("my-gpt", "openrouter", 1_000_000), &prices, false);
        assert_eq!(priced.derived.amount, None);
        assert!(priced.derived.unpriced);
    }

    #[test]
    fn eight_hops_inherit_and_the_ninth_is_unpriced() {
        let ok = chain(8);
        let priced = price_usage(usage("a0", "openrouter", 4), &ok, false);
        assert_eq!(priced.derived.amount, Some(2.0));
        assert!(!priced.derived.unpriced);

        let too_long = chain(9);
        let missed = price_usage(usage("a0", "openrouter", 4), &too_long, false);
        assert_eq!(missed.derived.amount, None);
        assert!(missed.derived.unpriced);
    }

    #[test]
    fn cycle_and_self_alias_are_unpriced() {
        let cycle = table(vec![
            alias("a", Some("p"), "b"),
            alias("b", None, "a"),
            target(PriceOrigin::Snapshot, 2e-6),
        ]);
        let priced = price_usage(usage("a", "p", 10), &cycle, false);
        assert_eq!(priced.derived.amount, None);
        assert!(priced.derived.unpriced);

        let self_alias = table(vec![alias("a", Some("p"), "a")]);
        let looped = price_usage(usage("a", "p", 10), &self_alias, false);
        assert_eq!(looped.derived.amount, None);
        assert!(looped.derived.unpriced);
    }

    #[test]
    fn broken_user_alias_does_not_fall_through_to_the_snapshot_of_the_same_model() {
        let prices = table(vec![
            alias("gpt-4o", None, "missing"),
            target(PriceOrigin::Snapshot, 2.5e-6),
        ]);
        let priced = price_usage(usage("gpt-4o", "", 1_000_000), &prices, false);
        assert_eq!(priced.derived.amount, None);
        assert!(priced.derived.unpriced);
    }

    #[test]
    fn merge_keeps_alias_and_prices_it_from_the_snapshot_target() {
        let user = alias("my-gpt", Some("openrouter"), "gpt-4o");
        let snapshot = target(PriceOrigin::User, 2.5e-6);
        let merged = merge_preferred(&[user], &[snapshot]);
        let priced = price_usage(usage("my-gpt", "openrouter", 1_000_000), &merged, false);
        assert_eq!(priced.derived.amount, Some(5.3));
        assert_eq!(priced.derived.cost_source, CostSource::Snapshot);
        assert!(merged.prices.iter().any(|entry| entry.model == "gpt-4o"));
        assert!(merged
            .prices
            .iter()
            .any(|entry| entry.alias_of.as_deref() == Some("gpt-4o")));
    }

    #[test]
    fn normalize_clears_numeric_fields_on_alias_rows_only() {
        let mut prices = table(vec![
            alias("my-gpt", Some(" openrouter "), "  gpt-4o  "),
            PriceEntry {
                model: "hand".into(),
                provider: None,
                input: 1.5,
                output: 2.5,
                cache_read: 0.5,
                cache_creation: 0.25,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ]);
        prices.prices[0].cache_read = 3.0;
        prices.prices[0].cache_creation = 4.0;
        prices.prices[0].output_above_200k = 7.0;
        prices.prices[0].cache_read_above_200k = 8.0;
        prices.prices[0].cache_creation_above_200k = 9.0;
        prices.prices[0].cache_creation_1h_above_200k = 10.0;

        normalize_user_prices(&mut prices);

        let alias_row = &prices.prices[0];
        assert_eq!(alias_row.alias_of.as_deref(), Some("gpt-4o"));
        assert_eq!(alias_row.model, "my-gpt");
        assert_eq!(alias_row.provider.as_deref(), Some(" openrouter "));
        assert_eq!(alias_row.input, 0.0);
        assert_eq!(alias_row.output, 0.0);
        assert_eq!(alias_row.cache_read, 0.0);
        assert_eq!(alias_row.cache_creation, 0.0);
        assert_eq!(alias_row.cache_creation_1h, 0.0);
        assert_eq!(alias_row.input_above_200k, 0.0);
        assert_eq!(alias_row.output_above_200k, 0.0);
        assert_eq!(alias_row.cache_read_above_200k, 0.0);
        assert_eq!(alias_row.cache_creation_above_200k, 0.0);
        assert_eq!(alias_row.cache_creation_1h_above_200k, 0.0);
        assert!(alias_row.service_tiers.is_none());
        assert_eq!(alias_row.max_input_tokens, None);

        assert_eq!(prices.prices[1].input, 1.5);
        assert_eq!(prices.prices[1].output, 2.5);
        assert_eq!(prices.prices[1].alias_of, None);
    }

    #[test]
    fn blank_alias_stays_an_alias_and_is_unpriced() {
        let mut prices = table(vec![alias("my-gpt", Some("p"), "   ")]);
        normalize_user_prices(&mut prices);
        assert_eq!(prices.prices[0].alias_of.as_deref(), Some(""));
        assert_eq!(prices.prices[0].input, 0.0);
        let priced = price_usage(usage("my-gpt", "p", 10), &prices, false);
        assert_eq!(priced.derived.amount, None);
        assert!(priced.derived.unpriced);
    }

    fn chain(hops: usize) -> PriceTable {
        let mut prices = Vec::new();
        for index in 0..hops {
            let next = if index + 1 == hops {
                "target".to_string()
            } else {
                format!("a{}", index + 1)
            };
            let mut row = alias(&format!("a{index}"), Some("openrouter"), &next);
            if index > 0 {
                row.provider = None;
            }
            prices.push(row);
        }
        prices.push(PriceEntry {
            model: "target".into(),
            provider: None,
            input: 0.5,
            output: 0.0,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        });
        table(prices)
    }
}

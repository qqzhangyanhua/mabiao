//! 把价目套到 token 数上，得出费用与来源。

use crate::lookup::{resolve_price_hit, PriceCache, PriceHit};
use crate::{CostSource, DerivedCost, PriceEntry, PriceOrigin, PriceTable};

pub struct PricedUsage<'a> {
    pub model: &'a str,
    pub provider: &'a str,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    /// 1h 缓存创建；计入 `cache_creation_tokens`（KPI 仍是 5m+1h），计价时单独乘 1h 单价。
    pub cache_creation_1h_tokens: i64,
    pub native_cost: Option<f64>,
    /// 规范档位：`""` / `priority` / `fast` / `ultrafast` / `flex`。
    pub service_tier: &'a str,
}

/// LiteLLM `*_above_200k_tokens` 的默认边际阈值。
pub const LONG_CONTEXT_THRESHOLD: i64 = 200_000;
/// ccusage：未配置 1h 单价时用 `2 × input`。
pub const CACHE_CREATE_1H_MULTIPLIER: f64 = 2.0;

#[derive(Clone, Copy)]
struct CostParts {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_creation: f64,
}

impl CostParts {
    fn total(&self) -> f64 {
        self.input + self.output + self.cache_read + self.cache_creation
    }
}

fn tiered(tokens: i64, base: f64, above: f64) -> f64 {
    if above > 0.0 && tokens > LONG_CONTEXT_THRESHOLD {
        (LONG_CONTEXT_THRESHOLD as f64) * base + (tokens - LONG_CONTEXT_THRESHOLD) as f64 * above
    } else {
        tokens as f64 * base
    }
}

fn priced_parts(usage: &PricedUsage<'_>, entry: &PriceEntry) -> CostParts {
    priced_from_rates(usage, &crate::tier::rates_from_entry(entry))
}

fn priced_from_rates(usage: &PricedUsage<'_>, rates: &crate::tier::ResolvedRates) -> CostParts {
    let one_h = usage
        .cache_creation_1h_tokens
        .max(0)
        .min(usage.cache_creation_tokens.max(0));
    let five_m = usage.cache_creation_tokens.max(0) - one_h;
    CostParts {
        input: tiered(usage.input_tokens, rates.input, rates.input_above_200k),
        output: tiered(usage.output_tokens, rates.output, rates.output_above_200k),
        cache_read: tiered(
            usage.cache_read_tokens,
            rates.cache_read,
            rates.cache_read_above_200k,
        ),
        cache_creation: tiered(
            five_m,
            rates.cache_creation,
            rates.cache_creation_above_200k,
        ) + tiered(
            one_h,
            rates.cache_creation_1h,
            rates.cache_creation_1h_above_200k,
        ),
    }
}

/// 单条记录的缓存省钱金额：`max(0, cache_read_tokens) × max(0, input - cache_read)`。
pub fn cache_savings_usd(cache_read_tokens: i64, entry: &PriceEntry) -> f64 {
    let tokens = cache_read_tokens.max(0) as f64;
    let diff = (entry.input - entry.cache_read).max(0.0);
    tokens * diff
}

pub struct CostAttribution {
    pub derived: DerivedCost,
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub cache_read: Option<f64>,
    pub cache_creation: Option<f64>,
}

/// 已按日/维度预聚合的 token 与超 200k 边际分摊数，用于对 `usage_rollup` 行在 Rust 侧直接计价。
pub struct PreaggregatedUsage<'a> {
    pub input_tokens: i64,
    pub input_tokens_above_200k: i64,
    pub output_tokens: i64,
    pub output_tokens_above_200k: i64,
    pub cache_read_tokens: i64,
    pub cache_read_tokens_above_200k: i64,
    pub cache_creation_tokens: i64,
    pub cache_creation_tokens_above_200k: i64,
    pub cache_creation_1h_tokens: i64,
    pub cache_creation_1h_tokens_above_200k: i64,
    pub native_cost: Option<f64>,
    pub service_tier: &'a str,
}

#[inline]
fn tiered_preagg(tokens: i64, above_tokens: i64, base: f64, above: f64) -> f64 {
    if above > 0.0 && above_tokens > 0 {
        ((tokens - above_tokens) as f64) * base + (above_tokens as f64) * above
    } else {
        (tokens as f64) * base
    }
}

fn priced_preagg_from_rates(
    usage: &PreaggregatedUsage<'_>,
    rates: &crate::tier::ResolvedRates,
) -> CostParts {
    let one_h = usage.cache_creation_1h_tokens.max(0);
    let five_m = (usage.cache_creation_tokens.max(0) - one_h).max(0);
    CostParts {
        input: tiered_preagg(
            usage.input_tokens,
            usage.input_tokens_above_200k,
            rates.input,
            rates.input_above_200k,
        ),
        output: tiered_preagg(
            usage.output_tokens,
            usage.output_tokens_above_200k,
            rates.output,
            rates.output_above_200k,
        ),
        cache_read: tiered_preagg(
            usage.cache_read_tokens,
            usage.cache_read_tokens_above_200k,
            rates.cache_read,
            rates.cache_read_above_200k,
        ),
        cache_creation: tiered_preagg(
            five_m,
            usage.cache_creation_tokens_above_200k,
            rates.cache_creation,
            rates.cache_creation_above_200k,
        ) + tiered_preagg(
            one_h,
            usage.cache_creation_1h_tokens_above_200k,
            rates.cache_creation_1h,
            rates.cache_creation_1h_above_200k,
        ),
    }
}

/// 把查好的价目条目套到 `usage_rollup` 预聚合行上，语义与 `ROLLUP_COST_EXPR` / `apply_entry_attribution` 一致。
pub fn apply_entry_preaggregated(
    usage: &PreaggregatedUsage<'_>,
    entry: Option<&PriceEntry>,
) -> CostAttribution {
    let cache_savings = entry.map(|e| cache_savings_usd(usage.cache_read_tokens, e));
    if let Some(amount) = usage.native_cost {
        return CostAttribution {
            derived: DerivedCost {
                amount: Some(amount),
                unpriced: false,
                source_native: true,
                cost_source: CostSource::Native,
                cache_savings_usd: cache_savings,
                speed_premium_usd: 0.0,
                speed_tier_unmet: false,
            },
            input: None,
            output: None,
            cache_read: None,
            cache_creation: None,
        };
    }
    let Some(entry) = entry else {
        return CostAttribution {
            derived: DerivedCost {
                amount: None,
                unpriced: true,
                source_native: false,
                cost_source: CostSource::None,
                cache_savings_usd: None,
                speed_premium_usd: 0.0,
                speed_tier_unmet: false,
            },
            input: None,
            output: None,
            cache_read: None,
            cache_creation: None,
        };
    };
    let standard = priced_preagg_from_rates(usage, &crate::tier::rates_from_entry(entry));
    let (charged, buckets, premium, unmet) =
        match crate::tier::pick(usage.service_tier, entry.service_tiers.as_ref()) {
            crate::tier::TierPick::Standard => (standard, standard, 0.0, false),
            crate::tier::TierPick::Unmet => (standard, standard, 0.0, true),
            crate::tier::TierPick::Hit(rate) => {
                let tier_parts =
                    priced_preagg_from_rates(usage, &crate::tier::overlay_rates(entry, rate));
                let premium = if tier_parts.total() > standard.total() {
                    tier_parts.total() - standard.total()
                } else {
                    0.0
                };
                (tier_parts, standard, premium, false)
            }
        };
    CostAttribution {
        derived: DerivedCost {
            amount: Some(charged.total()),
            unpriced: false,
            source_native: false,
            cost_source: match entry.origin {
                PriceOrigin::Snapshot => CostSource::Snapshot,
                PriceOrigin::User => CostSource::User,
            },
            cache_savings_usd: cache_savings,
            speed_premium_usd: premium,
            speed_tier_unmet: unmet,
        },
        input: Some(buckets.input),
        output: Some(buckets.output),
        cache_read: Some(buckets.cache_read),
        cache_creation: Some(buckets.cache_creation),
    }
}

/// 把查好的价目条目套到 token 数上。与查价分开，好让批量路径只缓存前者。
///
/// 来源自带费用是整笔，四档口径为 `None`；未命中价目同样不拆。推理含在输出里，不单独乘单价。
pub fn apply_entry(usage: &PricedUsage<'_>, entry: Option<&PriceEntry>) -> DerivedCost {
    apply_entry_attribution(usage, entry).derived
}

pub fn apply_entry_attribution(
    usage: &PricedUsage<'_>,
    entry: Option<&PriceEntry>,
) -> CostAttribution {
    let cache_savings = entry.map(|e| cache_savings_usd(usage.cache_read_tokens, e));
    if let Some(amount) = usage.native_cost {
        return CostAttribution {
            derived: DerivedCost {
                amount: Some(amount),
                unpriced: false,
                source_native: true,
                cost_source: CostSource::Native,
                cache_savings_usd: cache_savings,
                speed_premium_usd: 0.0,
                speed_tier_unmet: false,
            },
            input: None,
            output: None,
            cache_read: None,
            cache_creation: None,
        };
    }
    let Some(entry) = entry else {
        return CostAttribution {
            derived: DerivedCost {
                amount: None,
                unpriced: true,
                source_native: false,
                cost_source: CostSource::None,
                cache_savings_usd: None,
                speed_premium_usd: 0.0,
                speed_tier_unmet: false,
            },
            input: None,
            output: None,
            cache_read: None,
            cache_creation: None,
        };
    };
    let standard = priced_parts(usage, entry);
    let (charged, buckets, premium, unmet) =
        match crate::tier::pick(usage.service_tier, entry.service_tiers.as_ref()) {
            crate::tier::TierPick::Standard => (standard, standard, 0.0, false),
            crate::tier::TierPick::Unmet => (standard, standard, 0.0, true),
            crate::tier::TierPick::Hit(rate) => {
                let tier_parts = priced_from_rates(usage, &crate::tier::overlay_rates(entry, rate));
                let premium = if tier_parts.total() > standard.total() {
                    tier_parts.total() - standard.total()
                } else {
                    0.0
                };
                (tier_parts, standard, premium, false)
            }
        };
    CostAttribution {
        derived: DerivedCost {
            amount: Some(charged.total()),
            unpriced: false,
            source_native: false,
            cost_source: match entry.origin {
                PriceOrigin::Snapshot => CostSource::Snapshot,
                PriceOrigin::User => CostSource::User,
            },
            cache_savings_usd: cache_savings,
            speed_premium_usd: premium,
            speed_tier_unmet: unmet,
        },
        input: Some(buckets.input),
        output: Some(buckets.output),
        cache_read: Some(buckets.cache_read),
        cache_creation: Some(buckets.cache_creation),
    }
}

/// 费用的定价来源，给推送费用快照用。
///
/// 与 [`CostSource`] 不同：那个说「钱来自谁」（自带 / 用户 / 快照），
/// 这个说「价目是怎么命中的」（精确 / 兜底）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PricingBasis {
    /// 来源自带 `native_cost`。
    Native,
    /// 价目条目带 provider，且 model+provider 都对上。
    Exact,
    /// provider 为空的条目：按 model 兜底，含 LiteLLM 快照与签名模糊匹配。
    Fallback,
    Unpriced,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PricedCost {
    pub derived: DerivedCost,
    pub basis: PricingBasis,
}

/// 单条计价：费用加定价来源。`allow_signature_match` 只给 Cursor 账号事件开。
pub fn price_usage(
    usage: PricedUsage<'_>,
    prices: &PriceTable,
    allow_signature_match: bool,
) -> PricedCost {
    let hit = resolve_price_hit(usage.model, usage.provider, prices, allow_signature_match);
    priced_with_hit(&usage, hit)
}

/// 批量版 [`price_usage`]：同一 (model, provider) 只查一次价目，结果与单条路径逐条一致。
pub fn price_usage_cached<'p, 'r>(
    cache: &mut PriceCache<'p, 'r>,
    usage: PricedUsage<'r>,
    allow_signature_match: bool,
) -> PricedCost {
    let hit = cache.resolve_hit(usage.model, usage.provider, allow_signature_match);
    priced_with_hit(&usage, hit)
}

fn priced_with_hit(usage: &PricedUsage<'_>, hit: Option<PriceHit<'_>>) -> PricedCost {
    let basis = if usage.native_cost.is_some() {
        PricingBasis::Native
    } else {
        match hit {
            None => PricingBasis::Unpriced,
            Some(hit) if hit.exact => PricingBasis::Exact,
            Some(_) => PricingBasis::Fallback,
        }
    };
    PricedCost {
        derived: apply_entry(usage, hit.map(|hit| hit.rates)),
        basis,
    }
}

/// 按模型计价：native_cost 优先，其次用户价目，再次 LiteLLM 快照（provider 为空的兜底）。
/// 单条路径；批量计价带 `PriceCache`。
pub fn derive_priced(
    usage: PricedUsage<'_>,
    prices: &PriceTable,
    allow_signature_match: bool,
) -> DerivedCost {
    price_usage(usage, prices, allow_signature_match).derived
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ServiceTierRate, ServiceTiers};

    fn entry(model: &str, provider: Option<&str>, input: f64, origin: PriceOrigin) -> PriceEntry {
        PriceEntry {
            model: model.into(),
            provider: provider.map(str::to_string),
            input,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin,
            ..Default::default()
        }
    }

    fn usage<'a>(model: &'a str, provider: &'a str, native: Option<f64>) -> PricedUsage<'a> {
        PricedUsage {
            model,
            provider,
            input_tokens: 10,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            cache_creation_1h_tokens: 0,
            native_cost: native,
            service_tier: "",
        }
    }

    #[test]
    fn one_hour_cache_creation_uses_double_input_when_unpriced() {
        let entry = PriceEntry {
            model: "claude".into(),
            provider: None,
            input: 3e-6,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 3.75e-6,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        };
        let cost = apply_entry(
            &PricedUsage {
                model: "claude",
                provider: "",
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 100,
                cache_creation_1h_tokens: 40,
                native_cost: None,
                service_tier: "",
            },
            Some(&entry),
        );
        // 60 * 3.75e-6 + 40 * (2 * 3e-6)
        assert!((cost.amount.unwrap() - 0.000465).abs() < 1e-12);
    }

    #[test]
    fn above_200k_is_marginal_per_bucket() {
        let entry = PriceEntry {
            model: "claude".into(),
            provider: None,
            input: 3e-6,
            output: 15e-6,
            cache_read: 0.3e-6,
            cache_creation: 3.75e-6,
            input_above_200k: 6e-6,
            output_above_200k: 22.5e-6,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        };
        let cost = apply_entry(
            &PricedUsage {
                model: "claude",
                provider: "",
                input_tokens: 250_000,
                output_tokens: 10,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                cache_creation_1h_tokens: 0,
                native_cost: None,
                service_tier: "",
            },
            Some(&entry),
        );
        let expected = 200_000.0 * 3e-6 + 50_000.0 * 6e-6 + 10.0 * 15e-6;
        assert!((cost.amount.unwrap() - expected).abs() < 1e-12);
    }

    fn table(prices: Vec<PriceEntry>) -> PriceTable {
        PriceTable { prices }
    }

    fn tiered_entry(tiers: ServiceTiers) -> PriceEntry {
        PriceEntry {
            model: "m".into(),
            provider: Some("p".into()),
            input: 1.0,
            output: 2.0,
            origin: PriceOrigin::User,
            service_tiers: Some(tiers),
            ..Default::default()
        }
    }

    fn tier_usage<'a>(service_tier: &'a str, native: Option<f64>) -> PricedUsage<'a> {
        PricedUsage {
            model: "m",
            provider: "p",
            input_tokens: 2,
            output_tokens: 1,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            cache_creation_1h_tokens: 0,
            native_cost: native,
            service_tier,
        }
    }

    fn one_hour_cost(fast: ServiceTierRate) -> DerivedCost {
        apply_entry(
            &PricedUsage {
                model: "m",
                provider: "p",
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 10,
                cache_creation_1h_tokens: 10,
                native_cost: None,
                service_tier: "fast",
            },
            Some(&tiered_entry(ServiceTiers {
                fast: Some(fast),
                ..Default::default()
            })),
        )
    }

    fn rate(input: f64, output: f64) -> ServiceTierRate {
        ServiceTierRate {
            input,
            output,
            ..Default::default()
        }
    }

    #[test]
    fn service_tier_premium_is_only_the_positive_gap_above_standard() {
        // 标准：2*1 + 1*2 = 4。fast：2*3 + 1*5 = 11。溢价 7。
        let fast = apply_entry_attribution(
            &tier_usage("fast", None),
            Some(&tiered_entry(ServiceTiers {
                fast: Some(rate(3.0, 5.0)),
                ..Default::default()
            })),
        );
        assert_eq!(fast.derived.amount, Some(11.0));
        assert_eq!(fast.derived.speed_premium_usd, 7.0);
        assert!(!fast.derived.speed_tier_unmet);
        assert_eq!(fast.input, Some(2.0));
        assert_eq!(fast.output, Some(2.0));
        assert_eq!(fast.cache_read, Some(0.0));
        assert_eq!(fast.cache_creation, Some(0.0));

        // flex 低于标准：实收 2，溢价不是负数。四档仍是标准价 2+2。
        let flex = apply_entry_attribution(
            &tier_usage("flex", None),
            Some(&tiered_entry(ServiceTiers {
                flex: Some(rate(0.5, 1.0)),
                ..Default::default()
            })),
        );
        assert_eq!(flex.derived.amount, Some(2.0));
        assert_eq!(flex.derived.speed_premium_usd, 0.0);
        assert!(!flex.derived.speed_tier_unmet);
        assert_eq!(flex.input, Some(2.0));
        assert_eq!(flex.output, Some(2.0));

        // 档位单价为 0 的口径继承标准价。fast 输出继承 2：2*3 + 1*2 = 8，溢价 4。
        let inherited = apply_entry(
            &tier_usage("fast", None),
            Some(&tiered_entry(ServiceTiers {
                fast: Some(rate(3.0, 0.0)),
                ..Default::default()
            })),
        );
        assert_eq!(inherited.amount, Some(8.0));
        assert_eq!(inherited.speed_premium_usd, 4.0);
        assert!(!inherited.speed_tier_unmet);

        // fast 没有自己的单价时用 priority。2*4 + 1*4 = 12，溢价 8。
        let fallback = apply_entry(
            &tier_usage("fast", None),
            Some(&tiered_entry(ServiceTiers {
                priority: Some(rate(4.0, 4.0)),
                fast: Some(ServiceTierRate::default()),
                ..Default::default()
            })),
        );
        assert_eq!(fallback.amount, Some(12.0));
        assert_eq!(fallback.speed_premium_usd, 8.0);
        assert!(!fallback.speed_tier_unmet);

        // 仍然没有档位单价：按标准价估算，并标未命中。不乘固定倍数。
        let unmet = apply_entry(
            &tier_usage("ultrafast", None),
            Some(&tiered_entry(ServiceTiers::default())),
        );
        assert_eq!(unmet.amount, Some(4.0));
        assert_eq!(unmet.speed_premium_usd, 0.0);
        assert!(unmet.speed_tier_unmet);

        // 空档位即使价目里有 fast 也走标准价。
        let standard = apply_entry(
            &tier_usage("", None),
            Some(&tiered_entry(ServiceTiers {
                fast: Some(rate(3.0, 5.0)),
                ..Default::default()
            })),
        );
        assert_eq!(standard.amount, Some(4.0));
        assert_eq!(standard.speed_premium_usd, 0.0);
        assert!(!standard.speed_tier_unmet);

        // 未知档位不当成未命中，按标准价。
        let unknown = apply_entry(
            &tier_usage("turbo", None),
            Some(&tiered_entry(ServiceTiers {
                fast: Some(rate(3.0, 5.0)),
                ..Default::default()
            })),
        );
        assert_eq!(unknown.amount, Some(4.0));
        assert_eq!(unknown.speed_premium_usd, 0.0);
        assert!(!unknown.speed_tier_unmet);

        // 10 个 1h token。标准 1h 单价是 2×input = 2。fast 没标 1h 时继承 20，而不是 2×fast input = 60。
        let inherited_hour = one_hour_cost(ServiceTierRate {
            input: 3.0,
            ..Default::default()
        });
        assert_eq!(inherited_hour.amount, Some(20.0));
        assert_eq!(inherited_hour.speed_premium_usd, 0.0);
        assert!(!inherited_hour.speed_tier_unmet);

        // fast 自己的 1h 单价 4：实收 40，相对标准 20 的溢价 20。
        let priced_hour = one_hour_cost(ServiceTierRate {
            cache_creation_1h: 4.0,
            ..Default::default()
        });
        assert_eq!(priced_hour.amount, Some(40.0));
        assert_eq!(priced_hour.speed_premium_usd, 20.0);
        assert!(!priced_hour.speed_tier_unmet);

        // native_cost 整笔胜出，不二次乘价，也不扣溢价。
        let native = apply_entry_attribution(
            &tier_usage("fast", Some(9.0)),
            Some(&tiered_entry(ServiceTiers {
                fast: Some(rate(3.0, 5.0)),
                ..Default::default()
            })),
        );
        assert_eq!(native.derived.amount, Some(9.0));
        assert_eq!(native.derived.speed_premium_usd, 0.0);
        assert!(!native.derived.speed_tier_unmet);
        assert_eq!(native.input, None);
        assert_eq!(native.output, None);

        // 别名沿用目标的 fast 单价，不用别名行自己的 priority=9。
        let prices = table(vec![
            PriceEntry {
                model: "gpt-4o".into(),
                provider: None,
                input: 1.0,
                output: 2.0,
                origin: PriceOrigin::Snapshot,
                service_tiers: Some(ServiceTiers {
                    fast: Some(rate(3.0, 5.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PriceEntry {
                model: "my-gpt".into(),
                provider: Some("p".into()),
                input: 9.0,
                output: 9.0,
                alias_of: Some("gpt-4o".into()),
                origin: PriceOrigin::User,
                service_tiers: Some(ServiceTiers {
                    priority: Some(rate(9.0, 9.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ]);
        let alias = price_usage(
            PricedUsage {
                model: "my-gpt",
                provider: "p",
                input_tokens: 2,
                output_tokens: 1,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                cache_creation_1h_tokens: 0,
                native_cost: None,
                service_tier: "fast",
            },
            &prices,
            false,
        );
        assert_eq!(alias.derived.amount, Some(11.0));
        assert_eq!(alias.derived.speed_premium_usd, 7.0);
        assert!(!alias.derived.speed_tier_unmet);
        assert_eq!(alias.derived.cost_source, CostSource::Snapshot);
    }

    #[test]
    fn native_cost_wins_over_any_price_entry() {
        let prices = table(vec![entry("m", Some("p"), 1.0, PriceOrigin::User)]);
        let priced = price_usage(usage("m", "p", Some(0.5)), &prices, false);
        assert_eq!(priced.basis, PricingBasis::Native);
        assert_eq!(priced.derived.amount, Some(0.5));
        assert_eq!(priced.derived.cost_source, CostSource::Native);
    }

    #[test]
    fn provider_entry_is_exact_and_beats_model_only_entry() {
        let prices = table(vec![
            entry("m", None, 9.0, PriceOrigin::Snapshot),
            entry("m", Some("p"), 1.0, PriceOrigin::User),
        ]);
        let priced = price_usage(usage("m", "p", None), &prices, false);
        assert_eq!(priced.basis, PricingBasis::Exact);
        assert_eq!(priced.derived.amount, Some(10.0));
        assert_eq!(priced.derived.cost_source, CostSource::User);
    }

    #[test]
    fn model_only_entry_is_fallback_for_user_and_snapshot_alike() {
        for origin in [PriceOrigin::User, PriceOrigin::Snapshot] {
            let prices = table(vec![entry("m", None, 2.0, origin)]);
            let priced = price_usage(usage("m", "other", None), &prices, false);
            assert_eq!(priced.basis, PricingBasis::Fallback);
            assert_eq!(priced.derived.amount, Some(20.0));
        }
    }

    #[test]
    fn provider_entry_for_a_different_provider_does_not_match() {
        let prices = table(vec![entry("m", Some("p"), 1.0, PriceOrigin::User)]);
        let priced = price_usage(usage("m", "q", None), &prices, false);
        assert_eq!(priced.basis, PricingBasis::Unpriced);
        assert!(priced.derived.unpriced);
        assert_eq!(priced.derived.amount, None);
    }

    #[test]
    fn model_match_ignores_ascii_case() {
        let prices = table(vec![entry("gpt-4o", None, 1.0, PriceOrigin::User)]);
        let priced = price_usage(usage("GPT-4o", "", None), &prices, false);
        assert_eq!(priced.basis, PricingBasis::Fallback);
    }

    #[test]
    fn local_pricing_strips_date_suffix_and_vendor_prefix_without_signature() {
        let prices = table(vec![entry(
            "claude-sonnet-4-6",
            None,
            1.0,
            PriceOrigin::Snapshot,
        )]);
        // 修前这两条都 unpriced（精确匹配失败，且本机不允许签名）。
        let dated = price_usage(
            usage("claude-sonnet-4-6-20250929", "", None),
            &prices,
            false,
        );
        assert_eq!(dated.basis, PricingBasis::Fallback);
        assert_eq!(dated.derived.amount, Some(10.0));
        let prefixed = price_usage(
            usage("anthropic/claude-sonnet-4-6", "", None),
            &prices,
            false,
        );
        assert_eq!(prefixed.basis, PricingBasis::Fallback);
        assert_eq!(prefixed.derived.amount, Some(10.0));
        let both = price_usage(
            usage("openrouter/anthropic/claude-sonnet-4-6-20250929", "", None),
            &prices,
            false,
        );
        assert_eq!(both.basis, PricingBasis::Fallback);
        assert_eq!(both.derived.amount, Some(10.0));
    }

    #[test]
    fn local_pricing_does_not_cross_match_different_price_tiers() {
        let prices = table(vec![
            entry("claude-sonnet-4-5", None, 3.0, PriceOrigin::Snapshot),
            entry("claude-sonnet-4-6", None, 1.0, PriceOrigin::Snapshot),
        ]);
        let priced = price_usage(
            usage("claude-sonnet-4-6-20250929", "", None),
            &prices,
            false,
        );
        assert_eq!(priced.derived.amount, Some(10.0));
        let other = price_usage(usage("claude-sonnet-4-5", "", None), &prices, false);
        assert_eq!(other.derived.amount, Some(30.0));
        let reordered = price_usage(usage("claude-4.6-sonnet", "", None), &prices, false);
        assert_eq!(reordered.basis, PricingBasis::Unpriced);
    }

    #[test]
    fn warp_hyphen_version_matches_litellm_dot_key() {
        // Warp fixture 模型名是 claude-4-5-sonnet；LiteLLM 快照键是 claude-4.5-sonnet。
        let prices = table(vec![entry(
            "claude-4.5-sonnet",
            None,
            3e-6,
            PriceOrigin::Snapshot,
        )]);
        let priced = price_usage(usage("claude-4-5-sonnet", "warp", None), &prices, false);
        assert_eq!(priced.basis, PricingBasis::Fallback);
        assert_eq!(priced.derived.cost_source, CostSource::Snapshot);
        assert!((priced.derived.amount.unwrap() - 3e-5).abs() < 1e-12);
        let already_dotted = price_usage(usage("claude-4.5-sonnet", "", None), &prices, false);
        assert_eq!(already_dotted.basis, PricingBasis::Fallback);
        let turbo = price_usage(usage("gpt-4-turbo", "", None), &prices, false);
        assert_eq!(turbo.basis, PricingBasis::Unpriced);
    }

    #[test]
    fn dated_table_key_still_wins_over_stripped_generic() {
        let prices = table(vec![
            entry("claude-3-5-sonnet", None, 1.0, PriceOrigin::Snapshot),
            entry(
                "claude-3-5-sonnet-20241022",
                None,
                9.0,
                PriceOrigin::Snapshot,
            ),
        ]);
        let priced = price_usage(
            usage("anthropic/claude-3-5-sonnet-20241022", "", None),
            &prices,
            false,
        );
        assert_eq!(priced.derived.amount, Some(90.0));
    }

    #[test]
    fn signature_match_is_fallback_and_only_when_allowed() {
        let prices = table(vec![entry(
            "claude-sonnet-4-6",
            None,
            1.0,
            PriceOrigin::Snapshot,
        )]);
        let strict = price_usage(usage("claude-4.6-sonnet", "", None), &prices, false);
        assert_eq!(strict.basis, PricingBasis::Unpriced);
        let loose = price_usage(usage("claude-4.6-sonnet", "", None), &prices, true);
        assert_eq!(loose.basis, PricingBasis::Fallback);
        assert_eq!(loose.derived.cost_source, CostSource::Snapshot);
    }

    #[test]
    fn signature_match_does_not_strip_fast_onto_the_standard_model() {
        let both = table(vec![
            entry("claude-sonnet-4-6", None, 1.0, PriceOrigin::Snapshot),
            entry("claude-sonnet-4-6-fast", None, 4.0, PriceOrigin::Snapshot),
        ]);
        let priced = price_usage(usage("claude-4.6-sonnet-fast", "", None), &both, true);
        assert_eq!(priced.basis, PricingBasis::Fallback);
        assert_eq!(priced.derived.amount, Some(40.0));

        let standard_only = table(vec![entry(
            "claude-sonnet-4-6",
            None,
            1.0,
            PriceOrigin::Snapshot,
        )]);
        let missed = price_usage(
            usage("claude-4.6-sonnet-fast", "", None),
            &standard_only,
            true,
        );
        assert_eq!(missed.basis, PricingBasis::Unpriced);
        assert_eq!(missed.derived.amount, None);
    }

    #[test]
    fn cached_pricing_agrees_with_single_pricing_for_every_basis() {
        let prices = table(vec![
            entry("exact", Some("p"), 1.0, PriceOrigin::User),
            entry("fallback", None, 2.0, PriceOrigin::Snapshot),
        ]);
        let mut cache = PriceCache::new(&prices);
        for (model, provider, native) in [
            ("exact", "p", None),
            ("fallback", "x", None),
            ("missing", "p", None),
            ("exact", "p", Some(0.25)),
            // 同一 (model, provider) 第二次走缓存
            ("fallback", "x", None),
        ] {
            let cached = price_usage_cached(&mut cache, usage(model, provider, native), false);
            let single = price_usage(usage(model, provider, native), &prices, false);
            assert_eq!(cached, single, "{model}/{provider}/{native:?}");
        }
    }

    #[test]
    fn derive_priced_agrees_with_price_usage() {
        let prices = table(vec![entry("m", None, 3.0, PriceOrigin::User)]);
        assert_eq!(
            derive_priced(usage("m", "", None), &prices, false),
            price_usage(usage("m", "", None), &prices, false).derived
        );
    }

    #[test]
    fn cache_savings_covers_rate_orderings_native_and_unpriced_records() {
        let prices = table(vec![
            PriceEntry {
                model: "higher-input".into(),
                provider: None,
                input: 3e-6,
                output: 15e-6,
                cache_read: 0.3e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "equal-rate".into(),
                provider: None,
                input: 2e-6,
                output: 8e-6,
                cache_read: 2e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "lower-input".into(),
                provider: None,
                input: 1e-6,
                output: 4e-6,
                cache_read: 1.5e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ]);

        let with_cache =
            |model: &'static str, cache_read_tokens: i64, native_cost: Option<f64>| PricedUsage {
                model,
                provider: "",
                input_tokens: 100,
                output_tokens: 50,
                cache_read_tokens,
                cache_creation_tokens: 0,
                cache_creation_1h_tokens: 0,
                native_cost,
                service_tier: "",
            };

        // 标准输入单价 > 缓存读取单价：100_000 * (3e-6 - 0.3e-6) = 0.27
        let higher = price_usage(with_cache("higher-input", 100_000, None), &prices, false);
        assert!((higher.derived.cache_savings_usd.unwrap() - 0.27).abs() < 1e-12);

        // 标准输入单价 == 缓存读取单价：0.0
        let equal = price_usage(with_cache("equal-rate", 100_000, None), &prices, false);
        assert_eq!(equal.derived.cache_savings_usd, Some(0.0));

        // 标准输入单价 < 缓存读取单价：max(0, diff) 截断为 0.0，不出现负省钱
        let lower = price_usage(with_cache("lower-input", 100_000, None), &prices, false);
        assert_eq!(lower.derived.cache_savings_usd, Some(0.0));

        // 负异常 token 防御：截断为 0.0
        let negative_tokens = price_usage(with_cache("higher-input", -500, None), &prices, false);
        assert_eq!(negative_tokens.derived.cache_savings_usd, Some(0.0));

        // 自带 native_cost 且价目存在：总费用仍走 native_cost，缓存省钱按匹配单价估算
        let native_with_price = price_usage(
            with_cache("higher-input", 50_000, Some(0.99)),
            &prices,
            false,
        );
        assert_eq!(native_with_price.derived.amount, Some(0.99));
        assert!((native_with_price.derived.cache_savings_usd.unwrap() - 0.135).abs() < 1e-12);

        // 自带 native_cost 但无匹配单价：无法计算单价差，返回 None
        let native_unknown = price_usage(
            with_cache("unknown-model", 50_000, Some(0.99)),
            &prices,
            false,
        );
        assert_eq!(native_unknown.derived.amount, Some(0.99));
        assert_eq!(native_unknown.derived.cache_savings_usd, None);

        // 未定价记录：忽略，返回 None
        let unpriced = price_usage(with_cache("unknown-model", 50_000, None), &prices, false);
        assert!(unpriced.derived.unpriced);
        assert_eq!(unpriced.derived.cache_savings_usd, None);

        // PriceCache 批量路径与单条路径完全一致
        let mut cache = PriceCache::new(&prices);
        for (model, tokens, native) in [
            ("higher-input", 100_000, None),
            ("higher-input", 50_000, Some(0.99)),
            ("unknown-model", 50_000, None),
        ] {
            assert_eq!(
                price_usage_cached(&mut cache, with_cache(model, tokens, native), false),
                price_usage(with_cache(model, tokens, native), &prices, false)
            );
        }
    }

    #[test]
    fn price_index_matches_find_price_across_normalization_precedence_and_duplicates() {
        use crate::lookup::{find_price, PriceIndex};

        let prices = table(vec![
            // Duplicate entries: first must win, matching find_price.
            entry("gpt-4o", None, 2.0, PriceOrigin::User),
            entry("GPT-4o", None, 99.0, PriceOrigin::Snapshot),
            entry("gpt-4o", Some("openai"), 1.0, PriceOrigin::User),
            entry("GPT-4o", Some("OpenAI"), 88.0, PriceOrigin::User),
            // Exact model-only beats normalized provider-specific.
            entry("anthropic/claude-sonnet-4-6", None, 4.0, PriceOrigin::User),
            entry(
                "claude-sonnet-4-6",
                Some("openrouter"),
                5.0,
                PriceOrigin::User,
            ),
            entry("claude-sonnet-4-6", None, 3.0, PriceOrigin::Snapshot),
            // Version hyphen normalization + provider override.
            entry("claude-4.5-sonnet", Some("warp"), 6.0, PriceOrigin::User),
            entry("claude-4.5-sonnet", None, 3.0, PriceOrigin::Snapshot),
            // Dated key beats stripped generic.
            entry("claude-3-5-sonnet", None, 1.0, PriceOrigin::Snapshot),
            entry(
                "claude-3-5-sonnet-20241022",
                None,
                9.0,
                PriceOrigin::Snapshot,
            ),
            // Provider-only entry with no fallback.
            entry("only-prov", Some("acme"), 7.0, PriceOrigin::User),
        ]);
        let index = PriceIndex::new(&prices);

        let models = [
            "gpt-4o",
            "GPT-4o",
            "anthropic/claude-sonnet-4-6",
            "openrouter/anthropic/claude-sonnet-4-6-20250929",
            "claude-sonnet-4-6-20250929",
            "claude-4-5-sonnet",
            "anthropic/claude-3-5-sonnet-20241022",
            "only-prov",
            "anthropic/only-prov-20250101",
            "unknown-model",
        ];
        let providers = [
            "",
            "openai",
            "OpenAI",
            "openrouter",
            "warp",
            "acme",
            "other",
        ];

        for model in models {
            let (fallback, exact) = index.resolve_model_rows(model);
            let exact_map: std::collections::HashMap<String, &PriceEntry> =
                exact.into_iter().collect();
            for provider in providers {
                let got = exact_map
                    .get(&provider.to_ascii_lowercase())
                    .copied()
                    .or(fallback);
                let expected = find_price(model, provider, &prices);
                assert_eq!(got, expected, "model={model} provider={provider}");
            }
        }
    }
}

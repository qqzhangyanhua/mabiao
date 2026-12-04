//! 加速档位相对标准价的取价。0 表示该口径没有单独标价，沿用标准价。

use crate::{PriceEntry, ServiceTierRate, ServiceTiers, CACHE_CREATE_1H_MULTIPLIER};

/// 规范档位。空串是标准档，不在这张表里。`fast` 折到 `priority` 只发生在 `pick`。
pub const SERVICE_TIERS: [&str; 4] = ["priority", "fast", "ultrafast", "flex"];

/// 只保留规范档位。未知值、标准档和空串都是 `""`。
pub fn canonical_service_tier(raw: &str) -> &'static str {
    SERVICE_TIERS
        .iter()
        .copied()
        .find(|tier| *tier == raw)
        .unwrap_or("")
}

/// `IN` 列表，名字来自 [`SERVICE_TIERS`]。
pub fn service_tier_sql_list() -> String {
    SERVICE_TIERS
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone, Copy)]
pub(crate) struct ResolvedRates {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_creation: f64,
    pub cache_creation_1h: f64,
    pub input_above_200k: f64,
    pub output_above_200k: f64,
    pub cache_read_above_200k: f64,
    pub cache_creation_above_200k: f64,
    pub cache_creation_1h_above_200k: f64,
}

pub(crate) enum TierPick<'a> {
    Standard,
    Unmet,
    Hit(&'a ServiceTierRate),
}

/// 空串和未知档位走标准价。`fast` 没有自己的单价时用 `priority`。
pub(crate) fn pick<'a>(service_tier: &str, tiers: Option<&'a ServiceTiers>) -> TierPick<'a> {
    let Some(rate) = (match service_tier {
        "priority" => tiers.and_then(|tiers| present(&tiers.priority)),
        "ultrafast" => tiers.and_then(|tiers| present(&tiers.ultrafast)),
        "flex" => tiers.and_then(|tiers| present(&tiers.flex)),
        "fast" => tiers.and_then(|tiers| present(&tiers.fast).or(present(&tiers.priority))),
        _ => return TierPick::Standard,
    }) else {
        return TierPick::Unmet;
    };
    TierPick::Hit(rate)
}

fn present(rate: &Option<ServiceTierRate>) -> Option<&ServiceTierRate> {
    rate.as_ref().filter(|rate| !rate.is_empty())
}

pub(crate) fn rates_from_entry(entry: &PriceEntry) -> ResolvedRates {
    ResolvedRates {
        input: entry.input,
        output: entry.output,
        cache_read: entry.cache_read,
        cache_creation: entry.cache_creation,
        cache_creation_1h: one_hour_rate(entry.cache_creation_1h, entry.input),
        input_above_200k: entry.input_above_200k,
        output_above_200k: entry.output_above_200k,
        cache_read_above_200k: entry.cache_read_above_200k,
        cache_creation_above_200k: entry.cache_creation_above_200k,
        cache_creation_1h_above_200k: one_hour_above(entry),
    }
}

/// 档位里为 0 的口径继承已经解析好的标准价。1h 因此不会改成 `2 ×` 档位输入价。
pub(crate) fn overlay_rates(entry: &PriceEntry, tier: &ServiceTierRate) -> ResolvedRates {
    let base = rates_from_entry(entry);
    ResolvedRates {
        input: prefer(tier.input, base.input),
        output: prefer(tier.output, base.output),
        cache_read: prefer(tier.cache_read, base.cache_read),
        cache_creation: prefer(tier.cache_creation, base.cache_creation),
        cache_creation_1h: prefer(tier.cache_creation_1h, base.cache_creation_1h),
        input_above_200k: prefer(tier.input_above_200k, base.input_above_200k),
        output_above_200k: prefer(tier.output_above_200k, base.output_above_200k),
        cache_read_above_200k: prefer(tier.cache_read_above_200k, base.cache_read_above_200k),
        cache_creation_above_200k: prefer(
            tier.cache_creation_above_200k,
            base.cache_creation_above_200k,
        ),
        cache_creation_1h_above_200k: prefer(
            tier.cache_creation_1h_above_200k,
            base.cache_creation_1h_above_200k,
        ),
    }
}

fn prefer(tier: f64, standard: f64) -> f64 {
    if tier > 0.0 {
        tier
    } else {
        standard
    }
}

fn one_hour_rate(explicit: f64, input: f64) -> f64 {
    if explicit > 0.0 {
        explicit
    } else {
        input * CACHE_CREATE_1H_MULTIPLIER
    }
}

/// 一条可写入价目行的单价。`service_tier == ""` 是原始标准价；其余档位是已经叠好的单价。
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceTierPrice {
    pub service_tier: &'static str,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_creation: f64,
    pub cache_creation_1h: f64,
    pub input_above_200k: f64,
    pub output_above_200k: f64,
    pub cache_read_above_200k: f64,
    pub cache_creation_above_200k: f64,
    pub cache_creation_1h_above_200k: f64,
}

/// 标准行保留原始数字，好让 SQL 继续用 `2 × input` 补未配置的 1h 价。
/// 加速行写入叠完的单价，`fast` 没有自己的价时用 `priority`。
pub fn service_tier_prices(entry: &PriceEntry) -> Vec<ServiceTierPrice> {
    let mut rows = vec![ServiceTierPrice {
        service_tier: "",
        input: entry.input,
        output: entry.output,
        cache_read: entry.cache_read,
        cache_creation: entry.cache_creation,
        cache_creation_1h: entry.cache_creation_1h,
        input_above_200k: entry.input_above_200k,
        output_above_200k: entry.output_above_200k,
        cache_read_above_200k: entry.cache_read_above_200k,
        cache_creation_above_200k: entry.cache_creation_above_200k,
        cache_creation_1h_above_200k: entry.cache_creation_1h_above_200k,
    }];
    let Some(tiers) = entry.service_tiers.as_ref() else {
        return rows;
    };
    for (name, rate) in priced_tiers(tiers) {
        let rates = overlay_rates(entry, rate);
        rows.push(ServiceTierPrice {
            service_tier: name,
            input: rates.input,
            output: rates.output,
            cache_read: rates.cache_read,
            cache_creation: rates.cache_creation,
            cache_creation_1h: rates.cache_creation_1h,
            input_above_200k: rates.input_above_200k,
            output_above_200k: rates.output_above_200k,
            cache_read_above_200k: rates.cache_read_above_200k,
            cache_creation_above_200k: rates.cache_creation_above_200k,
            cache_creation_1h_above_200k: rates.cache_creation_1h_above_200k,
        });
    }
    rows
}

fn priced_tiers(tiers: &ServiceTiers) -> Vec<(&'static str, &ServiceTierRate)> {
    let mut rows = Vec::new();
    if let Some(rate) = present(&tiers.priority) {
        rows.push(("priority", rate));
    }
    if let Some(rate) = present(&tiers.fast).or(present(&tiers.priority)) {
        rows.push(("fast", rate));
    }
    if let Some(rate) = present(&tiers.ultrafast) {
        rows.push(("ultrafast", rate));
    }
    if let Some(rate) = present(&tiers.flex) {
        rows.push(("flex", rate));
    }
    rows
}

fn one_hour_above(entry: &PriceEntry) -> f64 {
    if entry.cache_creation_1h_above_200k > 0.0 {
        entry.cache_creation_1h_above_200k
    } else if entry.input_above_200k > 0.0 {
        entry.input_above_200k * CACHE_CREATE_1H_MULTIPLIER
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{canonical_service_tier, service_tier_sql_list, SERVICE_TIERS};

    #[test]
    fn service_tier_whitelist_is_priority_fast_ultrafast_and_flex() {
        assert_eq!(SERVICE_TIERS, ["priority", "fast", "ultrafast", "flex"]);
        assert_eq!(canonical_service_tier("priority"), "priority");
        assert_eq!(canonical_service_tier("fast"), "fast");
        assert_eq!(canonical_service_tier("ultrafast"), "ultrafast");
        assert_eq!(canonical_service_tier("flex"), "flex");
        assert_eq!(canonical_service_tier(""), "");
        assert_eq!(canonical_service_tier("turbo"), "");
        assert_eq!(canonical_service_tier("Priority"), "");
        assert_eq!(
            service_tier_sql_list(),
            "'priority', 'fast', 'ultrafast', 'flex'"
        );
    }
}

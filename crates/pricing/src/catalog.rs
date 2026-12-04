//! LiteLLM 快照清洗，以及「已配价目优先、快照只补没配过的模型」。
//!
//! 桌面落盘快照与远程内置快照都走这里，避免两边各写一份规则。不含文件读写，也不认上游 JSON 键。

use std::collections::{HashMap, HashSet};

use crate::{PriceEntry, PriceOrigin, PriceTable, ServiceTierRate, ServiceTiers};

/// 快照单价的每 token 合理上限（$1,000 / 1M tokens）。
///
/// 社区 JSON 偶发把「每百万或每千 token 单价」错填进 `*_cost_per_token`。用户或团队手填的单价不走这个上限。
pub const MAX_SNAPSHOT_PRICE_PER_TOKEN: f64 = 0.001;

fn sane_rate(value: f64) -> bool {
    value.is_finite() && (0.0..=MAX_SNAPSHOT_PRICE_PER_TOKEN).contains(&value)
}

fn sane_tier(rate: &ServiceTierRate) -> bool {
    rate.rates().into_iter().all(sane_rate)
}

fn clean_service_tiers(tiers: Option<ServiceTiers>) -> Option<ServiceTiers> {
    let tiers = tiers?;
    let cleaned = ServiceTiers {
        priority: tiers.priority.filter(sane_tier),
        fast: tiers.fast.filter(sane_tier),
        ultrafast: tiers.ultrafast.filter(sane_tier),
        flex: tiers.flex.filter(sane_tier),
    };
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn is_sane_snapshot_entry(entry: &PriceEntry) -> bool {
    // 至少一个非零输入或输出单价，避免用 $0 把未知费用伪装成已核算。
    if entry.input <= 0.0 && entry.output <= 0.0 {
        return false;
    }
    [
        entry.input,
        entry.output,
        entry.cache_read,
        entry.cache_creation,
        entry.cache_creation_1h,
        entry.input_above_200k,
        entry.output_above_200k,
        entry.cache_read_above_200k,
        entry.cache_creation_above_200k,
        entry.cache_creation_1h_above_200k,
    ]
    .into_iter()
    .all(sane_rate)
}

/// 丢掉空模型与量级异常条目，并按 ASCII 小写模型名去重。
///
/// 同一模型同时有大小写两种键时，优先保留本来就全小写的那条。结果模型名一律小写，`provider` 清空，来源标成快照。
pub fn sanitize_entries(entries: Vec<PriceEntry>) -> Vec<PriceEntry> {
    let mut chosen: HashMap<String, (bool, PriceEntry)> = HashMap::new();
    for mut entry in entries {
        entry.service_tiers = clean_service_tiers(entry.service_tiers);
        if entry.model.is_empty() || !is_sane_snapshot_entry(&entry) {
            continue;
        }
        let key = entry.model.to_ascii_lowercase();
        let exact_lower = entry.model == key;
        entry.model = key.clone();
        entry.provider = None;
        entry.origin = PriceOrigin::Snapshot;
        match chosen.get(&key) {
            Some((true, _)) if !exact_lower => {}
            _ => {
                chosen.insert(key, (exact_lower, entry));
            }
        }
    }
    let mut entries: Vec<PriceEntry> = chosen.into_values().map(|(_, entry)| entry).collect();
    entries.sort_by(|a, b| a.model.cmp(&b.model));
    entries
}

/// 已配价目始终优先。快照只补 ASCII 小写后完全没出现过的模型，来源标成快照。
///
/// 只要某个模型配过任意单价，该模型的快照条目整模排除，不再按大小写各留一条。
pub fn merge_preferred(preferred: &[PriceEntry], snapshot: &[PriceEntry]) -> PriceTable {
    let mut seen_models: HashSet<String> = preferred
        .iter()
        .map(|entry| entry.model.to_ascii_lowercase())
        .collect();
    let mut prices: Vec<PriceEntry> = preferred
        .iter()
        .cloned()
        .map(|mut entry| {
            entry.origin = PriceOrigin::User;
            entry
        })
        .collect();
    for entry in snapshot {
        if !seen_models.insert(entry.model.to_ascii_lowercase()) {
            continue;
        }
        let mut fallback = entry.clone();
        fallback.origin = PriceOrigin::Snapshot;
        prices.push(fallback);
    }
    PriceTable { prices }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(model: &str, input: f64, output: f64) -> PriceEntry {
        PriceEntry {
            model: model.into(),
            input,
            output,
            origin: PriceOrigin::User,
            ..Default::default()
        }
    }

    #[test]
    fn sanitize_entries_drops_corrupt_rates_and_prefers_already_lowercase_keys() {
        let cleaned = sanitize_entries(vec![
            PriceEntry {
                model: "GLM-4.5".into(),
                provider: Some("zai".into()),
                input: 0.055,
                output: 0.2,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            price("glm-4.5", 6e-7, 2.2e-6),
            price("Kimi-K2.5", 9e-7, 3e-6),
            price("kimi-k2.5", 6e-7, 3e-6),
            price("deepseek-r1", 5.5e-7, 2.19e-6),
            price("DeepSeek-R1", 3e-6, 7e-6),
            price("corrupt-only-model", 0.135, 0.54),
            price("", 1e-6, 1e-6),
            price("nan-rate", f64::NAN, 1e-6),
            price("free", 0.0, 0.0),
            price("negative", -1e-9, 1e-6),
            PriceEntry {
                model: "side-inf".into(),
                input: 1e-6,
                output: 1e-6,
                cache_read: f64::INFINITY,
                ..Default::default()
            },
        ]);

        assert_eq!(cleaned.len(), 3);
        assert_eq!(cleaned[0].model, "deepseek-r1");
        assert_eq!(cleaned[0].input, 5.5e-7);
        assert_eq!(cleaned[0].output, 2.19e-6);
        assert_eq!(cleaned[1].model, "glm-4.5");
        assert_eq!(cleaned[1].input, 6e-7);
        assert_eq!(cleaned[1].output, 2.2e-6);
        assert_eq!(cleaned[1].provider, None);
        assert_eq!(cleaned[1].origin, PriceOrigin::Snapshot);
        assert_eq!(cleaned[2].model, "kimi-k2.5");
        assert_eq!(cleaned[2].input, 6e-7);
        assert_eq!(cleaned[2].output, 3e-6);
        assert_eq!(cleaned[2].origin, PriceOrigin::Snapshot);
    }

    #[test]
    fn sanitize_entries_keeps_the_cap_output_only_and_a_lone_mixed_case_key() {
        let cleaned = sanitize_entries(vec![
            price("at-cap", MAX_SNAPSHOT_PRICE_PER_TOKEN, 0.0),
            price("over-cap", 0.0011, 1e-6),
            price("output-only", 0.0, 1e-6),
            price("Kimi-K2.5", 9e-7, 3e-6),
        ]);

        assert_eq!(
            cleaned.iter().map(|e| e.model.as_str()).collect::<Vec<_>>(),
            vec!["at-cap", "kimi-k2.5", "output-only"]
        );
        assert_eq!(cleaned[0].input, MAX_SNAPSHOT_PRICE_PER_TOKEN);
        assert_eq!(cleaned[1].input, 9e-7);
        assert_eq!(cleaned[1].output, 3e-6);
        assert_eq!(cleaned[2].input, 0.0);
        assert_eq!(cleaned[2].output, 1e-6);
        assert!(cleaned.iter().all(|e| e.origin == PriceOrigin::Snapshot));
        assert!(cleaned.iter().all(|e| e.provider.is_none()));
    }

    #[test]
    fn sanitize_entries_drops_insane_service_tier_and_keeps_the_standard_rate() {
        let cleaned = sanitize_entries(vec![PriceEntry {
            model: "gpt-5.4".into(),
            input: 1e-6,
            output: 2e-6,
            service_tiers: Some(ServiceTiers {
                priority: Some(ServiceTierRate {
                    input: 0.2,
                    output: 0.4,
                    ..Default::default()
                }),
                flex: Some(ServiceTierRate {
                    input: 5e-7,
                    output: 1e-6,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            max_input_tokens: Some(1_050_000),
            ..Default::default()
        }]);

        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].input, 1e-6);
        assert_eq!(cleaned[0].max_input_tokens, Some(1_050_000));
        let tiers = cleaned[0].service_tiers.as_ref().expect("flex tier stays");
        assert!(tiers.priority.is_none());
        assert!(tiers.fast.is_none());
        assert!(tiers.ultrafast.is_none());
        assert_eq!(tiers.flex.as_ref().unwrap().input, 5e-7);
        assert_eq!(tiers.flex.as_ref().unwrap().output, 1e-6);
    }

    #[test]
    fn merge_preferred_keeps_configured_model_and_fills_only_unseen_models() {
        let preferred = vec![PriceEntry {
            model: "Glm-4.5".into(),
            provider: Some("custom".into()),
            input: 1e-6,
            output: 2e-6,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        }];
        let snapshot = vec![
            price("GLM-4.5", 9e-7, 9e-7),
            price("glm-4.5", 6e-7, 2.2e-6),
            price("Other-Model", 1e-6, 2e-6),
        ];

        let merged = merge_preferred(&preferred, &snapshot);

        assert_eq!(merged.prices.len(), 2);
        assert_eq!(merged.prices[0].model, "Glm-4.5");
        assert_eq!(merged.prices[0].provider.as_deref(), Some("custom"));
        assert_eq!(merged.prices[0].input, 1e-6);
        assert_eq!(merged.prices[0].output, 2e-6);
        assert_eq!(merged.prices[0].origin, PriceOrigin::User);
        assert_eq!(merged.prices[1].model, "Other-Model");
        assert_eq!(merged.prices[1].input, 1e-6);
        assert_eq!(merged.prices[1].origin, PriceOrigin::Snapshot);
    }
}

//! 码表的计价规则（ADR 0026「代码布局」）。
//!
//! 优先级：来源自带 `native_cost` > 价目 model+provider 精确匹配 > model 兜底
//! （provider 为空的条目，含 LiteLLM 快照）> 未定价。桌面端 `cost.rs` 与远程服务的团队价目重算
//! 共用这一份，避免第三处实现漂移。只含规则与匹配，不依赖 sqlite / Tauri。
//!
//! `aggregate.rs` 与 `query.rs` 各有一份 SQL / 内存聚合，语义必须与这里一致，
//! 由桌面端 `cargo test parity` 守住。

mod alias;
mod apply;
mod catalog;
mod lookup;
mod sql_frag;
mod tier;
mod types;

pub use alias::{concrete_targets, normalize_user_prices, MAX_ALIAS_HOPS};
pub use apply::{
    apply_entry, apply_entry_attribution, apply_entry_preaggregated, cache_savings_usd,
    derive_priced, price_usage, price_usage_cached, CostAttribution, PreaggregatedUsage,
    PricedCost, PricedUsage, PricingBasis, CACHE_CREATE_1H_MULTIPLIER, LONG_CONTEXT_THRESHOLD,
};
pub use catalog::{merge_preferred, sanitize_entries, MAX_SNAPSHOT_PRICE_PER_TOKEN};
pub use lookup::{
    find_price, find_price_by_signature, model_lookup_keys, resolve_entry, PriceCache, PriceIndex,
};
pub use sql_frag::{
    cache_create_1h_multiplier, cache_savings_sql, five_minute_tokens_sql, long_context_threshold,
    one_hour_above_rate_sql, one_hour_rate_sql, one_hour_tokens_sql, tiered_preaggregated_sql,
    tiered_sql,
};
pub use tier::{
    canonical_service_tier, service_tier_prices, service_tier_sql_list, ServiceTierPrice,
    SERVICE_TIERS,
};
pub use types::{
    CostSource, DerivedCost, PriceEntry, PriceOrigin, PriceTable, ServiceTierRate, ServiceTiers,
};

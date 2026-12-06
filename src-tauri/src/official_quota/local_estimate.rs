//! 官方额度固定周期窗口的本机整窗吞吐与等效 API 标价派生估值（ADR 0008 / ADR 0029）。
//!
//! 严格守住维度隔离：
//! - 只针对同时满足五项前提的内置固定窗口计算独立派生估值行：① 具备 `resets_at` 与
//!   `window_seconds`；② `used_percent >= 5%`；③ 当前窗口内存在本机同品牌消耗记录；
//!   ④ 该品牌仅启用 1 个额度账号；⑤ 排除 Cursor（以及无品牌的 Devin 与自定义提供商）。
//! - 只读查询 `usage_records` 并复用 `crates/pricing` 只读计价 API（零临时表、零写库），
//!   绝不写回消耗记录，不进入本机总览 KPI、报告七槽位或托盘。
//! - 仅在联网刷新写库路径（`refresh_and_notify` 等主动写库刷新）持久化当前有效估值，
//!   供刚重置但新周期尚不满足当前门槛时对照展示；纯快照与 `open_readonly` 路径严格零写入。

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use pricing::{price_usage_cached, PriceCache, PricedUsage};
use rusqlite::{params_from_iter, types::Value, Connection};

use super::{accounts, custom, QuotaEnv};
use crate::domain::{
    Brand, OfficialQuotaProvider, OfficialQuotaRow, OfficialQuotaWindow, PriceTable,
    QuotaLocalEstimateDto, QuotaLocalEstimatePeriod, Source,
};
use crate::store::{self, StoredQuotaLocalEstimate};

/// 当前窗口估算所需的最低官方已用百分比门槛。
pub(crate) const MIN_USED_PERCENT: f64 = 5.0;

struct FixedWindowBounds {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    duration_secs: i64,
}

struct WindowUsageTotals {
    local_tokens: u64,
    local_api_usd: Option<f64>,
    partial_pricing: bool,
}

struct UsageSliceRow {
    occurred_at: String,
    model: String,
    provider: String,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    cache_creation_1h_tokens: i64,
    total_tokens: i64,
    native_cost: Option<f64>,
    service_tier: String,
}

struct LazyPrices<F> {
    loader: Option<F>,
    table: Option<PriceTable>,
}

impl<F: FnOnce() -> PriceTable> LazyPrices<F> {
    fn new(loader: F) -> Self {
        Self {
            loader: Some(loader),
            table: None,
        }
    }

    fn get(&mut self) -> &PriceTable {
        let loader = &mut self.loader;
        self.table
            .get_or_insert_with(|| loader.take().map(|f| f()).unwrap_or_default())
    }
}

/// 根据 `official_quota.provider` 键解析对应的内置提供方；自定义提供商返回 `None`。
pub(crate) fn provider_of_quota_id(id: &str) -> Option<OfficialQuotaProvider> {
    if custom::is_custom_id(id) {
        return None;
    }
    if let Some(slug) = super::acct_provider_slug(id) {
        if let Some(provider) = OfficialQuotaProvider::parse(slug) {
            return Some(provider);
        }
    }
    OfficialQuotaProvider::parse(id)
}

/// 解析官方额度行对应的内置提供方。自定义提供商返回 `None`。
pub(crate) fn builtin_provider_of_row(row: &OfficialQuotaRow) -> Option<OfficialQuotaProvider> {
    if custom::is_custom_id(&row.provider) {
        return None;
    }
    if let Some(base) = row.base_provider.as_deref() {
        if let Some(provider) = OfficialQuotaProvider::parse(base.trim()) {
            return Some(provider);
        }
    }
    provider_of_quota_id(&row.provider)
}

/// 参与本机整窗估值的品牌：内置且有品牌，排除 Cursor（本机用量不完整）。
pub(crate) fn eligible_brand(provider: OfficialQuotaProvider) -> Option<Brand> {
    match provider.brand() {
        Some(Brand::Cursor) | None => None,
        Some(brand) => Some(brand),
    }
}

/// 纯只读统计 `rows` 中各内置品牌的启用账号行数量（用于判定「该品牌仅启用 1 个额度账号」）。
pub(crate) fn brand_row_counts(rows: &[OfficialQuotaRow]) -> HashMap<Brand, usize> {
    let mut counts = HashMap::new();
    for row in rows {
        let Some(provider) = builtin_provider_of_row(row) else {
            continue;
        };
        let Some(brand) = eligible_brand(provider) else {
            continue;
        };
        *counts.entry(brand).or_insert(0) += 1;
    }
    counts
}

/// 纯只读路径：在内存中为符合条件的内置固定窗口附加当前估值或已保存上期估值。严格零写入。
pub(crate) fn attach_to_rows(
    conn: &Connection,
    rows: &mut [OfficialQuotaRow],
    saved_by_provider: &HashMap<String, BTreeMap<String, StoredQuotaLocalEstimate>>,
    brand_enabled_counts: &HashMap<Brand, usize>,
    load_prices: impl FnOnce() -> PriceTable,
) {
    let mut lazy_prices = LazyPrices::new(load_prices);
    for row in rows.iter_mut() {
        for window in &mut row.windows {
            window.local_estimate = None;
        }
        let Some(provider) = builtin_provider_of_row(row) else {
            continue;
        };
        let Some(brand) = eligible_brand(provider) else {
            continue;
        };
        if brand_enabled_counts.get(&brand).copied().unwrap_or(0) != 1 {
            continue;
        }
        let captured_at = row.captured_at.as_deref().and_then(parse_utc);
        let saved = saved_by_provider.get(&row.provider);
        for window in &mut row.windows {
            let Some(bounds) = fixed_window_bounds(window) else {
                continue;
            };
            let Some(used_percent) = window
                .used_percent
                .filter(|value| value.is_finite() && *value >= 0.0)
            else {
                continue;
            };
            if used_percent >= MIN_USED_PERCENT {
                if let Some(current) = compute_current_estimate(
                    conn,
                    brand,
                    &bounds,
                    captured_at,
                    used_percent,
                    &mut lazy_prices,
                ) {
                    window.local_estimate = Some(current);
                    continue;
                }
            }
            if let Some(saved) = saved {
                window.local_estimate = previous_estimate_for_window(saved, window, &bounds);
            }
        }
    }
}

/// 仅在联网刷新写库路径调用：为单账号非 Cursor 的内置固定窗口持久化当前有效估值。
/// `only_provider` 为 `Some` 时仅处理该内置提供方（用于单目标刷新）；
/// 若窗口刚重置尚不满足当前门槛，则原样保留库内已有上期估值。
pub(crate) fn persist_current_estimates(
    conn: &Connection,
    env: &QuotaEnv,
    accounts: &[accounts::ResolvedQuotaAccount],
    logins: &[accounts::LocalLogin],
    only_provider: Option<OfficialQuotaProvider>,
) -> Result<(), String> {
    let live_accounts = accounts::with_live_profiles_at(accounts, env.now());
    let mut lazy_prices = LazyPrices::new(|| env.effective_prices());

    for provider in OfficialQuotaProvider::ALL {
        if only_provider.is_some_and(|only| only != provider) {
            continue;
        }
        let Some(brand) = eligible_brand(provider) else {
            continue;
        };
        let Some(row_id) = single_enabled_row_id(provider, &live_accounts, logins) else {
            continue;
        };
        let Some(stored) = store::load_official_quota_row(conn, &row_id)? else {
            continue;
        };
        if stored.error.is_some() || stored.windows.is_empty() || stored.captured_at.is_empty() {
            continue;
        }
        let captured_at = parse_utc(&stored.captured_at);
        let mut next_saved = stored.local_estimates.clone();
        for window in &stored.windows {
            let Some(bounds) = fixed_window_bounds(window) else {
                continue;
            };
            let Some(used_percent) = window
                .used_percent
                .filter(|value| value.is_finite() && *value >= MIN_USED_PERCENT)
            else {
                continue;
            };
            if let Some(current) = compute_current_estimate(
                conn,
                brand,
                &bounds,
                captured_at,
                used_percent,
                &mut lazy_prices,
            ) {
                next_saved.insert(window.kind.clone(), to_stored(&current));
            }
        }
        if next_saved != stored.local_estimates {
            store::save_official_quota_local_estimates(conn, &row_id, &next_saved)?;
        }
    }
    Ok(())
}

/// 该内置提供方当前恰好启用 1 个额度行时返回该行的 `official_quota.provider` 键；
/// 启用 0 个或 ≥ 2 个时返回 `None`。
fn single_enabled_row_id(
    provider: OfficialQuotaProvider,
    live_accounts: &[accounts::ResolvedQuotaAccount],
    logins: &[accounts::LocalLogin],
) -> Option<String> {
    match accounts::plan::plan_provider(provider, live_accounts, logins) {
        accounts::plan::ProviderPlan::Unchanged => Some(provider.as_str().to_string()),
        accounts::plan::ProviderPlan::Managed {
            show_builtin,
            placements,
        } => {
            let total = usize::from(show_builtin) + placements.len();
            if total != 1 {
                return None;
            }
            if show_builtin {
                Some(provider.as_str().to_string())
            } else {
                placements
                    .first()
                    .map(|placement| placement.account.config.id.clone())
            }
        }
    }
}

fn fixed_window_bounds(window: &OfficialQuotaWindow) -> Option<FixedWindowBounds> {
    if window.kind == "balance" {
        return None;
    }
    let seconds = window.window_seconds.filter(|secs| *secs > 0)?;
    let duration_secs = i64::try_from(seconds).ok()?;
    let end = window.resets_at.as_deref().and_then(parse_utc)?;
    let start = end.checked_sub_signed(Duration::seconds(duration_secs))?;
    if start >= end {
        return None;
    }
    Some(FixedWindowBounds {
        start,
        end,
        duration_secs,
    })
}

fn compute_current_estimate<F: FnOnce() -> PriceTable>(
    conn: &Connection,
    brand: Brand,
    bounds: &FixedWindowBounds,
    captured_at: Option<DateTime<Utc>>,
    used_percent: f64,
    lazy_prices: &mut LazyPrices<F>,
) -> Option<QuotaLocalEstimateDto> {
    if !used_percent.is_finite() || used_percent < MIN_USED_PERCENT {
        return None;
    }
    let totals = query_brand_window_usage(conn, brand, bounds, captured_at, lazy_prices)?;
    if totals.local_tokens == 0 {
        return None;
    }
    let frac = used_percent / 100.0;
    let est_tokens = (totals.local_tokens as f64) / frac;
    if !est_tokens.is_finite() || est_tokens <= 0.0 {
        return None;
    }
    let estimated_window_tokens = est_tokens.round().clamp(1.0, u64::MAX as f64) as u64;
    let estimated_api_usd = totals.local_api_usd.and_then(|usd| {
        let value = usd / frac;
        (value.is_finite() && value >= 0.0).then_some(value)
    });
    Some(QuotaLocalEstimateDto {
        period: QuotaLocalEstimatePeriod::Current,
        estimated_window_tokens,
        estimated_api_usd,
        partial_pricing: totals.partial_pricing,
        window_start: format_utc(bounds.start),
        window_end: format_utc(bounds.end),
        local_tokens: totals.local_tokens,
        local_api_usd: totals.local_api_usd,
        used_percent,
    })
}

fn previous_estimate_for_window(
    saved: &BTreeMap<String, StoredQuotaLocalEstimate>,
    window: &OfficialQuotaWindow,
    bounds: &FixedWindowBounds,
) -> Option<QuotaLocalEstimateDto> {
    let entry = saved.get(&window.kind)?;
    if entry.estimated_window_tokens == 0
        || entry.local_tokens == 0
        || !entry.used_percent.is_finite()
        || entry.used_percent < MIN_USED_PERCENT
    {
        return None;
    }
    let saved_start = parse_utc(&entry.window_start)?;
    let saved_end = parse_utc(&entry.window_end)?;
    if saved_start >= saved_end {
        return None;
    }
    // 严格要求已保存估值来自更早的重置周期，并过滤上游 resets_at 的秒级抖动。
    let min_cycle_gap = Duration::seconds((bounds.duration_secs / 2).max(1));
    if saved_end >= bounds.end || (bounds.end - saved_end) < min_cycle_gap {
        return None;
    }
    Some(QuotaLocalEstimateDto {
        period: QuotaLocalEstimatePeriod::Previous,
        estimated_window_tokens: entry.estimated_window_tokens,
        estimated_api_usd: entry
            .estimated_api_usd
            .filter(|value| value.is_finite() && *value >= 0.0),
        partial_pricing: entry.partial_pricing,
        window_start: format_utc(saved_start),
        window_end: format_utc(saved_end),
        local_tokens: entry.local_tokens,
        local_api_usd: entry
            .local_api_usd
            .filter(|value| value.is_finite() && *value >= 0.0),
        used_percent: entry.used_percent,
    })
}

fn to_stored(dto: &QuotaLocalEstimateDto) -> StoredQuotaLocalEstimate {
    StoredQuotaLocalEstimate {
        estimated_window_tokens: dto.estimated_window_tokens,
        estimated_api_usd: dto.estimated_api_usd,
        partial_pricing: dto.partial_pricing,
        window_start: dto.window_start.clone(),
        window_end: dto.window_end.clone(),
        local_tokens: dto.local_tokens,
        local_api_usd: dto.local_api_usd,
        used_percent: dto.used_percent,
    }
}

fn brand_sources(brand: Brand) -> Vec<&'static str> {
    Source::ALL
        .iter()
        .filter(|source| source.brand() == brand)
        .map(|source| source.as_str())
        .collect()
}

fn query_brand_window_usage<F: FnOnce() -> PriceTable>(
    conn: &Connection,
    brand: Brand,
    bounds: &FixedWindowBounds,
    captured_at: Option<DateTime<Utc>>,
    lazy_prices: &mut LazyPrices<F>,
) -> Option<WindowUsageTotals> {
    let sources = brand_sources(brand);
    if sources.is_empty() {
        return None;
    }
    let upper = captured_at.map_or(bounds.end, |captured| captured.min(bounds.end));
    if upper < bounds.start {
        return None;
    }
    // 放宽 ±1 天走 (source, occurred_at) 索引，避免 Z / +00:00 / 带时区偏移字符串排序边界误差，
    // 取出后再按精确 UTC 时间戳过滤。
    let coarse_from = format_utc(bounds.start - Duration::days(1));
    let coarse_to = format_utc(upper + Duration::days(1));
    let rows = load_usage_slice(conn, &sources, &coarse_from, &coarse_to).ok()?;

    let mut matched = Vec::new();
    let mut local_tokens = 0u64;
    for row in rows {
        let Some(ts) = parse_utc(&row.occurred_at) else {
            continue;
        };
        if ts < bounds.start || ts >= bounds.end {
            continue;
        }
        if let Some(captured) = captured_at {
            if ts > captured {
                continue;
            }
        }
        if row.total_tokens > 0 {
            local_tokens = local_tokens.saturating_add(row.total_tokens as u64);
        }
        matched.push(row);
    }
    if matched.is_empty() || local_tokens == 0 {
        return None;
    }

    let prices = lazy_prices.get();
    let mut cache = PriceCache::new(prices);
    let mut cost_sum = 0.0;
    let mut has_priced = false;
    let mut has_unpriced = false;
    for row in &matched {
        let priced = price_usage_cached(
            &mut cache,
            PricedUsage {
                model: &row.model,
                provider: &row.provider,
                input_tokens: row.input_tokens,
                output_tokens: row.output_tokens,
                cache_read_tokens: row.cache_read_tokens,
                cache_creation_tokens: row.cache_creation_tokens,
                cache_creation_1h_tokens: row.cache_creation_1h_tokens,
                native_cost: row.native_cost,
                service_tier: &row.service_tier,
            },
            false,
        );
        if let Some(amount) = priced
            .derived
            .amount
            .filter(|value| value.is_finite() && *value >= 0.0)
        {
            cost_sum += amount;
            has_priced = true;
        }
        if priced.derived.unpriced {
            has_unpriced = true;
        }
    }
    Some(WindowUsageTotals {
        local_tokens,
        local_api_usd: has_priced.then_some(cost_sum),
        partial_pricing: has_unpriced,
    })
}

fn load_usage_slice(
    conn: &Connection,
    sources: &[&str],
    coarse_from: &str,
    coarse_to: &str,
) -> Result<Vec<UsageSliceRow>, String> {
    let placeholders = vec!["?"; sources.len()].join(", ");
    let full_sql = format!(
        "SELECT occurred_at, model, provider, input_tokens, output_tokens,
                cache_read_tokens, cache_creation_tokens, cache_creation_1h_tokens,
                total_tokens, native_cost, service_tier
         FROM usage_records
         WHERE source IN ({placeholders})
           AND occurred_at >= ?
           AND occurred_at <= ?"
    );
    match query_usage_slice(conn, &full_sql, sources, coarse_from, coarse_to, true) {
        Ok(rows) => Ok(rows),
        Err(error) if error.contains("no such column") => {
            let legacy_sql = format!(
                "SELECT occurred_at, model, provider, input_tokens, output_tokens,
                        cache_read_tokens, cache_creation_tokens, total_tokens, native_cost
                 FROM usage_records
                 WHERE source IN ({placeholders})
                   AND occurred_at >= ?
                   AND occurred_at <= ?"
            );
            query_usage_slice(conn, &legacy_sql, sources, coarse_from, coarse_to, false)
        }
        Err(error) => Err(error),
    }
}

fn query_usage_slice(
    conn: &Connection,
    sql: &str,
    sources: &[&str],
    coarse_from: &str,
    coarse_to: &str,
    has_extended_cols: bool,
) -> Result<Vec<UsageSliceRow>, String> {
    let mut params: Vec<Value> = Vec::with_capacity(sources.len() + 2);
    for source in sources {
        params.push(Value::Text((*source).to_string()));
    }
    params.push(Value::Text(coarse_from.to_string()));
    params.push(Value::Text(coarse_to.to_string()));

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            if has_extended_cols {
                Ok(UsageSliceRow {
                    occurred_at: row.get(0)?,
                    model: row.get(1)?,
                    provider: row.get(2)?,
                    input_tokens: row.get(3)?,
                    output_tokens: row.get(4)?,
                    cache_read_tokens: row.get(5)?,
                    cache_creation_tokens: row.get(6)?,
                    cache_creation_1h_tokens: row.get(7)?,
                    total_tokens: row.get(8)?,
                    native_cost: row.get(9)?,
                    service_tier: row.get(10)?,
                })
            } else {
                Ok(UsageSliceRow {
                    occurred_at: row.get(0)?,
                    model: row.get(1)?,
                    provider: row.get(2)?,
                    input_tokens: row.get(3)?,
                    output_tokens: row.get(4)?,
                    cache_read_tokens: row.get(5)?,
                    cache_creation_tokens: row.get(6)?,
                    cache_creation_1h_tokens: 0,
                    total_tokens: row.get(7)?,
                    native_cost: row.get(8)?,
                    service_tier: String::new(),
                })
            }
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn parse_utc(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.trim())
        .ok()
        .map(|stamp| stamp.with_timezone(&Utc))
}

fn format_utc(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

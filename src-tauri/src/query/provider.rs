use std::collections::{BTreeMap, HashMap};

use rusqlite::{params_from_iter, Connection};

use crate::domain::{
    cache_hit_rate, classify_provider_channel, cmp_token_rank_desc, non_cache_tokens, token_share,
    Filter, NamedAmount, PriceTable, ProviderAnalyticsDto, ProviderChannel, ProviderChannelSummary,
    ProviderRow, ProviderSummary, ProviderTrendPoint, SessionLatencyAccumulator,
    SessionLatencyMetrics, SpeedGroup, SpeedHist, TokenDisplayBasis,
};
use crate::rollup_source::rollup_source;
use crate::rollup_split::rollup_plan;

use super::sql::*;

const MAX_PROVIDER_TOP_MODELS: usize = 8;

struct RawProviderAggregate {
    provider: String,
    call_count: i64,
    session_count: i64,
    model_count: u32,
    source_count: u32,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    reasoning_tokens: i64,
    total_tokens: i64,
    cost: Option<f64>,
    cache_savings_usd: Option<f64>,
    unpriced: bool,
}

struct RawProviderModel {
    name: String,
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    cost: Option<f64>,
    cache_savings_usd: Option<f64>,
    unpriced: bool,
    priced_tokens: i64,
}

fn provider_display_name(raw: &str) -> String {
    if raw.is_empty() {
        "（未标注）".to_string()
    } else {
        raw.to_string()
    }
}

fn model_display_name(raw: &str) -> String {
    if raw.is_empty() {
        "（未标注）".to_string()
    } else {
        raw.to_string()
    }
}

#[derive(Default)]
struct ProviderTiming {
    timing: SessionLatencyMetrics,
    speed_hist: SpeedHist,
}

fn query_provider_timings(
    conn: &Connection,
    filter: &Filter,
) -> Result<BTreeMap<String, ProviderTiming>, String> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut accs: Vec<(String, SessionLatencyAccumulator, SpeedGroup)> = Vec::new();
    super::speed::for_each_latency_sample(conn, filter, false, |_, _, provider, metrics| {
        let slot = if let Some(&slot) = index.get(provider) {
            slot
        } else {
            let slot = accs.len();
            let owned = provider.to_owned();
            index.insert(owned.clone(), slot);
            accs.push((
                owned,
                SessionLatencyAccumulator::default(),
                SpeedGroup::default(),
            ));
            slot
        };
        accs[slot].1.add(metrics);
        accs[slot]
            .2
            .observe_speed(metrics.tokens_per_second, metrics.speed_absent_reason);
    })?;
    Ok(accs
        .into_iter()
        .map(|(provider, session, speed)| {
            let mut timing = session.finish();
            timing.tokens_per_second = speed.median();
            timing.speed_absent_reason = speed.absent_reason();
            (
                provider,
                ProviderTiming {
                    timing,
                    speed_hist: speed.hist,
                },
            )
        })
        .collect())
}

fn build_channel_summaries(rows: &[ProviderRow], grand_tokens: i64) -> Vec<ProviderChannelSummary> {
    let mut result = Vec::new();
    for channel in [
        ProviderChannel::Official,
        ProviderChannel::Relay,
        ProviderChannel::Unlabeled,
    ] {
        let matching: Vec<&ProviderRow> = rows.iter().filter(|r| r.channel == channel).collect();
        if matching.is_empty() {
            continue;
        }
        let provider_count = matching.len() as u32;
        let call_count: i64 = matching.iter().map(|r| r.call_count).sum();
        let total_tokens: i64 = matching.iter().map(|r| r.total_tokens).sum();
        let has_cost = matching.iter().any(|r| r.cost.is_some());
        let cost = has_cost.then(|| matching.iter().filter_map(|r| r.cost).sum());
        let unpriced = matching.iter().any(|r| r.unpriced);
        let non_cache: i64 = matching.iter().map(|row| row.non_cache_tokens).sum();
        let grand_non_cache: i64 = rows.iter().map(|row| row.non_cache_tokens).sum();
        result.push(ProviderChannelSummary {
            channel,
            provider_count,
            call_count,
            total_tokens,
            share: token_share(total_tokens, grand_tokens),
            non_cache_tokens: non_cache,
            non_cache_share: token_share(non_cache, grand_non_cache),
            cost,
            unpriced,
        });
    }
    result
}

/// 接口统计分析：按实际调用的 API 聚合用量、费用、渠道、缓存命中率、响应估算与时间趋势。
///
/// 不叠加 Cursor 账号用量（账号级事件不含实际 API provider 信息）。
pub fn provider_analytics(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
) -> Result<ProviderAnalyticsDto, String> {
    provider_analytics_for_basis(conn, filter, prices, grain, TokenDisplayBasis::WithCache)
}

pub fn provider_analytics_for_basis(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
    basis: TokenDisplayBasis,
) -> Result<ProviderAnalyticsDto, String> {
    install_prices(conn, prices)?;
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some(grain),
        ),
        filter,
    );
    conn.execute("DROP TABLE IF EXISTS provider_analytics_src", [])
        .map_err(|e| e.to_string())?;
    conn.execute(
        &format!("CREATE TEMP TABLE provider_analytics_src AS {}", inner.sql),
        params_from_iter(inner.params.iter()),
    )
    .map_err(|e| e.to_string())?;

    let result = query_provider_analytics_from_temp(conn, filter, grain, basis);
    let _ = conn.execute("DROP TABLE IF EXISTS provider_analytics_src", []);
    result
}

fn query_provider_analytics_from_temp(
    conn: &Connection,
    filter: &Filter,
    grain: &str,
    basis: TokenDisplayBasis,
) -> Result<ProviderAnalyticsDto, String> {
    let session_count: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT d.source || char(31) || d.session_id)
             FROM provider_analytics_src d",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    let by_provider_sql = format!(
        "SELECT d.provider,
            COALESCE(SUM(d.record_count), 0),
            COUNT(DISTINCT d.source || char(31) || d.session_id),
            COUNT(DISTINCT CASE WHEN d.model != '' THEN d.model END),
            COUNT(DISTINCT CASE WHEN d.source != '' THEN d.source END),
            COALESCE(SUM(d.input_tokens), 0),
            COALESCE(SUM(d.output_tokens), 0),
            COALESCE(SUM(d.cache_read_tokens), 0),
            COALESCE(SUM(d.cache_creation_tokens), 0),
            COALESCE(SUM(d.reasoning_tokens), 0),
            COALESCE(SUM(d.total_tokens), 0),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR}),
            COALESCE(SUM({ROLLUP_UNPRICED_EXPR}), 0)
         FROM provider_analytics_src d
         {ROLLUP_PRICE_JOINS}
         GROUP BY d.provider"
    );
    let mut stmt = conn.prepare(&by_provider_sql).map_err(|e| e.to_string())?;
    let raw_providers = stmt
        .query_map([], |row| {
            Ok(RawProviderAggregate {
                provider: row.get(0)?,
                call_count: row.get(1)?,
                session_count: row.get(2)?,
                model_count: row.get::<_, u32>(3)?,
                source_count: row.get::<_, u32>(4)?,
                input_tokens: row.get(5)?,
                output_tokens: row.get(6)?,
                cache_read_tokens: row.get(7)?,
                cache_creation_tokens: row.get(8)?,
                reasoning_tokens: row.get(9)?,
                total_tokens: row.get(10)?,
                cost: row.get(11)?,
                cache_savings_usd: row.get(12)?,
                unpriced: row.get::<_, i64>(13)? > 0,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let models_sql = format!(
        "SELECT d.provider, d.model,
            COALESCE(SUM(d.total_tokens), 0),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR}),
            COALESCE(SUM({ROLLUP_UNPRICED_EXPR}), 0),
            COALESCE(SUM({ROLLUP_PRICED_TOKENS_EXPR}), 0),
            COALESCE(SUM(d.cache_read_tokens), 0),
            COALESCE(SUM(d.cache_creation_tokens), 0)
         FROM provider_analytics_src d
         {ROLLUP_PRICE_JOINS}
         GROUP BY d.provider, d.model"
    );
    let mut stmt = conn.prepare(&models_sql).map_err(|e| e.to_string())?;
    let raw_models = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, Option<f64>>(4)?,
                row.get::<_, i64>(5)? > 0,
                row.get::<_, i64>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut models_by_provider: BTreeMap<String, Vec<RawProviderModel>> = BTreeMap::new();
    for (
        provider,
        model,
        total_tokens,
        cost,
        cache_savings_usd,
        unpriced,
        priced_tokens,
        cache_read_tokens,
        cache_creation_tokens,
    ) in raw_models
    {
        models_by_provider
            .entry(provider)
            .or_default()
            .push(RawProviderModel {
                name: model_display_name(&model),
                total_tokens,
                cache_read_tokens,
                cache_creation_tokens,
                cost,
                cache_savings_usd,
                unpriced,
                priced_tokens,
            });
    }

    let sources_sql = "SELECT d.provider, d.source, COALESCE(SUM(d.total_tokens), 0)
         FROM provider_analytics_src d
         WHERE d.source != ''
         GROUP BY d.provider, d.source";
    let mut stmt = conn.prepare(sources_sql).map_err(|e| e.to_string())?;
    let raw_sources = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut sources_by_provider: BTreeMap<String, Vec<(String, i64)>> = BTreeMap::new();
    for (provider, source, total_tokens) in raw_sources {
        sources_by_provider
            .entry(provider)
            .or_default()
            .push((source, total_tokens));
    }

    let bucket = bucket_expr(grain);
    let trend_sql = format!(
        "SELECT {bucket} AS bucket, d.provider,
            COALESCE(SUM(d.total_tokens), 0),
            SUM({ROLLUP_COST_EXPR}),
            SUM({ROLLUP_CACHE_SAVINGS_EXPR}),
            COALESCE(SUM(d.cache_read_tokens), 0),
            COALESCE(SUM(d.cache_creation_tokens), 0)
         FROM provider_analytics_src d
         {ROLLUP_PRICE_JOINS}
         GROUP BY 1, 2
         ORDER BY 1, 2"
    );
    let mut stmt = conn.prepare(&trend_sql).map_err(|e| e.to_string())?;
    let trend_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, Option<f64>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut trend_map: BTreeMap<String, ProviderTrendPoint> = BTreeMap::new();
    for (bucket_key, provider, total_tokens, cost, cache_savings_usd, cache_read, cache_creation) in
        trend_rows
    {
        let point = trend_map
            .entry(bucket_key.clone())
            .or_insert_with(|| ProviderTrendPoint {
                bucket: bucket_key,
                total_tokens: 0,
                total_cost: None,
                total_cache_savings_usd: None,
                token_values: BTreeMap::new(),
                cost_values: BTreeMap::new(),
                non_cache_tokens: 0,
                non_cache_token_values: BTreeMap::new(),
            });
        point.total_tokens += total_tokens;
        *point.token_values.entry(provider.clone()).or_default() += total_tokens;
        let provider_non_cache = non_cache_tokens(total_tokens, cache_read, cache_creation);
        point.non_cache_tokens += provider_non_cache;
        *point
            .non_cache_token_values
            .entry(provider.clone())
            .or_default() += provider_non_cache;
        if let Some(c) = cost {
            point.total_cost = Some(point.total_cost.unwrap_or(0.0) + c);
            *point.cost_values.entry(provider).or_default() += c;
        }
        if let Some(s) = cache_savings_usd {
            point.total_cache_savings_usd = Some(point.total_cache_savings_usd.unwrap_or(0.0) + s);
        }
    }

    let mut timings = query_provider_timings(conn, filter)?;

    let grand_tokens: i64 = raw_providers.iter().map(|row| row.total_tokens).sum();
    let total_input: i64 = raw_providers.iter().map(|row| row.input_tokens).sum();
    let total_cache_read: i64 = raw_providers.iter().map(|row| row.cache_read_tokens).sum();
    let total_cache_creation: i64 = raw_providers
        .iter()
        .map(|row| row.cache_creation_tokens)
        .sum();
    let total_calls: i64 = raw_providers.iter().map(|row| row.call_count).sum();
    let has_total_cost = raw_providers.iter().any(|row| row.cost.is_some());
    let total_cost = has_total_cost.then(|| raw_providers.iter().filter_map(|row| row.cost).sum());
    let has_total_savings = raw_providers
        .iter()
        .any(|row| row.cache_savings_usd.is_some());
    let total_cache_savings = has_total_savings.then(|| {
        raw_providers
            .iter()
            .filter_map(|row| row.cache_savings_usd)
            .sum()
    });

    let grand_non_cache: i64 = raw_providers
        .iter()
        .map(|row| {
            non_cache_tokens(
                row.total_tokens,
                row.cache_read_tokens,
                row.cache_creation_tokens,
            )
        })
        .sum();
    let mut by_provider: Vec<ProviderRow> = raw_providers
        .into_iter()
        .map(|raw| {
            let provider_non_cache = non_cache_tokens(
                raw.total_tokens,
                raw.cache_read_tokens,
                raw.cache_creation_tokens,
            );
            let mut model_entries = models_by_provider.remove(&raw.provider).unwrap_or_default();
            model_entries.sort_by(|a, b| {
                cmp_token_rank_desc(
                    basis,
                    a.total_tokens,
                    non_cache_tokens(a.total_tokens, a.cache_read_tokens, a.cache_creation_tokens),
                    b.total_tokens,
                    non_cache_tokens(b.total_tokens, b.cache_read_tokens, b.cache_creation_tokens),
                )
                .then_with(|| a.name.cmp(&b.name))
            });
            let top_models = model_entries
                .into_iter()
                .take(MAX_PROVIDER_TOP_MODELS)
                .map(|item| {
                    let item_non_cache = non_cache_tokens(
                        item.total_tokens,
                        item.cache_read_tokens,
                        item.cache_creation_tokens,
                    );
                    NamedAmount {
                        name: item.name,
                        total_tokens: item.total_tokens,
                        share: token_share(item.total_tokens, raw.total_tokens),
                        cost: item.cost,
                        cache_savings_usd: item.cache_savings_usd,
                        unpriced: item.unpriced,
                        priced_tokens: item.priced_tokens,
                        non_cache_tokens: item_non_cache,
                        non_cache_share: token_share(item_non_cache, provider_non_cache),
                    }
                })
                .collect();

            let mut source_entries = sources_by_provider
                .remove(&raw.provider)
                .unwrap_or_default();
            source_entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let sources = source_entries.into_iter().map(|(src, _)| src).collect();

            let display_name = provider_display_name(&raw.provider);
            let channel = classify_provider_channel(&raw.provider);
            let provider_timing = timings.remove(&raw.provider).unwrap_or_default();
            let cache_hit = cache_hit_rate(
                raw.cache_read_tokens,
                raw.cache_creation_tokens,
                raw.input_tokens,
            );
            ProviderRow {
                provider: raw.provider,
                display_name,
                channel,
                call_count: raw.call_count,
                session_count: raw.session_count,
                model_count: raw.model_count,
                source_count: raw.source_count,
                input_tokens: raw.input_tokens,
                output_tokens: raw.output_tokens,
                cache_read_tokens: raw.cache_read_tokens,
                cache_creation_tokens: raw.cache_creation_tokens,
                reasoning_tokens: raw.reasoning_tokens,
                total_tokens: raw.total_tokens,
                share: token_share(raw.total_tokens, grand_tokens),
                non_cache_tokens: provider_non_cache,
                non_cache_share: token_share(provider_non_cache, grand_non_cache),
                cost: raw.cost,
                cache_savings_usd: raw.cache_savings_usd,
                unpriced: raw.unpriced,
                cache_hit_rate: cache_hit,
                timing: provider_timing.timing,
                speed_hist: provider_timing.speed_hist,
                top_models,
                sources,
            }
        })
        .collect();

    by_provider.sort_by(|a, b| {
        cmp_token_rank_desc(
            basis,
            a.total_tokens,
            a.non_cache_tokens,
            b.total_tokens,
            b.non_cache_tokens,
        )
        .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let unpriced_count = by_provider.iter().filter(|row| row.unpriced).count() as u32;
    let channels = build_channel_summaries(&by_provider, grand_tokens);

    Ok(ProviderAnalyticsDto {
        summary: ProviderSummary {
            provider_count: by_provider.len() as u32,
            call_count: total_calls,
            session_count,
            total_tokens: grand_tokens,
            non_cache_tokens: grand_non_cache,
            cost: total_cost,
            cache_savings_usd: total_cache_savings,
            unpriced_count,
            cache_hit_rate: cache_hit_rate(total_cache_read, total_cache_creation, total_input),
            channels,
        },
        by_provider,
        trend: trend_map.into_values().collect(),
    })
}

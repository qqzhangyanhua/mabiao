//! 零排序流式聚合引擎：直接顺序扫描 `usage_rollup` / `usage_records` 并在 Rust 中用
//! `crates/pricing` 哈希聚合，避免 SQLite 因缺少 HashAggregate 对数万行宽表反复临时排序与 4 路 JOIN。

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use pricing::{
    apply_entry_preaggregated, CostAttribution, CostSource, PreaggregatedUsage, PriceEntry,
    PriceIndex, PriceTable,
};
use rusqlite::{params_from_iter, Connection};

use crate::domain::{
    cmp_token_rank_desc, non_cache_tokens, token_share, CursorUsageEvent, Filter, NamedAmount,
    OverviewCostBreakdown, OverviewCostSources, OverviewDto, ProjectUsageRow, SeriesPoint,
    SessionRow, Source, TokenDisplayBasis,
};
use crate::rollup_source::rollup_source;
use crate::rollup_split::rollup_plan;

use super::session_timing::SessionTimingQuery;

/// 对 `(model, provider)` 查价结果的零分配小缓存：典型库内组合只有 10–40 个，
/// 直接借用 SQLite 行缓冲 `&str` 命中缓存，单行查价耗时约 15 ns。
pub(crate) struct FastPriceLookup<'a> {
    index: PriceIndex<'a>,
    small: Vec<(String, String, Option<&'a PriceEntry>)>,
    large: Option<HashMap<(String, String), Option<&'a PriceEntry>>>,
}

impl<'a> FastPriceLookup<'a> {
    pub(crate) fn new(prices: &'a PriceTable) -> Self {
        Self {
            index: PriceIndex::new(prices),
            small: Vec::with_capacity(32),
            large: None,
        }
    }

    #[inline]
    pub(crate) fn get(&mut self, model: &str, provider: &str) -> Option<&'a PriceEntry> {
        if let Some(map) = self.large.as_ref() {
            if let Some(&entry) = map.get(&(model.to_owned(), provider.to_owned())) {
                return entry;
            }
        } else {
            for (m, p, entry) in &self.small {
                if m == model && p == provider {
                    return *entry;
                }
            }
        }
        let resolved = self.index.lookup(model, provider);
        if let Some(map) = self.large.as_mut() {
            map.insert((model.to_owned(), provider.to_owned()), resolved);
        } else if self.small.len() < 64 {
            self.small
                .push((model.to_owned(), provider.to_owned(), resolved));
        } else {
            let mut map = HashMap::with_capacity(128);
            for (m, p, e) in self.small.drain(..) {
                map.insert((m, p), e);
            }
            map.insert((model.to_owned(), provider.to_owned()), resolved);
            self.large = Some(map);
        }
        resolved
    }
}

#[derive(Default)]
pub(crate) struct OverviewAcc {
    pub total_tokens: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub cost: Option<f64>,
    pub cache_savings_usd: Option<f64>,
    pub unpriced_records: i64,
    pub cost_input: Option<f64>,
    pub cost_output: Option<f64>,
    pub cost_cache_read: Option<f64>,
    pub cost_cache_creation: Option<f64>,
    pub source_native: Option<f64>,
    pub source_user: Option<f64>,
    pub source_snapshot: Option<f64>,
    pub speed_premium_usd: f64,
    pub speed_tier_unmet: bool,
    pub sessions: HashMap<String, HashSet<String>>,
}

impl OverviewAcc {
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_row(
        &mut self,
        source: &str,
        session_id: &str,
        total_tokens: i64,
        input_tokens: i64,
        output_tokens: i64,
        cache_read_tokens: i64,
        cache_creation_tokens: i64,
        reasoning_tokens: i64,
        record_count: i64,
        attr: &CostAttribution,
    ) {
        self.total_tokens += total_tokens;
        self.input_tokens += input_tokens;
        self.output_tokens += output_tokens;
        self.cache_read_tokens += cache_read_tokens;
        self.cache_creation_tokens += cache_creation_tokens;
        self.reasoning_tokens += reasoning_tokens;
        if let Some(set) = self.sessions.get_mut(source) {
            if !set.contains(session_id) {
                set.insert(session_id.to_owned());
            }
        } else {
            let mut set = HashSet::with_capacity(16);
            set.insert(session_id.to_owned());
            self.sessions.insert(source.to_owned(), set);
        }
        add_opt(&mut self.cost, attr.derived.amount);
        add_opt(&mut self.cache_savings_usd, attr.derived.cache_savings_usd);
        if attr.derived.unpriced {
            self.unpriced_records += record_count;
        }
        add_opt(&mut self.cost_input, attr.input);
        add_opt(&mut self.cost_output, attr.output);
        add_opt(&mut self.cost_cache_read, attr.cache_read);
        add_opt(&mut self.cost_cache_creation, attr.cache_creation);
        if let Some(amount) = attr.derived.amount {
            match attr.derived.cost_source {
                CostSource::Native => add_opt(&mut self.source_native, Some(amount)),
                CostSource::User => add_opt(&mut self.source_user, Some(amount)),
                CostSource::Snapshot => add_opt(&mut self.source_snapshot, Some(amount)),
                CostSource::None => {}
            }
        }
        self.speed_premium_usd += attr.derived.speed_premium_usd;
        if attr.derived.speed_tier_unmet {
            self.speed_tier_unmet = true;
        }
    }

    pub(crate) fn finish(self) -> OverviewDto {
        let session_count: i64 = self.sessions.values().map(|s| s.len() as i64).sum();
        OverviewDto {
            total_tokens: self.total_tokens,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            cache_read_tokens: self.cache_read_tokens,
            cache_creation_tokens: self.cache_creation_tokens,
            reasoning_tokens: self.reasoning_tokens,
            non_cache_tokens: non_cache_tokens(
                self.total_tokens,
                self.cache_read_tokens,
                self.cache_creation_tokens,
            ),
            session_count,
            cost: self.cost,
            cache_savings_usd: self.cache_savings_usd,
            unpriced: self.unpriced_records > 0,
            cost_breakdown: OverviewCostBreakdown {
                input: self.cost_input,
                output: self.cost_output,
                cache_read: self.cost_cache_read,
                cache_creation: self.cost_cache_creation,
            },
            cost_sources: OverviewCostSources {
                native: self.source_native,
                user: self.source_user,
                snapshot: self.source_snapshot,
                unpriced_records: self.unpriced_records,
            },
            speed_premium_usd: self.speed_premium_usd,
            speed_tier_unmet: self.speed_tier_unmet,
        }
    }
}

#[derive(Default)]
pub(crate) struct BreakdownAcc {
    pub total_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub cost: Option<f64>,
    pub cache_savings_usd: Option<f64>,
    pub unpriced_count: i64,
    pub priced_tokens: i64,
}

impl BreakdownAcc {
    #[inline]
    pub(crate) fn add(
        &mut self,
        total_tokens: i64,
        cache_read_tokens: i64,
        cache_creation_tokens: i64,
        record_count: i64,
        attr: &CostAttribution,
    ) {
        self.total_tokens += total_tokens;
        self.cache_read_tokens += cache_read_tokens;
        self.cache_creation_tokens += cache_creation_tokens;
        add_opt(&mut self.cost, attr.derived.amount);
        add_opt(&mut self.cache_savings_usd, attr.derived.cache_savings_usd);
        if attr.derived.unpriced {
            self.unpriced_count += record_count;
        } else {
            self.priced_tokens += total_tokens;
        }
    }
}

#[derive(Default)]
struct TrendAcc {
    total_tokens: i64,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    reasoning_tokens: i64,
    cost: Option<f64>,
    cache_savings_usd: Option<f64>,
}

#[derive(Default)]
struct SessionAcc {
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    started_at: String,
    ended_at: String,
    project_key: Option<String>,
    model_key: Option<String>,
    file_key: Option<String>,
    cost: Option<f64>,
    unpriced: bool,
}

#[inline]
fn add_opt(slot: &mut Option<f64>, val: Option<f64>) {
    if let Some(v) = val {
        *slot = Some(slot.unwrap_or(0.0) + v);
    }
}

fn unwrap_latest_key(key: Option<String>) -> String {
    match key {
        Some(raw) => match raw.find('\x1f') {
            Some(pos) => raw[pos + 1..].to_string(),
            None => raw,
        },
        None => String::new(),
    }
}

fn update_max_key(slot: &mut Option<String>, at: &str, val: &str) {
    if val.is_empty() {
        return;
    }
    let better = match slot.as_deref() {
        None => true,
        Some(cur) => match cur.find('\x1f') {
            Some(pos) => (at, val) > (&cur[..pos], &cur[pos + 1..]),
            None => true,
        },
    };
    if better {
        let mut combined = String::with_capacity(at.len() + 1 + val.len());
        combined.push_str(at);
        combined.push('\x1f');
        combined.push_str(val);
        *slot = Some(combined);
    }
}

fn update_max_raw_key(slot: &mut Option<String>, raw: Option<&str>) {
    let Some(val) = raw else {
        return;
    };
    if slot.as_deref().is_none_or(|cur| val > cur) {
        *slot = Some(val.to_owned());
    }
}

fn bucket_for_grain<'a>(
    grain: &str,
    day: &'a str,
    first_at: &'a str,
    week_cache: &'a mut HashMap<String, String>,
) -> &'a str {
    match grain {
        "hour" => first_at.get(..13).unwrap_or(first_at),
        "month" => day.get(..7).unwrap_or(day),
        "week" => {
            if !week_cache.contains_key(day) {
                let formatted = NaiveDate::parse_from_str(day, "%Y-%m-%d")
                    .map(|d| {
                        let iso = d.iso_week();
                        format!("{:04}-W{:02}", iso.year(), iso.week())
                    })
                    .unwrap_or_else(|_| day.to_owned());
                week_cache.insert(day.to_owned(), formatted);
            }
            week_cache.get(day).map(String::as_str).unwrap_or(day)
        }
        _ => day,
    }
}

/// 把一组 `BreakdownAcc` 整理为排好序的 `Vec<NamedAmount>`。
pub(crate) fn finish_breakdown(
    raw: Vec<(String, BreakdownAcc)>,
    dimension: &str,
    basis: TokenDisplayBasis,
) -> Vec<NamedAmount> {
    let grand: i64 = raw.iter().map(|(_, acc)| acc.total_tokens).sum();
    let grand_non_cache: i64 = raw
        .iter()
        .map(|(_, acc)| {
            non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            )
        })
        .sum();
    let mut rows: Vec<NamedAmount> = raw
        .into_iter()
        .map(|(name, acc)| {
            let non_cache = non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            );
            let display = if dimension == "application" {
                Source::parse(&name)
                    .map(|s| s.application_name().to_string())
                    .unwrap_or(name)
            } else if name.is_empty() {
                "（未标注）".to_string()
            } else {
                name
            };
            NamedAmount {
                name: display,
                total_tokens: acc.total_tokens,
                share: token_share(acc.total_tokens, grand),
                cost: acc.cost,
                cache_savings_usd: acc.cache_savings_usd,
                unpriced: acc.unpriced_count > 0,
                priced_tokens: acc.priced_tokens,
                non_cache_tokens: non_cache,
                non_cache_share: token_share(non_cache, grand_non_cache),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        cmp_token_rank_desc(
            basis,
            a.total_tokens,
            a.non_cache_tokens,
            b.total_tokens,
            b.non_cache_tokens,
        )
        .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

/// 零排序单趟 `lifetime_cost`：顺序流式读 `usage_rollup`，在 Rust 按 `(model, provider, service_tier, has_native)` 折叠后计价。
pub(crate) fn lifetime_cost_fast(
    conn: &Connection,
    prices: &PriceTable,
) -> Result<(Option<f64>, bool), String> {
    if !crate::store::rollup_is_ready(conn) {
        // 预聚合尚未就绪时直接走明细流式计价（同样零排序、零临时表）。
        return lifetime_cost_raw_fast(conn, prices);
    }
    let mut lookup = FastPriceLookup::new(prices);
    let mut stmt = conn
        .prepare_cached(
            "SELECT model, provider, service_tier, has_native,
                    input_tokens, input_tokens_above_200k,
                    output_tokens, output_tokens_above_200k,
                    cache_read_tokens, cache_read_tokens_above_200k,
                    cache_creation_tokens, cache_creation_tokens_above_200k,
                    cache_creation_1h_tokens, cache_creation_1h_tokens_above_200k,
                    native_cost
             FROM usage_rollup",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut total_cost: Option<f64> = None;
    let mut unpriced = false;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let has_native: i64 = row.get(3).map_err(|e| e.to_string())?;
        if has_native != 0 {
            let native: f64 = row.get(14).map_err(|e| e.to_string())?;
            add_opt(&mut total_cost, Some(native));
            continue;
        }
        let model = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let Some(entry) = lookup.get(model, provider) else {
            unpriced = true;
            continue;
        };
        let service_tier = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let usage = PreaggregatedUsage {
            input_tokens: row.get(4).map_err(|e| e.to_string())?,
            input_tokens_above_200k: row.get(5).map_err(|e| e.to_string())?,
            output_tokens: row.get(6).map_err(|e| e.to_string())?,
            output_tokens_above_200k: row.get(7).map_err(|e| e.to_string())?,
            cache_read_tokens: row.get(8).map_err(|e| e.to_string())?,
            cache_read_tokens_above_200k: row.get(9).map_err(|e| e.to_string())?,
            cache_creation_tokens: row.get(10).map_err(|e| e.to_string())?,
            cache_creation_tokens_above_200k: row.get(11).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens: row.get(12).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens_above_200k: row.get(13).map_err(|e| e.to_string())?,
            native_cost: None,
            service_tier,
        };
        let attr = apply_entry_preaggregated(&usage, Some(entry));
        add_opt(&mut total_cost, attr.derived.amount);
    }
    Ok((total_cost, unpriced))
}

fn lifetime_cost_raw_fast(
    conn: &Connection,
    prices: &PriceTable,
) -> Result<(Option<f64>, bool), String> {
    let mut lookup = FastPriceLookup::new(prices);
    let mut stmt = conn
        .prepare_cached(
            "SELECT model, provider, service_tier, native_cost,
                    input_tokens, output_tokens, cache_read_tokens,
                    cache_creation_tokens, cache_creation_1h_tokens
             FROM usage_records",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut total_cost: Option<f64> = None;
    let mut unpriced = false;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let native_cost: Option<f64> = row.get(3).map_err(|e| e.to_string())?;
        if let Some(native) = native_cost {
            add_opt(&mut total_cost, Some(native));
            continue;
        }
        let model = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let Some(entry) = lookup.get(model, provider) else {
            unpriced = true;
            continue;
        };
        let service_tier = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let usage = pricing::PricedUsage {
            model,
            provider,
            input_tokens: row.get(4).map_err(|e| e.to_string())?,
            output_tokens: row.get(5).map_err(|e| e.to_string())?,
            cache_read_tokens: row.get(6).map_err(|e| e.to_string())?,
            cache_creation_tokens: row.get(7).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens: row.get(8).map_err(|e| e.to_string())?,
            native_cost: None,
            service_tier,
        };
        let attr = pricing::apply_entry_attribution(&usage, Some(entry));
        add_opt(&mut total_cost, attr.derived.amount);
    }
    Ok((total_cost, unpriced))
}

/// 零排序单趟 `overview`（复用调用方已建好的 `FastPriceLookup`）。
pub(crate) fn stream_overview(
    conn: &Connection,
    filter: &Filter,
    lookup: &mut FastPriceLookup<'_>,
) -> Result<OverviewDto, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    let sql = format!(
        "SELECT d.source, d.session_id, d.model, d.provider, d.service_tier, d.has_native,
                d.input_tokens, d.input_tokens_above_200k,
                d.output_tokens, d.output_tokens_above_200k,
                d.cache_read_tokens, d.cache_read_tokens_above_200k,
                d.cache_creation_tokens, d.cache_creation_tokens_above_200k,
                d.cache_creation_1h_tokens, d.cache_creation_1h_tokens_above_200k,
                d.reasoning_tokens, d.total_tokens, d.native_cost, d.record_count
         FROM ({}) d",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(inner.params.iter()))
        .map_err(|e| e.to_string())?;
    let mut acc = OverviewAcc::default();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let source = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let session_id = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let model = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(3)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let service_tier = row
            .get_ref(4)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let has_native: i64 = row.get(5).map_err(|e| e.to_string())?;
        let input_tokens: i64 = row.get(6).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(8).map_err(|e| e.to_string())?;
        let cache_read_tokens: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cache_creation_tokens: i64 = row.get(12).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(16).map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(17).map_err(|e| e.to_string())?;
        let native_raw: f64 = row.get(18).map_err(|e| e.to_string())?;
        let record_count: i64 = row.get(19).map_err(|e| e.to_string())?;
        let entry = lookup.get(model, provider);
        let usage = PreaggregatedUsage {
            input_tokens,
            input_tokens_above_200k: row.get(7).map_err(|e| e.to_string())?,
            output_tokens,
            output_tokens_above_200k: row.get(9).map_err(|e| e.to_string())?,
            cache_read_tokens,
            cache_read_tokens_above_200k: row.get(11).map_err(|e| e.to_string())?,
            cache_creation_tokens,
            cache_creation_tokens_above_200k: row.get(13).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens: row.get(14).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens_above_200k: row.get(15).map_err(|e| e.to_string())?,
            native_cost: (has_native != 0).then_some(native_raw),
            service_tier,
        };
        let attr = apply_entry_preaggregated(&usage, entry);
        acc.add_row(
            source,
            session_id,
            total_tokens,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            reasoning_tokens,
            record_count,
            &attr,
        );
    }
    Ok(acc.finish())
}

/// 零排序单趟 `trend`（供 `heatmap` 等复用同一 `FastPriceLookup`）。
pub(crate) fn stream_trend_with_cursor(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    lookup: &mut FastPriceLookup<'_>,
    grain: &str,
    cursor_events: &[CursorUsageEvent],
) -> Result<Vec<SeriesPoint>, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some(grain),
        ),
        filter,
    );
    let sql = format!(
        "SELECT d.day, d.first_at, d.model, d.provider, d.service_tier, d.has_native,
                d.input_tokens, d.input_tokens_above_200k,
                d.output_tokens, d.output_tokens_above_200k,
                d.cache_read_tokens, d.cache_read_tokens_above_200k,
                d.cache_creation_tokens, d.cache_creation_tokens_above_200k,
                d.cache_creation_1h_tokens, d.cache_creation_1h_tokens_above_200k,
                d.reasoning_tokens, d.total_tokens, d.native_cost
         FROM ({}) d",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(inner.params.iter()))
        .map_err(|e| e.to_string())?;
    let mut buckets: HashMap<String, TrendAcc> = HashMap::with_capacity(256);
    let mut week_cache: HashMap<String, String> = HashMap::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let day = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let first_at = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let model = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(3)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let service_tier = row
            .get_ref(4)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let has_native: i64 = row.get(5).map_err(|e| e.to_string())?;
        let input_tokens: i64 = row.get(6).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(8).map_err(|e| e.to_string())?;
        let cache_read_tokens: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cache_creation_tokens: i64 = row.get(12).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(16).map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(17).map_err(|e| e.to_string())?;
        let native_raw: f64 = row.get(18).map_err(|e| e.to_string())?;
        let entry = lookup.get(model, provider);
        let usage = PreaggregatedUsage {
            input_tokens,
            input_tokens_above_200k: row.get(7).map_err(|e| e.to_string())?,
            output_tokens,
            output_tokens_above_200k: row.get(9).map_err(|e| e.to_string())?,
            cache_read_tokens,
            cache_read_tokens_above_200k: row.get(11).map_err(|e| e.to_string())?,
            cache_creation_tokens,
            cache_creation_tokens_above_200k: row.get(13).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens: row.get(14).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens_above_200k: row.get(15).map_err(|e| e.to_string())?,
            native_cost: (has_native != 0).then_some(native_raw),
            service_tier,
        };
        let attr = apply_entry_preaggregated(&usage, entry);
        let bucket = bucket_for_grain(grain, day, first_at, &mut week_cache);
        let acc = if let Some(existing) = buckets.get_mut(bucket) {
            existing
        } else {
            buckets.entry(bucket.to_owned()).or_default()
        };
        acc.total_tokens += total_tokens;
        acc.input_tokens += input_tokens;
        acc.output_tokens += output_tokens;
        acc.cache_read_tokens += cache_read_tokens;
        acc.cache_creation_tokens += cache_creation_tokens;
        acc.reasoning_tokens += reasoning_tokens;
        add_opt(&mut acc.cost, attr.derived.amount);
        add_opt(&mut acc.cache_savings_usd, attr.derived.cache_savings_usd);
    }
    let mut ordered: Vec<(String, TrendAcc)> = buckets.into_iter().collect();
    ordered.sort_by(|a, b| a.0.cmp(&b.0));
    let points: Vec<SeriesPoint> = ordered
        .into_iter()
        .map(|(bucket, acc)| SeriesPoint {
            bucket,
            total_tokens: acc.total_tokens,
            input_tokens: acc.input_tokens,
            output_tokens: acc.output_tokens,
            cache_read_tokens: acc.cache_read_tokens,
            cache_creation_tokens: acc.cache_creation_tokens,
            reasoning_tokens: acc.reasoning_tokens,
            cost: acc.cost,
            cache_savings_usd: acc.cache_savings_usd,
            non_cache_tokens: non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            ),
        })
        .collect();
    Ok(crate::cursor_overlay::attach_cursor_trend(
        points,
        cursor_events,
        prices,
        grain,
    ))
}

pub(crate) struct OverviewPrimaryBundle {
    pub overview: OverviewDto,
    pub trend: Vec<SeriesPoint>,
    pub models: Vec<NamedAmount>,
    pub projects: Vec<NamedAmount>,
    pub sessions: Vec<SessionRow>,
}

/// 概览主筛选区间的单趟流式聚合：一次扫描同时产出 `overview`、`trend`、`models`、`projects` 与 `top_sessions`。
#[allow(clippy::too_many_arguments)]
pub(crate) fn stream_overview_primary(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    lookup: &mut FastPriceLookup<'_>,
    grain: &str,
    basis: TokenDisplayBasis,
    sessions_limit: usize,
    trend_cursor_events: &[CursorUsageEvent],
) -> Result<OverviewPrimaryBundle, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some(grain),
        ),
        filter,
    );
    let sql = format!(
        "SELECT d.day, d.source, d.model, d.provider, d.project, d.service_tier, d.session_id,
                d.has_native, d.input_tokens, d.input_tokens_above_200k,
                d.output_tokens, d.output_tokens_above_200k,
                d.cache_read_tokens, d.cache_read_tokens_above_200k,
                d.cache_creation_tokens, d.cache_creation_tokens_above_200k,
                d.cache_creation_1h_tokens, d.cache_creation_1h_tokens_above_200k,
                d.reasoning_tokens, d.total_tokens, d.native_cost, d.record_count,
                d.first_at, d.last_at, d.file_key
         FROM ({}) d",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(inner.params.iter()))
        .map_err(|e| e.to_string())?;

    let mut overview_acc = OverviewAcc::default();
    let mut trend_map: HashMap<String, TrendAcc> = HashMap::with_capacity(256);
    let mut model_map: HashMap<String, BreakdownAcc> = HashMap::with_capacity(32);
    let mut project_map: HashMap<String, BreakdownAcc> = HashMap::with_capacity(32);
    let mut session_map: HashMap<String, HashMap<String, SessionAcc>> = HashMap::with_capacity(8);
    let mut week_cache: HashMap<String, String> = HashMap::new();

    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let day = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let source = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let model = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(3)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let project = row
            .get_ref(4)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let service_tier = row
            .get_ref(5)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let session_id = row
            .get_ref(6)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let has_native: i64 = row.get(7).map_err(|e| e.to_string())?;
        let input_tokens: i64 = row.get(8).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cache_read_tokens: i64 = row.get(12).map_err(|e| e.to_string())?;
        let cache_creation_tokens: i64 = row.get(14).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(18).map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(19).map_err(|e| e.to_string())?;
        let native_raw: f64 = row.get(20).map_err(|e| e.to_string())?;
        let record_count: i64 = row.get(21).map_err(|e| e.to_string())?;
        let first_at = row
            .get_ref(22)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let last_at = row
            .get_ref(23)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let file_key = row
            .get_ref(24)
            .and_then(|v| Ok(v.as_str_or_null()?))
            .map_err(|e| e.to_string())?;

        let entry = lookup.get(model, provider);
        let usage = PreaggregatedUsage {
            input_tokens,
            input_tokens_above_200k: row.get(9).map_err(|e| e.to_string())?,
            output_tokens,
            output_tokens_above_200k: row.get(11).map_err(|e| e.to_string())?,
            cache_read_tokens,
            cache_read_tokens_above_200k: row.get(13).map_err(|e| e.to_string())?,
            cache_creation_tokens,
            cache_creation_tokens_above_200k: row.get(15).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens: row.get(16).map_err(|e| e.to_string())?,
            cache_creation_1h_tokens_above_200k: row.get(17).map_err(|e| e.to_string())?,
            native_cost: (has_native != 0).then_some(native_raw),
            service_tier,
        };
        let attr = apply_entry_preaggregated(&usage, entry);

        // 1. overview
        overview_acc.add_row(
            source,
            session_id,
            total_tokens,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            reasoning_tokens,
            record_count,
            &attr,
        );

        // 2. trend
        let bucket = bucket_for_grain(grain, day, first_at, &mut week_cache);
        let t_acc = if let Some(existing) = trend_map.get_mut(bucket) {
            existing
        } else {
            trend_map.entry(bucket.to_owned()).or_default()
        };
        t_acc.total_tokens += total_tokens;
        t_acc.input_tokens += input_tokens;
        t_acc.output_tokens += output_tokens;
        t_acc.cache_read_tokens += cache_read_tokens;
        t_acc.cache_creation_tokens += cache_creation_tokens;
        t_acc.reasoning_tokens += reasoning_tokens;
        add_opt(&mut t_acc.cost, attr.derived.amount);
        add_opt(&mut t_acc.cache_savings_usd, attr.derived.cache_savings_usd);

        // 3. models breakdown
        let m_acc = if let Some(existing) = model_map.get_mut(model) {
            existing
        } else {
            model_map.entry(model.to_owned()).or_default()
        };
        m_acc.add(
            total_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            record_count,
            &attr,
        );

        // 4. projects breakdown
        let p_acc = if let Some(existing) = project_map.get_mut(project) {
            existing
        } else {
            project_map.entry(project.to_owned()).or_default()
        };
        p_acc.add(
            total_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            record_count,
            &attr,
        );

        // 5. sessions（按 source -> session_id 两级借用查找，零热循环 String 分配）
        if sessions_limit > 0 {
            let by_session = if let Some(map) = session_map.get_mut(source) {
                map
            } else {
                session_map
                    .entry(source.to_owned())
                    .or_insert_with(|| HashMap::with_capacity(64))
            };
            let s_acc = if let Some(acc) = by_session.get_mut(session_id) {
                acc
            } else {
                by_session.entry(session_id.to_owned()).or_default()
            };
            s_acc.total_tokens += total_tokens;
            s_acc.cache_read_tokens += cache_read_tokens;
            s_acc.cache_creation_tokens += cache_creation_tokens;
            if s_acc.started_at.is_empty() || first_at < s_acc.started_at.as_str() {
                s_acc.started_at.clear();
                s_acc.started_at.push_str(first_at);
            }
            if s_acc.ended_at.is_empty() || last_at > s_acc.ended_at.as_str() {
                s_acc.ended_at.clear();
                s_acc.ended_at.push_str(last_at);
            }
            update_max_key(&mut s_acc.project_key, last_at, project);
            update_max_key(&mut s_acc.model_key, last_at, model);
            update_max_raw_key(&mut s_acc.file_key, file_key);
            add_opt(&mut s_acc.cost, attr.derived.amount);
            if attr.derived.unpriced {
                s_acc.unpriced = true;
            }
        }
    }

    let overview = overview_acc.finish();

    let mut trend_ordered: Vec<(String, TrendAcc)> = trend_map.into_iter().collect();
    trend_ordered.sort_by(|a, b| a.0.cmp(&b.0));
    let trend_points: Vec<SeriesPoint> = trend_ordered
        .into_iter()
        .map(|(bucket, acc)| SeriesPoint {
            bucket,
            total_tokens: acc.total_tokens,
            input_tokens: acc.input_tokens,
            output_tokens: acc.output_tokens,
            cache_read_tokens: acc.cache_read_tokens,
            cache_creation_tokens: acc.cache_creation_tokens,
            reasoning_tokens: acc.reasoning_tokens,
            cost: acc.cost,
            cache_savings_usd: acc.cache_savings_usd,
            non_cache_tokens: non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            ),
        })
        .collect();
    let trend = crate::cursor_overlay::attach_cursor_trend(
        trend_points,
        trend_cursor_events,
        prices,
        grain,
    );

    let models = finish_breakdown(model_map.into_iter().collect(), "model", basis);
    let projects = crate::cursor_overlay::attach_cursor_project_breakdown(
        finish_breakdown(project_map.into_iter().collect(), "project", basis),
        trend_cursor_events,
        prices,
        basis,
    );

    let mut sessions = if sessions_limit > 0 {
        let mut list: Vec<SessionRow> = session_map
            .into_iter()
            .flat_map(|(source, by_session)| {
                by_session.into_iter().map(move |(session_id, acc)| {
                    let non_cache = non_cache_tokens(
                        acc.total_tokens,
                        acc.cache_read_tokens,
                        acc.cache_creation_tokens,
                    );
                    SessionRow {
                        source: source.clone(),
                        session_id,
                        total_tokens: acc.total_tokens,
                        started_at: acc.started_at,
                        ended_at: acc.ended_at,
                        project: unwrap_latest_key(acc.project_key),
                        model: unwrap_latest_key(acc.model_key),
                        source_file: unwrap_latest_key(acc.file_key),
                        cost: acc.cost,
                        unpriced: acc.unpriced,
                        non_cache_tokens: non_cache,
                        timing: Default::default(),
                    }
                })
            })
            .collect();
        list.sort_by(|a, b| {
            cmp_token_rank_desc(
                basis,
                a.total_tokens,
                a.non_cache_tokens,
                b.total_tokens,
                b.non_cache_tokens,
            )
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.session_id.cmp(&b.session_id))
        });
        list.truncate(sessions_limit);
        list
    } else {
        Vec::new()
    };

    if !sessions.is_empty() {
        let keys: Vec<(String, String)> = sessions
            .iter()
            .map(|row| (row.source.clone(), row.session_id.clone()))
            .collect();
        let mut timings = SessionTimingQuery::load_batch(conn, filter, &keys)?;
        for row in &mut sessions {
            if let Some(timing) = timings.remove(&(row.source.clone(), row.session_id.clone())) {
                row.timing = timing;
            }
        }
    }

    Ok(OverviewPrimaryBundle {
        overview,
        trend,
        models,
        projects,
        sessions,
    })
}

pub(crate) type ProjectUsageAccMap =
    HashMap<String, (i64, HashMap<String, HashSet<String>>, Option<f64>)>;

/// 从单趟扫描里构造 `Vec<ProjectUsageRow>`（供报告 Wrapped 复用）。
pub(crate) fn finish_project_usage_rows(raw: ProjectUsageAccMap) -> Vec<ProjectUsageRow> {
    let mut rows: Vec<ProjectUsageRow> = raw
        .into_iter()
        .map(|(project, (total_tokens, sessions, cost))| {
            let session_count: i64 = sessions.values().map(|s| s.len() as i64).sum();
            ProjectUsageRow {
                project,
                total_tokens,
                session_count,
                cost,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.total_tokens
            .cmp(&a.total_tokens)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.project.cmp(&b.project))
    });
    rows
}

/// 辅助函数：单趟统计 Cursor 账号事件在热力图/趋势等场景下与主筛选是否等价。
pub(crate) fn filter_matches_day_trend(a: &Filter, b: &Filter, grain: &str) -> bool {
    grain == "day" && a == b
}

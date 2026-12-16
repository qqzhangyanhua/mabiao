//! 消耗记录的内存聚合预言机，只给 parity / 查询测试用。
//! 生产查询不得引用本模块。

use std::collections::BTreeMap;

#[path = "aggregate_report.rs"]
mod report;

pub(crate) use report::{
    annual_activity, golden_moment_summary, late_night_summary, local_day_activity,
    marathon_session_summary, weekday_hour_matrix,
};

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

use crate::billing_window;
use crate::cost::{derive_cost, finish_unpriced_groups, overview_costs, UnpricedGroupAcc};
use crate::domain::{
    cache_hit_rate, call_latency_metrics, cmp_token_rank_desc, non_cache_tokens, token_share,
    ApplicationAnalyticsDto, ApplicationEfficiency, ApplicationTrendPoint, BillingWindowsDto,
    DerivedCost, EfficiencyMetrics, Filter, FilterOptions, ModelLatencyAccumulator,
    ModelLatencyBenchmark, NamedAmount, OverviewCostBreakdown, OverviewCostSources, OverviewDto,
    PriceTable, ProjectApplicationRow, ProjectUsageRow, SeriesPoint, SessionLatencyAccumulator,
    SessionRow, SpeedGroup, TokenDisplayBasis, TurnRow, UnpricedGroupDto, UsageRecord,
    WorkTimelineDto,
};
use crate::work_timeline::assign_latest;

pub(crate) fn matches_filter(record: &UsageRecord, filter: &Filter) -> bool {
    if let Some(from) = &filter.from {
        if record.occurred_at.as_str() < from.as_str() {
            return false;
        }
    }
    if let Some(to) = &filter.to {
        if record.occurred_at.as_str() > to.as_str() {
            return false;
        }
    }
    if !filter.sources.is_empty() && !filter.sources.iter().any(|s| s == record.source.as_str()) {
        return false;
    }
    if !filter.models.is_empty() && !filter.models.iter().any(|m| m == &record.model) {
        return false;
    }
    if !filter.projects.is_empty()
        && !filter
            .projects
            .iter()
            .any(|p| p == &crate::canonical_project::canonical_project(&record.project))
    {
        return false;
    }
    if !filter.providers.is_empty() && !filter.providers.iter().any(|p| p == &record.provider) {
        return false;
    }
    true
}

pub(crate) fn apply_filter<'a>(
    records: &'a [UsageRecord],
    filter: &Filter,
) -> Vec<&'a UsageRecord> {
    records
        .iter()
        .filter(|r| matches_filter(r, filter))
        .collect()
}

pub(crate) fn overview(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
) -> OverviewDto {
    let filtered = apply_filter(records, filter);
    let mut sessions = std::collections::BTreeSet::new();
    let mut dto = OverviewDto {
        total_tokens: 0,
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        session_count: 0,
        cost: None,
        cache_savings_usd: None,
        unpriced: false,
        cost_breakdown: OverviewCostBreakdown::default(),
        cost_sources: OverviewCostSources::default(),
        speed_premium_usd: 0.0,
        speed_tier_unmet: false,
        non_cache_tokens: 0,
    };
    for record in &filtered {
        dto.total_tokens += record.total_tokens;
        dto.input_tokens += record.input_tokens;
        dto.output_tokens += record.output_tokens;
        dto.cache_read_tokens += record.cache_read_tokens;
        dto.cache_creation_tokens += record.cache_creation_tokens;
        dto.reasoning_tokens += record.reasoning_tokens;
        sessions.insert((
            record.source.as_str().to_string(),
            record.session_id.clone(),
        ));
    }
    dto.session_count = sessions.len() as i64;
    dto.non_cache_tokens = non_cache_tokens(
        dto.total_tokens,
        dto.cache_read_tokens,
        dto.cache_creation_tokens,
    );
    let rolled = overview_costs(&filtered, prices);
    dto.cost = rolled.cost;
    dto.cache_savings_usd = rolled.cache_savings_usd;
    dto.unpriced = rolled.unpriced;
    dto.cost_breakdown = rolled.breakdown;
    dto.cost_sources = rolled.sources;
    dto.speed_premium_usd = rolled.speed_premium_usd;
    dto.speed_tier_unmet = rolled.speed_tier_unmet;
    dto
}

/// 全库未定价诊断。不接筛选，语义与 `query::unpriced_diagnosis` 对齐。
pub(crate) fn unpriced_diagnosis(
    records: &[UsageRecord],
    prices: &PriceTable,
) -> Vec<UnpricedGroupDto> {
    let mut groups: BTreeMap<(String, String), UnpricedGroupAcc> = BTreeMap::new();
    for record in records {
        let derived = derive_cost(record, prices);
        if !derived.unpriced {
            continue;
        }
        let acc = groups
            .entry((record.model.clone(), record.provider.clone()))
            .or_default();
        acc.sources.insert(record.source.as_str().to_string());
        acc.total_tokens += record.total_tokens;
        acc.record_count += 1;
    }
    finish_unpriced_groups(groups, prices)
}

pub(crate) fn billing_windows(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    now: DateTime<Utc>,
) -> BillingWindowsDto {
    let scoped = Filter {
        from: None,
        to: None,
        sources: filter.sources.clone(),
        models: filter.models.clone(),
        projects: filter.projects.clone(),
        providers: filter.providers.clone(),
    };
    // Cursor 账号用量在 query.rs 里从独立表挂进 7 天滚动；内存路径只对照消耗记录。
    billing_window::summarize(apply_filter(records, &scoped), prices, now)
}

pub(crate) fn trend(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
) -> Vec<SeriesPoint> {
    let filtered = apply_filter(records, filter);
    let mut buckets: BTreeMap<String, TrendBucket> = BTreeMap::new();
    for record in filtered {
        let key = bucket_key(&record.occurred_at, grain);
        let entry = buckets.entry(key).or_default();
        entry.total_tokens += record.total_tokens;
        entry.input_tokens += record.input_tokens;
        entry.output_tokens += record.output_tokens;
        entry.cache_read_tokens += record.cache_read_tokens;
        entry.cache_creation_tokens += record.cache_creation_tokens;
        entry.reasoning_tokens += record.reasoning_tokens;
        let derived = derive_cost(record, prices);
        if let Some(amount) = derived.amount {
            entry.cost = Some(entry.cost.unwrap_or(0.0) + amount);
        }
        if let Some(saved) = derived.cache_savings_usd {
            entry.cache_savings_usd = Some(entry.cache_savings_usd.unwrap_or(0.0) + saved);
        }
        if derived.unpriced {
            entry.unpriced = true;
        }
    }
    buckets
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
        .collect()
}

/// 按本地一天中的第几个小时（0–23）跨天汇总 token。与 `query::hour_of_day` 同口径。
pub(crate) fn hour_of_day(records: &[UsageRecord], filter: &Filter) -> [i64; 24] {
    let mut hours = [0i64; 24];
    for record in apply_filter(records, filter) {
        if let Some(hour) = local_hour_of_day(&record.occurred_at) {
            hours[hour as usize] += record.total_tokens;
        }
    }
    hours
}

fn local_hour_of_day(occurred_at: &str) -> Option<u8> {
    Some(
        billing_window::parse_occurred_at(occurred_at)?
            .with_timezone(&Local)
            .hour() as u8,
    )
}

/// 与 `ccusage daily --json` 同构。按本地日历日切，不叠 Cursor 账号用量。
pub(crate) fn ccusage_daily(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
) -> crate::ccusage_export::CcusageDailyJson {
    crate::ccusage_export::from_records(&apply_filter(records, filter), prices)
}

/// 按本地日历日汇总 token。与 `query::tokens_by_local_day` 同口径。
pub(crate) fn tokens_by_local_day(records: &[UsageRecord], filter: &Filter) -> Vec<(String, i64)> {
    let mut days: BTreeMap<String, i64> = BTreeMap::new();
    for record in apply_filter(records, filter) {
        if let Some(date) = local_calendar_day(&record.occurred_at) {
            *days.entry(date).or_default() += record.total_tokens;
        }
    }
    days.into_iter().collect()
}

fn local_calendar_day(occurred_at: &str) -> Option<String> {
    Some(
        billing_window::parse_occurred_at(occurred_at)?
            .with_timezone(&Local)
            .date_naive()
            .format("%Y-%m-%d")
            .to_string(),
    )
}

#[derive(Default)]
struct TrendBucket {
    total_tokens: i64,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    reasoning_tokens: i64,
    cost: Option<f64>,
    cache_savings_usd: Option<f64>,
    unpriced: bool,
}

fn bucket_key(occurred_at: &str, grain: &str) -> String {
    if grain == "hour" {
        return occurred_at.get(0..13).unwrap_or(occurred_at).to_string();
    }
    let date = occurred_at.get(0..10).unwrap_or(occurred_at);
    if grain == "week" {
        if let Ok(parsed) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") {
            let week = parsed.iso_week();
            return format!("{:04}-W{:02}", week.year(), week.week());
        }
    }
    if grain == "month" {
        return date.get(0..7).unwrap_or(date).to_string();
    }
    date.to_string()
}

#[cfg(test)]
pub(crate) fn application_analytics(
    records: &[UsageRecord],
    filter: &Filter,
    grain: &str,
) -> ApplicationAnalyticsDto {
    application_analytics_with_prices(records, filter, &PriceTable::default(), grain)
}

pub(crate) fn application_analytics_with_prices(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
) -> ApplicationAnalyticsDto {
    application_analytics_for_basis(records, filter, prices, grain, TokenDisplayBasis::WithCache)
}

pub(crate) fn application_analytics_for_basis(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    grain: &str,
    basis: TokenDisplayBasis,
) -> ApplicationAnalyticsDto {
    let filtered = apply_filter(records, filter);
    let mut summary = EfficiencyAcc::default();
    let mut applications: BTreeMap<String, EfficiencyAcc> = BTreeMap::new();
    let mut trend: BTreeMap<String, ApplicationTrendPoint> = BTreeMap::new();
    let mut trend_cache: BTreeMap<String, BTreeMap<String, (i64, i64)>> = BTreeMap::new();
    let mut projects: BTreeMap<String, ProjectApplicationRow> = BTreeMap::new();
    let mut project_cache: BTreeMap<String, BTreeMap<String, (i64, i64)>> = BTreeMap::new();

    for record in filtered {
        let source = record.source.as_str().to_string();
        let session = (source.clone(), record.session_id.clone());
        let derived = derive_cost(record, prices);

        summary.add(record, session.clone(), &derived);
        applications
            .entry(source.clone())
            .or_default()
            .add(record, session, &derived);

        let bucket = bucket_key(&record.occurred_at, grain);
        let trend_point = trend
            .entry(bucket.clone())
            .or_insert_with(|| ApplicationTrendPoint {
                bucket,
                total_tokens: 0,
                values: BTreeMap::new(),
                non_cache_tokens: 0,
                non_cache_values: BTreeMap::new(),
            });
        trend_point.total_tokens += record.total_tokens;
        *trend_point.values.entry(source.clone()).or_default() += record.total_tokens;
        let trend_caches = trend_cache.entry(trend_point.bucket.clone()).or_default();
        let source_cache = trend_caches.entry(source.clone()).or_default();
        source_cache.0 += record.cache_read_tokens;
        source_cache.1 += record.cache_creation_tokens;

        let canonical = crate::canonical_project::canonical_project(&record.project);
        let project = if canonical.is_empty() {
            "（未标注）".to_string()
        } else {
            canonical
        };
        let project_row =
            projects
                .entry(project.clone())
                .or_insert_with(|| ProjectApplicationRow {
                    project,
                    total_tokens: 0,
                    values: BTreeMap::new(),
                    non_cache_tokens: 0,
                    non_cache_values: BTreeMap::new(),
                });
        project_row.total_tokens += record.total_tokens;
        *project_row.values.entry(source.clone()).or_default() += record.total_tokens;
        let project_caches = project_cache
            .entry(project_row.project.clone())
            .or_default();
        let source_cache = project_caches.entry(source).or_default();
        source_cache.0 += record.cache_read_tokens;
        source_cache.1 += record.cache_creation_tokens;
    }
    for point in trend.values_mut() {
        let caches = trend_cache.get(&point.bucket);
        fill_grouped_non_cache(
            &mut point.non_cache_tokens,
            &mut point.non_cache_values,
            &point.values,
            caches,
        );
    }
    for row in projects.values_mut() {
        let caches = project_cache.get(&row.project);
        fill_grouped_non_cache(
            &mut row.non_cache_tokens,
            &mut row.non_cache_values,
            &row.values,
            caches,
        );
    }

    let mut by_application: Vec<ApplicationEfficiency> = applications
        .into_iter()
        .filter_map(|(source, acc)| {
            crate::domain::Source::parse(&source).map(|parsed| ApplicationEfficiency {
                source,
                application: parsed.application_name().to_string(),
                metrics: acc.finish(),
            })
        })
        .collect();
    by_application.sort_by(|a, b| {
        cmp_token_rank_desc(
            basis,
            a.metrics.total_tokens,
            a.metrics.non_cache_tokens,
            b.metrics.total_tokens,
            b.metrics.non_cache_tokens,
        )
        .then_with(|| a.application.cmp(&b.application))
    });

    let mut project_rows: Vec<ProjectApplicationRow> = projects.into_values().collect();
    project_rows.sort_by(|a, b| {
        cmp_token_rank_desc(
            basis,
            a.total_tokens,
            a.non_cache_tokens,
            b.total_tokens,
            b.non_cache_tokens,
        )
        .then_with(|| a.project.cmp(&b.project))
    });

    ApplicationAnalyticsDto {
        summary: summary.finish(),
        by_application,
        trend: trend.into_values().collect(),
        projects: project_rows,
    }
}

#[derive(Default)]
struct EfficiencyAcc {
    total_tokens: i64,
    input_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    reasoning_tokens: i64,
    cache_savings_usd: Option<f64>,
    priced_tokens: i64,
    cost: Option<f64>,
    unpriced: bool,
    sessions: std::collections::BTreeSet<(String, String)>,
    speed: SpeedGroup,
}

impl EfficiencyAcc {
    fn add(&mut self, record: &UsageRecord, session: (String, String), derived: &DerivedCost) {
        self.total_tokens += record.total_tokens;
        self.input_tokens += record.input_tokens;
        self.cache_read_tokens += record.cache_read_tokens;
        self.cache_creation_tokens += record.cache_creation_tokens;
        self.reasoning_tokens += record.reasoning_tokens;
        if let Some(saved) = derived.cache_savings_usd {
            self.cache_savings_usd = Some(self.cache_savings_usd.unwrap_or(0.0) + saved);
        }
        if let Some(amount) = derived.amount {
            self.cost = Some(self.cost.unwrap_or(0.0) + amount);
        }
        if derived.unpriced {
            self.unpriced = true;
        } else {
            self.priced_tokens += record.total_tokens;
        }
        self.sessions.insert(session);
        let metrics = call_latency_metrics(
            Some(record.source),
            record.ttft_ms,
            record.decode_ms,
            record.output_tokens,
            record.reasoning_tokens,
        );
        self.speed
            .observe_speed(metrics.tokens_per_second, metrics.speed_absent_reason);
    }

    fn finish(self) -> EfficiencyMetrics {
        let session_count = self.sessions.len() as i64;
        let mut metrics = EfficiencyMetrics {
            total_tokens: self.total_tokens,
            session_count,
            cache_hit_rate: cache_hit_rate(
                self.cache_read_tokens,
                self.cache_creation_tokens,
                self.input_tokens,
            ),
            average_session_tokens: if session_count == 0 {
                None
            } else {
                Some(self.total_tokens as f64 / session_count as f64)
            },
            reasoning_share: ratio(self.reasoning_tokens, self.total_tokens),
            non_cache_tokens: non_cache_tokens(
                self.total_tokens,
                self.cache_read_tokens,
                self.cache_creation_tokens,
            ),
            cache_savings_usd: self.cache_savings_usd,
            priced_tokens: self.priced_tokens,
            cost: self.cost,
            unpriced: self.unpriced,
            speed_hist: Default::default(),
            speed_median: None,
            speed_absent_reason: None,
        };
        metrics.apply_speed(&self.speed);
        metrics
    }
}

fn fill_grouped_non_cache(
    total: &mut i64,
    values: &mut BTreeMap<String, i64>,
    totals: &BTreeMap<String, i64>,
    caches: Option<&BTreeMap<String, (i64, i64)>>,
) {
    values.clear();
    *total = 0;
    for (key, tokens) in totals {
        let (read, creation) = caches
            .and_then(|map| map.get(key))
            .copied()
            .unwrap_or((0, 0));
        let non_cache = non_cache_tokens(*tokens, read, creation);
        *total += non_cache;
        values.insert(key.clone(), non_cache);
    }
}

fn ratio(numerator: i64, denominator: i64) -> Option<f64> {
    if denominator <= 0 {
        None
    } else {
        Some(numerator as f64 / denominator as f64)
    }
}

#[derive(Default)]
struct NamedAmountAcc {
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    cost: Option<f64>,
    cache_savings_usd: Option<f64>,
    unpriced: bool,
    priced_tokens: i64,
}

pub(crate) fn by_name(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    selector: impl Fn(&UsageRecord) -> String,
) -> Vec<NamedAmount> {
    by_name_for_basis(
        records,
        filter,
        prices,
        TokenDisplayBasis::WithCache,
        selector,
    )
}

pub(crate) fn by_name_for_basis(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    basis: TokenDisplayBasis,
    selector: impl Fn(&UsageRecord) -> String,
) -> Vec<NamedAmount> {
    let filtered = apply_filter(records, filter);
    let mut map: BTreeMap<String, NamedAmountAcc> = BTreeMap::new();
    let mut grand = 0i64;
    for record in filtered {
        let name = selector(record);
        let key = if name.is_empty() {
            "（未标注）".to_string()
        } else {
            name
        };
        let entry = map.entry(key).or_default();
        entry.total_tokens += record.total_tokens;
        entry.cache_read_tokens += record.cache_read_tokens;
        entry.cache_creation_tokens += record.cache_creation_tokens;
        grand += record.total_tokens;
        let derived = derive_cost(record, prices);
        if let Some(amount) = derived.amount {
            entry.cost = Some(entry.cost.unwrap_or(0.0) + amount);
        }
        if let Some(saved) = derived.cache_savings_usd {
            entry.cache_savings_usd = Some(entry.cache_savings_usd.unwrap_or(0.0) + saved);
        }
        if derived.unpriced {
            entry.unpriced = true;
        } else {
            entry.priced_tokens += record.total_tokens;
        }
    }
    let grand_non_cache: i64 = map
        .values()
        .map(|acc| {
            non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            )
        })
        .sum();
    let mut rows: Vec<NamedAmount> = map
        .into_iter()
        .map(|(name, acc)| {
            let non_cache = non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            );
            NamedAmount {
                name,
                total_tokens: acc.total_tokens,
                share: token_share(acc.total_tokens, grand),
                cost: acc.cost,
                cache_savings_usd: acc.cache_savings_usd,
                unpriced: acc.unpriced,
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

pub(crate) fn model_latency_benchmarks(
    records: &[UsageRecord],
    filter: &Filter,
) -> Vec<ModelLatencyBenchmark> {
    let filtered = apply_filter(records, filter);
    let mut map: BTreeMap<String, (i64, ModelLatencyAccumulator)> = BTreeMap::new();
    for record in filtered {
        let key = if record.model.is_empty() {
            "（未标注）".to_string()
        } else {
            record.model.clone()
        };
        let entry = map.entry(key).or_default();
        entry.0 += record.total_tokens;
        entry.1.add(call_latency_metrics(
            Some(record.source),
            record.ttft_ms,
            record.decode_ms,
            record.output_tokens,
            record.reasoning_tokens,
        ));
    }
    let mut ranked: Vec<(String, i64, ModelLatencyAccumulator)> = map
        .into_iter()
        .map(|(model, (total_tokens, acc))| (model, total_tokens, acc))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .map(|(model, _, acc)| {
            let finished = acc.finish();
            ModelLatencyBenchmark {
                model,
                ttft_ms: finished.ttft_ms,
                tokens_per_second: finished.tokens_per_second,
                speed_hist: finished.speed_hist,
                speed_absent_reason: finished.speed_absent_reason,
            }
        })
        .collect()
}

pub(crate) fn top_sessions(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    limit: usize,
) -> Vec<SessionRow> {
    top_sessions_for_basis(records, filter, prices, limit, TokenDisplayBasis::WithCache)
}

pub(crate) fn top_sessions_for_basis(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
    limit: usize,
    basis: TokenDisplayBasis,
) -> Vec<SessionRow> {
    let filtered = apply_filter(records, filter);
    let mut map: BTreeMap<(String, String), SessionAcc> = BTreeMap::new();
    for record in filtered {
        let key = (
            record.source.as_str().to_string(),
            record.session_id.clone(),
        );
        let entry = map.entry(key).or_insert_with(|| SessionAcc {
            source: record.source.as_str().to_string(),
            session_id: record.session_id.clone(),
            project: String::new(),
            model: String::new(),
            source_file: String::new(),
            project_at: None,
            model_at: None,
            source_file_at: None,
            total_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            started_at: record.occurred_at.clone(),
            ended_at: record.occurred_at.clone(),
            cost: None,
            unpriced: false,
            timing: SessionLatencyAccumulator::default(),
        });
        entry.timing.add(call_latency_metrics(
            Some(record.source),
            record.ttft_ms,
            record.decode_ms,
            record.output_tokens,
            record.reasoning_tokens,
        ));
        entry.total_tokens += record.total_tokens;
        entry.cache_read_tokens += record.cache_read_tokens;
        entry.cache_creation_tokens += record.cache_creation_tokens;
        if record.occurred_at < entry.started_at || entry.started_at.is_empty() {
            entry.started_at = record.occurred_at.clone();
        }
        if record.occurred_at > entry.ended_at {
            entry.ended_at = record.occurred_at.clone();
        }
        assign_latest(
            &mut entry.project,
            &mut entry.project_at,
            &crate::canonical_project::canonical_project(&record.project),
            &record.occurred_at,
        );
        assign_latest(
            &mut entry.model,
            &mut entry.model_at,
            &record.model,
            &record.occurred_at,
        );
        assign_latest(
            &mut entry.source_file,
            &mut entry.source_file_at,
            &record.source_file,
            &record.occurred_at,
        );
        let derived = derive_cost(record, prices);
        if let Some(amount) = derived.amount {
            entry.cost = Some(entry.cost.unwrap_or(0.0) + amount);
        }
        if derived.unpriced {
            entry.unpriced = true;
        }
    }
    let mut rows: Vec<SessionRow> = map
        .into_values()
        .map(|acc| SessionRow {
            session_id: acc.session_id,
            source: acc.source,
            project: acc.project,
            model: acc.model,
            total_tokens: acc.total_tokens,
            started_at: acc.started_at,
            ended_at: acc.ended_at,
            source_file: acc.source_file,
            cost: acc.cost,
            unpriced: acc.unpriced,
            non_cache_tokens: non_cache_tokens(
                acc.total_tokens,
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
            ),
            timing: acc.timing.finish(),
        })
        .collect();
    rows.sort_by(|left, right| {
        cmp_token_rank_desc(
            basis,
            left.total_tokens,
            left.non_cache_tokens,
            right.total_tokens,
            right.non_cache_tokens,
        )
        .then_with(|| left.source.cmp(&right.source))
        .then_with(|| left.session_id.cmp(&right.session_id))
    });
    rows.truncate(limit);
    rows
}

struct SessionAcc {
    source: String,
    session_id: String,
    project: String,
    model: String,
    source_file: String,
    project_at: Option<String>,
    model_at: Option<String>,
    source_file_at: Option<String>,
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    started_at: String,
    ended_at: String,
    cost: Option<f64>,
    unpriced: bool,
    timing: SessionLatencyAccumulator,
}

pub(crate) fn session_turns(
    records: &[UsageRecord],
    session_id: &str,
    source: Option<&str>,
    filter: &Filter,
    prices: &PriceTable,
) -> Vec<TurnRow> {
    let mut rows: Vec<TurnRow> = records
        .iter()
        .filter(|r| r.session_id == session_id)
        .filter(|r| source.map(|s| r.source.as_str() == s).unwrap_or(true))
        .filter(|r| matches_filter(r, filter))
        .map(|record| {
            let derived = derive_cost(record, prices);
            TurnRow {
                occurred_at: record.occurred_at.clone(),
                model: record.model.clone(),
                provider: record.provider.clone(),
                input_tokens: record.input_tokens,
                output_tokens: record.output_tokens,
                cache_read_tokens: record.cache_read_tokens,
                cache_creation_tokens: record.cache_creation_tokens,
                reasoning_tokens: record.reasoning_tokens,
                total_tokens: record.total_tokens,
                source_file: record.source_file.clone(),
                cost: derived.amount,
                unpriced: derived.unpriced,
                cost_source: derived.cost_source,
                cost_note: Some(derived.cost_note()),
            }
        })
        .collect();
    rows.sort_by(|a, b| a.occurred_at.cmp(&b.occurred_at));
    rows
}

/// 单日工作时间线：不经 `Filter`，只看 `day`（本地日历日）这一天，独立于顶栏范围筛选。
/// 内存路径默认不带 Cursor 本机会话区间；带区间的对照走 `work_timeline_with_spans`。
pub(crate) fn work_timeline(records: &[UsageRecord], day: &str) -> WorkTimelineDto {
    work_timeline_with_spans(records, &[], day, &PriceTable::default())
}

pub(crate) fn work_timeline_with_spans(
    records: &[UsageRecord],
    extra: &[crate::domain::WorkSessionSpan],
    day: &str,
    prices: &PriceTable,
) -> WorkTimelineDto {
    crate::work_timeline::build(records, extra, day, prices)
}

pub(crate) fn project_usage_summary(
    records: &[UsageRecord],
    filter: &Filter,
    prices: &PriceTable,
) -> Vec<ProjectUsageRow> {
    let filtered = apply_filter(records, filter);
    let mut groups: BTreeMap<String, Vec<&UsageRecord>> = BTreeMap::new();
    for record in filtered {
        let project = crate::canonical_project::canonical_project(&record.project);
        groups.entry(project).or_default().push(record);
    }
    let mut rows: Vec<ProjectUsageRow> = groups
        .into_iter()
        .map(|(project, group)| {
            let total_tokens: i64 = group.iter().map(|r| r.total_tokens).sum();
            let mut sessions = std::collections::BTreeSet::new();
            for record in &group {
                sessions.insert((record.source.as_str(), record.session_id.as_str()));
            }
            let cost = overview_costs(&group, prices).cost;
            ProjectUsageRow {
                project,
                total_tokens,
                session_count: sessions.len() as i64,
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

pub(crate) fn filter_options(records: &[UsageRecord]) -> FilterOptions {
    let mut sources = std::collections::BTreeSet::new();
    let mut models = std::collections::BTreeSet::new();
    let mut projects = std::collections::BTreeSet::new();
    let mut providers = std::collections::BTreeSet::new();
    for record in records {
        sources.insert(record.source.as_str().to_string());
        if !record.model.is_empty() {
            models.insert(record.model.clone());
        }
        let canonical = crate::canonical_project::canonical_project(&record.project);
        if !canonical.is_empty() {
            projects.insert(canonical);
        }
        if !record.provider.is_empty() {
            providers.insert(record.provider.clone());
        }
    }
    FilterOptions {
        sources: sources.into_iter().collect(),
        models: models.into_iter().collect(),
        projects: projects.into_iter().collect(),
        providers: providers.into_iter().collect(),
    }
}

//! 把 Cursor 账号用量叠进趋势、项目维度分解和应用分析。
//!
//! 不进消耗记录、不进本机 token KPI、不进本机 5 小时估计窗。
//! 缺价时走 LiteLLM 快照按模型签名兜底。

use std::collections::BTreeMap;

use chrono::Datelike;

use crate::billing_window;
use crate::cost::{price_cursor_events, sum_cursor_event_costs_with_savings};
use crate::domain::{
    cache_hit_rate, cmp_token_rank_desc, non_cache_tokens, token_share, ApplicationAnalyticsDto,
    ApplicationEfficiency, ApplicationTrendPoint, CursorUsageEvent, EfficiencyMetrics, NamedAmount,
    PriceTable, ProjectApplicationRow, SeriesPoint, TokenDisplayBasis,
};

/// 把 Cursor 账号用量并进使用统计时间桶（本机消耗记录之上叠加）。
pub(crate) fn attach_cursor_trend(
    points: Vec<SeriesPoint>,
    events: &[CursorUsageEvent],
    prices: &PriceTable,
    grain: &str,
) -> Vec<SeriesPoint> {
    if events.is_empty() {
        return points;
    }
    let mut buckets: BTreeMap<String, SeriesPoint> = points
        .into_iter()
        .map(|point| (point.bucket.clone(), point))
        .collect();
    let mut events_by_bucket: BTreeMap<String, Vec<&CursorUsageEvent>> = BTreeMap::new();
    for event in events {
        events_by_bucket
            .entry(bucket_key(&event.occurred_at, grain))
            .or_default()
            .push(event);
    }
    for (bucket, bucket_events) in events_by_bucket {
        let point = buckets
            .entry(bucket.clone())
            .or_insert_with(|| SeriesPoint {
                bucket,
                total_tokens: 0,
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                reasoning_tokens: 0,
                cost: None,
                cache_savings_usd: None,
                non_cache_tokens: 0,
            });
        for event in &bucket_events {
            point.total_tokens += event.total_tokens();
            point.input_tokens += event.input_tokens;
            point.output_tokens += event.output_tokens;
            point.cache_read_tokens += event.cache_read_tokens;
            point.cache_creation_tokens += event.cache_creation_tokens;
        }
        let rolled = sum_cursor_event_costs_with_savings(&bucket_events, prices);
        if let Some(amount) = rolled.cost {
            point.cost = Some(point.cost.unwrap_or(0.0) + amount);
        }
        if let Some(saved) = rolled.cache_savings_usd {
            point.cache_savings_usd = Some(point.cache_savings_usd.unwrap_or(0.0) + saved);
        }
        point.non_cache_tokens = non_cache_tokens(
            point.total_tokens,
            point.cache_read_tokens,
            point.cache_creation_tokens,
        );
    }
    buckets.into_values().collect()
}

/// 项目统计没有账号级 cwd：单独挂一行 `Cursor`，不和本机「未标注」混在一起。
pub(crate) fn attach_cursor_project_breakdown(
    mut rows: Vec<NamedAmount>,
    events: &[CursorUsageEvent],
    prices: &PriceTable,
    basis: TokenDisplayBasis,
) -> Vec<NamedAmount> {
    rows.retain(|row| row.name != billing_window::CURSOR_WEEKLY_APPLICATION);
    if events.is_empty() {
        return rows;
    }
    let total_tokens: i64 = events.iter().map(CursorUsageEvent::total_tokens).sum();
    if total_tokens == 0 {
        return rows;
    }
    let cache_read_tokens: i64 = events.iter().map(|event| event.cache_read_tokens).sum();
    let cache_creation_tokens: i64 = events.iter().map(|event| event.cache_creation_tokens).sum();
    let event_refs: Vec<&CursorUsageEvent> = events.iter().collect();
    let priced = price_cursor_events(&event_refs, prices);
    rows.push(NamedAmount {
        name: billing_window::CURSOR_WEEKLY_APPLICATION.to_string(),
        total_tokens,
        share: 0.0,
        cost: priced.rollup.cost,
        cache_savings_usd: priced.rollup.cache_savings_usd,
        unpriced: priced.rollup.unpriced,
        priced_tokens: priced.priced_tokens,
        non_cache_tokens: non_cache_tokens(total_tokens, cache_read_tokens, cache_creation_tokens),
        non_cache_share: 0.0,
    });
    let grand: i64 = rows.iter().map(|row| row.total_tokens).sum();
    let grand_non_cache: i64 = rows.iter().map(|row| row.non_cache_tokens).sum();
    for row in &mut rows {
        row.share = token_share(row.total_tokens, grand);
        row.non_cache_share = token_share(row.non_cache_tokens, grand_non_cache);
    }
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

/// 把 Cursor 账号用量挂进来源统计（不改 summary，不进本机 Token KPI）。
pub(crate) fn attach_cursor_application(
    mut dto: ApplicationAnalyticsDto,
    events: &[CursorUsageEvent],
    prices: &PriceTable,
    grain: &str,
    basis: TokenDisplayBasis,
) -> ApplicationAnalyticsDto {
    strip_cursor_application(&mut dto);
    if events.is_empty() {
        return dto;
    }

    let mut total_tokens = 0i64;
    let mut input_tokens = 0i64;
    let mut cache_read_tokens = 0i64;
    let mut cache_creation_tokens = 0i64;
    let reasoning_tokens = 0i64;
    for event in events {
        total_tokens += event.total_tokens();
        input_tokens += event.input_tokens;
        cache_read_tokens += event.cache_read_tokens;
        cache_creation_tokens += event.cache_creation_tokens;
    }
    let event_refs: Vec<&CursorUsageEvent> = events.iter().collect();
    let priced = price_cursor_events(&event_refs, prices);
    let session_count = events.len() as i64;
    dto.by_application.push(ApplicationEfficiency {
        source: billing_window::CURSOR_WEEKLY_SOURCE.to_string(),
        application: billing_window::CURSOR_WEEKLY_APPLICATION.to_string(),
        metrics: EfficiencyMetrics {
            total_tokens,
            session_count,
            cache_hit_rate: cache_hit_rate(cache_read_tokens, cache_creation_tokens, input_tokens),
            average_session_tokens: if session_count == 0 {
                None
            } else {
                Some(total_tokens as f64 / session_count as f64)
            },
            reasoning_share: ratio(reasoning_tokens, total_tokens),
            non_cache_tokens: non_cache_tokens(
                total_tokens,
                cache_read_tokens,
                cache_creation_tokens,
            ),
            cache_savings_usd: priced.rollup.cache_savings_usd,
            priced_tokens: priced.priced_tokens,
            cost: priced.rollup.cost,
            unpriced: priced.rollup.unpriced,
            speed_hist: Default::default(),
            speed_median: None,
            speed_absent_reason: None,
        },
    });
    dto.by_application.sort_by(|a, b| {
        cmp_token_rank_desc(
            basis,
            a.metrics.total_tokens,
            a.metrics.non_cache_tokens,
            b.metrics.total_tokens,
            b.metrics.non_cache_tokens,
        )
        .then_with(|| a.application.cmp(&b.application))
    });

    let mut trend: BTreeMap<String, ApplicationTrendPoint> = dto
        .trend
        .into_iter()
        .map(|point| (point.bucket.clone(), point))
        .collect();
    for event in events {
        let total = event.total_tokens();
        if total == 0 {
            continue;
        }
        let bucket = bucket_key(&event.occurred_at, grain);
        let point = trend
            .entry(bucket.clone())
            .or_insert_with(|| ApplicationTrendPoint {
                bucket,
                total_tokens: 0,
                values: BTreeMap::new(),
                non_cache_tokens: 0,
                non_cache_values: BTreeMap::new(),
            });
        point.total_tokens += total;
        *point
            .values
            .entry(billing_window::CURSOR_WEEKLY_SOURCE.to_string())
            .or_default() += total;
        let event_non_cache =
            non_cache_tokens(total, event.cache_read_tokens, event.cache_creation_tokens);
        point.non_cache_tokens += event_non_cache;
        *point
            .non_cache_values
            .entry(billing_window::CURSOR_WEEKLY_SOURCE.to_string())
            .or_default() += event_non_cache;
    }
    dto.trend = trend.into_values().collect();

    let unlabeled = "（未标注）".to_string();
    let cursor_project_total: i64 = events.iter().map(CursorUsageEvent::total_tokens).sum();
    if cursor_project_total > 0 {
        let mut projects: BTreeMap<String, ProjectApplicationRow> = dto
            .projects
            .into_iter()
            .map(|row| (row.project.clone(), row))
            .collect();
        let row = projects
            .entry(unlabeled.clone())
            .or_insert_with(|| ProjectApplicationRow {
                project: unlabeled,
                total_tokens: 0,
                values: BTreeMap::new(),
                non_cache_tokens: 0,
                non_cache_values: BTreeMap::new(),
            });
        row.total_tokens += cursor_project_total;
        *row.values
            .entry(billing_window::CURSOR_WEEKLY_SOURCE.to_string())
            .or_default() += cursor_project_total;
        let cursor_non_cache = non_cache_tokens(
            cursor_project_total,
            events.iter().map(|event| event.cache_read_tokens).sum(),
            events.iter().map(|event| event.cache_creation_tokens).sum(),
        );
        row.non_cache_tokens += cursor_non_cache;
        *row.non_cache_values
            .entry(billing_window::CURSOR_WEEKLY_SOURCE.to_string())
            .or_default() += cursor_non_cache;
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
        dto.projects = project_rows;
    }

    dto
}

fn strip_cursor_application(dto: &mut ApplicationAnalyticsDto) {
    dto.by_application
        .retain(|row| row.source != billing_window::CURSOR_WEEKLY_SOURCE);
    for point in &mut dto.trend {
        if let Some(value) = point.values.remove(billing_window::CURSOR_WEEKLY_SOURCE) {
            point.total_tokens -= value;
        }
    }
    dto.trend
        .retain(|point| !point.values.is_empty() || point.total_tokens > 0);
    for row in &mut dto.projects {
        if let Some(value) = row.values.remove(billing_window::CURSOR_WEEKLY_SOURCE) {
            row.total_tokens -= value;
        }
    }
    dto.projects
        .retain(|row| !row.values.is_empty() || row.total_tokens > 0);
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

fn ratio(numerator: i64, denominator: i64) -> Option<f64> {
    if denominator <= 0 {
        None
    } else {
        Some(numerator as f64 / denominator as f64)
    }
}

//! 报告时序查询的内存聚合预言机，与 `query::report_series` 保持逐字段等价。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Local, Timelike};

use crate::billing_window;
use crate::domain::{Filter, LateNightQuerySummary, LocalDayActivityRow, UsageRecord};
use crate::query::report_series::{is_later_candidate, previous_calendar_date, LateNightCandidate};

use super::apply_filter;

/// 按本地 00:00 日历日汇总 token、会话数与当日主力来源。与 `query::local_day_activity` 同口径。
pub(crate) fn local_day_activity(
    records: &[UsageRecord],
    filter: &Filter,
) -> Vec<LocalDayActivityRow> {
    let mut days: BTreeMap<String, DayAcc> = BTreeMap::new();
    for record in apply_filter(records, filter) {
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            continue;
        };
        let date = dt
            .with_timezone(&Local)
            .date_naive()
            .format("%Y-%m-%d")
            .to_string();
        let entry = days.entry(date).or_default();
        entry.total_tokens += record.total_tokens;
        let source = record.source.as_str().to_string();
        entry
            .sessions
            .insert((source.clone(), record.session_id.clone()));
        *entry.by_source.entry(source).or_default() += record.total_tokens;
    }

    days.into_iter()
        .map(|(date, acc)| {
            let mut top_source: Option<(String, i64)> = None;
            for (source, tokens) in acc.by_source {
                if tokens <= 0 {
                    continue;
                }
                let take = match &top_source {
                    None => true,
                    Some((_, best_tokens)) => tokens > *best_tokens,
                };
                if take {
                    top_source = Some((source, tokens));
                }
            }
            LocalDayActivityRow {
                date,
                total_tokens: acc.total_tokens,
                session_count: acc.sessions.len() as i64,
                top_source: top_source.map(|(source, _)| source),
            }
        })
        .collect()
}

#[derive(Default)]
struct DayAcc {
    total_tokens: i64,
    sessions: BTreeSet<(String, String)>,
    by_source: BTreeMap<String, i64>,
}

/// 7×24 本地星期（0=周一..6=周日）×小时矩阵。与 `query::weekday_hour_matrix` 同口径。
pub(crate) fn weekday_hour_matrix(records: &[UsageRecord], filter: &Filter) -> [[i64; 24]; 7] {
    let mut matrix = [[0i64; 24]; 7];
    for record in apply_filter(records, filter) {
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            continue;
        };
        let local = dt.with_timezone(&Local);
        let weekday = local.weekday().num_days_from_monday() as usize;
        let hour = local.hour() as usize;
        matrix[weekday][hour] += record.total_tokens;
    }
    matrix
}

/// 05:00 逻辑编码日切分深夜汇总。与 `query::late_night_summary` 同口径。
pub(crate) fn late_night_summary(
    records: &[UsageRecord],
    filter: &Filter,
) -> Option<LateNightQuerySummary> {
    let mut days = BTreeSet::new();
    let mut late_night_tokens = 0i64;
    let mut best: Option<LateNightCandidate> = None;

    for record in apply_filter(records, filter) {
        if record.total_tokens <= 0 {
            continue;
        }
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            continue;
        };
        let local = dt.with_timezone(&Local);
        let hour = local.hour() as u8;
        if hour >= 5 {
            continue;
        }
        let local_date = local.date_naive().format("%Y-%m-%d").to_string();
        days.insert(local_date.clone());
        late_night_tokens += record.total_tokens;
        let candidate = LateNightCandidate {
            local_date,
            hour,
            minute: local.minute() as u8,
            second: local.second() as u8,
            occurred_at: record.occurred_at.clone(),
            source: record.source.as_str().to_string(),
            session_id: record.session_id.clone(),
            project: crate::canonical_project::canonical_project(&record.project),
            total_tokens: record.total_tokens,
        };
        if best
            .as_ref()
            .is_none_or(|current| is_later_candidate(&candidate, current))
        {
            best = Some(candidate);
        }
    }

    let latest = best?;
    let logical_date = previous_calendar_date(&latest.local_date).ok()?;
    let crossed_midnight = records.iter().any(|record| {
        if record.source.as_str() != latest.source || record.session_id != latest.session_id {
            return false;
        }
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            return false;
        };
        let local = dt.with_timezone(&Local);
        local.hour() >= 5 && local.date_naive().format("%Y-%m-%d").to_string() == logical_date
    });

    Some(LateNightQuerySummary {
        latest_calendar_date: latest.local_date,
        latest_logical_date: logical_date,
        latest_hour: latest.hour,
        latest_minute: latest.minute,
        latest_source: latest.source,
        latest_session_id: latest.session_id,
        latest_project: latest.project,
        latest_session_crossed_midnight: crossed_midnight,
        late_night_days: u32::try_from(days.len()).unwrap_or(u32::MAX),
        late_night_tokens,
    })
}

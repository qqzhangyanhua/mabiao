//! 报告时序查询的内存聚合预言机，与 `query::report_series` 保持逐字段等价。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Local, Timelike};

use crate::billing_window;
use crate::domain::{
    Filter, GoldenMomentQuerySummary, LateNightQuerySummary, LocalDayActivityRow,
    MarathonSessionQuerySummary, ReportRhythmDaySource, UsageRecord,
};
use crate::query::report_series::{
    is_later_candidate, marathon_local_date_and_minutes, previous_calendar_date, GoldenMomentAcc,
    LateNightCandidate,
};
use crate::work_timeline::assign_latest;

use super::apply_filter;

pub(crate) fn annual_activity(
    records: &[UsageRecord],
    filter: &Filter,
) -> crate::query::AnnualActivity {
    let mut result = BTreeMap::new();
    for record in apply_filter(records, filter) {
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            continue;
        };
        let date = dt.with_timezone(&Local).date_naive().to_string();
        let project = crate::canonical_project::canonical_project(&record.project);
        *result
            .entry((date, record.model.clone(), project))
            .or_default() += record.total_tokens;
    }
    result.retain(|_, tokens| *tokens > 0);
    result
}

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
            let mut sources: Vec<ReportRhythmDaySource> = acc
                .by_source
                .into_iter()
                .filter(|(_, tokens)| *tokens > 0)
                .map(|(source, total_tokens)| ReportRhythmDaySource {
                    source,
                    total_tokens,
                })
                .collect();
            sources.sort_by(|a, b| {
                b.total_tokens
                    .cmp(&a.total_tokens)
                    .then_with(|| a.source.cmp(&b.source))
            });
            let top_source = sources.first().map(|item| item.source.clone());
            LocalDayActivityRow {
                date,
                total_tokens: acc.total_tokens,
                session_count: acc.sessions.len() as i64,
                top_source,
                sources,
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

/// 年报黄金时刻兜底内存聚合。与 `query::golden_moment_summary` 同口径。
pub(crate) fn golden_moment_summary(
    records: &[UsageRecord],
    filter: &Filter,
) -> Option<GoldenMomentQuerySummary> {
    let mut acc = GoldenMomentAcc::default();
    for record in apply_filter(records, filter) {
        if record.total_tokens <= 0 {
            continue;
        }
        let Some(dt) = billing_window::parse_occurred_at(&record.occurred_at) else {
            continue;
        };
        let local = dt.with_timezone(&Local);
        acc.observe(LateNightCandidate {
            local_date: local.date_naive().format("%Y-%m-%d").to_string(),
            hour: local.hour() as u8,
            minute: local.minute() as u8,
            second: local.second() as u8,
            occurred_at: record.occurred_at.clone(),
            source: record.source.as_str().to_string(),
            session_id: record.session_id.clone(),
            project: crate::canonical_project::canonical_project(&record.project),
            total_tokens: record.total_tokens,
        });
    }
    acc.finish()
}

#[derive(Default)]
struct MarathonAcc {
    turn_count: i64,
    total_tokens: i64,
    started_at: String,
    ended_at: String,
    project: String,
    project_at: Option<String>,
}

/// 单场最长马拉松会话内存聚合。与 `query::marathon_session_summary` 同口径。
pub(crate) fn marathon_session_summary(
    records: &[UsageRecord],
    filter: &Filter,
) -> Option<MarathonSessionQuerySummary> {
    let mut sessions: BTreeMap<(String, String), MarathonAcc> = BTreeMap::new();
    for record in apply_filter(records, filter) {
        let key = (
            record.source.as_str().to_string(),
            record.session_id.clone(),
        );
        let entry = sessions.entry(key).or_default();
        entry.turn_count += 1;
        entry.total_tokens += record.total_tokens;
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
    }

    let ((source, session_id), best) = sessions
        .into_iter()
        .filter(|(_, acc)| acc.total_tokens > 0)
        .max_by(|((sa, ida), a), ((sb, idb), b)| {
            a.turn_count
                .cmp(&b.turn_count)
                .then_with(|| a.total_tokens.cmp(&b.total_tokens))
                .then_with(|| sb.cmp(sa))
                .then_with(|| idb.cmp(ida))
        })?;
    let (local_date, duration_minutes) =
        marathon_local_date_and_minutes(&best.started_at, &best.ended_at);
    Some(MarathonSessionQuerySummary {
        local_date,
        source,
        session_id,
        turn_count: best.turn_count,
        total_tokens: best.total_tokens,
        duration_minutes,
        project: best.project,
    })
}

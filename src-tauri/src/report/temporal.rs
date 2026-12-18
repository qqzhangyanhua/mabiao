//! 报告 Wrapped 消耗记录时序与作息计算：节奏热力图/月度/连击、24 小时生物钟与作息人格、
//! 以及 05:00 逻辑编码日切分的深夜最晚时刻。本模块仅产出结构化 ID 与数值，不含文案。

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, Local, NaiveDate};

use crate::billing_window;
use crate::domain::{
    CursorUsageEvent, GoldenMomentKind, GoldenMomentQuerySummary, LateNightQuerySummary,
    LocalDayActivityRow, ReportChronotypeId, ReportCircadian, ReportLateNight, ReportLateNightKind,
    ReportPeriodKind, ReportRhythm, ReportRhythmDay, ReportRhythmDaySource, ReportRhythmMonth,
    ReportStreakSpan, ReportWeekdayBalanceId,
};

use super::wrapped::{project_alias_for, share_pct};

struct RawRhythmDay {
    date: String,
    total_tokens: i64,
    session_count: i64,
    top_source: Option<String>,
    sources: Vec<ReportRhythmDaySource>,
}

/// 基于本地 00:00 日历日活动明细构造节奏卡数据（含非零日动态分位数色阶 0–4、月度汇总与最长连击）。
/// 若周期内存在已缓存的 Cursor 账号用量事件，则额外构造 `heatmap_days` 供构建热力图叠加展示，
/// 不改动 `days`、`months`、`active_days`、`longest_streak` 与 `peak_day` 的本机消耗记录口径。
pub(super) fn build_rhythm(
    period_kind: ReportPeriodKind,
    start: NaiveDate,
    end_inclusive: NaiveDate,
    sparse: &[LocalDayActivityRow],
    cursor_events: &[CursorUsageEvent],
) -> ReportRhythm {
    let lookup: BTreeMap<&str, &LocalDayActivityRow> =
        sparse.iter().map(|row| (row.date.as_str(), row)).collect();

    let mut raw_days = Vec::new();
    let mut day = start;
    while day <= end_inclusive {
        let date = day.format("%Y-%m-%d").to_string();
        if let Some(found) = lookup.get(date.as_str()) {
            raw_days.push(RawRhythmDay {
                date,
                total_tokens: found.total_tokens,
                session_count: found.session_count,
                top_source: found.top_source.clone(),
                sources: found.sources.clone(),
            });
        } else {
            raw_days.push(RawRhythmDay {
                date,
                total_tokens: 0,
                session_count: 0,
                top_source: None,
                sources: Vec::new(),
            });
        }
        day += Duration::days(1);
    }

    let mut positive: Vec<i64> = raw_days
        .iter()
        .map(|day| day.total_tokens)
        .filter(|tokens| *tokens > 0)
        .collect();
    positive.sort_unstable();

    let days: Vec<ReportRhythmDay> = raw_days
        .into_iter()
        .map(|day| ReportRhythmDay {
            level: quantile_level(day.total_tokens, &positive),
            date: day.date,
            total_tokens: day.total_tokens,
            session_count: day.session_count,
            top_source: day.top_source,
            sources: day.sources,
        })
        .collect();

    let heatmap_days = build_cursor_overlay_heatmap_days(&days, cursor_events);
    let total_days = u32::try_from(days.len()).unwrap_or(u32::MAX);
    let active_days =
        u32::try_from(days.iter().filter(|d| d.total_tokens > 0).count()).unwrap_or(u32::MAX);
    let longest_streak = compute_longest_streak(&days);
    let peak_day = days
        .iter()
        .filter(|d| d.total_tokens > 0)
        .fold(None::<&ReportRhythmDay>, |best, item| match best {
            None => Some(item),
            Some(current) if item.total_tokens > current.total_tokens => Some(item),
            Some(current) => Some(current),
        })
        .cloned();
    let months = compute_months(period_kind, start, &days);

    ReportRhythm {
        days,
        heatmap_days,
        months,
        active_days,
        total_days,
        longest_streak,
        peak_day,
    }
}

fn cursor_local_day(occurred_at: &str) -> Option<String> {
    if let Some(dt) = billing_window::parse_occurred_at(occurred_at) {
        return Some(dt.with_timezone(&Local).format("%Y-%m-%d").to_string());
    }
    occurred_at.get(0..10).map(str::to_string)
}

fn build_cursor_overlay_heatmap_days(
    local_days: &[ReportRhythmDay],
    cursor_events: &[CursorUsageEvent],
) -> Option<Vec<ReportRhythmDay>> {
    if cursor_events.is_empty() || local_days.is_empty() {
        return None;
    }
    let first_date = local_days.first()?.date.as_str();
    let last_date = local_days.last()?.date.as_str();
    let mut cursor_by_day: BTreeMap<String, i64> = BTreeMap::new();
    for event in cursor_events {
        let tokens = event.total_tokens();
        if tokens <= 0 {
            continue;
        }
        let Some(date) = cursor_local_day(&event.occurred_at) else {
            continue;
        };
        if date.as_str() < first_date || date.as_str() > last_date {
            continue;
        }
        *cursor_by_day.entry(date).or_insert(0) += tokens;
    }
    if cursor_by_day.is_empty() {
        return None;
    }

    let mut merged: Vec<RawRhythmDay> = Vec::with_capacity(local_days.len());
    for day in local_days {
        let cursor_tokens = cursor_by_day.get(&day.date).copied().unwrap_or(0);
        let total_tokens = day.total_tokens + cursor_tokens;
        let mut sources = day.sources.clone();
        let top_source = if cursor_tokens > 0 {
            sources.push(ReportRhythmDaySource {
                source: billing_window::CURSOR_WEEKLY_SOURCE.to_string(),
                total_tokens: cursor_tokens,
            });
            sources.sort_by(|a, b| {
                b.total_tokens
                    .cmp(&a.total_tokens)
                    .then_with(|| a.source.cmp(&b.source))
            });
            match &day.top_source {
                None => Some(billing_window::CURSOR_WEEKLY_SOURCE.to_string()),
                Some(local_top)
                    if cursor_tokens > day.total_tokens
                        || (cursor_tokens == day.total_tokens
                            && billing_window::CURSOR_WEEKLY_SOURCE < local_top.as_str()) =>
                {
                    Some(billing_window::CURSOR_WEEKLY_SOURCE.to_string())
                }
                Some(local_top) => Some(local_top.clone()),
            }
        } else {
            day.top_source.clone()
        };
        merged.push(RawRhythmDay {
            date: day.date.clone(),
            total_tokens,
            session_count: day.session_count,
            top_source,
            sources,
        });
    }

    let mut positive: Vec<i64> = merged
        .iter()
        .map(|day| day.total_tokens)
        .filter(|tokens| *tokens > 0)
        .collect();
    positive.sort_unstable();

    Some(
        merged
            .into_iter()
            .map(|day| ReportRhythmDay {
                level: quantile_level(day.total_tokens, &positive),
                date: day.date,
                total_tokens: day.total_tokens,
                session_count: day.session_count,
                top_source: day.top_source,
                sources: day.sources,
            })
            .collect(),
    )
}

fn quantile(sorted: &[i64], p: f64) -> f64 {
    let pos = (sorted.len() - 1) as f64 * p;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    sorted[lo] as f64 + (sorted[hi] as f64 - sorted[lo] as f64) * frac
}

fn quantile_level(tokens: i64, sorted_positive: &[i64]) -> u8 {
    if tokens <= 0 || sorted_positive.is_empty() {
        return 0;
    }
    if sorted_positive[0] == sorted_positive[sorted_positive.len() - 1] {
        return 4;
    }
    let value = tokens as f64;
    if value <= quantile(sorted_positive, 0.25) {
        1
    } else if value <= quantile(sorted_positive, 0.50) {
        2
    } else if value <= quantile(sorted_positive, 0.75) {
        3
    } else {
        4
    }
}

fn compute_longest_streak(days: &[ReportRhythmDay]) -> Option<ReportStreakSpan> {
    let mut best: Option<ReportStreakSpan> = None;
    let mut run_start: Option<&str> = None;
    let mut run_len = 0u32;

    for (index, day) in days.iter().enumerate() {
        if day.total_tokens > 0 {
            if run_start.is_none() {
                run_start = Some(day.date.as_str());
            }
            run_len += 1;
            let is_end = index + 1 == days.len() || days[index + 1].total_tokens <= 0;
            if is_end {
                if let Some(start_date) = run_start {
                    let take = match &best {
                        None => true,
                        Some(current) => run_len >= current.days,
                    };
                    if take {
                        best = Some(ReportStreakSpan {
                            days: run_len,
                            start_date: start_date.to_string(),
                            end_date: day.date.clone(),
                        });
                    }
                }
                run_start = None;
                run_len = 0;
            }
        }
    }
    best
}

fn compute_months(
    period_kind: ReportPeriodKind,
    start: NaiveDate,
    days: &[ReportRhythmDay],
) -> Vec<ReportRhythmMonth> {
    let mut buckets: BTreeMap<String, (i64, u32)> = BTreeMap::new();
    if period_kind == ReportPeriodKind::Year {
        let year = start.year();
        for month in 1..=12u32 {
            buckets.insert(format!("{year:04}-{month:02}"), (0, 0));
        }
    }
    for day in days {
        let key = day.date.get(0..7).unwrap_or(day.date.as_str()).to_string();
        let entry = buckets.entry(key).or_insert((0, 0));
        entry.0 += day.total_tokens;
        if day.total_tokens > 0 {
            entry.1 += 1;
        }
    }
    buckets
        .into_iter()
        .map(|(month, (total_tokens, active_days))| ReportRhythmMonth {
            month,
            total_tokens,
            active_days,
        })
        .collect()
}

/// 由 7×24 本地星期×小时矩阵派生 24 小时径向分布。
pub(super) fn hourly_from_matrix(matrix: &[[i64; 24]; 7]) -> [i64; 24] {
    let mut hours = [0i64; 24];
    for (hour, slot) in hours.iter_mut().enumerate() {
        *slot = (0..7).map(|weekday| matrix[weekday][hour]).sum();
    }
    hours
}

/// 构造 24 小时生物钟卡数据（峰值 4h、最安静 3h、工作日 vs 周末日均与确定性作息人格）。
pub(super) fn build_circadian(
    start: NaiveDate,
    end_inclusive: NaiveDate,
    weekday_hour_matrix: [[i64; 24]; 7],
    hourly_tokens: [i64; 24],
    peak_start_hour: u8,
    peak_end_hour: u8,
) -> ReportCircadian {
    let total_tokens: i64 = hourly_tokens.iter().sum();
    let peak_window_tokens: i64 = (0..4)
        .map(|offset| hourly_tokens[usize::from((peak_start_hour + offset) % 24)])
        .sum();
    let peak_window_pct = share_pct(peak_window_tokens, total_tokens);
    let (quiet_start_hour, quiet_window_tokens) = quietest_three_hour_window(&hourly_tokens);
    let quiet_end_hour = (quiet_start_hour + 3) % 24;

    let mut weekday_days = 0u32;
    let mut weekend_days = 0u32;
    let mut day = start;
    while day <= end_inclusive {
        if day.weekday().num_days_from_monday() < 5 {
            weekday_days += 1;
        } else {
            weekend_days += 1;
        }
        day += Duration::days(1);
    }

    let weekday_total_tokens: i64 = (0..5)
        .flat_map(|w| weekday_hour_matrix[w].iter().copied())
        .sum();
    let weekend_total_tokens: i64 = (5..7)
        .flat_map(|w| weekday_hour_matrix[w].iter().copied())
        .sum();
    let weekday_daily_avg = daily_avg(weekday_total_tokens, weekday_days);
    let weekend_daily_avg = daily_avg(weekend_total_tokens, weekend_days);
    let weekday_balance = classify_weekday_balance(
        weekday_days,
        weekend_days,
        weekday_daily_avg,
        weekend_daily_avg,
    );
    let chronotype = classify_chronotype(&hourly_tokens, peak_start_hour, peak_window_pct);

    ReportCircadian {
        weekday_hour_matrix,
        hourly_tokens,
        peak_start_hour,
        peak_end_hour,
        peak_window_tokens,
        peak_window_pct,
        quiet_start_hour,
        quiet_end_hour,
        quiet_window_tokens,
        weekday_total_tokens,
        weekend_total_tokens,
        weekday_days,
        weekend_days,
        weekday_daily_avg,
        weekend_daily_avg,
        weekday_balance,
        chronotype,
    }
}

fn classify_weekday_balance(
    weekday_days: u32,
    weekend_days: u32,
    weekday_daily_avg: i64,
    weekend_daily_avg: i64,
) -> ReportWeekdayBalanceId {
    if weekend_days == 0 {
        return ReportWeekdayBalanceId::WeekdayOnly;
    }
    if weekday_days == 0 {
        return ReportWeekdayBalanceId::WeekendOnly;
    }
    if (weekday_daily_avg as f64) > (weekend_daily_avg as f64) * 1.15 {
        return ReportWeekdayBalanceId::WeekdayHeavier;
    }
    if (weekend_daily_avg as f64) > (weekday_daily_avg as f64) * 1.15 {
        return ReportWeekdayBalanceId::WeekendHeavier;
    }
    ReportWeekdayBalanceId::Balanced
}

fn daily_avg(total: i64, days: u32) -> i64 {
    if days == 0 || total <= 0 {
        return 0;
    }
    ((total as f64) / f64::from(days)).round() as i64
}

fn quietest_three_hour_window(hours: &[i64; 24]) -> (u8, i64) {
    let window = |start: u8| -> i64 {
        (0..3)
            .map(|offset| hours[usize::from((start + offset) % 24)])
            .sum()
    };
    // 平局时优先贴近凌晨深睡段（03:00 起扫描），非平局始终命中唯一最小 3h 窗。
    let mut best_start = 3u8;
    let mut best_sum = window(3);
    for step in 1..24u8 {
        let start = (3 + step) % 24;
        let sum = window(start);
        if sum < best_sum {
            best_sum = sum;
            best_start = start;
        }
    }
    (best_start, best_sum)
}

fn classify_chronotype(
    hours: &[i64; 24],
    peak_start_hour: u8,
    peak_window_pct: i64,
) -> ReportChronotypeId {
    let total: i64 = hours.iter().sum();
    if total <= 0 {
        return ReportChronotypeId::DaylightBuilder;
    }
    let morning_tokens: i64 = (5..=10).map(|h| hours[h]).sum();
    let night_owl_tokens: i64 = hours[22] + hours[23] + hours[0..=4].iter().sum::<i64>();
    let morning_share = morning_tokens as f64 / total as f64;
    let night_owl_share = night_owl_tokens as f64 / total as f64;
    let active_hours = hours.iter().filter(|tokens| **tokens > 0).count();

    if active_hours >= 16 && peak_window_pct <= 32 && night_owl_share < 0.45 && morning_share < 0.45
    {
        return ReportChronotypeId::AlwaysOn;
    }
    if night_owl_share >= 0.30 || peak_start_hour >= 22 || peak_start_hour <= 3 {
        return ReportChronotypeId::NightOwl;
    }
    if morning_share >= 0.35 || (5..=9).contains(&peak_start_hour) {
        return ReportChronotypeId::EarlyBird;
    }
    ReportChronotypeId::DaylightBuilder
}

/// 构造深夜最晚时刻卡（05:00 逻辑切日，无 00:00–04:59 活跃记录则返回 `None`）。
pub(super) fn build_late_night(
    summary: Option<LateNightQuerySummary>,
    period_total_tokens: i64,
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportLateNight> {
    let summary = summary?;
    let trimmed_project = summary.latest_project.trim();
    let project = if trimmed_project.is_empty() {
        None
    } else {
        Some(trimmed_project.to_string())
    };
    let project_alias = project_alias_for(trimmed_project, project_aliases);
    let kind = if summary.latest_session_crossed_midnight {
        ReportLateNightKind::DeepGrind
    } else {
        ReportLateNightKind::EarlyInspiration
    };

    Some(ReportLateNight {
        latest_time: format!("{:02}:{:02}", summary.latest_hour, summary.latest_minute),
        latest_hour: summary.latest_hour,
        latest_minute: summary.latest_minute,
        calendar_date: summary.latest_calendar_date,
        logical_date: summary.latest_logical_date,
        late_night_days: summary.late_night_days,
        late_night_tokens: summary.late_night_tokens,
        late_night_pct: share_pct(summary.late_night_tokens, period_total_tokens),
        kind,
        source: summary.latest_source,
        project,
        project_alias,
    })
}

/// 年报在全年无 00:00–04:59 记录时的黄金时刻兜底（晨光开局或心流巅峰）。
pub(super) fn build_golden_moment(
    summary: Option<GoldenMomentQuerySummary>,
    period_total_tokens: i64,
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportLateNight> {
    let summary = summary?;
    let trimmed_project = summary.project.trim();
    let project = if trimmed_project.is_empty() {
        None
    } else {
        Some(trimmed_project.to_string())
    };
    let project_alias = project_alias_for(trimmed_project, project_aliases);
    let kind = match summary.kind {
        GoldenMomentKind::Dawn => ReportLateNightKind::GoldenDawn,
        GoldenMomentKind::Peak => ReportLateNightKind::GoldenPeak,
    };

    Some(ReportLateNight {
        latest_time: format!("{:02}:{:02}", summary.hour, summary.minute),
        latest_hour: summary.hour,
        latest_minute: summary.minute,
        calendar_date: summary.calendar_date.clone(),
        logical_date: summary.calendar_date,
        late_night_days: summary.window_days,
        late_night_tokens: summary.window_tokens,
        late_night_pct: share_pct(summary.window_tokens, period_total_tokens),
        kind,
        source: summary.source,
        project,
        project_alias,
    })
}

//! 报告：已结束自然周期、当前进行中自然周期或用户选定的闭区间内、以消耗记录为主的可分享汇总。
//! 七个槽位与 Wrapped 消耗记录底座只读消耗记录；Cursor 账号用量另开分区（ADR 0015 / 0023 / 0039）。
//! 洞察与人格规则在本模块；前端只做措辞与排版。

mod annual;
mod metrics;
pub mod narrative;
pub mod semantic;
mod temporal;
mod wrapped;

pub use narrative::ReportNarrativeJob;
pub use semantic::job::ReportSemanticJob;

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, Months, NaiveDate};
use rusqlite::{params_from_iter, Connection};

use crate::billing_window;
use crate::cost::sum_cursor_event_costs;
use crate::domain::{
    CursorUsageEvent, Filter, NamedAmount, PriceTable, ReportCursorAccount, ReportDayPoint,
    ReportDto, ReportInsight, ReportPeriod, ReportPeriodKind, ReportShareSlice, ReportTopSessionBy,
    SessionRow,
};
use crate::query;
use crate::rollup_source::rollup_source;
use crate::rollup_split::rollup_plan;
use crate::store;
use crate::work_timeline;

use self::temporal::{
    build_circadian, build_golden_moment, build_late_night, build_rhythm, hourly_from_matrix,
};
use self::wrapped::{build_wrapped, project_alias_for, rank_projects, share_pct, WrappedInput};

pub(super) fn resolve_period_with_fallback(
    conn: &Connection,
    period: &ReportPeriod,
    now: DateTime<Local>,
) -> Result<ResolvedPeriod, String> {
    let today = now.date_naive();
    let mut resolved = resolve_period(period, today)?;
    if period.kind == ReportPeriodKind::Year && period.include_current && period.offset == 0 {
        let filter = period_filter(resolved.start, resolved.end_exclusive);
        if usage_record_count(conn, &filter)? == 0 {
            if let Some(fallback_year) = latest_usage_year_before(conn, resolved.start)? {
                let fallback_offset = u32::try_from(today.year() - 1 - fallback_year)
                    .map_err(|_| "年周期超出范围".to_string())?;
                let (start, end_exclusive) = calendar_year_bounds(fallback_year)?;
                resolved = ResolvedPeriod {
                    start,
                    end_exclusive,
                    offset: fallback_offset,
                    is_in_progress: false,
                };
            }
        }
    }
    Ok(resolved)
}

/// 报告模块的单一入口。`now` 由调用方注入，便于用例固定本地时刻。
pub fn build(
    conn: &Connection,
    prices: &PriceTable,
    period: ReportPeriod,
    now: DateTime<Local>,
) -> Result<ReportDto, String> {
    let resolved = resolve_period_with_fallback(conn, &period, now)?;
    let filter = period_filter(resolved.start, resolved.end_exclusive);
    let record_count = usage_record_count(conn, &filter)?;
    let end_inclusive = resolved.end_exclusive - Duration::days(1);
    let totals = query::overview(conn, &filter, prices)?;
    let has_data = record_count > 0;
    let day_activity = query::local_day_activity(conn, &filter)?;
    let sparse_days: Vec<(String, i64)> = day_activity
        .iter()
        .map(|row| (row.date.clone(), row.total_tokens))
        .collect();
    let days = complete_days(resolved.start, end_inclusive, &sparse_days);
    let sources = share_slices(&query::breakdown(conn, &filter, prices, "source")?);
    let model_rows = query::breakdown(conn, &filter, prices, "model")?;
    let models = top_models(&model_rows);
    let project_rows = if has_data {
        query::project_usage_summary(conn, &filter, prices)?
    } else {
        Vec::new()
    };
    let ranked_projects = rank_projects(&project_rows, totals.total_tokens);
    let metrics = has_data
        .then(|| {
            metrics::build(
                conn,
                &filter,
                &model_rows,
                &project_rows,
                &ranked_projects.aliases,
            )
        })
        .transpose()?;
    let cursor_events = crate::cursor_account::events_for_application_analytics(conn, &filter)?;
    let (insights, schedule, rhythm, circadian, late_night) = if has_data {
        let matrix = query::weekday_hour_matrix(conn, &filter)?;
        let hours = hourly_from_matrix(&matrix);
        let sessions = query::top_sessions(
            conn,
            &filter,
            prices,
            usize::try_from(totals.session_count.max(1)).unwrap_or(usize::MAX),
        )?;
        let schedule = compute_schedule(&hours);
        let insights = period_insights(
            &schedule,
            resolved.start,
            &days,
            &sessions,
            &ranked_projects.aliases,
        );
        let rhythm = build_rhythm(
            period.kind,
            resolved.start,
            end_inclusive,
            &day_activity,
            &cursor_events,
        );
        let circadian = build_circadian(
            resolved.start,
            end_inclusive,
            matrix,
            hours,
            schedule.peak_start_hour,
            schedule.peak_end_hour,
        );
        let late_night_raw = query::late_night_summary(conn, &filter)?;
        let late_night = build_late_night(
            late_night_raw,
            totals.total_tokens,
            &ranked_projects.aliases,
        )
        .or_else(|| {
            if period.kind != ReportPeriodKind::Year {
                return None;
            }
            let golden = query::golden_moment_summary(conn, &filter).ok().flatten();
            build_golden_moment(golden, totals.total_tokens, &ranked_projects.aliases)
        });
        (
            insights,
            schedule,
            Some(rhythm),
            Some(circadian),
            late_night,
        )
    } else {
        (Vec::new(), ScheduleSummary::default(), None, None, None)
    };
    let annual_review = match (period.kind, &rhythm) {
        (ReportPeriodKind::Year, Some(rhythm)) => Some(annual::build(
            conn,
            prices,
            resolved.start,
            end_inclusive,
            &totals,
            rhythm,
            &ranked_projects,
        )?),
        _ => None,
    };
    let wrapped = build_wrapped(WrappedInput {
        has_data,
        totals: &totals,
        days: &days,
        sources: &sources,
        model_rows: &model_rows,
        night_pct: schedule.night_pct,
        peak_start_hour: schedule.peak_start_hour,
        peak_end_hour: schedule.peak_end_hour,
        ranked_projects: &ranked_projects,
        rhythm,
        annual_review,
        metrics,
        circadian,
        late_night,
    });
    let cursor_account = cursor_account_slice(&cursor_events, prices, &ranked_projects.aliases);
    Ok(ReportDto {
        period_kind: period.kind,
        offset: resolved.offset,
        is_in_progress: resolved.is_in_progress,
        start_date: resolved.start.format("%Y-%m-%d").to_string(),
        end_date: end_inclusive.format("%Y-%m-%d").to_string(),
        has_data,
        totals,
        days,
        sources,
        models,
        insights,
        cursor_account,
        wrapped,
    })
}

fn cursor_account_slice(
    events: &[CursorUsageEvent],
    prices: &PriceTable,
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportCursorAccount> {
    let total_tokens: i64 = events.iter().map(CursorUsageEvent::total_tokens).sum();
    if total_tokens <= 0 {
        return None;
    }
    let refs: Vec<&CursorUsageEvent> = events.iter().collect();
    let (cost, _) = sum_cursor_event_costs(&refs, prices);
    let models = cursor_models(events);
    let redacted_models = models
        .iter()
        .map(|name| semantic::redact::redact_pair(name, project_aliases))
        .collect();
    Some(ReportCursorAccount {
        total_tokens,
        event_count: i64::try_from(events.len()).unwrap_or(i64::MAX),
        cost: cost.filter(|amount| *amount > 0.0),
        models,
        redacted_models,
    })
}

fn cursor_models(events: &[CursorUsageEvent]) -> Vec<String> {
    let mut totals: BTreeMap<&str, i64> = BTreeMap::new();
    for event in events {
        if unlabeled_model(&event.model) {
            continue;
        }
        *totals.entry(event.model.as_str()).or_insert(0) += event.total_tokens();
    }
    let mut rows: Vec<(&str, i64)> = totals.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    rows.into_iter()
        .take(3)
        .map(|(name, _)| name.to_string())
        .collect()
}

fn share_slices(rows: &[NamedAmount]) -> Vec<ReportShareSlice> {
    let rows: Vec<&NamedAmount> = rows.iter().filter(|row| row.total_tokens > 0).collect();
    let tokens: Vec<i64> = rows.iter().map(|row| row.total_tokens).collect();
    integer_pcts(&tokens)
        .into_iter()
        .zip(rows)
        .map(|(pct, row)| ReportShareSlice {
            name: row.name.clone(),
            pct,
        })
        .collect()
}

fn unlabeled_model(name: &str) -> bool {
    name.is_empty() || name == "（未标注）"
}

fn top_models(rows: &[NamedAmount]) -> Vec<String> {
    rows.iter()
        .filter(|row| row.total_tokens > 0)
        .filter(|row| !unlabeled_model(&row.name))
        .take(3)
        .map(|row| row.name.clone())
        .collect()
}

fn integer_pcts(tokens: &[i64]) -> Vec<i64> {
    let n = tokens.len();
    if n == 0 {
        return Vec::new();
    }
    let total: i64 = tokens.iter().sum();
    if total <= 0 {
        return vec![0; n];
    }
    if n == 1 {
        return vec![100];
    }
    let mut floors = Vec::with_capacity(n);
    let mut remainders = Vec::with_capacity(n);
    let mut used = 0i64;
    for (index, &token) in tokens.iter().enumerate() {
        let exact = token as f64 * 100.0 / total as f64;
        let floor = exact.floor() as i64;
        used += floor;
        floors.push(floor);
        remainders.push((exact - floor as f64, index));
    }
    remainders.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    let mut leftover = 100 - used;
    for (_, index) in remainders {
        if leftover <= 0 {
            break;
        }
        floors[index] += 1;
        leftover -= 1;
    }
    floors
}

#[derive(Default)]
struct ScheduleSummary {
    night_tokens: i64,
    total_tokens: i64,
    night_pct: i64,
    peak_start_hour: u8,
    peak_end_hour: u8,
}

fn compute_schedule(hours: &[i64; 24]) -> ScheduleSummary {
    let total_tokens: i64 = hours.iter().sum();
    let night_tokens: i64 = hours[..6].iter().sum();
    let peak_start_hour = peak_start_hour(hours);
    ScheduleSummary {
        night_tokens,
        total_tokens,
        night_pct: share_pct(night_tokens, total_tokens),
        peak_start_hour,
        peak_end_hour: (peak_start_hour + 4) % 24,
    }
}

fn period_insights(
    schedule: &ScheduleSummary,
    start: NaiveDate,
    days: &[ReportDayPoint],
    sessions: &[SessionRow],
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportInsight> {
    vec![
        ReportInsight::NightShare {
            night_tokens: schedule.night_tokens,
            total_tokens: schedule.total_tokens,
            pct: schedule.night_pct,
        },
        ReportInsight::PeakHours {
            start_hour: schedule.peak_start_hour,
            end_hour: schedule.peak_end_hour,
        },
        ReportInsight::BusiestDay {
            weekday: busiest_weekday(start, days),
        },
        top_session_insight(sessions, project_aliases),
    ]
}

fn top_session_insight(
    sessions: &[SessionRow],
    project_aliases: &BTreeMap<String, String>,
) -> ReportInsight {
    assert!(!sessions.is_empty(), "有数据时至少有一条会话");
    let mut best_priced: Option<&SessionRow> = None;
    for row in sessions {
        let Some(cost) = row.cost.filter(|cost| *cost > 0.0) else {
            continue;
        };
        let take = match best_priced.and_then(|current| current.cost) {
            None => true,
            Some(best_cost) => cost > best_cost,
        };
        if take {
            best_priced = Some(row);
        }
    }
    let (row, by) = match best_priced {
        Some(row) => (row, ReportTopSessionBy::Cost),
        None => (&sessions[0], ReportTopSessionBy::Tokens),
    };
    let project = row.project.trim();
    let project_alias = project_alias_for(project, project_aliases);
    ReportInsight::TopSession {
        by,
        source: row.source.clone(),
        session_id: row.session_id.clone(),
        project: if project.is_empty() {
            None
        } else {
            Some(project.to_string())
        },
        project_alias,
        cost: row.cost,
        total_tokens: row.total_tokens,
    }
}

fn complete_days(
    start: NaiveDate,
    end_inclusive: NaiveDate,
    sparse: &[(String, i64)],
) -> Vec<ReportDayPoint> {
    let lookup: std::collections::BTreeMap<&str, i64> = sparse
        .iter()
        .map(|(date, tokens)| (date.as_str(), *tokens))
        .collect();
    let mut days = Vec::new();
    let mut day = start;
    while day <= end_inclusive {
        let date = day.format("%Y-%m-%d").to_string();
        days.push(ReportDayPoint {
            total_tokens: lookup.get(date.as_str()).copied().unwrap_or(0),
            date,
        });
        day += Duration::days(1);
    }
    days
}

fn busiest_weekday(start: NaiveDate, days: &[ReportDayPoint]) -> u8 {
    assert!(!days.is_empty(), "有数据时按天序列必须覆盖周期内每一天");
    let mut best_index = 0usize;
    let mut best_tokens = i64::MIN;
    for (index, point) in days.iter().enumerate() {
        if point.total_tokens > best_tokens {
            best_tokens = point.total_tokens;
            best_index = index;
        }
    }
    let weekday = i64::from(start.weekday().num_days_from_monday()) + best_index as i64;
    (weekday.rem_euclid(7)) as u8
}

fn peak_start_hour(hours: &[i64; 24]) -> u8 {
    let window = |start: u8| -> i64 {
        (0..4)
            .map(|offset| hours[usize::from((start + offset) % 24)])
            .sum()
    };
    let mut best_start = 0u8;
    let mut best_sum = window(0);
    for start in 1..24u8 {
        let sum = window(start);
        if sum > best_sum {
            best_sum = sum;
            best_start = start;
        }
    }
    best_start
}

const CUSTOM_PERIOD_MAX_DAYS: i64 = 366;

pub(super) struct ResolvedPeriod {
    pub(super) start: NaiveDate,
    pub(super) end_exclusive: NaiveDate,
    pub(super) offset: u32,
    pub(super) is_in_progress: bool,
}

fn next_day(date: NaiveDate, err: &str) -> Result<NaiveDate, String> {
    date.checked_add_signed(Duration::days(1))
        .ok_or_else(|| err.to_string())
}

fn calendar_year_bounds(year: i32) -> Result<(NaiveDate, NaiveDate), String> {
    let start = NaiveDate::from_ymd_opt(year, 1, 1).ok_or_else(|| "年周期超出范围".to_string())?;
    let end = year
        .checked_add(1)
        .and_then(|next| NaiveDate::from_ymd_opt(next, 1, 1))
        .ok_or_else(|| "年周期超出范围".to_string())?;
    Ok((start, end))
}

fn resolve_in_progress(
    start: NaiveDate,
    today: NaiveDate,
    err: &str,
) -> Result<ResolvedPeriod, String> {
    Ok(ResolvedPeriod {
        start,
        end_exclusive: next_day(today, err)?,
        offset: 0,
        is_in_progress: true,
    })
}

fn completed_offset(period: &ReportPeriod) -> u32 {
    if period.include_current {
        period.offset - 1
    } else {
        period.offset
    }
}

fn resolve_period(period: &ReportPeriod, today: NaiveDate) -> Result<ResolvedPeriod, String> {
    match period.kind {
        ReportPeriodKind::Week => {
            let weekday = i64::from(today.weekday().num_days_from_monday());
            let current_week_start = today - Duration::days(weekday);
            if period.include_current && period.offset == 0 {
                return resolve_in_progress(current_week_start, today, "周周期超出范围");
            }
            let offset = completed_offset(period);
            let start = current_week_start
                .checked_sub_signed(Duration::days(7 * (i64::from(offset) + 1)))
                .ok_or_else(|| "周周期超出范围".to_string())?;
            let end = start
                .checked_add_signed(Duration::days(7))
                .ok_or_else(|| "周周期超出范围".to_string())?;
            Ok(ResolvedPeriod {
                start,
                end_exclusive: end,
                offset,
                is_in_progress: false,
            })
        }
        ReportPeriodKind::Month => {
            let current_month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
                .ok_or_else(|| "无法解析当前月".to_string())?;
            if period.include_current && period.offset == 0 {
                return resolve_in_progress(current_month_start, today, "月周期超出范围");
            }
            let offset = completed_offset(period);
            let start = current_month_start
                .checked_sub_months(Months::new(offset + 1))
                .ok_or_else(|| "月周期超出范围".to_string())?;
            let end = current_month_start
                .checked_sub_months(Months::new(offset))
                .ok_or_else(|| "月周期超出范围".to_string())?;
            Ok(ResolvedPeriod {
                start,
                end_exclusive: end,
                offset,
                is_in_progress: false,
            })
        }
        ReportPeriodKind::Year => {
            if period.include_current && period.offset == 0 {
                let start = NaiveDate::from_ymd_opt(today.year(), 1, 1)
                    .ok_or_else(|| "无法解析当前年".to_string())?;
                return resolve_in_progress(start, today, "年周期超出范围");
            }
            let offset = completed_offset(period);
            let delta = i32::try_from(offset)
                .ok()
                .and_then(|value| value.checked_add(1))
                .ok_or_else(|| "年周期超出范围".to_string())?;
            let target_year = today
                .year()
                .checked_sub(delta)
                .ok_or_else(|| "年周期超出范围".to_string())?;
            let (start, end) = calendar_year_bounds(target_year)?;
            Ok(ResolvedPeriod {
                start,
                end_exclusive: end,
                offset,
                is_in_progress: false,
            })
        }
        ReportPeriodKind::Custom => {
            resolve_custom_period(period.from.as_deref(), period.to.as_deref(), today)
        }
    }
}

fn resolve_custom_period(
    from: Option<&str>,
    to: Option<&str>,
    today: NaiveDate,
) -> Result<ResolvedPeriod, String> {
    let start = parse_iso_date(from.ok_or("区间缺少起始日")?)?;
    let end_inclusive = parse_iso_date(to.ok_or("区间缺少结束日")?)?;
    if start > today {
        return Err("起始日不能晚于今天".to_string());
    }
    if end_inclusive > today {
        return Err("结束日不能晚于今天".to_string());
    }
    if start > end_inclusive {
        return Err("起始日不能晚于结束日".to_string());
    }
    let days = (end_inclusive - start).num_days() + 1;
    if days > CUSTOM_PERIOD_MAX_DAYS {
        return Err(format!("区间最多 {CUSTOM_PERIOD_MAX_DAYS} 天"));
    }
    let end_exclusive = next_day(end_inclusive, "区间超出范围")?;
    Ok(ResolvedPeriod {
        start,
        end_exclusive,
        offset: 0,
        is_in_progress: end_inclusive == today,
    })
}

fn latest_usage_year_before(
    conn: &Connection,
    before_local_date: NaiveDate,
) -> Result<Option<i32>, String> {
    let to = work_timeline::local_midnight_utc(before_local_date) - Duration::milliseconds(1);
    let filter = Filter {
        from: None,
        to: Some(work_timeline::rfc3339_millis(to)),
        sources: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        providers: Vec::new(),
    };
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            store::rollup_is_ready(conn),
            None,
        ),
        &filter,
    );
    let sql = format!("SELECT MAX(d.last_at) FROM ({}) d", inner.sql);
    let latest: Option<String> = conn
        .query_row(&sql, params_from_iter(inner.params.iter()), |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    let Some(ts) = latest else {
        return Ok(None);
    };
    let year = billing_window::parse_occurred_at(&ts)
        .map(|dt| dt.with_timezone(&Local).date_naive().year())
        .filter(|year| *year < before_local_date.year());
    Ok(year)
}

fn parse_iso_date(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| format!("无法解析日期：{value}"))
}

fn usage_record_count(conn: &Connection, filter: &Filter) -> Result<i64, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    let sql = format!(
        "SELECT COALESCE(SUM(d.record_count), 0) FROM ({}) d",
        inner.sql
    );
    conn.query_row(&sql, params_from_iter(inner.params.iter()), |row| {
        row.get(0)
    })
    .map_err(|e| e.to_string())
}

/// 本地半开区间 `[start, end)`，转换成 Filter 的闭区间（`to` 含最后一毫秒）。
pub(super) fn period_filter(start: NaiveDate, end_exclusive: NaiveDate) -> Filter {
    let from = work_timeline::local_midnight_utc(start);
    let to = work_timeline::local_midnight_utc(end_exclusive) - Duration::milliseconds(1);
    Filter {
        from: Some(work_timeline::rfc3339_millis(from)),
        to: Some(work_timeline::rfc3339_millis(to)),
        sources: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        providers: Vec::new(),
    }
}

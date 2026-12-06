//! 5 分钟 idle gap 活跃时长。
//!
//! 只在同一 `(source, session_id)` 内把相邻调用连起来：间隔 `> 0` 且 `<= 5 分钟` 的那段算活跃。
//! 单独一次调用不占时长，别的会话落在空隙里也不会把两头接上。
//! 跨会话的区间再取并集，重叠墙钟只计一次。
//! 热力和连续天数用本地时区，和 `work_timeline::local_midnight_utc` 同一套日历日。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, Timelike, Utc};

use crate::behavior_health::{
    build_active_duration_histogram, build_autonomy_histogram, build_message_histogram,
};
use crate::billing_window::parse_occurred_at;
use crate::domain::{BehaviorIndexCoverageDto, BehaviorPortraitDto, UsageRecord};

const HEAT_CELLS: usize = 168;
type ActivityInterval = (DateTime<Utc>, DateTime<Utc>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActivitySample {
    pub at: DateTime<Utc>,
    pub source: String,
    pub session_id: String,
    pub total_tokens: i64,
}

impl ActivitySample {
    pub(crate) fn from_usage(record: &UsageRecord) -> Option<Self> {
        let at = parse_occurred_at(&record.occurred_at)?;
        Some(Self {
            at,
            source: record.source.as_str().to_string(),
            session_id: record.session_id.clone(),
            total_tokens: record.total_tokens,
        })
    }
}

pub(crate) fn portrait(samples: &[ActivitySample]) -> BehaviorPortraitDto {
    let (intervals, per_session_minutes) = session_intervals_and_durations(samples);
    let mut heatmap = [0.0; HEAT_CELLS];
    for (start, end) in &intervals {
        add_interval_to_heatmap(&mut heatmap, *start, *end);
    }
    let (busiest_weekday, busiest_hour, busiest_minutes) = busiest(&heatmap);
    let (session_count, session_token_median, session_token_p90) = session_token_stats(samples);
    BehaviorPortraitDto {
        active_minutes: interval_minutes(&intervals),
        heatmap_minutes: heatmap.to_vec(),
        busiest_weekday,
        busiest_hour,
        busiest_minutes,
        streak_days: longest_streak(samples),
        session_count,
        session_token_median,
        session_token_p90,
        index_coverage: BehaviorIndexCoverageDto::default(),
        message_histogram: build_message_histogram(&[]),
        active_duration_histogram: build_active_duration_histogram(&per_session_minutes),
        autonomy_histogram: build_autonomy_histogram(&[]),
        total_tool_calls: 0,
        top_tools: Vec::new(),
        tool_categories: Vec::new(),
        tool_trend_weeks: Vec::new(),
        top_skills: Vec::new(),
        context_health: Vec::new(),
    }
}

/// 窗口两侧各留一个 5 分钟邻点，接上跨过边界的间隙，再把区间裁进 `[start, end)`。
/// 裁完的分钟只归这一侧；另一侧用自己的窗口再裁，同一段不会算两次。
pub(crate) fn minutes_in_range(
    samples: &[ActivitySample],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> f64 {
    let gap = idle_gap();
    let scoped: Vec<ActivitySample> = samples
        .iter()
        .filter(|sample| sample.at >= start - gap && sample.at < end + gap)
        .cloned()
        .collect();
    let clipped = session_intervals(&scoped)
        .into_iter()
        .filter_map(|(interval_start, interval_end)| {
            let clipped_start = interval_start.max(start);
            let clipped_end = interval_end.min(end);
            (clipped_end > clipped_start).then_some((clipped_start, clipped_end))
        })
        .collect::<Vec<_>>();
    interval_minutes(&clipped)
}

fn idle_gap() -> Duration {
    Duration::minutes(5)
}

fn session_intervals(samples: &[ActivitySample]) -> Vec<ActivityInterval> {
    session_intervals_and_durations(samples).0
}

fn session_intervals_and_durations(
    samples: &[ActivitySample],
) -> (Vec<ActivityInterval>, Vec<f64>) {
    let mut by_session: BTreeMap<(String, String), Vec<DateTime<Utc>>> = BTreeMap::new();
    for sample in samples {
        by_session
            .entry((sample.source.clone(), sample.session_id.clone()))
            .or_default()
            .push(sample.at);
    }
    let gap = idle_gap();
    let mut intervals = Vec::new();
    let mut per_session_minutes = Vec::with_capacity(by_session.len());
    for times in by_session.values_mut() {
        times.sort();
        let mut session_ms = 0_i64;
        for pair in times.windows(2) {
            let delta = pair[1] - pair[0];
            if delta > Duration::zero() && delta <= gap {
                session_ms += delta.num_milliseconds();
                intervals.push((pair[0], pair[1]));
            }
        }
        per_session_minutes.push(session_ms as f64 / 60_000.0);
    }
    (merge_intervals(intervals), per_session_minutes)
}

fn merge_intervals(mut intervals: Vec<ActivityInterval>) -> Vec<ActivityInterval> {
    intervals.sort_by_key(|interval| interval.0);
    let mut merged: Vec<(DateTime<Utc>, DateTime<Utc>)> = Vec::new();
    for (start, end) in intervals {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 {
                if end > last.1 {
                    last.1 = end;
                }
                continue;
            }
        }
        merged.push((start, end));
    }
    merged
}

fn interval_minutes(intervals: &[(DateTime<Utc>, DateTime<Utc>)]) -> f64 {
    intervals
        .iter()
        .map(|(start, end)| (*end - *start).num_milliseconds() as f64 / 60_000.0)
        .sum()
}

fn add_interval_to_heatmap(heat: &mut [f64; HEAT_CELLS], start: DateTime<Utc>, end: DateTime<Utc>) {
    let mut cursor = start;
    while cursor < end {
        let local = cursor.with_timezone(&Local);
        let slice_end = end.min(next_local_hour(local));
        if slice_end <= cursor {
            break;
        }
        let minutes = (slice_end - cursor).num_milliseconds() as f64 / 60_000.0;
        let weekday = local.weekday().num_days_from_monday() as usize;
        let hour = local.hour() as usize;
        if let Some(cell) = heat.get_mut(weekday * 24 + hour) {
            *cell += minutes;
        }
        cursor = slice_end;
    }
}

fn next_local_hour(local: DateTime<Local>) -> DateTime<Utc> {
    let Some(truncated) = local.date_naive().and_hms_opt(local.hour(), 0, 0) else {
        return local.with_timezone(&Utc) + Duration::hours(1);
    };
    let next_naive = truncated + Duration::hours(1);
    match next_naive.and_local_timezone(Local) {
        LocalResult::Single(dt) => dt.with_timezone(&Utc),
        LocalResult::Ambiguous(earliest, _) => earliest.with_timezone(&Utc),
        LocalResult::None => local.with_timezone(&Utc) + Duration::hours(1),
    }
}

fn busiest(heat: &[f64; HEAT_CELLS]) -> (Option<u8>, Option<u8>, f64) {
    let mut best_at = None;
    let mut best = 0.0;
    for (index, value) in heat.iter().enumerate() {
        if *value > best {
            best = *value;
            best_at = Some(index);
        }
    }
    match best_at {
        Some(index) => (
            u8::try_from(index / 24).ok(),
            u8::try_from(index % 24).ok(),
            best,
        ),
        None => (None, None, 0.0),
    }
}

fn longest_streak(samples: &[ActivitySample]) -> i64 {
    let days = samples
        .iter()
        .map(|sample| local_date(sample.at))
        .collect::<BTreeSet<_>>();
    let mut best = 0_i64;
    let mut run = 0_i64;
    let mut previous: Option<NaiveDate> = None;
    for day in days {
        run = if previous.and_then(|previous_day| previous_day.succ_opt()) == Some(day) {
            run + 1
        } else {
            1
        };
        best = best.max(run);
        previous = Some(day);
    }
    best
}

fn local_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Local).date_naive()
}

fn session_token_stats(samples: &[ActivitySample]) -> (i64, Option<f64>, Option<f64>) {
    let mut totals: BTreeMap<(String, String), i64> = BTreeMap::new();
    for sample in samples {
        *totals
            .entry((sample.source.clone(), sample.session_id.clone()))
            .or_default() += sample.total_tokens;
    }
    let mut values: Vec<i64> = totals.into_values().collect();
    let count = i64::try_from(values.len()).unwrap_or(i64::MAX);
    if values.is_empty() {
        return (0, None, None);
    }
    values.sort_unstable();
    (
        count,
        Some(quantile(&values, 0.5)),
        Some(quantile(&values, 0.9)),
    )
}

/// 与 `summarize_latency_quantiles` 相同的线性插值：位置 `q * (n - 1)`。
fn quantile(sorted: &[i64], q: f64) -> f64 {
    let last = sorted.len() - 1;
    if last == 0 {
        return sorted[0] as f64;
    }
    let pos = q * last as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    let left = sorted[lo] as f64;
    let right = sorted[hi] as f64;
    left + (right - left) * frac
}

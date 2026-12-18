//! 报告 Wrapped 消耗记录时序查询：本地 00:00 日历日活动明细、7×24 星期×小时矩阵与
//! 05:00 逻辑切日深夜（00:00–04:59）汇总。所有查询均在 `aggregate` 具有内存等价实现。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, Offset, Timelike, Utc};
use rusqlite::{params, params_from_iter, Connection};

use crate::billing_window;
use crate::domain::{
    call_latency_metrics, non_cache_tokens, Filter, GoldenMomentKind, GoldenMomentQuerySummary,
    LateNightQuerySummary, LocalDayActivityRow, MarathonSessionQuerySummary,
    ModelLatencyAccumulator, NamedAmount, OverviewDto, PriceTable, ProjectUsageRow,
    ReportRhythmDaySource, SessionRow, Source, TokenDisplayBasis,
};
use crate::rollup_source::{rollup_source, RollupSource};
use crate::rollup_split::rollup_plan;

use super::sql::{filter_clauses, unwrap_latest_key_sql, where_sql};
use super::stream::{
    finish_breakdown, finish_project_usage_rows, BreakdownAcc, FastPriceLookup, OverviewAcc,
};

/// 按 UTC 天缓存本地时区偏移，消除对每条记录调用 SQLite `strftime('localtime')` / `localtime_r`
/// 带来的全局 TZ 锁开销；在夏令时切换日（首尾偏移不同）自动回退到精确 `with_timezone(&Local)`。
pub(crate) struct LocalClockCache {
    day_offsets: HashMap<i64, Option<FixedOffset>>,
    date_strings: HashMap<NaiveDate, String>,
}

impl LocalClockCache {
    pub(crate) fn new() -> Self {
        Self {
            day_offsets: HashMap::with_capacity(256),
            date_strings: HashMap::with_capacity(256),
        }
    }

    #[inline]
    fn local_parts(&mut self, ts: &str) -> Option<(NaiveDate, usize, u8, u8, u8)> {
        let dt = parse_rfc3339_utc_fast(ts)?;
        let utc_day = dt.timestamp().div_euclid(86_400);
        let fixed = *self.day_offsets.entry(utc_day).or_insert_with(|| {
            let start = DateTime::from_timestamp(utc_day * 86_400, 0)?;
            let end = DateTime::from_timestamp(utc_day * 86_400 + 86_399, 0)?;
            let o1 = start.with_timezone(&Local).offset().fix();
            let o2 = end.with_timezone(&Local).offset().fix();
            (o1 == o2).then_some(o1)
        });
        match fixed {
            Some(offset) => {
                let local = dt.with_timezone(&offset);
                Some((
                    local.date_naive(),
                    local.weekday().num_days_from_monday() as usize,
                    local.hour() as u8,
                    local.minute() as u8,
                    local.second() as u8,
                ))
            }
            None => {
                let local = dt.with_timezone(&Local);
                Some((
                    local.date_naive(),
                    local.weekday().num_days_from_monday() as usize,
                    local.hour() as u8,
                    local.minute() as u8,
                    local.second() as u8,
                ))
            }
        }
    }

    fn format_date(&mut self, date: NaiveDate) -> &str {
        self.date_strings
            .entry(date)
            .or_insert_with(|| date.format("%Y-%m-%d").to_string())
    }
}

#[inline]
fn parse_2(bytes: &[u8], idx: usize) -> Option<u32> {
    let a = bytes[idx].wrapping_sub(b'0');
    let b = bytes[idx + 1].wrapping_sub(b'0');
    (a <= 9 && b <= 9).then_some((a as u32) * 10 + (b as u32))
}

#[inline]
fn parse_4(bytes: &[u8], idx: usize) -> Option<i32> {
    let hi = parse_2(bytes, idx)? as i32;
    let lo = parse_2(bytes, idx + 2)? as i32;
    Some(hi * 100 + lo)
}

/// 快速解析常见 `YYYY-MM-DDTHH:MM:SS(.frac)?(Z|[+-]HH:MM)`，非常规格式回退到 `parse_occurred_at`。
#[inline]
fn parse_rfc3339_utc_fast(ts: &str) -> Option<DateTime<Utc>> {
    let bytes = ts.as_bytes();
    if bytes.len() >= 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && matches!(bytes[10], b'T' | b't' | b' ')
        && bytes[13] == b':'
        && bytes[16] == b':'
    {
        if let (Some(year), Some(month), Some(day), Some(hour), Some(min), Some(sec)) = (
            parse_4(bytes, 0),
            parse_2(bytes, 5),
            parse_2(bytes, 8),
            parse_2(bytes, 11),
            parse_2(bytes, 14),
            parse_2(bytes, 17),
        ) {
            let mut pos = 19;
            if pos < bytes.len() && bytes[pos] == b'.' {
                pos += 1;
                let frac_start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                if pos == frac_start {
                    return billing_window::parse_occurred_at(ts);
                }
            }
            let offset_secs: Option<i64> =
                if pos + 1 == bytes.len() && matches!(bytes[pos], b'Z' | b'z') {
                    Some(0)
                } else if pos + 6 == bytes.len()
                    && matches!(bytes[pos], b'+' | b'-')
                    && bytes[pos + 3] == b':'
                {
                    let sign = if bytes[pos] == b'+' { 1i64 } else { -1i64 };
                    match (parse_2(bytes, pos + 1), parse_2(bytes, pos + 4)) {
                        (Some(oh), Some(om)) if oh < 24 && om < 60 => {
                            Some(sign * (i64::from(oh) * 3600 + i64::from(om) * 60))
                        }
                        _ => None,
                    }
                } else {
                    None
                };
            if let Some(offset_secs) = offset_secs {
                if let Some(naive) = NaiveDate::from_ymd_opt(year, month, day)
                    .and_then(|d| d.and_hms_opt(hour, min, sec))
                {
                    let utc_secs = naive.and_utc().timestamp() - offset_secs;
                    if let Some(dt) = DateTime::from_timestamp(utc_secs, 0) {
                        return Some(dt);
                    }
                }
            }
        }
    }
    billing_window::parse_occurred_at(ts)
}

/// 报告构建单遍全量扫描产物：一次 `usage_records` 扫描同时产出汇总、来源/模型/项目拆分、
/// Top 会话、马拉松会话、按日活动、7×24 矩阵、熬夜/黄金时刻、响应速度分组与（年报时）年度活动，
/// 彻底省去 10+ 次全表重复扫描、SQLite 临时排序与临时价目表安装。
pub(crate) struct ReportFullScan {
    pub record_count: i64,
    pub totals: OverviewDto,
    pub source_rows: Vec<NamedAmount>,
    pub model_rows: Vec<NamedAmount>,
    pub project_rows: Vec<ProjectUsageRow>,
    pub top_session: Option<SessionRow>,
    pub marathon_session: Option<MarathonSessionQuerySummary>,
    pub day_activity: Vec<LocalDayActivityRow>,
    pub weekday_hour_matrix: [[i64; 24]; 7],
    pub late_night: Option<LateNightQuerySummary>,
    pub golden_moment: Option<GoldenMomentQuerySummary>,
    pub response_speed_groups: BTreeMap<(String, String), ModelLatencyAccumulator>,
    pub annual_activity: Option<AnnualActivity>,
}

#[derive(Default)]
struct ScanDayAcc {
    total_tokens: i64,
    tokens_by_source: HashMap<String, i64>,
    sessions_by_source: HashMap<String, HashSet<String>>,
}

#[derive(Default)]
struct ReportSessionAcc {
    turn_count: i64,
    total_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    started_at: String,
    ended_at: String,
    project_at: String,
    project: String,
    model_at: String,
    model: String,
    file_at: String,
    source_file: String,
    cost: Option<f64>,
    unpriced: bool,
}

#[inline]
fn update_latest_field(best_at: &mut String, best_val: &mut String, at: &str, val: &str) {
    if val.is_empty() {
        return;
    }
    if best_at.is_empty() || (at, val) > (best_at.as_str(), best_val.as_str()) {
        best_at.clear();
        best_at.push_str(at);
        best_val.clear();
        best_val.push_str(val);
    }
}

pub(crate) fn report_full_scan(
    conn: &Connection,
    filter: &Filter,
    prices: &PriceTable,
    include_golden_moment: bool,
    include_annual: bool,
) -> Result<ReportFullScan, String> {
    let (clauses, params) = filter_clauses(filter);
    let project_expr = crate::canonical_project::sql_expr("r");
    let sql = format!(
        "SELECT r.occurred_at, r.source, r.session_id, {project_expr}, r.total_tokens,
                r.model, r.provider, r.service_tier, r.source_file,
                r.input_tokens, r.output_tokens, r.cache_read_tokens,
                r.cache_creation_tokens, r.cache_creation_1h_tokens,
                r.reasoning_tokens, r.native_cost,
                r.ttft_ms, r.decode_ms
         FROM usage_records r {}",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;

    let mut lookup = FastPriceLookup::new(prices);
    let mut clock = LocalClockCache::new();
    let mut record_count = 0i64;
    let mut overview_acc = OverviewAcc::default();
    let mut source_map: HashMap<String, BreakdownAcc> = HashMap::with_capacity(8);
    let mut model_map: HashMap<String, BreakdownAcc> = HashMap::with_capacity(32);
    let mut project_map: super::stream::ProjectUsageAccMap = HashMap::with_capacity(32);
    let mut session_map: HashMap<String, HashMap<String, ReportSessionAcc>> =
        HashMap::with_capacity(8);
    let mut days: HashMap<NaiveDate, ScanDayAcc> = HashMap::with_capacity(256);
    let mut matrix = [[0i64; 24]; 7];
    let mut late_night_days: BTreeSet<NaiveDate> = BTreeSet::new();
    let mut late_night_tokens = 0i64;
    let mut late_night_best: Option<LateNightCandidate> = None;
    let mut golden_acc = GoldenMomentAcc::default();
    let mut speed_slots: Vec<((String, String), ModelLatencyAccumulator)> = Vec::new();
    let mut annual_raw: HashMap<(NaiveDate, String, String), i64> = if include_annual {
        HashMap::with_capacity(512)
    } else {
        HashMap::new()
    };

    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        record_count += 1;
        let occurred_at = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let source = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let session_id = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let project = row
            .get_ref(3)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let total_tokens: i64 = row.get(4).map_err(|e| e.to_string())?;
        let model = row
            .get_ref(5)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let provider = row
            .get_ref(6)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let service_tier = row
            .get_ref(7)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let source_file = row
            .get_ref(8)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let input_tokens: i64 = row.get(9).map_err(|e| e.to_string())?;
        let output_tokens: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cache_read_tokens: i64 = row.get(11).map_err(|e| e.to_string())?;
        let cache_creation_tokens: i64 = row.get(12).map_err(|e| e.to_string())?;
        let cache_creation_1h_tokens: i64 = row.get(13).map_err(|e| e.to_string())?;
        let reasoning_tokens: i64 = row.get(14).map_err(|e| e.to_string())?;
        let native_cost: Option<f64> = row.get(15).map_err(|e| e.to_string())?;
        let ttft_ms: Option<i64> = row.get(16).map_err(|e| e.to_string())?;
        let decode_ms: Option<i64> = row.get(17).map_err(|e| e.to_string())?;

        // 0. 实时套价（单次 15ns 查表 + 纯浮点计算）
        let entry = lookup.get(model, provider);
        let attr = pricing::apply_entry_attribution(
            &pricing::PricedUsage {
                model,
                provider,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_creation_tokens,
                cache_creation_1h_tokens,
                native_cost,
                service_tier,
            },
            entry,
        );

        // 1. overview / sources / models / projects / sessions
        overview_acc.add_row(
            source,
            session_id,
            total_tokens,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            reasoning_tokens,
            1,
            &attr,
        );

        let src_acc = if let Some(existing) = source_map.get_mut(source) {
            existing
        } else {
            source_map.entry(source.to_owned()).or_default()
        };
        src_acc.add(
            total_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            1,
            &attr,
        );

        let mod_acc = if let Some(existing) = model_map.get_mut(model) {
            existing
        } else {
            model_map.entry(model.to_owned()).or_default()
        };
        mod_acc.add(
            total_tokens,
            cache_read_tokens,
            cache_creation_tokens,
            1,
            &attr,
        );

        let proj_acc = if let Some(existing) = project_map.get_mut(project) {
            existing
        } else {
            project_map
                .entry(project.to_owned())
                .or_insert_with(|| (0, HashMap::with_capacity(4), None))
        };
        proj_acc.0 += total_tokens;
        if let Some(set) = proj_acc.1.get_mut(source) {
            if !set.contains(session_id) {
                set.insert(session_id.to_owned());
            }
        } else {
            let mut set = HashSet::with_capacity(8);
            set.insert(session_id.to_owned());
            proj_acc.1.insert(source.to_owned(), set);
        }
        if let Some(amount) = attr.derived.amount {
            proj_acc.2 = Some(proj_acc.2.unwrap_or(0.0) + amount);
        }

        let by_session = if let Some(map) = session_map.get_mut(source) {
            map
        } else {
            session_map
                .entry(source.to_owned())
                .or_insert_with(|| HashMap::with_capacity(64))
        };
        let sess_acc = if let Some(existing) = by_session.get_mut(session_id) {
            existing
        } else {
            by_session.entry(session_id.to_owned()).or_default()
        };
        sess_acc.turn_count += 1;
        sess_acc.total_tokens += total_tokens;
        sess_acc.cache_read_tokens += cache_read_tokens;
        sess_acc.cache_creation_tokens += cache_creation_tokens;
        if sess_acc.started_at.is_empty() || occurred_at < sess_acc.started_at.as_str() {
            sess_acc.started_at.clear();
            sess_acc.started_at.push_str(occurred_at);
        }
        if sess_acc.ended_at.is_empty() || occurred_at > sess_acc.ended_at.as_str() {
            sess_acc.ended_at.clear();
            sess_acc.ended_at.push_str(occurred_at);
        }
        update_latest_field(
            &mut sess_acc.project_at,
            &mut sess_acc.project,
            occurred_at,
            project,
        );
        update_latest_field(
            &mut sess_acc.model_at,
            &mut sess_acc.model,
            occurred_at,
            model,
        );
        update_latest_field(
            &mut sess_acc.file_at,
            &mut sess_acc.source_file,
            occurred_at,
            source_file,
        );
        if let Some(amount) = attr.derived.amount {
            sess_acc.cost = Some(sess_acc.cost.unwrap_or(0.0) + amount);
        }
        if attr.derived.unpriced {
            sess_acc.unpriced = true;
        }

        // 2. 响应速度样本（不依赖本地时区解析）
        if (ttft_ms.is_some() || decode_ms.is_some()) && !model.is_empty() && model != "（未标注）"
        {
            let metrics = call_latency_metrics(
                Source::parse(source),
                ttft_ms,
                decode_ms,
                output_tokens,
                reasoning_tokens,
            );
            if metrics.ttft_ms.is_some() || metrics.tokens_per_second.is_some() {
                let slot = if let Some(pos) = speed_slots
                    .iter()
                    .position(|((s, m), _)| s == source && m == model)
                {
                    pos
                } else {
                    let pos = speed_slots.len();
                    speed_slots.push((
                        (source.to_owned(), model.to_owned()),
                        ModelLatencyAccumulator::default(),
                    ));
                    pos
                };
                speed_slots[slot].1.add(metrics);
            }
        }

        let Some((local_date, weekday, hour, minute, second)) = clock.local_parts(occurred_at)
        else {
            continue;
        };

        // 3. 星期×小时矩阵
        matrix[weekday][usize::from(hour)] += total_tokens;

        // 4. 本地日历日活动
        let day_acc = days.entry(local_date).or_default();
        day_acc.total_tokens += total_tokens;
        if let Some(tok) = day_acc.tokens_by_source.get_mut(source) {
            *tok += total_tokens;
        } else {
            day_acc
                .tokens_by_source
                .insert(source.to_owned(), total_tokens);
        }
        if let Some(sessions) = day_acc.sessions_by_source.get_mut(source) {
            if !sessions.contains(session_id) {
                sessions.insert(session_id.to_owned());
            }
        } else {
            let mut set = HashSet::with_capacity(8);
            set.insert(session_id.to_owned());
            day_acc.sessions_by_source.insert(source.to_owned(), set);
        }

        // 5. 熬夜汇总（仅 00:00–04:59 且 total_tokens > 0）
        if total_tokens > 0 && hour <= 4 {
            late_night_days.insert(local_date);
            late_night_tokens += total_tokens;
            let maybe_better = match late_night_best.as_ref() {
                None => true,
                Some(current) => {
                    (hour, minute, second) >= (current.hour, current.minute, current.second)
                }
            };
            if maybe_better {
                let candidate = LateNightCandidate {
                    local_date: clock.format_date(local_date).to_owned(),
                    hour,
                    minute,
                    second,
                    occurred_at: occurred_at.to_owned(),
                    source: source.to_owned(),
                    session_id: session_id.to_owned(),
                    project: project.to_owned(),
                    total_tokens,
                };
                if late_night_best
                    .as_ref()
                    .is_none_or(|current| is_later_candidate(&candidate, current))
                {
                    late_night_best = Some(candidate);
                }
            }
        }

        // 6. 黄金时刻（仅在年报且目前尚未见到任何深夜记录时累积）
        if include_golden_moment && late_night_best.is_none() && total_tokens > 0 {
            let date_str = clock.format_date(local_date).to_owned();
            golden_acc.observe_fast(
                &date_str,
                hour,
                minute,
                second,
                occurred_at,
                source,
                session_id,
                project,
                total_tokens,
            );
        }

        // 7. 年度活动（仅年报）
        if include_annual {
            let key = (local_date, model.to_owned(), project.to_owned());
            *annual_raw.entry(key).or_insert(0) += total_tokens;
        }
    }

    // 整理 top_session 与 marathon_session
    let mut top_session: Option<SessionRow> = None;
    let mut best_marathon: Option<(String, String, i64, i64, String, String, String)> = None;
    for (source, by_session) in session_map {
        for (session_id, acc) in by_session {
            if include_annual && acc.total_tokens > 0 {
                let take_marathon = match &best_marathon {
                    None => true,
                    Some((bs, bsid, bturns, btoks, _, _, _)) => {
                        (acc.turn_count, acc.total_tokens) > (*bturns, *btoks)
                            || ((acc.turn_count, acc.total_tokens) == (*bturns, *btoks)
                                && (source.as_str(), session_id.as_str())
                                    < (bs.as_str(), bsid.as_str()))
                    }
                };
                if take_marathon {
                    best_marathon = Some((
                        source.clone(),
                        session_id.clone(),
                        acc.turn_count,
                        acc.total_tokens,
                        acc.started_at.clone(),
                        acc.ended_at.clone(),
                        acc.project.clone(),
                    ));
                }
            }

            let row = SessionRow {
                source: source.clone(),
                session_id,
                total_tokens: acc.total_tokens,
                started_at: acc.started_at,
                ended_at: acc.ended_at,
                project: acc.project,
                model: acc.model,
                source_file: acc.source_file,
                cost: acc.cost,
                unpriced: acc.unpriced,
                non_cache_tokens: non_cache_tokens(
                    acc.total_tokens,
                    acc.cache_read_tokens,
                    acc.cache_creation_tokens,
                ),
                timing: Default::default(),
            };
            let take_top = match &top_session {
                None => true,
                Some(best) => is_better_report_session(&row, best),
            };
            if take_top {
                top_session = Some(row);
            }
        }
    }

    let marathon_session = best_marathon.map(
        |(source, session_id, turn_count, total_tokens, started_at, ended_at, project)| {
            let (local_date, duration_minutes) =
                marathon_local_date_and_minutes(&started_at, &ended_at);
            MarathonSessionQuerySummary {
                local_date,
                source,
                session_id,
                turn_count,
                total_tokens,
                duration_minutes,
                project,
            }
        },
    );

    // 整理 day_activity（按日期升序）
    let mut day_entries: Vec<(NaiveDate, ScanDayAcc)> = days.into_iter().collect();
    day_entries.sort_by_key(|(date, _)| *date);
    let day_activity = day_entries
        .into_iter()
        .map(|(date, acc)| {
            let session_count = acc
                .sessions_by_source
                .values()
                .map(|set| set.len() as i64)
                .sum();
            let mut sources: Vec<ReportRhythmDaySource> = acc
                .tokens_by_source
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
                date: clock.format_date(date).to_owned(),
                total_tokens: acc.total_tokens,
                session_count,
                top_source,
                sources,
            }
        })
        .collect();

    // 整理 late_night（若有命中，按复合索引补查一次跨午夜 EXISTS）
    let late_night = if let Some(latest) = late_night_best {
        let logical_date = previous_calendar_date(&latest.local_date)?;
        let crossed_midnight = session_active_after_5am_on_local_date(
            conn,
            &latest.source,
            &latest.session_id,
            &logical_date,
            &mut clock,
        )?;
        Some(LateNightQuerySummary {
            latest_calendar_date: latest.local_date,
            latest_logical_date: logical_date,
            latest_hour: latest.hour,
            latest_minute: latest.minute,
            latest_source: latest.source,
            latest_session_id: latest.session_id,
            latest_project: latest.project,
            latest_session_crossed_midnight: crossed_midnight,
            late_night_days: u32::try_from(late_night_days.len()).unwrap_or(u32::MAX),
            late_night_tokens,
        })
    } else {
        None
    };

    let golden_moment = if include_golden_moment && late_night.is_none() {
        golden_acc.finish()
    } else {
        None
    };

    let response_speed_groups: BTreeMap<(String, String), ModelLatencyAccumulator> =
        speed_slots.into_iter().collect();

    let annual_activity = if include_annual {
        let mut out = AnnualActivity::new();
        for ((date, model, project), tokens) in annual_raw {
            if tokens > 0 {
                out.insert((clock.format_date(date).to_owned(), model, project), tokens);
            }
        }
        Some(out)
    } else {
        None
    };

    Ok(ReportFullScan {
        record_count,
        totals: overview_acc.finish(),
        source_rows: finish_breakdown(
            source_map.into_iter().collect(),
            "source",
            TokenDisplayBasis::WithCache,
        ),
        model_rows: finish_breakdown(
            model_map.into_iter().collect(),
            "model",
            TokenDisplayBasis::WithCache,
        ),
        project_rows: finish_project_usage_rows(project_map),
        top_session,
        marathon_session,
        day_activity,
        weekday_hour_matrix: matrix,
        late_night,
        golden_moment,
        response_speed_groups,
        annual_activity,
    })
}

fn is_better_report_session(cand: &SessionRow, best: &SessionRow) -> bool {
    let cand_priced = cand.cost.is_some_and(|c| c > 0.0);
    let best_priced = best.cost.is_some_and(|c| c > 0.0);
    if cand_priced != best_priced {
        return cand_priced;
    }
    if cand_priced {
        let cmp = cand
            .cost
            .unwrap_or(0.0)
            .total_cmp(&best.cost.unwrap_or(0.0));
        if cmp != std::cmp::Ordering::Equal {
            return cmp == std::cmp::Ordering::Greater;
        }
    }
    let tok_cmp = cand.total_tokens.cmp(&best.total_tokens);
    if tok_cmp != std::cmp::Ordering::Equal {
        return tok_cmp == std::cmp::Ordering::Greater;
    }
    (cand.source.as_str(), cand.session_id.as_str())
        < (best.source.as_str(), best.session_id.as_str())
}

fn session_active_after_5am_on_local_date(
    conn: &Connection,
    source: &str,
    session_id: &str,
    target_local_date: &str,
    clock: &mut LocalClockCache,
) -> Result<bool, String> {
    let target = NaiveDate::parse_from_str(target_local_date, "%Y-%m-%d")
        .map_err(|_| format!("无法解析本地日期：{target_local_date}"))?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT r.occurred_at
             FROM usage_records r INDEXED BY idx_usage_source_session
             WHERE r.source = ?1 AND r.session_id = ?2",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params![source, session_id])
        .map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let occurred_at = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        if let Some((local_date, _, hour, _, _)) = clock.local_parts(occurred_at) {
            if local_date == target && hour >= 5 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn detail_rollup_source(conn: &Connection, filter: &Filter) -> RollupSource {
    rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            Some("hour"),
        ),
        filter,
    )
}

/// 年报以本地日期、模型、规范项目为键，跨来源合并后再做活跃日去重。
pub(crate) type AnnualActivity = BTreeMap<(String, String, String), i64>;

pub(crate) fn annual_activity(
    conn: &Connection,
    filter: &Filter,
) -> Result<AnnualActivity, String> {
    let (clauses, params) = filter_clauses(filter);
    let project_expr = crate::canonical_project::sql_expr("r");
    let sql = format!(
        "SELECT r.occurred_at, r.model, {project_expr}, r.total_tokens
         FROM usage_records r {}",
        where_sql(&clauses),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params_from_iter(params.iter()))
        .map_err(|e| e.to_string())?;
    let mut clock = LocalClockCache::new();
    let mut acc: HashMap<(NaiveDate, String, String), i64> = HashMap::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let occurred_at = row
            .get_ref(0)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let Some((local_date, _, _, _, _)) = clock.local_parts(occurred_at) else {
            continue;
        };
        let model = row
            .get_ref(1)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let project = row
            .get_ref(2)
            .and_then(|v| Ok(v.as_str()?))
            .map_err(|e| e.to_string())?;
        let tokens: i64 = row.get(3).map_err(|e| e.to_string())?;
        *acc.entry((local_date, model.to_owned(), project.to_owned()))
            .or_insert(0) += tokens;
    }
    let mut out = AnnualActivity::new();
    for ((date, model, project), tokens) in acc {
        if tokens > 0 {
            out.insert((clock.format_date(date).to_owned(), model, project), tokens);
        }
    }
    Ok(out)
}

/// 按本地 00:00 日历日汇总 token、会话数与当日主力来源（不含 Cursor 账号用量）。
///
/// 会话键为 `(source, session_id)`，不同来源互不相交，因此按 `(local_day, source)`
/// 求 `COUNT(DISTINCT session_id)` 再按日求和严格等于当日 `COUNT(DISTINCT (source, session_id))`。
pub fn local_day_activity(
    conn: &Connection,
    filter: &Filter,
) -> Result<Vec<LocalDayActivityRow>, String> {
    let inner = detail_rollup_source(conn, filter);
    let sql = format!(
        "SELECT strftime('%Y-%m-%d', d.first_at, 'localtime'),
                d.source,
                COALESCE(SUM(d.total_tokens), 0),
                COUNT(DISTINCT d.session_id)
         FROM ({}) d
         GROUP BY 1, 2
         ORDER BY 1, 2",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut days: BTreeMap<String, DayAcc> = BTreeMap::new();
    for row in rows {
        let (date, source, tokens, sessions) = row.map_err(|e| e.to_string())?;
        let Some(date) = date else {
            continue;
        };
        let entry = days.entry(date).or_default();
        entry.total_tokens += tokens;
        entry.session_count += sessions;
        if tokens > 0 {
            entry.sources.push(ReportRhythmDaySource {
                source,
                total_tokens: tokens,
            });
        }
    }

    Ok(days
        .into_iter()
        .map(|(date, mut acc)| {
            acc.sources.sort_by(|a, b| {
                b.total_tokens
                    .cmp(&a.total_tokens)
                    .then_with(|| a.source.cmp(&b.source))
            });
            let top_source = acc.sources.first().map(|item| item.source.clone());
            LocalDayActivityRow {
                date,
                total_tokens: acc.total_tokens,
                session_count: acc.session_count,
                top_source,
                sources: acc.sources,
            }
        })
        .collect())
}

#[derive(Default)]
struct DayAcc {
    total_tokens: i64,
    session_count: i64,
    sources: Vec<ReportRhythmDaySource>,
}

/// 按本地星期（0 = 周一 … 6 = 周日）× 本地小时（0–23）汇总 token 矩阵。
///
/// 每列 7 天之和与 `hour_of_day` 完全一致。小时无法从日级预聚合还原，强制走明细。
pub fn weekday_hour_matrix(conn: &Connection, filter: &Filter) -> Result<[[i64; 24]; 7], String> {
    let inner = detail_rollup_source(conn, filter);
    let sql = format!(
        "SELECT CAST(strftime('%w', d.first_at, 'localtime') AS INTEGER),
                CAST(strftime('%H', d.first_at, 'localtime') AS INTEGER),
                COALESCE(SUM(d.total_tokens), 0)
         FROM ({}) d
         GROUP BY 1, 2",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut matrix = [[0i64; 24]; 7];
    for row in rows {
        let (sqlite_w, hour, tokens) = row.map_err(|e| e.to_string())?;
        let (Some(sqlite_w), Some(hour)) = (sqlite_w, hour) else {
            continue;
        };
        if (0..7).contains(&sqlite_w) && (0..24).contains(&hour) {
            let weekday = ((sqlite_w + 6) % 7) as usize;
            matrix[weekday][hour as usize] = tokens;
        }
    }
    Ok(matrix)
}

/// 仅针对 `late_night` 卡片的 05:00 逻辑编码日切分查询：
/// 扫描周期内本地 `00:00–04:59` 且 `total_tokens > 0` 的活跃消耗记录，
/// 统计熬夜天数、凌晨 token 与最晚编码时刻，并检查最晚时刻对应会话是否在前一日
/// `05:00–23:59`（同一 05:00 逻辑编码日的午夜前段）已有活跃记录以区分跨午夜连轴转。
pub fn late_night_summary(
    conn: &Connection,
    filter: &Filter,
) -> Result<Option<LateNightQuerySummary>, String> {
    let inner = detail_rollup_source(conn, filter);
    let sql = format!(
        "SELECT strftime('%Y-%m-%d', d.first_at, 'localtime'),
                CAST(strftime('%H', d.first_at, 'localtime') AS INTEGER),
                CAST(strftime('%M', d.first_at, 'localtime') AS INTEGER),
                CAST(strftime('%S', d.first_at, 'localtime') AS INTEGER),
                d.first_at,
                d.source,
                d.session_id,
                d.project,
                d.total_tokens
         FROM ({}) d
         WHERE d.total_tokens > 0
           AND CAST(strftime('%H', d.first_at, 'localtime') AS INTEGER) BETWEEN 0 AND 4",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok(LateNightCandidate {
                local_date: row.get::<_, String>(0)?,
                hour: row.get::<_, i64>(1)? as u8,
                minute: row.get::<_, i64>(2)? as u8,
                second: row.get::<_, i64>(3)? as u8,
                occurred_at: row.get::<_, String>(4)?,
                source: row.get::<_, String>(5)?,
                session_id: row.get::<_, String>(6)?,
                project: row.get::<_, String>(7)?,
                total_tokens: row.get::<_, i64>(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut days = BTreeSet::new();
    let mut late_night_tokens = 0i64;
    let mut best: Option<LateNightCandidate> = None;
    for row in rows {
        let candidate = row.map_err(|e| e.to_string())?;
        days.insert(candidate.local_date.clone());
        late_night_tokens += candidate.total_tokens;
        if best
            .as_ref()
            .is_none_or(|current| is_later_candidate(&candidate, current))
        {
            best = Some(candidate);
        }
    }

    let Some(latest) = best else {
        return Ok(None);
    };
    let logical_date = previous_calendar_date(&latest.local_date)?;
    let crossed_midnight: i64 = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1
                FROM usage_records r
                WHERE r.session_id = ?1
                  AND r.source = ?2
                  AND strftime('%Y-%m-%d', r.occurred_at, 'localtime') = ?3
                  AND CAST(strftime('%H', r.occurred_at, 'localtime') AS INTEGER) >= 5
             )",
            params![latest.session_id, latest.source, logical_date],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    Ok(Some(LateNightQuerySummary {
        latest_calendar_date: latest.local_date,
        latest_logical_date: logical_date,
        latest_hour: latest.hour,
        latest_minute: latest.minute,
        latest_source: latest.source,
        latest_session_id: latest.session_id,
        latest_project: latest.project,
        latest_session_crossed_midnight: crossed_midnight != 0,
        late_night_days: u32::try_from(days.len()).unwrap_or(u32::MAX),
        late_night_tokens,
    }))
}

pub(crate) struct LateNightCandidate {
    pub local_date: String,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub occurred_at: String,
    pub source: String,
    pub session_id: String,
    pub project: String,
    pub total_tokens: i64,
}

pub(crate) fn is_later_candidate(
    candidate: &LateNightCandidate,
    current: &LateNightCandidate,
) -> bool {
    let time_cmp = (candidate.hour, candidate.minute, candidate.second).cmp(&(
        current.hour,
        current.minute,
        current.second,
    ));
    if time_cmp != std::cmp::Ordering::Equal {
        return time_cmp == std::cmp::Ordering::Greater;
    }
    let cand_utc: Option<DateTime<Utc>> = billing_window::parse_occurred_at(&candidate.occurred_at);
    let curr_utc: Option<DateTime<Utc>> = billing_window::parse_occurred_at(&current.occurred_at);
    let ts_cmp = cand_utc
        .cmp(&curr_utc)
        .then_with(|| candidate.occurred_at.cmp(&current.occurred_at));
    if ts_cmp != std::cmp::Ordering::Equal {
        return ts_cmp == std::cmp::Ordering::Greater;
    }
    let tok_cmp = candidate.total_tokens.cmp(&current.total_tokens);
    if tok_cmp != std::cmp::Ordering::Equal {
        return tok_cmp == std::cmp::Ordering::Greater;
    }
    (
        candidate.source.as_str(),
        candidate.session_id.as_str(),
        candidate.project.as_str(),
    ) < (
        current.source.as_str(),
        current.session_id.as_str(),
        current.project.as_str(),
    )
}

pub(crate) fn previous_calendar_date(local_date: &str) -> Result<String, String> {
    let parsed = NaiveDate::parse_from_str(local_date, "%Y-%m-%d")
        .map_err(|_| format!("无法解析本地日期：{local_date}"))?;
    let prev = parsed
        .checked_sub_signed(Duration::days(1))
        .ok_or_else(|| format!("日期超出范围：{local_date}"))?;
    Ok(prev.format("%Y-%m-%d").to_string())
}

/// 年报无 00:00–04:59 熬夜记录时的黄金时刻查询：
/// 优先选取 05:00–08:59 的最早晨光开局时刻，若全年无晨间记录则回退到单笔算力最高的心流巅峰时刻。
pub fn golden_moment_summary(
    conn: &Connection,
    filter: &Filter,
) -> Result<Option<GoldenMomentQuerySummary>, String> {
    let inner = detail_rollup_source(conn, filter);
    let sql = format!(
        "SELECT strftime('%Y-%m-%d', d.first_at, 'localtime'),
                CAST(strftime('%H', d.first_at, 'localtime') AS INTEGER),
                CAST(strftime('%M', d.first_at, 'localtime') AS INTEGER),
                CAST(strftime('%S', d.first_at, 'localtime') AS INTEGER),
                d.first_at,
                d.source,
                d.session_id,
                d.project,
                d.total_tokens
         FROM ({}) d
         WHERE d.total_tokens > 0",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok(LateNightCandidate {
                local_date: row.get::<_, String>(0)?,
                hour: row.get::<_, i64>(1)? as u8,
                minute: row.get::<_, i64>(2)? as u8,
                second: row.get::<_, i64>(3)? as u8,
                occurred_at: row.get::<_, String>(4)?,
                source: row.get::<_, String>(5)?,
                session_id: row.get::<_, String>(6)?,
                project: row.get::<_, String>(7)?,
                total_tokens: row.get::<_, i64>(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut acc = GoldenMomentAcc::default();
    for row in rows {
        acc.observe(row.map_err(|e| e.to_string())?);
    }
    Ok(acc.finish())
}

#[derive(Default)]
pub(crate) struct GoldenMomentAcc {
    dawn_days: BTreeSet<String>,
    dawn_tokens: i64,
    earliest_dawn: Option<LateNightCandidate>,
    days_by_hour: [BTreeSet<String>; 24],
    tokens_by_hour: [i64; 24],
    best_peak: Option<LateNightCandidate>,
}

impl GoldenMomentAcc {
    #[allow(clippy::too_many_arguments)]
    fn observe_fast(
        &mut self,
        local_date: &str,
        hour: u8,
        minute: u8,
        second: u8,
        occurred_at: &str,
        source: &str,
        session_id: &str,
        project: &str,
        total_tokens: i64,
    ) {
        if total_tokens <= 0 {
            return;
        }
        let hour_idx = usize::from(hour.min(23));
        if !self.days_by_hour[hour_idx].contains(local_date) {
            self.days_by_hour[hour_idx].insert(local_date.to_owned());
        }
        self.tokens_by_hour[hour_idx] += total_tokens;

        if (5..=8).contains(&hour) {
            if !self.dawn_days.contains(local_date) {
                self.dawn_days.insert(local_date.to_owned());
            }
            self.dawn_tokens += total_tokens;
            let maybe_earlier = self
                .earliest_dawn
                .as_ref()
                .is_none_or(|c| (hour, minute, second) <= (c.hour, c.minute, c.second));
            if maybe_earlier {
                let candidate = LateNightCandidate {
                    local_date: local_date.to_owned(),
                    hour,
                    minute,
                    second,
                    occurred_at: occurred_at.to_owned(),
                    source: source.to_owned(),
                    session_id: session_id.to_owned(),
                    project: project.to_owned(),
                    total_tokens,
                };
                if self
                    .earliest_dawn
                    .as_ref()
                    .is_none_or(|current| is_earlier_dawn_candidate(&candidate, current))
                {
                    self.earliest_dawn = Some(candidate);
                }
            }
        }

        let maybe_stronger = self
            .best_peak
            .as_ref()
            .is_none_or(|c| total_tokens >= c.total_tokens);
        if maybe_stronger {
            let candidate = LateNightCandidate {
                local_date: local_date.to_owned(),
                hour,
                minute,
                second,
                occurred_at: occurred_at.to_owned(),
                source: source.to_owned(),
                session_id: session_id.to_owned(),
                project: project.to_owned(),
                total_tokens,
            };
            if self
                .best_peak
                .as_ref()
                .is_none_or(|current| is_stronger_peak_candidate(&candidate, current))
            {
                self.best_peak = Some(candidate);
            }
        }
    }

    pub(crate) fn observe(&mut self, candidate: LateNightCandidate) {
        if candidate.total_tokens <= 0 {
            return;
        }
        let hour_idx = usize::from(candidate.hour.min(23));
        self.days_by_hour[hour_idx].insert(candidate.local_date.clone());
        self.tokens_by_hour[hour_idx] += candidate.total_tokens;

        if (5..=8).contains(&candidate.hour) {
            self.dawn_days.insert(candidate.local_date.clone());
            self.dawn_tokens += candidate.total_tokens;
            if self
                .earliest_dawn
                .as_ref()
                .is_none_or(|current| is_earlier_dawn_candidate(&candidate, current))
            {
                self.earliest_dawn = Some(LateNightCandidate {
                    local_date: candidate.local_date.clone(),
                    hour: candidate.hour,
                    minute: candidate.minute,
                    second: candidate.second,
                    occurred_at: candidate.occurred_at.clone(),
                    source: candidate.source.clone(),
                    session_id: candidate.session_id.clone(),
                    project: candidate.project.clone(),
                    total_tokens: candidate.total_tokens,
                });
            }
        }

        if self
            .best_peak
            .as_ref()
            .is_none_or(|current| is_stronger_peak_candidate(&candidate, current))
        {
            self.best_peak = Some(candidate);
        }
    }

    pub(crate) fn finish(self) -> Option<GoldenMomentQuerySummary> {
        if let Some(dawn) = self.earliest_dawn {
            return Some(GoldenMomentQuerySummary {
                kind: GoldenMomentKind::Dawn,
                calendar_date: dawn.local_date,
                hour: dawn.hour,
                minute: dawn.minute,
                source: dawn.source,
                session_id: dawn.session_id,
                project: dawn.project,
                window_days: u32::try_from(self.dawn_days.len()).unwrap_or(u32::MAX),
                window_tokens: self.dawn_tokens,
            });
        }
        let peak = self.best_peak?;
        let hour_idx = usize::from(peak.hour.min(23));
        Some(GoldenMomentQuerySummary {
            kind: GoldenMomentKind::Peak,
            calendar_date: peak.local_date,
            hour: peak.hour,
            minute: peak.minute,
            source: peak.source,
            session_id: peak.session_id,
            project: peak.project,
            window_days: u32::try_from(self.days_by_hour[hour_idx].len()).unwrap_or(u32::MAX),
            window_tokens: self.tokens_by_hour[hour_idx],
        })
    }
}

fn is_earlier_dawn_candidate(candidate: &LateNightCandidate, current: &LateNightCandidate) -> bool {
    let time_cmp = (candidate.hour, candidate.minute, candidate.second).cmp(&(
        current.hour,
        current.minute,
        current.second,
    ));
    if time_cmp != std::cmp::Ordering::Equal {
        return time_cmp == std::cmp::Ordering::Less;
    }
    let cand_utc: Option<DateTime<Utc>> = billing_window::parse_occurred_at(&candidate.occurred_at);
    let curr_utc: Option<DateTime<Utc>> = billing_window::parse_occurred_at(&current.occurred_at);
    let ts_cmp = cand_utc
        .cmp(&curr_utc)
        .then_with(|| candidate.occurred_at.cmp(&current.occurred_at));
    if ts_cmp != std::cmp::Ordering::Equal {
        return ts_cmp == std::cmp::Ordering::Less;
    }
    let tok_cmp = candidate.total_tokens.cmp(&current.total_tokens);
    if tok_cmp != std::cmp::Ordering::Equal {
        return tok_cmp == std::cmp::Ordering::Greater;
    }
    (
        candidate.source.as_str(),
        candidate.session_id.as_str(),
        candidate.project.as_str(),
    ) < (
        current.source.as_str(),
        current.session_id.as_str(),
        current.project.as_str(),
    )
}

fn is_stronger_peak_candidate(
    candidate: &LateNightCandidate,
    current: &LateNightCandidate,
) -> bool {
    let tok_cmp = candidate.total_tokens.cmp(&current.total_tokens);
    if tok_cmp != std::cmp::Ordering::Equal {
        return tok_cmp == std::cmp::Ordering::Greater;
    }
    is_earlier_dawn_candidate(candidate, current)
}

/// 单周期内单场最长马拉松会话查询（按调用轮数、总 Token 降序，支持 `usage_rollup` 预聚合加速）。
pub fn marathon_session_summary(
    conn: &Connection,
    filter: &Filter,
) -> Result<Option<MarathonSessionQuerySummary>, String> {
    let inner = rollup_source(
        &rollup_plan(
            filter.from.as_deref(),
            filter.to.as_deref(),
            crate::store::rollup_is_ready(conn),
            None,
        ),
        filter,
    );
    let project = unwrap_latest_key_sql("project_key");
    let sql = format!(
        "SELECT source,
                session_id,
                turn_count,
                total_tokens,
                started_at,
                ended_at,
                {project} AS project
         FROM (
             SELECT d.source AS source,
                    d.session_id AS session_id,
                    COALESCE(SUM(d.record_count), 0) AS turn_count,
                    COALESCE(SUM(d.total_tokens), 0) AS total_tokens,
                    MIN(d.first_at) AS started_at,
                    MAX(d.last_at) AS ended_at,
                    MAX(CASE WHEN d.project != '' THEN d.last_at || char(31) || d.project END) AS project_key
             FROM ({}) d
             GROUP BY d.source, d.session_id
             HAVING COALESCE(SUM(d.total_tokens), 0) > 0
             ORDER BY turn_count DESC, total_tokens DESC, source ASC, session_id ASC
             LIMIT 1
         )",
        inner.sql,
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let Some(first) = rows.next() else {
        return Ok(None);
    };
    let (source, session_id, turn_count, total_tokens, started_at, ended_at, project) =
        first.map_err(|e| e.to_string())?;
    let (local_date, duration_minutes) = marathon_local_date_and_minutes(&started_at, &ended_at);
    Ok(Some(MarathonSessionQuerySummary {
        local_date,
        source,
        session_id,
        turn_count,
        total_tokens,
        duration_minutes,
        project,
    }))
}

pub(crate) fn marathon_local_date_and_minutes(started_at: &str, ended_at: &str) -> (String, u32) {
    let start_dt = billing_window::parse_occurred_at(started_at);
    let end_dt = billing_window::parse_occurred_at(ended_at);
    let local_date = start_dt
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| started_at.get(0..10).unwrap_or("").to_string());
    let duration_minutes = match (start_dt, end_dt) {
        (Some(s), Some(e)) => {
            let secs = (e - s).num_seconds().max(0);
            u32::try_from(secs / 60).unwrap_or(u32::MAX)
        }
        _ => 0,
    };
    (local_date, duration_minutes)
}

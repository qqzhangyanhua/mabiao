//! 报告 Wrapped 消耗记录时序查询：本地 00:00 日历日活动明细、7×24 星期×小时矩阵与
//! 05:00 逻辑切日深夜（00:00–04:59）汇总。所有查询均在 `aggregate` 具有内存等价实现。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use rusqlite::{params, params_from_iter, Connection};

use crate::billing_window;
use crate::domain::{
    Filter, GoldenMomentKind, GoldenMomentQuerySummary, LateNightQuerySummary, LocalDayActivityRow,
    MarathonSessionQuerySummary,
};
use crate::rollup_source::{rollup_source, RollupSource};
use crate::rollup_split::rollup_plan;

use super::sql::unwrap_latest_key_sql;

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
    let inner = detail_rollup_source(conn, filter);
    let sql = format!(
        "SELECT strftime('%Y-%m-%d', d.first_at, 'localtime'), d.model, d.project,
                SUM(d.total_tokens)
         FROM ({}) d GROUP BY 1, 2, 3 HAVING SUM(d.total_tokens) > 0",
        inner.sql
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(inner.params.iter()), |row| {
            Ok(((row.get(0)?, row.get(1)?, row.get(2)?), row.get(3)?))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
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
            let take = match &entry.top_source {
                None => true,
                Some((best_source, best_tokens)) => {
                    tokens > *best_tokens || (tokens == *best_tokens && source < *best_source)
                }
            };
            if take {
                entry.top_source = Some((source, tokens));
            }
        }
    }

    Ok(days
        .into_iter()
        .map(|(date, acc)| LocalDayActivityRow {
            date,
            total_tokens: acc.total_tokens,
            session_count: acc.session_count,
            top_source: acc.top_source.map(|(source, _)| source),
        })
        .collect())
}

#[derive(Default)]
struct DayAcc {
    total_tokens: i64,
    session_count: i64,
    top_source: Option<(String, i64)>,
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

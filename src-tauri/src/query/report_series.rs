//! 报告 Wrapped 消耗记录时序查询：本地 00:00 日历日活动明细、7×24 星期×小时矩阵与
//! 05:00 逻辑切日深夜（00:00–04:59）汇总。所有查询均在 `aggregate` 具有内存等价实现。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, params_from_iter, Connection};

use crate::billing_window;
use crate::domain::{Filter, LateNightQuerySummary, LocalDayActivityRow};
use crate::rollup_source::{rollup_source, RollupSource};
use crate::rollup_split::rollup_plan;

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

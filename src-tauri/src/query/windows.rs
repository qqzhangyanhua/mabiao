use std::collections::BTreeMap;

use rusqlite::{params, Connection};

use crate::billing_window;
use crate::domain::{
    call_latency_metrics, PriceTable, SessionLatencyAccumulator, Source, WorkSessionSpan,
    WorkTimelineDto,
};
use crate::work_timeline::SessionAcc;

use super::sql::*;

pub fn work_timeline(
    conn: &Connection,
    day: &str,
    prices: &PriceTable,
) -> Result<WorkTimelineDto, String> {
    let Some((from, to)) = crate::work_timeline::broad_date_bounds(day) else {
        return Ok(WorkTimelineDto::empty(day));
    };
    let Some((day_start, day_end)) = crate::work_timeline::local_day_sql_bounds(day) else {
        return Ok(WorkTimelineDto::empty(day));
    };
    install_prices(conn, prices)?;
    let to_end = billing_window::iso_day_end(&to);
    let canonical = crate::canonical_project::sql_expr("r");
    let project_key = format!(
        "MAX(CASE WHEN ({canonical}) != '' THEN r.occurred_at || char(31) || ({canonical}) END)"
    );
    let worktree_key = latest_nonempty_key_sql("project");
    let model_key = latest_nonempty_key_sql("model");
    let in_day = "r.occurred_at >= ?3 AND r.occurred_at < ?4";
    let sql = format!(
        "SELECT
            r.source,
            r.session_id,
            MIN(r.occurred_at),
            MAX(r.occurred_at),
            {project_key},
            {worktree_key},
            {model_key},
            COALESCE(SUM(CASE WHEN {in_day} THEN r.total_tokens END), 0),
            COUNT(CASE WHEN {in_day} THEN 1 END),
            SUM(CASE WHEN {in_day} THEN {COST_EXPR} END),
            COALESCE(MAX(CASE WHEN {in_day} THEN {UNPRICED_EXPR} END), 0)
        FROM usage_records r
        {PRICE_JOINS}
        WHERE r.occurred_at >= ?1 AND r.occurred_at < ?2
        GROUP BY r.source, r.session_id"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![from, to_end, day_start, day_end], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, Option<f64>>(9)?,
                row.get::<_, bool>(10)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut sessions = BTreeMap::new();
    for row in rows {
        let (
            source,
            session_id,
            start_at,
            end_at,
            project_key,
            worktree_key,
            model_key,
            day_tokens,
            day_turns,
            cost,
            unpriced,
        ) = row.map_err(|e| e.to_string())?;
        let Some(start) = billing_window::parse_occurred_at(&start_at) else {
            continue;
        };
        let Some(end) = billing_window::parse_occurred_at(&end_at) else {
            continue;
        };
        let (project, project_at) = split_latest_key(project_key);
        let (worktree, worktree_at) = split_latest_key(worktree_key);
        let (model, model_at) = split_latest_key(model_key);
        sessions.insert(
            (source.clone(), session_id.clone()),
            SessionAcc {
                source,
                session_id,
                project,
                project_at,
                worktree,
                worktree_at,
                model,
                model_at,
                start,
                end,
                day_tokens,
                day_turns,
                cost,
                unpriced,
                timing: SessionLatencyAccumulator::default(),
            },
        );
    }
    add_day_timing(conn, &mut sessions, &day_start, &day_end)?;
    let extra = work_session_spans(conn, &from, &to)?;
    let active_minutes = active_minutes_for_day(conn, &from, &to_end, day)?;
    Ok(crate::work_timeline::assemble(
        sessions,
        &extra,
        day,
        active_minutes,
    ))
}

fn active_minutes_for_day(
    conn: &Connection,
    from: &str,
    to_end: &str,
    day: &str,
) -> Result<f64, String> {
    let Some((start, end)) = crate::work_timeline::local_day_instants(day) else {
        return Ok(0.0);
    };
    let clauses = vec![
        "r.occurred_at >= ?".to_string(),
        "r.occurred_at < ?".to_string(),
    ];
    let params = vec![
        rusqlite::types::Value::Text(from.to_string()),
        rusqlite::types::Value::Text(to_end.to_string()),
    ];
    let samples = super::behavior::load_activity_samples(conn, &clauses, &params)?;
    Ok(crate::activity::minutes_in_range(&samples, start, end))
}

fn add_day_timing(
    conn: &Connection,
    sessions: &mut BTreeMap<(String, String), SessionAcc>,
    day_start: &str,
    day_end: &str,
) -> Result<(), String> {
    // 只扫当天带计时字段的记录，复用逐条调用的估算规则。
    let mut stmt = conn
        .prepare(
            "SELECT source, session_id, ttft_ms, decode_ms, output_tokens, reasoning_tokens
             FROM usage_records
             WHERE occurred_at >= ?1 AND occurred_at < ?2
               AND (ttft_ms IS NOT NULL OR decode_ms IS NOT NULL)",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![day_start, day_end], |row| {
            let source: String = row.get(0)?;
            let timing = call_latency_metrics(
                Source::parse(&source),
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            );
            Ok(((source, row.get(1)?), timing))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (key, timing) = row.map_err(|e| e.to_string())?;
        if let Some(session) = sessions.get_mut(&key) {
            session.timing.add(timing);
        }
    }
    Ok(())
}

fn split_latest_key(raw: Option<String>) -> (String, Option<String>) {
    let Some(raw) = raw.filter(|value| !value.is_empty()) else {
        return (String::new(), None);
    };
    match raw.split_once('\u{1f}') {
        Some((at, value)) => (value.to_string(), Some(at.to_string())),
        None => (String::new(), None),
    }
}

/// 宽口径拉取与 `[from, to]` 日期串有交集的 Cursor 本机会话，转成时间线补充区间。
/// `first_seen_at` / `last_seen_at` 缺一则无法画条，直接跳过。
pub(crate) fn work_session_spans(
    conn: &Connection,
    from: &str,
    to: &str,
) -> Result<Vec<WorkSessionSpan>, String> {
    let to_end = billing_window::iso_day_end(to);
    let mut stmt = conn
        .prepare(
            r#"
            SELECT session_id,
                   COALESCE(NULLIF(canonical_project, ''), project),
                   project,
                   models_json, first_seen_at, last_seen_at
            FROM cursor_sessions
            WHERE first_seen_at IS NOT NULL AND first_seen_at != ''
              AND last_seen_at IS NOT NULL AND last_seen_at != ''
              AND first_seen_at < ?2
              AND last_seen_at >= ?1
            "#,
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![from, to_end], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut by_session: BTreeMap<String, WorkSessionSpan> = BTreeMap::new();
    for row in rows {
        let (session_id, project, raw_project, models_json, first_seen_at, last_seen_at) =
            row.map_err(|e| e.to_string())?;
        let span = WorkSessionSpan {
            source: Source::CursorAgent.as_str().to_string(),
            session_id: session_id.clone(),
            project,
            worktree_path: raw_project,
            model: last_model_from_json(&models_json),
            started_at: first_seen_at,
            ended_at: last_seen_at,
        };
        match by_session.get_mut(&session_id) {
            Some(existing) => {
                if span.started_at < existing.started_at {
                    existing.started_at = span.started_at;
                }
                if span.ended_at > existing.ended_at {
                    existing.ended_at = span.ended_at;
                    if !span.model.is_empty() {
                        existing.model = span.model;
                    }
                }
                if !span.project.is_empty() {
                    existing.project = span.project;
                }
            }
            None => {
                by_session.insert(session_id, span);
            }
        }
    }
    Ok(by_session.into_values().collect())
}

fn last_model_from_json(raw: &str) -> String {
    serde_json::from_str::<Vec<String>>(raw)
        .ok()
        .and_then(|models| models.into_iter().next_back())
        .unwrap_or_default()
}

//! 行为画像查询。只读 `usage_records`，左连对话目录丢掉子代理。
//! 不读 `cursor_account_usage`，账号用量不进这张统计。

use rusqlite::{params_from_iter, types::Value, Connection};

use crate::activity::{portrait, ActivitySample};
use crate::billing_window::parse_occurred_at;
use crate::domain::{BehaviorPortraitDto, Filter};

use super::sql::filter_clauses;

pub fn behavior_portrait(
    conn: &Connection,
    filter: &Filter,
) -> Result<BehaviorPortraitDto, String> {
    let (clauses, params) = filter_clauses(filter);
    let samples = load_activity_samples(conn, &clauses, &params)?;
    Ok(portrait(&samples))
}

/// `extra_clauses` 使用 `r.` 前缀，参数用 `?` 按顺序绑定。
/// 子代理条件固定在最前，没有对话目录行（`is_top_level` 为空）的消耗记录保留。
pub(crate) fn load_activity_samples(
    conn: &Connection,
    extra_clauses: &[String],
    params: &[Value],
) -> Result<Vec<ActivitySample>, String> {
    let mut clauses = vec!["(s.is_top_level IS NULL OR s.is_top_level != 0)".to_string()];
    clauses.extend(extra_clauses.iter().cloned());
    let sql = format!(
        "SELECT r.occurred_at, r.source, r.session_id, r.total_tokens
         FROM usage_records r
         LEFT JOIN conversation_sessions s
           ON s.source = r.source AND s.session_id = r.session_id
         WHERE {}",
        clauses.join(" AND ")
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut samples = Vec::new();
    for row in rows {
        let (occurred_at, source, session_id, total_tokens) =
            row.map_err(|error| error.to_string())?;
        let Some(at) = parse_occurred_at(&occurred_at) else {
            continue;
        };
        samples.push(ActivitySample {
            at,
            source,
            session_id,
            total_tokens,
        });
    }
    Ok(samples)
}

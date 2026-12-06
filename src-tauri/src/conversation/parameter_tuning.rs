//! 按会话体检的筛选现算参数调优回放。只读，不写预汇总，不改外部配置。

use pricing::PriceEntry;
use rusqlite::{params_from_iter, types::Value, Connection};

use crate::domain::{ConversationQuery, ParameterTuningReport, PriceTable};

use super::catalog::catalog_filter_sql;
use super::catalog_search::session_search_clause;
use super::context_series::window_table;
use super::parameter_tuning_replay::{replay, TuningCall, TuningCompaction};

const COMPACTION_NAMES: &str = "'compact_boundary', 'compact', 'compaction', \
     'compaction_checkpoint', 'auto_compact_started', 'auto_compact_completed', \
     'compression', 'compaction_state', 'compacted', 'context_compacted'";

pub fn run(
    conn: &Connection,
    prices: &PriceTable,
    snapshot: &[PriceEntry],
    query: &ConversationQuery,
) -> Result<ParameterTuningReport, String> {
    let (predicate, params) = filtered_predicate(conn, query)?;
    let calls = load_calls(conn, &predicate, &params)?;
    let compactions = load_compactions(conn, &predicate, &params)?;
    Ok(replay(
        &calls,
        &compactions,
        prices,
        &snapshot_windows(prices, snapshot),
    ))
}

pub(crate) fn snapshot_windows(prices: &PriceTable, snapshot: &[PriceEntry]) -> PriceTable {
    window_table(prices, snapshot)
}

fn filtered_predicate(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<(String, Vec<Value>), String> {
    let (predicate, mut params) = catalog_filter_sql(query);
    let Some((clause, search_params)) = session_search_clause(conn, query.search.as_deref())?
    else {
        return Ok((predicate, params));
    };
    params.extend(search_params);
    Ok((format!("{predicate} AND {clause}"), params))
}

fn cohort_sql(predicate: &str) -> String {
    format!(
        "WITH mains AS (\
            SELECT sessions.source AS source, sessions.session_id AS session_id \
            FROM conversation_sessions AS sessions \
            WHERE {predicate}\
         ), included AS (\
            SELECT source, session_id, 0 AS is_subagent FROM mains \
            UNION ALL \
            SELECT child.source, child.session_id, 1 \
            FROM conversation_sessions AS child \
            WHERE child.is_top_level = 0 \
              AND json_valid(child.agent_metadata_json) \
              AND EXISTS (\
                SELECT 1 \
                FROM json_each(child.agent_metadata_json, '$.parent_session_ids') AS parent \
                JOIN mains \
                  ON mains.source = child.source AND mains.session_id = parent.value\
              )\
         )"
    )
}

fn load_calls(
    conn: &Connection,
    predicate: &str,
    params: &[Value],
) -> Result<Vec<TuningCall>, String> {
    let sql = format!(
        "{cohort} \
         SELECT r.id, r.occurred_at, r.source, included.is_subagent, r.session_id, \
                r.model, r.provider, r.input_tokens, r.cache_read_tokens, r.cache_creation_tokens \
         FROM usage_records AS r \
         JOIN included ON included.source = r.source AND included.session_id = r.session_id \
         ORDER BY r.id",
        cohort = cohort_sql(predicate),
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(TuningCall {
                record_id: row.get(0)?,
                occurred_at: row.get(1)?,
                source: row.get(2)?,
                is_subagent: row.get::<_, i64>(3)? != 0,
                session_id: row.get(4)?,
                model: row.get(5)?,
                provider: row.get(6)?,
                input_tokens: row.get(7)?,
                cache_read_tokens: row.get(8)?,
                cache_creation_tokens: row.get(9)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

fn load_compactions(
    conn: &Connection,
    predicate: &str,
    params: &[Value],
) -> Result<Vec<TuningCompaction>, String> {
    let sql = format!(
        "{cohort} \
         SELECT e.source, e.session_id, COALESCE(e.occurred_at, '') \
         FROM conversation_events AS e \
         JOIN included ON included.source = e.source AND included.session_id = e.session_id \
         JOIN conversation_sessions AS owner \
           ON owner.source = e.source \
          AND owner.session_id = e.session_id \
          AND e.index_generation = owner.event_index_generation \
         WHERE e.kind = 'system_status' \
           AND (e.name IN ({COMPACTION_NAMES}) OR e.name LIKE 'compaction/%')",
        cohort = cohort_sql(predicate),
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(TuningCompaction {
                source: row.get(0)?,
                session_id: row.get(1)?,
                occurred_at: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

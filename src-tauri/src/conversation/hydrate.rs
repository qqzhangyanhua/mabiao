//! 会话行注水：SQL 查出来的一行只有会话自己的字段，其余几样都挂在别处。
//!
//! 目录页、正文搜索、单条详情走的都是这一条 `sessions`，注水顺序与口径只在这里定一次。
//! 谁去哪儿取（消耗记录汇总、Cursor 会话补模型、工作纪要打标）是实现细节，调用方不必知道。

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params_from_iter, Connection};

use crate::domain::{ConversationSessionRow, Filter, PriceTable};
use crate::query::{self, session_timing::SessionTimingQuery};

use super::cursor_bridge::hydrate_cursor_hash_models;
use super::lineage::folded_copies;
use super::session_store::load_session_files_batch;

/// 给会话行补齐展示需要的一切。
///
/// `prices` 为 `None` 表示调用方手上没有价目表（单条详情就是这样），此时跳过消耗记录汇总，
/// 行上的 token 与费用保持 SQL 里的占位值。
pub(super) fn sessions(
    conn: &Connection,
    prices: Option<&PriceTable>,
    rows: &mut [ConversationSessionRow],
) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let keys: Vec<(String, String)> = rows
        .iter()
        .map(|row| (row.source.clone(), row.session_id.clone()))
        .collect();
    let mut timings = SessionTimingQuery::load_batch(conn, &Filter::default(), &keys)?;
    let mut files_by_key = load_session_files_batch(conn, &keys)?;
    for row in rows.iter_mut() {
        let key = (row.source.clone(), row.session_id.clone());
        if let Some(timing) = timings.remove(&key) {
            row.timing = timing;
        }
        if let Some(paths) = files_by_key.remove(&key) {
            if !paths.is_empty() {
                row.source_files = paths
                    .into_iter()
                    .map(|path| path.to_string_lossy().to_string())
                    .collect();
            }
        }
    }
    // 折入副本只查一次，供用量汇总与族谱计数共用。
    let copies = folded_copies_of(conn, rows)?;
    if let Some(prices) = prices {
        hydrate_usage(conn, prices, rows, &copies)?;
    }
    hydrate_cursor_hash_models(conn, rows)?;
    hydrate_family_counts(conn, rows, &copies)?;
    crate::work_notes::decorate_sessions(conn, rows)
}

/// 折进这些行的纯前缀副本：(来源, 保留的会话) → 副本 id。副本不单列，它的子会话与用量算到保留的那场。
fn folded_copies_of(
    conn: &Connection,
    rows: &[ConversationSessionRow],
) -> Result<BTreeMap<(String, String), Vec<String>>, String> {
    let wanted = rows
        .iter()
        .map(|row| (row.source.clone(), row.session_id.clone()))
        .collect::<BTreeSet<_>>();
    let mut copies = BTreeMap::<(String, String), Vec<String>>::new();
    for source in wanted
        .iter()
        .map(|(source, _)| source)
        .collect::<BTreeSet<_>>()
    {
        for (copy, keeper) in folded_copies(conn, source)? {
            let key = (source.clone(), keeper);
            if wanted.contains(&key) {
                copies.entry(key).or_default().push(copy);
            }
        }
    }
    Ok(copies)
}

/// 分支数读 `branch_parent`（族谱刷新写下）；subagent 数与详情页的父子图同一口径：
/// 子会话自报的父会话，加上父会话派出时记下的子会话，去重后只算库里还在的。
fn hydrate_family_counts(
    conn: &Connection,
    rows: &mut [ConversationSessionRow],
    copies: &BTreeMap<(String, String), Vec<String>>,
) -> Result<(), String> {
    let mut keeper_of = BTreeMap::<(String, String), String>::new();
    let mut by_source = BTreeMap::<String, Vec<String>>::new();
    for row in rows.iter() {
        let key = (row.source.clone(), row.session_id.clone());
        let ids = by_source.entry(row.source.clone()).or_default();
        ids.push(row.session_id.clone());
        for copy in copies.get(&key).into_iter().flatten() {
            ids.push(copy.clone());
            keeper_of.insert((row.source.clone(), copy.clone()), row.session_id.clone());
        }
    }
    let mut branches = BTreeMap::<(String, String), u32>::new();
    let mut subagents = BTreeMap::<(String, String), BTreeSet<String>>::new();
    for (source, session_ids) in by_source {
        for chunk in session_ids.chunks(400) {
            let placeholders = (0..chunk.len())
                .map(|index| format!("?{}", index + 2))
                .collect::<Vec<_>>()
                .join(", ");
            let mut values = vec![source.clone()];
            values.extend(chunk.iter().cloned());
            let branch_sql = format!(
                "SELECT branch_parent, COUNT(*) FROM conversation_sessions
                 WHERE source = ?1 AND branch_parent != ''
                   AND branch_parent IN ({placeholders}) AND folded_into = ''
                 GROUP BY branch_parent"
            );
            for (session_id, count) in count_rows(conn, &branch_sql, &values)? {
                branches.insert((source.clone(), session_id), count);
            }
            let metadata = "CASE WHEN json_valid(s.agent_metadata_json) \
                            THEN s.agent_metadata_json ELSE '{}' END";
            let subagent_sql = format!(
                "WITH claims(parent_id, child_id) AS (
                     SELECT p.value, s.session_id
                     FROM conversation_sessions s,
                          json_each({metadata}, '$.parent_session_ids') p
                     WHERE s.source = ?1
                       AND instr(s.agent_metadata_json, '\"parent_session_ids\":[]') = 0
                       AND p.value IN ({placeholders})
                     UNION
                     SELECT s.session_id, json_extract(a.value, '$.child_session_id')
                     FROM conversation_sessions s,
                          json_each({metadata}, '$.spawn_attempts') a
                     WHERE s.source = ?1 AND s.session_id IN ({placeholders})
                       AND json_extract(a.value, '$.child_session_id') IS NOT NULL
                 )
                 SELECT DISTINCT parent_id, child_id FROM claims
                 WHERE child_id != parent_id AND EXISTS (
                     SELECT 1 FROM conversation_sessions k
                     WHERE k.source = ?1 AND k.session_id = claims.child_id
                 )"
            );
            for (parent_id, child_id) in query_pairs(conn, &subagent_sql, &values)? {
                let parent_id = keeper_of
                    .get(&(source.clone(), parent_id.clone()))
                    .cloned()
                    .unwrap_or(parent_id);
                subagents
                    .entry((source.clone(), parent_id))
                    .or_default()
                    .insert(child_id);
            }
        }
    }
    for row in rows {
        let key = (row.source.clone(), row.session_id.clone());
        row.branch_count = branches.get(&key).copied().unwrap_or_default();
        row.subagent_count = subagents
            .get(&key)
            .map_or(0, |children| children.len() as u32);
    }
    Ok(())
}

fn query_pairs(
    conn: &Connection,
    sql: &str,
    values: &[String],
) -> Result<Vec<(String, String)>, String> {
    let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(values.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string());
    rows
}

fn count_rows(
    conn: &Connection,
    sql: &str,
    values: &[String],
) -> Result<Vec<(String, u32)>, String> {
    let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(values.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?.max(0) as u32,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string());
    rows
}

fn hydrate_usage(
    conn: &Connection,
    prices: &PriceTable,
    rows: &mut [ConversationSessionRow],
    copies: &BTreeMap<(String, String), Vec<String>>,
) -> Result<(), String> {
    let mut keys = rows
        .iter()
        .map(|row| (row.source.clone(), row.session_id.clone()))
        .collect::<Vec<_>>();
    keys.extend(
        copies
            .iter()
            .flat_map(|((source, _), ids)| ids.iter().map(|id| (source.clone(), id.clone()))),
    );
    let totals = query::usage_rollups_for_sessions(conn, prices, &keys)?;
    for row in rows {
        let key = (row.source.clone(), row.session_id.clone());
        let parts = std::iter::once(key.clone())
            .chain(
                copies
                    .get(&key)
                    .into_iter()
                    .flatten()
                    .map(|id| (row.source.clone(), id.clone())),
            )
            .filter_map(|part| totals.get(&part))
            .collect::<Vec<_>>();
        if parts.is_empty() {
            continue;
        }
        row.total_tokens = parts.iter().map(|usage| usage.total_tokens).sum();
        row.non_cache_tokens = parts.iter().map(|usage| usage.non_cache_tokens).sum();
        row.cost = parts
            .iter()
            .filter_map(|usage| usage.cost)
            .reduce(|left, right| left + right);
        row.unpriced = parts.iter().any(|usage| usage.unpriced);
    }
    Ok(())
}

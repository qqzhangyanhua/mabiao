//! 会话事件索引的派生汇总（工具计次、消息/提问/压缩汇总、Skill 计次）与老库原地补算。
//!
//! 所有写入按 `(source, session_id, index_generation)` 幂等重算，与事件索引生命周期严格同代，
//! 供行为画像聚合直接查询而不扫描百万行 `conversation_events`。

use std::collections::BTreeMap;

use rusqlite::{params, Connection};

use crate::behavior_health::extract_skill_name;
use crate::conversation::CONVERSATION_ADAPTER_VERSION;

/// 工具汇总表的唯一定义：迁移、整份重建、增量追加都走这段 SQL，语义不会各写一份然后漂掉。
/// `predicate` 限定重建范围，聚合始终覆盖该范围内的全部事件，所以重跑是幂等的。
///
/// 三个标志位与 `conversation::catalog` 的筛选一一对应：`is_tool_event` = tool_call/tool_result，
/// `is_call` = 仅 tool_call（工具名下拉用），`is_failure` = kind=error 且 actor=tool
/// （失败的 tool_result 在摄取时就是记成这个形状的）。
/// `call_count` 与 `failure_count` 供行为画像 Top Tools、自主度与 Reliability 直接聚合。
pub(crate) fn conversation_session_tools_sql(predicate: &str) -> String {
    format!(
        r#"
        INSERT OR REPLACE INTO conversation_session_tools(
            source, session_id, index_generation, name,
            is_tool_event, is_call, is_failure, call_count, failure_count
        )
        SELECT source, session_id, index_generation, COALESCE(name, ''),
               MAX(kind IN ('tool_call', 'tool_result')),
               MAX(kind = 'tool_call'),
               MAX(kind = 'error' AND actor = 'tool'),
               SUM(CASE WHEN kind = 'tool_call' THEN 1 ELSE 0 END),
               SUM(CASE WHEN kind = 'error' AND actor = 'tool' THEN 1 ELSE 0 END)
        FROM conversation_events
        WHERE ({predicate})
          AND (kind IN ('tool_call', 'tool_result') OR (kind = 'error' AND actor = 'tool'))
        GROUP BY source, session_id, index_generation, COALESCE(name, '')
        "#
    )
}

/// 与 `conversation::context_series::is_compaction` 同口径的压缩边界事件 SQL 谓词。
const COMPACTION_EVENT_SQL: &str = "(kind = 'system_status' AND (name IN (\
    'compact_boundary', 'compact', 'compaction', 'compaction_checkpoint', \
    'auto_compact_started', 'auto_compact_completed', 'compression', \
    'compaction_state', 'compacted', 'context_compacted'\
) OR name LIKE 'compaction/%'))";

/// 按单场 `(source, session_id, index_generation)` 刷新会话级事件汇总行。
/// 即使该会话 0 条事件也写入一行全 0 记录，确保区分「已就绪空数据」与「缺数据」。
///
/// 统计消息数与人类提问数时同时剔除两类非人类输入：
/// 1. 显式标注 `prompt_origin IS NOT NULL` 的自动化/程序注入提示（#514）；
/// 2. Anthropic/Claude 形态里与 `tool_result` / 工具错误同行的 `user` 回显行（无助手回复与工具调用同序）。
pub(crate) fn refresh_session_stats(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
) -> Result<(), String> {
    let sql = format!(
        r#"
        WITH seq_flags AS (
            SELECT file_id,
                   source_sequence,
                   MAX(kind = 'tool_result' OR (kind = 'error' AND actor = 'tool')) AS has_tool_result,
                   MAX(kind = 'tool_call' OR (kind = 'message' AND actor = 'assistant')) AS has_assistant_or_call
            FROM conversation_events
            WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3
            GROUP BY file_id, source_sequence
        )
        INSERT OR REPLACE INTO conversation_session_stats(
            source, session_id, index_generation,
            message_count, human_prompt_count, compaction_count,
            tool_call_count, tool_failure_count, error_count
        )
        SELECT ?1, ?2, ?3,
               COALESCE(SUM(CASE
                   WHEN e.kind = 'message'
                    AND e.prompt_origin IS NULL
                    AND NOT (
                        COALESCE(e.actor, 'user') NOT IN ('assistant', 'tool')
                        AND COALESCE(sf.has_tool_result, 0) = 1
                        AND COALESCE(sf.has_assistant_or_call, 0) = 0
                    )
                   THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE
                   WHEN e.kind = 'message'
                    AND COALESCE(e.actor, 'user') NOT IN ('assistant', 'tool')
                    AND e.prompt_origin IS NULL
                    AND NOT (
                        COALESCE(sf.has_tool_result, 0) = 1
                        AND COALESCE(sf.has_assistant_or_call, 0) = 0
                    )
                   THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN {COMPACTION_EVENT_SQL} THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN e.kind = 'tool_call' THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN e.kind = 'error' AND e.actor = 'tool' THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN e.kind = 'error' THEN 1 ELSE 0 END), 0)
        FROM conversation_events e
        LEFT JOIN seq_flags sf
          ON sf.file_id = e.file_id AND sf.source_sequence = e.source_sequence
        WHERE e.source = ?1 AND e.session_id = ?2 AND e.index_generation = ?3
        "#
    );
    conn.execute(&sql, params![source, session_id, generation])
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// 按单场 `(source, session_id, index_generation)` 刷新观测到的 Skill 调用计次。
pub(crate) fn refresh_session_skills(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM conversation_session_skills
         WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3",
        params![source, session_id, generation],
    )
    .map_err(|error| error.to_string())?;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT name, text
            FROM conversation_events
            WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3
              AND kind = 'tool_call'
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![source, session_id, generation], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for row in rows {
        let (name, text) = row.map_err(|error| error.to_string())?;
        let Some(name) = name.as_deref().filter(|value| !value.is_empty()) else {
            continue;
        };
        if let Some(skill) = extract_skill_name(name, text.as_deref()) {
            *counts.entry(skill).or_default() += 1;
        }
    }
    if counts.is_empty() {
        return Ok(());
    }
    let mut insert = conn
        .prepare(
            "INSERT OR REPLACE INTO conversation_session_skills(
                source, session_id, index_generation, skill, call_count
             ) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .map_err(|error| error.to_string())?;
    for (skill, call_count) in counts {
        insert
            .execute(params![source, session_id, generation, skill, call_count])
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn ready_sessions_needing_backfill_where() -> String {
    format!(
        r#"
        s.adapter_version = {CONVERSATION_ADAPTER_VERSION}
          AND s.event_index_generation IS NOT NULL
          AND s.event_index_dirty = 0
          AND s.source_revision != 'usage-only'
          AND (
              NOT EXISTS (
                  SELECT 1 FROM conversation_session_stats st
                  WHERE st.source = s.source
                    AND st.session_id = s.session_id
                    AND st.index_generation = s.event_index_generation
              )
              OR EXISTS (
                  SELECT 1 FROM conversation_session_tools t
                  WHERE t.source = s.source
                    AND t.session_id = s.session_id
                    AND t.index_generation = s.event_index_generation
                    AND ((t.is_call = 1 AND t.call_count = 0)
                         OR (t.is_failure = 1 AND t.failure_count = 0))
              )
          )
        "#
    )
}

/// 老库升级后是否还有已就绪会话缺少计次/行为汇总行，或工具行残留全 0 计次。
/// 过滤条件与 `backfill_conversation_session_summaries` 严格一致，脏会话或旧代次不会反复触发补算。
pub(crate) fn conversation_session_summary_needs_backfill(
    conn: &Connection,
) -> Result<bool, String> {
    let predicate = ready_sessions_needing_backfill_where();
    conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM conversation_sessions s WHERE {predicate})"),
        [],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

/// 为升级前已就绪但缺少行为汇总或工具计次的会话原地补算，不重新解析源文件。
pub(crate) fn backfill_conversation_session_summaries(conn: &Connection) -> Result<(), String> {
    let predicate = ready_sessions_needing_backfill_where();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT s.source, s.session_id, s.event_index_generation
             FROM conversation_sessions s
             WHERE {predicate}"
        ))
        .map_err(|error| error.to_string())?;
    let targets: Vec<(String, String, i64)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    if targets.is_empty() {
        return Ok(());
    }
    conn.execute_batch("SAVEPOINT backfill_conversation_session_summaries;")
        .map_err(|error| error.to_string())?;
    let result = (|| -> Result<(), String> {
        let tools_sql = conversation_session_tools_sql(
            "source = ?1 AND session_id = ?2 AND index_generation = ?3",
        );
        for (source, session_id, generation) in &targets {
            conn.execute(
                "DELETE FROM conversation_session_tools
                 WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3",
                params![source, session_id, generation],
            )
            .map_err(|error| error.to_string())?;
            conn.execute(&tools_sql, params![source, session_id, generation])
                .map_err(|error| error.to_string())?;
            refresh_session_stats(conn, source, session_id, *generation)?;
            refresh_session_skills(conn, source, session_id, *generation)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = conn.execute_batch(
            "ROLLBACK TO SAVEPOINT backfill_conversation_session_summaries;
             RELEASE SAVEPOINT backfill_conversation_session_summaries;",
        );
        return Err(error);
    }
    conn.execute_batch("RELEASE SAVEPOINT backfill_conversation_session_summaries;")
        .map_err(|error| error.to_string())?;
    Ok(())
}

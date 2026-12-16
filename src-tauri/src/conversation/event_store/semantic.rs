//! 报告 Stage 2 语义分析对事件存储的只读边界（ADR 0039）。
//!
//! 约束：
//! 1. 仅读取库内 `event_index_ready`（适配器版本匹配、有已发布代次、`event_index_dirty = 0`）的会话；
//! 2. 仅读取非 `Deferred` 的 `user` 消息正文与 `tool_call` 工具名计数，绝不查询或回水 `tool_result` 或 `Deferred` 内容；
//! 3. 兼容 ADR 0025 外置正文回水；外置正文回水失败时安静跳过该会话，不触发整份源文件解析。

use std::path::Path;

use rusqlite::{params, Connection};

use crate::domain::{ConversationEventContentStatus, Source};

use super::super::catalog::{catalog_session_end_sql, catalog_session_start_sql};
use super::super::session_store::load_session;
use super::super::CONVERSATION_ADAPTERS;
use super::query::{
    hydrate_event_rows, query_live_assistant_events_non_deferred,
    query_live_user_events_non_deferred,
};

/// 每场会话用于 AI 口头禅抽样的助手消息上限：
/// 避免在 3,000 场长会话（尤其 ADR 0025 外置 JSONL）上做数十万次磁盘寻道。
const MAX_ASSISTANT_EVENTS_INLINE: u32 = 12;
const MAX_ASSISTANT_EVENTS_EXTERNAL: usize = 6;
use super::readiness::{
    event_index_ready_sql, is_session_ready, session_events_ready, session_generation,
};

/// 周期内对话会话的只读目录元信息（不含正文）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemanticSessionMeta {
    pub(crate) source: String,
    pub(crate) session_id: String,
    pub(crate) project: String,
    pub(crate) canonical_project: String,
    pub(crate) started_at: String,
    pub(crate) ended_at: String,
    pub(crate) source_revision: String,
    pub(crate) event_index_generation: Option<i64>,
    pub(crate) event_count: u32,
    pub(crate) event_index_ready: bool,
}

/// 单场已就绪会话的语义分析最小只读输入：用户消息、助手消息 + 工具/Skill 调用计数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReadySessionSemanticInput {
    pub(crate) user_messages: Vec<String>,
    pub(crate) assistant_messages: Vec<String>,
    pub(crate) tool_counts: Vec<(String, u32)>,
    pub(crate) skill_counts: Vec<(String, u32)>,
}

/// 来源是否在 `CONVERSATION_ADAPTERS` 中声明为无对话正文（如 Aider / Warp / Windsurf）。
pub(crate) fn is_bodyless_conversation_source(source: &str) -> bool {
    let Some(parsed) = Source::parse(source) else {
        return false;
    };
    CONVERSATION_ADAPTERS
        .iter()
        .find(|adapter| adapter.source == parsed)
        .is_some_and(|adapter| !adapter.has_conversation_body)
}

/// 列出与周期 `[from_rfc3339, to_rfc3339]` 重叠的全部顶层对话会话目录元信息。
pub(crate) fn list_period_semantic_sessions(
    conn: &Connection,
    from_rfc3339: &str,
    to_rfc3339: &str,
) -> Result<Vec<SemanticSessionMeta>, String> {
    let ready_sql = event_index_ready_sql("sessions");
    let start_sql = catalog_session_start_sql();
    let end_sql = catalog_session_end_sql();
    let canonical_sql = crate::canonical_project::sql_expr("sessions");
    let sql = format!(
        r#"
        SELECT sessions.source,
               sessions.session_id,
               sessions.project,
               {canonical_sql},
               {start_sql},
               {end_sql},
               sessions.source_revision,
               sessions.event_index_generation,
               COALESCE(sessions.event_count, 0),
               {ready_sql}
        FROM conversation_sessions AS sessions
        WHERE sessions.is_top_level = 1
          AND datetime({end_sql}) IS NOT NULL
          AND datetime({end_sql}) >= datetime(?1)
          AND datetime({start_sql}) IS NOT NULL
          AND datetime({start_sql}) <= datetime(?2)
        ORDER BY sessions.ended_at DESC, sessions.source ASC, sessions.session_id ASC
        "#
    );
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![from_rfc3339, to_rfc3339], |row| {
            Ok(SemanticSessionMeta {
                source: row.get(0)?,
                session_id: row.get(1)?,
                project: row.get(2)?,
                canonical_project: row.get(3)?,
                started_at: row.get(4)?,
                ended_at: row.get(5)?,
                source_revision: row.get(6)?,
                event_index_generation: row.get(7)?,
                event_count: row.get::<_, i64>(8)?.max(0) as u32,
                event_index_ready: row.get::<_, i64>(9)? == 1,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// 仅对已就绪会话读取非 `Deferred` 的 `user` 消息正文（含 ADR 0025 外置回水）与 `tool_call` 工具名计数。
///
/// - 会话未就绪（或脏标）返回 `Ok(None)`，绝不回退整份解析。
/// - 绝不读取 `tool_result` 或 `content_status = 'deferred'` 事件。
/// - 涉及 ADR 0025 外置正文回水时，先经 `is_session_ready` 校验可信路径白名单与磁盘修订号，
///   不通过或回水失败时安静跳过（ADR 0025 / `docs/agent-layers.md` 对话记录 §5）。
pub(crate) fn read_ready_session_semantic_input(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
) -> Result<Option<ReadySessionSemanticInput>, String> {
    if !session_events_ready(conn, source, session_id)? {
        return Ok(None);
    }
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(None);
    };
    let user_rows = query_live_user_events_non_deferred(conn, source, session_id, generation)?;
    let mut assistant_rows = query_live_assistant_events_non_deferred(
        conn,
        source,
        session_id,
        generation,
        MAX_ASSISTANT_EVENTS_INLINE,
    )?;
    if assistant_rows
        .iter()
        .any(|(_, text_ref)| text_ref.is_some())
        && assistant_rows.len() > MAX_ASSISTANT_EVENTS_EXTERNAL
    {
        assistant_rows.truncate(MAX_ASSISTANT_EVENTS_EXTERNAL);
    }

    let user_needs_disk = user_rows.iter().any(|(_, text_ref)| text_ref.is_some());
    let assistant_needs_disk = assistant_rows
        .iter()
        .any(|(_, text_ref)| text_ref.is_some());
    let mut disk_ready: Option<bool> = None;
    if user_needs_disk || assistant_needs_disk {
        let ready = match Source::parse(source) {
            Some(parsed_source) => match load_session(conn, source, session_id)? {
                Some(session) => is_session_ready(conn, home, parsed_source, &session)?,
                None => false,
            },
            None => false,
        };
        disk_ready = Some(ready);
        if user_needs_disk && !ready {
            return Ok(None);
        }
    }

    let Some(user_events) = hydrate_event_rows(source, session_id, user_rows) else {
        return Ok(None);
    };
    let user_messages: Vec<String> = user_events
        .into_iter()
        .filter(|event| event.content_status != ConversationEventContentStatus::Deferred)
        .filter_map(|event| event.text)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .collect();

    // 助手消息独立回水：即便某条外置助手正文失配也绝不丢弃整场用户消息与工具统计。
    let assistant_messages: Vec<String> = if assistant_needs_disk && disk_ready != Some(true) {
        Vec::new()
    } else {
        hydrate_event_rows(source, session_id, assistant_rows)
            .unwrap_or_default()
            .into_iter()
            .filter(|event| event.content_status != ConversationEventContentStatus::Deferred)
            .filter_map(|event| event.text)
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .collect()
    };

    let tool_counts = query_tool_call_counts(conn, source, session_id, generation)?;
    let skill_counts = query_skill_counts(conn, source, session_id, generation)?;
    Ok(Some(ReadySessionSemanticInput {
        user_messages,
        assistant_messages,
        tool_counts,
        skill_counts,
    }))
}

fn query_skill_counts(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
) -> Result<Vec<(String, u32)>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT skill, call_count
         FROM conversation_session_skills
         WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3 AND call_count > 0",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![source, session_id, generation], |row| {
            Ok((row.get(0)?, row.get::<_, u32>(1)?))
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

fn query_tool_call_counts(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
) -> Result<Vec<(String, u32)>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT TRIM(name), COUNT(*)
            FROM conversation_events
            WHERE source = ?1
              AND session_id = ?2
              AND index_generation = ?3
              AND kind = 'tool_call'
              AND name IS NOT NULL
              AND TRIM(name) != ''
            GROUP BY TRIM(name)
            ORDER BY COUNT(*) DESC, TRIM(name) ASC
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![source, session_id, generation], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?.max(0) as u32,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

//! `conversation_events` SQL 查询与 ADR-0025 外置正文回水辅助。

use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::domain::{
    ConversationEvent, ConversationEventActor, ConversationEventAnchor, ConversationEventCategory,
    ConversationEventContentStatus, ConversationEventKind, ConversationEventPage,
    ConversationTurnAnchor, Source,
};

use super::super::MAX_PAGE_SIZE;
use super::readiness::session_generation;
use super::storage::{hydrate_texts, restore_event_id, split_derived_event_id, TextRef};

const EVENT_SELECT: &str = r#"
    SELECT e.event_id, f.path, e.source_sequence, e.kind, e.actor, e.name, e.occurred_at, e.text,
           e.attachments_json, e.capability_status, e.content_status, e.sequence,
           e.line_offset, e.text_hash, e.prompt_origin
    FROM conversation_events e
    JOIN conversation_files f ON f.file_id = e.file_id
    WHERE e.source = ?1 AND e.session_id = ?2 AND e.index_generation = ?3
"#;

pub(super) enum IndexedEventLookup {
    Found(Box<ConversationEvent>),
    NotFound,
    ReferenceMismatch,
}

pub(super) fn lookup_indexed_event(
    conn: &Connection,
    source: &str,
    session_id: &str,
    event_id: &str,
) -> Result<IndexedEventLookup, String> {
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(IndexedEventLookup::NotFound);
    };
    let (file_id, source_sequence, stored_suffix) = match split_derived_event_id(event_id) {
        Some((path, source_sequence, suffix)) => (
            file_id_for_path(conn, &path)?.unwrap_or(-1),
            i64::from(source_sequence),
            suffix,
        ),
        None => (-1, -1, String::new()),
    };
    let row = conn
        .query_row(
            &format!(
                "{EVENT_SELECT} AND (e.event_id = ?4 \
                 OR (e.file_id = ?5 AND e.source_sequence = ?6 AND e.event_id = ?7))"
            ),
            params![
                source,
                session_id,
                generation,
                event_id,
                file_id,
                source_sequence,
                stored_suffix
            ],
            IndexedRow::from_sql,
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(IndexedEventLookup::NotFound);
    };
    match hydrated(source, session_id, vec![row.into_event()?]) {
        Some(events) => match events.into_iter().next() {
            Some(event) => Ok(IndexedEventLookup::Found(Box::new(event))),
            None => Ok(IndexedEventLookup::NotFound),
        },
        None => Ok(IndexedEventLookup::ReferenceMismatch),
    }
}

pub(super) fn category_sql_predicate(category: ConversationEventCategory) -> &'static str {
    match category {
        ConversationEventCategory::All => "1 = 1",
        ConversationEventCategory::User => {
            "(e.kind = 'message' AND (e.actor IS NULL OR e.actor NOT IN ('assistant', 'tool')))"
        }
        ConversationEventCategory::Assistant => {
            "((e.kind = 'message' AND e.actor = 'assistant') OR e.kind = 'plan')"
        }
        ConversationEventCategory::Tool => "e.kind IN ('tool_call', 'tool_result')",
        ConversationEventCategory::Error => "e.kind = 'error'",
    }
}

/// 返回 `Ok(None)` 表示存在已发布代次但 ADR-0025 外置正文回不了源文件或指纹失配。
pub(super) fn query_live_indexed_events(
    conn: &Connection,
    source: &str,
    session_id: &str,
) -> Result<Option<Vec<ConversationEvent>>, String> {
    query_live_indexed_events_by_category(conn, source, session_id, ConversationEventCategory::All)
}

/// 只取库内事件行，不回源文件。没有已发布代次时返回空数组。
pub(in crate::conversation) fn indexed_event_rows(
    conn: &Connection,
    source: &str,
    session_id: &str,
) -> Result<Vec<(ConversationEvent, Option<TextRef>)>, String> {
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(Vec::new());
    };
    query_events(
        conn,
        EventQuery {
            source,
            session_id,
            generation,
            category: ConversationEventCategory::All,
            extra_predicate: "1 = 1",
            bound: None,
            order_by: "e.sequence ASC",
            limit: None,
        },
    )
}

pub(in crate::conversation) fn hydrate_event_rows(
    source: &str,
    session_id: &str,
    rows: Vec<(ConversationEvent, Option<TextRef>)>,
) -> Option<Vec<ConversationEvent>> {
    hydrated(source, session_id, rows)
}

/// 仅供语义分析只读路径：在 SQL 侧直接跳过 `content_status = 'deferred'` 且仅取 `user` 消息事件。
pub(super) fn query_live_user_events_non_deferred(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
) -> Result<Vec<(ConversationEvent, Option<TextRef>)>, String> {
    query_events(
        conn,
        EventQuery {
            source,
            session_id,
            generation,
            category: ConversationEventCategory::User,
            extra_predicate: "e.content_status != 'deferred'",
            bound: None,
            order_by: "e.sequence ASC",
            limit: None,
        },
    )
}

/// 仅供语义分析只读路径：读取有上限的非 `Deferred` `assistant` 消息（供 AI 口头禅统计）。
pub(super) fn query_live_assistant_events_non_deferred(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
    limit: u32,
) -> Result<Vec<(ConversationEvent, Option<TextRef>)>, String> {
    query_events(
        conn,
        EventQuery {
            source,
            session_id,
            generation,
            category: ConversationEventCategory::All,
            extra_predicate:
                "e.content_status != 'deferred' AND e.kind = 'message' AND e.actor = 'assistant'",
            bound: None,
            order_by: "e.sequence ASC",
            limit: Some(limit),
        },
    )
}

/// 按事件类别读取已发布代次事件并回水 ADR-0025 外置正文；回水失配时返回 `Ok(None)` 触发整份回退解析。
pub(super) fn query_live_indexed_events_by_category(
    conn: &Connection,
    source: &str,
    session_id: &str,
    category: ConversationEventCategory,
) -> Result<Option<Vec<ConversationEvent>>, String> {
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(Some(Vec::new()));
    };
    let rows = query_events(
        conn,
        EventQuery {
            source,
            session_id,
            generation,
            category,
            extra_predicate: "1 = 1",
            bound: None,
            order_by: "e.sequence ASC",
            limit: None,
        },
    )?;
    Ok(hydrated(source, session_id, rows))
}

/// 外置正文回不了源文件时返回 `None`，调用方整份解析源文件再分页。
pub(super) fn query_indexed_events_page(
    conn: &Connection,
    source: &str,
    session_id: &str,
    anchor: &ConversationEventAnchor,
    limit: u32,
    category: ConversationEventCategory,
) -> Result<Option<ConversationEventPage>, String> {
    let limit = limit.clamp(1, MAX_PAGE_SIZE);
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(Some(empty_event_page()));
    };
    let rows = match anchor {
        ConversationEventAnchor::First => query_events(
            conn,
            EventQuery {
                source,
                session_id,
                generation,
                category,
                extra_predicate: "1 = 1",
                bound: None,
                order_by: "e.sequence ASC",
                limit: Some(limit),
            },
        )?,
        ConversationEventAnchor::Last => {
            let mut page = query_events(
                conn,
                EventQuery {
                    source,
                    session_id,
                    generation,
                    category,
                    extra_predicate: "1 = 1",
                    bound: None,
                    order_by: "e.sequence DESC",
                    limit: Some(limit),
                },
            )?;
            page.reverse();
            page
        }
        ConversationEventAnchor::Before { sequence } => {
            let mut page = query_events(
                conn,
                EventQuery {
                    source,
                    session_id,
                    generation,
                    category,
                    extra_predicate: "e.sequence < ?4",
                    bound: Some(*sequence),
                    order_by: "e.sequence DESC",
                    limit: Some(limit),
                },
            )?;
            page.reverse();
            page
        }
        ConversationEventAnchor::After { sequence } => query_events(
            conn,
            EventQuery {
                source,
                session_id,
                generation,
                category,
                extra_predicate: "e.sequence > ?4",
                bound: Some(*sequence),
                order_by: "e.sequence ASC",
                limit: Some(limit),
            },
        )?,
        ConversationEventAnchor::Around { sequence } => query_events(
            conn,
            EventQuery {
                source,
                session_id,
                generation,
                category,
                extra_predicate: "e.sequence >= ?4",
                bound: Some(*sequence),
                order_by: "e.sequence ASC",
                limit: Some(limit),
            },
        )?,
    };
    let total_count = count_indexed_events(conn, source, session_id, generation, category)?;
    if rows.is_empty() {
        return empty_page_flags(
            conn,
            source,
            session_id,
            generation,
            anchor,
            category,
            total_count,
        )
        .map(Some);
    }
    let Some(events) = hydrated(source, session_id, rows) else {
        return Ok(None);
    };
    let min_sequence = events[0].sequence;
    let max_sequence = events.last().expect("page is not empty").sequence;
    Ok(Some(ConversationEventPage {
        events,
        has_more_before: sequence_exists(
            conn,
            source,
            session_id,
            generation,
            category,
            "e.sequence < ?4",
            min_sequence,
        )?,
        has_more_after: sequence_exists(
            conn,
            source,
            session_id,
            generation,
            category,
            "e.sequence > ?4",
            max_sequence,
        )?,
        total_count,
    }))
}

pub(super) fn empty_event_page() -> ConversationEventPage {
    ConversationEventPage {
        events: Vec::new(),
        has_more_before: false,
        has_more_after: false,
        total_count: 0,
    }
}

fn file_id_for_path(conn: &Connection, path: &str) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT file_id FROM conversation_files WHERE path = ?1",
        params![path],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| error.to_string())
}

fn hydrated(
    source: &str,
    session_id: &str,
    rows: Vec<(ConversationEvent, Option<TextRef>)>,
) -> Option<Vec<ConversationEvent>> {
    let (mut events, refs): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    if refs.iter().all(Option::is_none) {
        return Some(events);
    }
    let source = Source::parse(source)?;
    hydrate_texts(source, session_id, &mut events, &refs).then_some(events)
}

struct EventQuery<'a> {
    source: &'a str,
    session_id: &'a str,
    generation: i64,
    category: ConversationEventCategory,
    extra_predicate: &'a str,
    bound: Option<u32>,
    order_by: &'a str,
    limit: Option<u32>,
}

fn query_events(
    conn: &Connection,
    query: EventQuery<'_>,
) -> Result<Vec<(ConversationEvent, Option<TextRef>)>, String> {
    let EventQuery {
        source,
        session_id,
        generation,
        category,
        extra_predicate,
        bound,
        order_by,
        limit,
    } = query;
    let category_predicate = category_sql_predicate(category);
    let mut sql = format!(
        "{EVENT_SELECT} AND ({category_predicate}) AND ({extra_predicate}) ORDER BY {order_by}"
    );
    if limit.is_some() {
        sql.push_str(if bound.is_some() {
            " LIMIT ?5"
        } else {
            " LIMIT ?4"
        });
    }
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = match (bound, limit) {
        (Some(bound), Some(limit)) => statement
            .query_map(
                params![source, session_id, generation, bound, i64::from(limit)],
                IndexedRow::from_sql,
            )
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>(),
        (None, Some(limit)) => statement
            .query_map(
                params![source, session_id, generation, i64::from(limit)],
                IndexedRow::from_sql,
            )
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>(),
        (Some(bound), None) => statement
            .query_map(
                params![source, session_id, generation, bound],
                IndexedRow::from_sql,
            )
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>(),
        (None, None) => statement
            .query_map(
                params![source, session_id, generation],
                IndexedRow::from_sql,
            )
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>(),
    }
    .map_err(|error| error.to_string())?;
    rows.into_iter().map(IndexedRow::into_event).collect()
}

/// `EVENT_SELECT` 的一行，列顺序与它一一对应。
struct IndexedRow {
    stored_event_id: String,
    source_file: String,
    source_sequence: u32,
    kind: String,
    actor: Option<String>,
    name: Option<String>,
    occurred_at: Option<String>,
    text: Option<String>,
    attachments_json: String,
    capability_status: String,
    content_status: String,
    sequence: u32,
    line_offset: Option<i64>,
    text_hash: Option<i64>,
    prompt_origin: Option<String>,
}

impl IndexedRow {
    fn from_sql(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            stored_event_id: row.get(0)?,
            source_file: row.get(1)?,
            source_sequence: row.get(2)?,
            kind: row.get(3)?,
            actor: row.get(4)?,
            name: row.get(5)?,
            occurred_at: row.get(6)?,
            text: row.get(7)?,
            attachments_json: row.get(8)?,
            capability_status: row.get(9)?,
            content_status: row.get(10)?,
            sequence: row.get(11)?,
            line_offset: row.get(12)?,
            text_hash: row.get(13)?,
            prompt_origin: row.get(14)?,
        })
    }

    fn into_event(self) -> Result<(ConversationEvent, Option<TextRef>), String> {
        let attachments =
            serde_json::from_str(&self.attachments_json).map_err(|e| e.to_string())?;
        let text_ref = match (self.line_offset, self.text_hash) {
            (Some(line_offset), Some(text_hash)) => Some(TextRef {
                line_offset,
                text_hash,
            }),
            _ => None,
        };
        let event = ConversationEvent {
            event_id: restore_event_id(
                self.stored_event_id,
                &self.source_file,
                self.source_sequence,
            ),
            sequence: self.sequence,
            source_file: self.source_file,
            source_sequence: self.source_sequence,
            kind: parse_token(&self.kind)?,
            occurred_at: self.occurred_at,
            actor: self.actor.map(|value| parse_token(&value)).transpose()?,
            name: self.name,
            text: self.text,
            details: Value::Null,
            attachments,
            capability_status: parse_token(&self.capability_status)?,
            content_status: parse_token(&self.content_status)?,
            prompt_origin: self.prompt_origin,
        };
        Ok((event, text_ref))
    }
}

fn count_indexed_events(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
    category: ConversationEventCategory,
) -> Result<u32, String> {
    let category_predicate = category_sql_predicate(category);
    conn.query_row(
        &format!(
            r#"
            SELECT COUNT(*)
            FROM conversation_events e
            WHERE e.source = ?1 AND e.session_id = ?2 AND e.index_generation = ?3
              AND ({category_predicate})
            "#
        ),
        params![source, session_id, generation],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count.max(0) as u32)
    .map_err(|error| error.to_string())
}

fn sequence_exists(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
    category: ConversationEventCategory,
    predicate: &str,
    sequence: u32,
) -> Result<bool, String> {
    let category_predicate = category_sql_predicate(category);
    conn.query_row(
        &format!(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM conversation_events e
                WHERE e.source = ?1 AND e.session_id = ?2 AND e.index_generation = ?3
                  AND ({category_predicate}) AND ({predicate})
            )
            "#
        ),
        params![source, session_id, generation, sequence],
        |row| row.get::<_, bool>(0),
    )
    .map_err(|error| error.to_string())
}

fn empty_page_flags(
    conn: &Connection,
    source: &str,
    session_id: &str,
    generation: i64,
    anchor: &ConversationEventAnchor,
    category: ConversationEventCategory,
    total_count: u32,
) -> Result<ConversationEventPage, String> {
    let (has_more_before, has_more_after) = match anchor {
        ConversationEventAnchor::First | ConversationEventAnchor::Last => (false, false),
        ConversationEventAnchor::Before { sequence } => (
            false,
            sequence_exists(
                conn,
                source,
                session_id,
                generation,
                category,
                "e.sequence >= ?4",
                *sequence,
            )?,
        ),
        ConversationEventAnchor::After { sequence } => (
            sequence_exists(
                conn,
                source,
                session_id,
                generation,
                category,
                "e.sequence <= ?4",
                *sequence,
            )?,
            false,
        ),
        ConversationEventAnchor::Around { sequence } => (
            sequence_exists(
                conn,
                source,
                session_id,
                generation,
                category,
                "e.sequence < ?4",
                *sequence,
            )?,
            sequence_exists(
                conn,
                source,
                session_id,
                generation,
                category,
                "e.sequence >= ?4",
                *sequence,
            )?,
        ),
    };
    Ok(ConversationEventPage {
        events: Vec::new(),
        has_more_before,
        has_more_after,
        total_count,
    })
}

fn parse_token<T: DeserializeOwned>(raw: &str) -> Result<T, String> {
    serde_json::from_value(Value::String(raw.to_string()))
        .map_err(|error| format!("事件索引字段无法解析：{error}"))
}

/// 判断用户侧消息正文是否仅为同一原始行上 `tool_result` / 工具错误的重复回声（如 Claude
/// JSONL 把 `tool_result` 包在 `role=user` 记录中）。导出「仅对话消息」与人类轮次锚点共用此判据。
pub(in crate::conversation) fn is_tool_result_shadow_text(
    message_text: Option<&str>,
    message_deferred: bool,
    tool_siblings: &[(Option<&str>, bool)],
) -> bool {
    if tool_siblings.is_empty() {
        return false;
    }
    let msg_text = message_text.unwrap_or("").trim();
    if msg_text.is_empty() {
        return true;
    }
    let joined = tool_siblings
        .iter()
        .filter_map(|(text, _)| *text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let joined_trimmed = joined.trim();
    if !joined_trimmed.is_empty()
        && (msg_text == joined_trimmed
            || (message_deferred && joined_trimmed.starts_with(msg_text)))
    {
        return true;
    }
    tool_siblings.iter().any(|(text, is_deferred)| {
        *is_deferred
            && text
                .filter(|preview| !preview.is_empty())
                .is_some_and(|preview| msg_text.starts_with(preview.trim()))
    })
}

/// 从已就绪索引读取整场会话的人类提问轮次锚点（无需回磁盘读 ADR 0025 外置正文）。
pub(in crate::conversation) fn indexed_human_turn_anchors(
    conn: &Connection,
    source: &str,
    session_id: &str,
) -> Result<Vec<ConversationTurnAnchor>, String> {
    let Some(generation) = session_generation(conn, source, session_id)? else {
        return Ok(Vec::new());
    };
    let mut statement = conn
        .prepare(
            r#"
            SELECT e.event_id, f.path, e.file_id, e.source_sequence, e.sequence, e.text,
                   e.content_status,
                   EXISTS(
                       SELECT 1 FROM conversation_events t
                       WHERE t.source = e.source
                         AND t.session_id = e.session_id
                         AND t.index_generation = e.index_generation
                         AND t.file_id = e.file_id
                         AND t.source_sequence = e.source_sequence
                         AND (t.kind = 'tool_result' OR (t.kind = 'error' AND t.actor = 'tool'))
                   ) AS has_tool_sibling
            FROM conversation_events e
            JOIN conversation_files f ON f.file_id = e.file_id
            WHERE e.source = ?1 AND e.session_id = ?2 AND e.index_generation = ?3
              AND e.kind = 'message'
              AND (e.actor IS NULL OR e.actor NOT IN ('assistant', 'tool'))
              AND (e.prompt_origin IS NULL OR TRIM(e.prompt_origin) = '')
            ORDER BY e.sequence ASC
            "#,
        )
        .map_err(|error| error.to_string())?;
    let candidates = statement
        .query_map(params![source, session_id, generation], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, u32>(3)?,
                row.get::<_, u32>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)? == "deferred",
                row.get::<_, bool>(7)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    let mut anchors = Vec::with_capacity(candidates.len());
    let mut sibling_stmt = if candidates.iter().any(|candidate| candidate.7) {
        Some(
            conn.prepare(
                r#"
                SELECT text, content_status
                FROM conversation_events
                WHERE source = ?1 AND session_id = ?2 AND index_generation = ?3
                  AND file_id = ?4 AND source_sequence = ?5
                  AND (kind = 'tool_result' OR (kind = 'error' AND actor = 'tool'))
                ORDER BY sequence ASC
                "#,
            )
            .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };

    for (
        stored_id,
        path,
        file_id,
        source_sequence,
        sequence,
        text,
        message_deferred,
        has_tool_sibling,
    ) in candidates
    {
        if has_tool_sibling {
            if let Some(stmt) = sibling_stmt.as_mut() {
                let siblings = stmt
                    .query_map(
                        params![source, session_id, generation, file_id, source_sequence],
                        |row| {
                            Ok((
                                row.get::<_, Option<String>>(0)?,
                                row.get::<_, String>(1)? == "deferred",
                            ))
                        },
                    )
                    .map_err(|error| error.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| error.to_string())?;
                let sibling_refs: Vec<(Option<&str>, bool)> = siblings
                    .iter()
                    .map(|(value, deferred)| (value.as_deref(), *deferred))
                    .collect();
                if is_tool_result_shadow_text(text.as_deref(), message_deferred, &sibling_refs) {
                    continue;
                }
            }
        }
        anchors.push(ConversationTurnAnchor {
            event_id: restore_event_id(stored_id, &path, source_sequence),
            sequence,
        });
    }
    Ok(anchors)
}

/// 从整份解析事件列表提取人类提问轮次锚点（ADR 0027 未就绪回退路径，与索引路径同口径）。
pub(in crate::conversation) fn human_turn_anchors_from_events(
    events: &[ConversationEvent],
) -> Vec<ConversationTurnAnchor> {
    let mut anchors = Vec::new();
    let mut index = 0;
    while index < events.len() {
        let file = &events[index].source_file;
        let line = events[index].source_sequence;
        let mut end = index + 1;
        while end < events.len()
            && events[end].source_file == *file
            && events[end].source_sequence == line
        {
            end += 1;
        }
        let group = &events[index..end];
        let tool_siblings: Vec<(Option<&str>, bool)> = group
            .iter()
            .filter(|sibling| {
                sibling.kind == ConversationEventKind::ToolResult
                    || (sibling.kind == ConversationEventKind::Error
                        && sibling.actor == Some(ConversationEventActor::Tool))
            })
            .map(|sibling| {
                (
                    sibling.text.as_deref(),
                    sibling.content_status == ConversationEventContentStatus::Deferred,
                )
            })
            .collect();
        for event in group {
            if !event.is_human_turn() {
                continue;
            }
            if is_tool_result_shadow_text(
                event.text.as_deref(),
                event.content_status == ConversationEventContentStatus::Deferred,
                &tool_siblings,
            ) {
                continue;
            }
            anchors.push(ConversationTurnAnchor {
                event_id: event.event_id.clone(),
                sequence: event.sequence,
            });
        }
        index = end;
    }
    anchors
}

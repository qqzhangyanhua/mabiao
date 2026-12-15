//! 推送要读的对话记录：选会话、读回完整事件、取上下文清单与注入原文（ADR 0026「推什么」）。
//!
//! 只负责「读」。打码、转协议类型、联网都在 `crate::push`。读不全的会话返回 `Err(原因)`，
//! 调用方整场跳过并把原因写给用户，不推半截正文。
//!
//! 事件 `details` 不在这里取：推送只带语义事件的 `text`，原始载荷不出本机。

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{params_from_iter, Connection};

use crate::domain::{
    ConversationContextManifest, ConversationEvent, ConversationEventContentStatus,
    ConversationQuery, ConversationSessionRow, Source,
};

use super::catalog::catalog_filter_sql;
use super::event_store::{
    event_index_ready_sql, events_from_paths, hydrate_event_rows, indexed_event_count,
    indexed_event_rows, load_stored_revision, revisions_match, session_events_ready, TextRef,
};
use super::session_store::{load_session_files, row_from_sql};
use super::trusted_path::{ensure_trusted_path, trusted_paths_for_session};
use super::{
    context_cache, context_content, context_first_use, context_manifest, cursor, hydrate,
    prepare_detail, scan_roots::conversation_source_roots, PreparedConversationDetail,
    PreparedDetailRead, CONVERSATION_SOURCES,
};

/// 一场会话推送时现场读到的全部内容。注入原文只活在这个值里，不落库。
pub struct PushSessionSource {
    pub session: ConversationSessionRow,
    /// 按显示顺序，`sequence` 连续；`text` 是完整正文，`details` 为空。
    pub events: Vec<ConversationEvent>,
    pub context: Option<PushContext>,
}

pub struct PushContext {
    pub manifest: ConversationContextManifest,
    /// `injected` 层条目 id → 注入原文。快照已清理、来自缓存度量时为空。
    pub injected_contents: BTreeMap<String, String>,
}

/// 与区间**有重叠**的顶层会话：结束时间 ≥ from 且开始时间 ≤ to，两端都含。
/// 整场推送不切开；源文件已不在的（已归档）会话也列出来，读不回时由 [`read_session`] 说明原因。
pub fn list_sessions(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<Vec<ConversationSessionRow>, String> {
    let (predicate, params) = catalog_filter_sql(query);
    let ready_sql = event_index_ready_sql("sessions");
    let sql = format!(
        r#"
        SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
               COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
               COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
               sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
               {ready_sql},
               -1,
               sessions.canonical_project
        FROM conversation_sessions AS sessions
        LEFT JOIN cursor_sessions AS cursor_times
          ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
        WHERE {predicate}
        ORDER BY sessions.source ASC, sessions.session_id ASC
        "#
    );
    let mut statement = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = statement
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    hydrate::sessions(conn, None, &mut rows)?;
    Ok(rows)
}

const TEXT_REF_MISMATCH: &str =
    "外置正文读不回，或与索引对不上（源文件在索引之后变了），请先刷新摄取再推送";
const DEFERRED_MISSING: &str = "大段正文在源文件里找不到了（源文件在索引之后变了）";

/// 库内快照。文件正文在 [`finish_push_session`] 里读，调用方可以先放开 sqlite 锁。
pub struct PushStage {
    source: Source,
    prepared: PreparedConversationDetail,
    sql_ready: bool,
    indexed_rows: Vec<(ConversationEvent, Option<TextRef>)>,
    stored: super::event_store::StoredRevision,
    sql_paths: Vec<PathBuf>,
    context_metrics: Option<context_cache::CachedContextMetrics>,
    observed: Vec<crate::domain::ConversationContextItem>,
    first_use: Vec<context_first_use::Candidate>,
    event_count: u32,
    /// 目录行上的时间。Cursor 空钟点已在列表 SQL 里用 `cursor_sessions` 补过。
    started_at: String,
    ended_at: String,
}

/// 读回一场会话的完整事件与上下文清单。`Err` 的文字就是给用户看的跳过原因。
pub fn read_session(
    conn: &Connection,
    home: &Path,
    row: &ConversationSessionRow,
) -> Result<PushSessionSource, String> {
    finish_push_session(home, stage_push_session(conn, row)?)
}

pub fn stage_push_session(
    conn: &Connection,
    row: &ConversationSessionRow,
) -> Result<PushStage, String> {
    let source = Source::parse(&row.source)
        .filter(|source| CONVERSATION_SOURCES.contains(source))
        .ok_or_else(|| "该来源尚未支持对话详情".to_string())?;
    let prepared = prepare_detail(conn, source.as_str(), &row.session_id)?;
    let sql_ready = session_events_ready(conn, source.as_str(), &row.session_id)?;
    let indexed_rows = if sql_ready {
        indexed_event_rows(conn, source.as_str(), &row.session_id)?
    } else {
        Vec::new()
    };
    let stored = load_stored_revision(conn, source, &row.session_id)?;
    let sql_paths = load_session_files(conn, source.as_str(), &row.session_id)?;
    let supported = context_manifest::supported_source(source);
    let context_metrics = if supported {
        context_cache::load(conn, source, &row.session_id)?
    } else {
        None
    };
    let (observed, first_use, event_count) = if supported && sql_ready {
        (
            context_manifest::observed_from_index(conn, source, &row.session_id)?,
            context_first_use::candidates_from_index(conn, source, &row.session_id)?,
            indexed_event_count(conn, source.as_str(), &row.session_id)?,
        )
    } else {
        (Vec::new(), Vec::new(), 0)
    };
    Ok(PushStage {
        source,
        prepared,
        sql_ready,
        indexed_rows,
        stored,
        sql_paths,
        context_metrics,
        observed,
        first_use,
        event_count,
        started_at: row.started_at.clone(),
        ended_at: row.ended_at.clone(),
    })
}

pub fn finish_push_session(home: &Path, mut stage: PushStage) -> Result<PushSessionSource, String> {
    let mut session = stage.prepared.session.clone();
    session.started_at.clone_from(&stage.started_at);
    session.ended_at.clone_from(&stage.ended_at);
    if !session.file_available {
        return Err("原始文件已不存在，正文读不回".to_string());
    }
    let representative = PathBuf::from(&session.source_file);
    if stage.source == Source::CursorAgent
        && (!cursor::is_native_transcript(&representative) || !representative.is_file())
    {
        return Err("Cursor transcript 不可读取，只剩用量元数据".to_string());
    }
    let matched = files_match(home, &stage)?;
    let events = strip_details(finish_events(home, &mut stage, &session, matched)?);
    let context = finish_context(home, stage, matched)?;
    Ok(PushSessionSource {
        session,
        events,
        context,
    })
}

fn files_match(home: &Path, stage: &PushStage) -> Result<bool, String> {
    if !stage.sql_ready {
        return Ok(false);
    }
    let Ok(paths) = trusted_paths_for_session(home, stage.source, &stage.prepared.session) else {
        return Ok(false);
    };
    revisions_match(stage.source, &paths, &stage.stored)
}

fn finish_events(
    home: &Path,
    stage: &mut PushStage,
    session: &ConversationSessionRow,
    matched: bool,
) -> Result<Vec<ConversationEvent>, String> {
    if matched {
        let rows = std::mem::take(&mut stage.indexed_rows);
        let Some(mut events) = hydrate_event_rows(stage.source.as_str(), &session.session_id, rows)
        else {
            return Err(TEXT_REF_MISMATCH.to_string());
        };
        if events
            .iter()
            .any(|event| event.content_status == ConversationEventContentStatus::Deferred)
        {
            let full = parse_full(home, stage, session)?;
            for event in events
                .iter_mut()
                .filter(|event| event.content_status == ConversationEventContentStatus::Deferred)
            {
                let Some(found) = full.iter().find(|item| item.event_id == event.event_id) else {
                    return Err(DEFERRED_MISSING.to_string());
                };
                event.text.clone_from(&found.text);
                event.content_status = ConversationEventContentStatus::Complete;
            }
        }
        return Ok(events);
    }
    parse_full(home, stage, session)
}

fn parse_full(
    home: &Path,
    stage: &PushStage,
    session: &ConversationSessionRow,
) -> Result<Vec<ConversationEvent>, String> {
    let paths = parse_paths(home, stage.source, session, &stage.sql_paths)?;
    events_from_paths(stage.source, session, paths.as_ref())
}

fn parse_paths<'a>(
    home: &Path,
    source: Source,
    session: &ConversationSessionRow,
    sql_paths: &'a [PathBuf],
) -> Result<Cow<'a, [PathBuf]>, String> {
    let roots = conversation_source_roots(home, source);
    let representative = PathBuf::from(&session.source_file);
    if !representative.exists() {
        return Err("原始文件已不存在，无法读取对话详情".to_string());
    }
    ensure_trusted_path(&representative, &roots)?;
    if sql_paths.is_empty() {
        return Ok(Cow::Owned(vec![representative]));
    }
    if !sql_paths.iter().any(|path| path == &representative) {
        return Err("会话索引的代表文件与来源清单不一致".to_string());
    }
    for path in sql_paths {
        if !path.exists() {
            return Err("原始文件已不存在，无法读取对话详情".to_string());
        }
        ensure_trusted_path(path, &roots)?;
    }
    Ok(Cow::Borrowed(sql_paths))
}

fn finish_context(
    home: &Path,
    stage: PushStage,
    matched: bool,
) -> Result<Option<PushContext>, String> {
    if !context_manifest::supported_source(stage.source) {
        return Ok(None);
    }
    let source = stage.source;
    let detail = if matched {
        super::finish_prepared_detail(
            home,
            PreparedDetailRead::Indexed {
                prepared: stage.prepared,
                event_count: stage.event_count,
                turn_anchors: Vec::new(),
                observed_context: stage.observed,
                context_metrics: stage.context_metrics,
                first_use_events: stage.first_use,
            },
        )?
    } else {
        super::finish_prepared_detail(
            home,
            PreparedDetailRead::Parsed {
                prepared: stage.prepared,
                context_metrics: stage.context_metrics,
            },
        )?
    };
    let Some(manifest) = detail.context_manifest else {
        return Ok(None);
    };
    let injected_contents = if manifest.has_injected_snapshot && !manifest.metrics_from_cache {
        context_content::injected_contents(home, source, &detail.session)
    } else {
        BTreeMap::new()
    };
    Ok(Some(PushContext {
        manifest,
        injected_contents,
    }))
}

fn strip_details(mut events: Vec<ConversationEvent>) -> Vec<ConversationEvent> {
    for event in &mut events {
        event.details = serde_json::Value::Null;
    }
    events
}

#[cfg(test)]
mod tests {
    use super::{list_sessions, read_session};
    use crate::domain::{ConversationQuery, Source};

    #[test]
    fn cursor_push_uses_the_listed_clock_when_the_session_row_is_blank() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let session_id = "sess-clock";
        let path = home.join(format!(
            ".cursor/projects/Users-workspace-project/agent-transcripts/{session_id}/{session_id}.jsonl"
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "{\"role\":\"user\",\"timestamp\":\"2026-08-22T00:00:00Z\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
        )
        .unwrap();
        let conn = crate::store::open_memory().unwrap();
        crate::conversation::refresh(&conn, Source::CursorAgent, &[home.join(".cursor/projects")])
            .unwrap();
        conn.execute(
            "UPDATE conversation_sessions SET started_at = '', ended_at = '' WHERE session_id = ?1",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cursor_sessions (
                source_file, session_id, project, turn_count, success_count, error_count,
                aborted_count, tool_calls_json, first_seen_at, last_seen_at
             ) VALUES (?1, ?2, '', 0, 0, 0, 0, '[]', ?3, ?4)",
            rusqlite::params![
                path.to_string_lossy().as_ref(),
                session_id,
                "2026-08-22T01:00:00Z",
                "2026-08-22T02:00:00Z"
            ],
        )
        .unwrap();

        let row = list_sessions(&conn, &ConversationQuery::default())
            .unwrap()
            .into_iter()
            .find(|row| row.session_id == session_id)
            .expect("目录应列出这场会话");
        assert_eq!(row.started_at, "2026-08-22T01:00:00Z");
        assert_eq!(row.ended_at, "2026-08-22T02:00:00Z");
        let source = read_session(&conn, home, &row).unwrap();
        assert_eq!(source.session.started_at, row.started_at);
        assert_eq!(source.session.ended_at, row.ended_at);
    }
}

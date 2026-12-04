use std::path::Path;

use rusqlite::{params_from_iter, Connection};

use crate::domain::{ConversationEvent, ConversationQuery, ConversationSessionRow};

use super::catalog::{catalog_filter_sql, catalog_session_end_sql, catalog_session_start_sql};
use super::event_store::{stream_events_for_export, ExportRecord};
use super::session_store::{load_trusted_session_files, row_from_sql};

pub(crate) fn edit_events(
    conn: &Connection,
    home: &Path,
    session: &ConversationSessionRow,
) -> Result<Vec<ConversationEvent>, String> {
    let (source, session, paths) =
        load_trusted_session_files(conn, home, &session.source, &session.session_id)?;
    let mut events = Vec::new();
    stream_events_for_export(conn, home, source, &session, &paths, |record| {
        if let ExportRecord::Event(event) = record {
            if event.kind == crate::domain::ConversationEventKind::ToolCall {
                events.push(event.clone());
            }
        }
        Ok(())
    })?;
    Ok(events)
}

pub(crate) fn attribution_sessions(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<Vec<ConversationSessionRow>, String> {
    let (predicate, params) = catalog_filter_sql(query);
    let mut statement = conn
        .prepare(&format!(
            "SELECT source, session_id, title, project, model, {}, {}, source_file,
                capabilities_json, support_status, file_available, 0, -1, canonical_project
         FROM conversation_sessions sessions WHERE ({predicate}) AND project <> ''",
            catalog_session_start_sql(),
            catalog_session_end_sql(),
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

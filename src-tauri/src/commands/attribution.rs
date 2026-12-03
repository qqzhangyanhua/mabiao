use tauri::Manager;

use crate::domain::{AttributedCommit, AttributionSummary, ConversationQuery, Filter};
use crate::{commit_attribution, conversation, ingest, AppState};

#[tauri::command]
pub async fn get_session_commit_attribution(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
) -> Result<Vec<AttributedCommit>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let home = ingest::default_home();
        let session = {
            let conn = state.lock_read()?;
            conversation::load_session(&conn, &source, &session_id)?.ok_or("未找到该对话记录")?
        };
        commit_attribution::for_session(&session, || {
            if !session.file_available || !std::path::Path::new(&session.source_file).is_file() {
                return Ok(Vec::new());
            }
            let conn = state.lock_read()?;
            conversation::edit_events(&conn, &home, &session)
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_commit_attribution_summary(
    app: tauri::AppHandle,
    filter: Filter,
) -> Result<AttributionSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let query = ConversationQuery {
            from: filter.from,
            to: filter.to,
            sources: filter.sources,
            projects: filter.projects,
            models: filter.models,
            providers: filter.providers,
            ..Default::default()
        };
        let sessions = {
            let conn = state.lock_read()?;
            conversation::attribution_sessions(&conn, &query)?
        };
        commit_attribution::summarize(&sessions)
    })
    .await
    .map_err(|error| error.to_string())?
}

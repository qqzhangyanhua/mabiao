use crate::{conversation, ingest, staged, user_files};
use tauri::Manager;

use crate::domain::{
    ConversationAttachmentContentDto, ConversationCatalogExportRow,
    ConversationContextItemContentDto, ConversationContextSeries, ConversationDetailDto,
    ConversationDetailStateDto, ConversationEventAnchor, ConversationEventCategory,
    ConversationEventContentDto, ConversationEventPage, ConversationEventSearchHit,
    ConversationExportFormat, ConversationIndexProgressDto, ConversationPage, ConversationQuery,
    ConversationUsagePage, ParameterTuningReport, SessionCheckupReport,
};
use crate::AppState;

#[tauri::command]
pub async fn get_conversation_sessions_page(
    app: tauri::AppHandle,
    query: ConversationQuery,
) -> Result<ConversationPage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        conversation::sessions_page_with_prices(&conn, &query, &prices)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_catalog_export(
    app: tauri::AppHandle,
    query: ConversationQuery,
) -> Result<Vec<ConversationCatalogExportRow>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        conversation::catalog_export_rows(&conn, &query, &prices)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_session_checkup(
    app: tauri::AppHandle,
    query: ConversationQuery,
) -> Result<SessionCheckupReport, String> {
    let home = ingest::default_home();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        conversation::run_session_checkup(&conn, &home, &prices, &query)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_parameter_tuning_replay(
    app: tauri::AppHandle,
    query: ConversationQuery,
) -> Result<ParameterTuningReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let snapshot = state
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entries
            .clone();
        conversation::run_parameter_tuning(&conn, &prices, &snapshot, &query)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_conversation_tool_names(
    app: tauri::AppHandle,
    query: ConversationQuery,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::catalog_tool_names(&conn, &query)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_detail(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
) -> Result<ConversationDetailDto, String> {
    let home = ingest::default_home();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let read = conversation::prepare_detail_read(&conn, &home, &source, &session_id)?;
        staged::prioritize_event_backfill(&app, &conn, &source, &session_id);
        drop(conn);
        conversation::finish_prepared_detail(&home, read)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_events(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    anchor: ConversationEventAnchor,
    limit: Option<u32>,
    category: Option<ConversationEventCategory>,
) -> Result<ConversationEventPage, String> {
    let home = ingest::default_home();
    let limit = limit.unwrap_or(200);
    let category = category.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let read = conversation::prepare_events_read(
            &conn,
            &home,
            &source,
            &session_id,
            &anchor,
            limit,
            category,
        )?;
        staged::prioritize_event_backfill(&app, &conn, &source, &session_id);
        drop(conn);
        conversation::finish_prepared_events(&home, read, &anchor, limit, category)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn search_conversation_events(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    query: String,
    category: Option<ConversationEventCategory>,
) -> Result<Vec<ConversationEventSearchHit>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let home = ingest::default_home();
    let category = category.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let read =
            conversation::prepare_session_search(&conn, &home, &source, &session_id, category)?;
        staged::prioritize_event_backfill(&app, &conn, &source, &session_id);
        drop(conn);
        conversation::finish_prepared_session_search(&home, read, &query, category)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_index_progress(
    app: tauri::AppHandle,
) -> Result<ConversationIndexProgressDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::event_index_progress(&conn)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_usage_records(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    page: u32,
    page_size: u32,
) -> Result<ConversationUsagePage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        conversation::usage_records_page_with_prices(
            &conn,
            &source,
            &session_id,
            page,
            page_size,
            &prices,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_context_series(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
) -> Result<ConversationContextSeries, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        let snapshot = state
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entries
            .clone();
        conversation::context_series(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &prices,
            &snapshot,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_detail_state(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    known_revision: String,
) -> Result<ConversationDetailStateDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::detail_state(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &known_revision,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_context_item_content(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    item_id: String,
) -> Result<ConversationContextItemContentDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::load_context_item_content(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &item_id,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_event_content(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    event_id: String,
) -> Result<ConversationEventContentDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::load_event_content(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &event_id,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_attachment(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    attachment_id: String,
) -> Result<ConversationAttachmentContentDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::load_attachment(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &attachment_id,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_conversation_attachment_thumbnail(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    attachment_id: String,
) -> Result<ConversationAttachmentContentDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        conversation::load_attachment_thumbnail(
            &conn,
            &ingest::default_home(),
            &source,
            &session_id,
            &attachment_id,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_conversation(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    format: ConversationExportFormat,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = ingest::default_home();
        let default_name = {
            let state = app.state::<AppState>();
            let conn = state.lock_read()?;
            conversation::export_default_name(&conn, &home, &source, &session_id, format)?
        };
        let extension = std::path::Path::new(&default_name)
            .extension()
            .and_then(|extension| extension.to_str())
            .ok_or("导出文件名缺少扩展名")?;
        let path = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .save_file();
        match path {
            Some(path) => {
                let expected_mtime = user_files::observe_mtime(&path)?;
                let state = app.state::<AppState>();
                let conn = state.lock_read()?;
                conversation::write_conversation_export(
                    &conn,
                    &home,
                    &source,
                    &session_id,
                    format,
                    &path,
                    expected_mtime.as_deref(),
                )?;
                Ok(true)
            }
            None => Ok(false),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

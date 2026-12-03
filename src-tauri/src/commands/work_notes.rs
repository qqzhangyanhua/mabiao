use tauri::Manager;

use crate::domain::{
    DetectedEngine, WorkNotesDto, WorkNotesHistoryPage, WorkNotesHistoryQuery, WorkNotesParams,
    WorkNotesPreviewDto, WorkNotesProgressDto, WorkNotesRange, WorkNotesSessionParams,
    WorkNotesSessionRef, WorkNotesSessionSummary,
};
use crate::ingest;
use crate::paths;
use crate::work_notes::{self, ProcessRunner};
use crate::AppState;

fn params(
    range: WorkNotesRange,
    extra_instructions: Option<String>,
    engine: Option<String>,
    model: Option<String>,
    confirmed: Option<bool>,
    sessions: Option<Vec<WorkNotesSessionRef>>,
    language: Option<String>,
) -> WorkNotesParams {
    WorkNotesParams {
        range,
        extra_instructions: extra_instructions.unwrap_or_default(),
        engine: engine.unwrap_or_default(),
        model: model.unwrap_or_default(),
        confirmed: confirmed.unwrap_or(false),
        sessions: sessions.unwrap_or_default(),
        language: language.unwrap_or_default(),
    }
}

#[tauri::command]
pub async fn preview_work_notes(
    app: tauri::AppHandle,
    range: WorkNotesRange,
    extra_instructions: Option<String>,
    engine_id: Option<String>,
    model: Option<String>,
    sessions: Option<Vec<WorkNotesSessionRef>>,
    language: Option<String>,
) -> Result<WorkNotesPreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let prices = state.effective_prices();
        work_notes::preview(
            &conn,
            &prices,
            &params(
                range,
                extra_instructions,
                engine_id,
                model,
                None,
                sessions,
                language,
            ),
            chrono::Local::now(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_work_notes(
    app: tauri::AppHandle,
    range: WorkNotesRange,
    engine_id: String,
    model: Option<String>,
    extra_instructions: Option<String>,
    confirmed: Option<bool>,
    sessions: Option<Vec<WorkNotesSessionRef>>,
    language: Option<String>,
) -> Result<(), String> {
    work_notes::require_engine(&engine_id)?;
    let state = app.state::<AppState>();
    // `begin` 必须跑在这条线程上：它兼当互斥闸门，「正在生成」要同步回到前端。
    state.work_notes.begin(
        &range,
        &engine_id,
        model.as_deref(),
        language.as_deref().unwrap_or(""),
    )?;
    let params = params(
        range,
        extra_instructions,
        Some(engine_id.clone()),
        model,
        confirmed,
        sessions,
        language,
    );
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let home = ingest::default_home();
        let _ = state.work_notes.run_generation(|| {
            work_notes::generate(
                &*state,
                &home,
                &state.effective_prices(),
                &params,
                chrono::Local::now(),
                &ProcessRunner,
                &paths::app_data_dir(),
                &state.work_notes,
            )
        });
    });
    Ok(())
}

#[tauri::command]
pub async fn get_work_notes_progress(
    app: tauri::AppHandle,
) -> Result<WorkNotesProgressDto, String> {
    let state = app.state::<AppState>();
    state.work_notes.snapshot()
}

#[tauri::command]
pub async fn cancel_work_notes(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.work_notes.request_cancel();
    Ok(())
}

#[tauri::command]
pub async fn summarize_conversation_session(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    engine_id: String,
    model: Option<String>,
    language: Option<String>,
) -> Result<Vec<WorkNotesSessionSummary>, String> {
    work_notes::require_engine(&engine_id)?;
    let state = app.state::<AppState>();
    state
        .work_notes
        .begin_session_summary(&engine_id, model.as_deref())?;
    let params = WorkNotesSessionParams {
        source,
        session_id,
        engine: engine_id,
        model: model.unwrap_or_default(),
        language: language.unwrap_or_default(),
    };
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let home = ingest::default_home();
        state.work_notes.run_session_summary(|| {
            work_notes::summarize_session(
                &*state,
                &home,
                &params,
                chrono::Local::now(),
                &ProcessRunner,
                &paths::app_data_dir(),
                &state.work_notes,
            )
        })
    })
    .await
    .map_err(|error| error.to_string())?;
    outcome
}

#[tauri::command]
pub async fn detect_work_note_engines() -> Result<Vec<DetectedEngine>, String> {
    tauri::async_runtime::spawn_blocking(work_notes::detect_engines)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_work_notes_history(
    app: tauri::AppHandle,
    query: WorkNotesHistoryQuery,
) -> Result<WorkNotesHistoryPage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        work_notes::history(&conn, &query)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_work_notes_history_entry(
    app: tauri::AppHandle,
    id: i64,
) -> Result<WorkNotesDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        work_notes::history_entry(&conn, id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_work_notes_history_entry(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write()?;
        work_notes::delete_history_entry(&conn, id)
    })
    .await
    .map_err(|error| error.to_string())?
}

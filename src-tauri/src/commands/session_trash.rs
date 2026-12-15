//! 会话回收站与按低 Token 批量清理的 Tauri command 层（#529 / ADR 0037）。
//!
//! 仅暴露可逆移入、列表、预览、一键恢复与在系统文件管理器中打开回收站目录；
//! 严禁任何永久删除（`rm` / 清空回收站）命令。

use std::time::SystemTime;

use tauri::Manager;

use crate::domain::{
    ConversationQuery, MoveSessionsToTrashResult, RestoreTrashedSessionResult,
    SessionTrashEligibility, SessionTrashListDto, SessionTrashPreviewDto,
    SessionTrashQuickSelectResult, SessionTrashTargetRef,
};
use crate::scan_paths::ScanEnv;
use crate::{ingest, paths, session_trash, AppState};

#[tauri::command]
pub async fn list_session_trash(app: tauri::AppHandle) -> Result<SessionTrashListDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        session_trash::list_trashed(&conn, &paths::app_data_dir())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn inspect_sessions_trash_eligibility(
    app: tauri::AppHandle,
    targets: Vec<SessionTrashTargetRef>,
) -> Result<Vec<SessionTrashEligibility>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        session_trash::inspect_sessions_with_env(&conn, &scan_env, &targets, SystemTime::now())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn select_low_token_sessions_for_trash(
    app: tauri::AppHandle,
    query: ConversationQuery,
    max_tokens: i64,
) -> Result<SessionTrashQuickSelectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        session_trash::select_low_token_sessions_with_env(
            &conn,
            &scan_env,
            &query,
            max_tokens,
            SystemTime::now(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_move_sessions_to_trash(
    app: tauri::AppHandle,
    targets: Vec<SessionTrashTargetRef>,
) -> Result<SessionTrashPreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        session_trash::preview_move_to_trash_with_env(&conn, &scan_env, &targets, SystemTime::now())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn move_sessions_to_trash(
    app: tauri::AppHandle,
    targets: Vec<SessionTrashTargetRef>,
) -> Result<MoveSessionsToTrashResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write_priority()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        session_trash::move_to_trash_with_env(
            &conn,
            &scan_env,
            &paths::app_data_dir(),
            &targets,
            SystemTime::now(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn restore_session_from_trash(
    app: tauri::AppHandle,
    source: String,
    entry_id: String,
) -> Result<RestoreTrashedSessionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write_priority()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        session_trash::restore_from_trash_with_env(
            &conn,
            &scan_env,
            &paths::app_data_dir(),
            &source,
            &entry_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn open_session_trash_dir() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| session_trash::open_trash_dir(&paths::app_data_dir()))
        .await
        .map_err(|error| error.to_string())?
}

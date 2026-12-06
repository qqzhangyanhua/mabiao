//! Claude Code 项目会话目录迁移的 Tauri command 层（#530 / ADR 0037）。
//!
//! 预览仅持只读连接池；确认迁移通过 `lock_write_priority` 复用既有写入编排，
//! 与分段摄取、对话目录刷新、事件补建及回收站写入严格互斥。

use std::time::SystemTime;

use tauri::Manager;

use crate::domain::{
    ClaudeRelocateConfirmRequest, ClaudeRelocatePreviewDto, ClaudeRelocatePreviewRequest,
    ClaudeRelocateResultDto,
};
use crate::scan_paths::ScanEnv;
use crate::{claude_relocate, ingest, paths, AppState};

#[tauri::command]
pub async fn preview_relocate_claude_project(
    app: tauri::AppHandle,
    request: ClaudeRelocatePreviewRequest,
) -> Result<ClaudeRelocatePreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_read()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        claude_relocate::preview_with_env(
            &conn,
            &scan_env,
            &paths::app_data_dir(),
            &request,
            SystemTime::now(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn relocate_claude_project(
    app: tauri::AppHandle,
    request: ClaudeRelocateConfirmRequest,
) -> Result<ClaudeRelocateResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.lock_write_priority()?;
        let scan_env = ScanEnv::capture_for_home(&ingest::default_home());
        claude_relocate::relocate_with_env(
            &conn,
            &scan_env,
            &paths::app_data_dir(),
            &request,
            SystemTime::now(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

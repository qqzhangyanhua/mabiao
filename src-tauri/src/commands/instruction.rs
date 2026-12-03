use crate::{instructions, query};
use tauri::Manager;

use crate::domain::{
    GlobalInstructionDto, InstructionBackupEntry, RollbackInstructionRequest, WriteUserFileRequest,
    WriteUserFileResult,
};
use crate::AppState;

#[tauri::command]
pub async fn get_global_instructions(
    app: tauri::AppHandle,
    project: Option<String>,
) -> Result<GlobalInstructionDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        let state = app.state::<AppState>();
        let (recent, usage) = {
            let conn = state.lock_read()?;
            (
                query::recent_projects(&conn)?,
                query::source_token_totals(&conn)?,
            )
        };
        Ok(instructions::scan_for_projects(
            &home,
            project.as_deref(),
            &recent,
            &usage,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn write_global_instruction(
    request: WriteUserFileRequest,
) -> Result<WriteUserFileResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        crate::user_files::write(
            &home,
            &crate::paths::app_data_dir(),
            std::path::Path::new(&request.abs_path),
            &request.content,
            request.expected_mtime.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_global_instruction_backups(
    abs_path: String,
) -> Result<Vec<InstructionBackupEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        crate::user_files::list_instruction_backups(
            &home,
            &crate::paths::app_data_dir(),
            std::path::Path::new(&abs_path),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_global_instruction_backup(
    abs_path: String,
    backup_id: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        crate::user_files::read_instruction_backup(
            &home,
            &crate::paths::app_data_dir(),
            std::path::Path::new(&abs_path),
            &backup_id,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rollback_global_instruction(
    request: RollbackInstructionRequest,
) -> Result<WriteUserFileResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        crate::user_files::rollback_instruction(
            &home,
            &crate::paths::app_data_dir(),
            std::path::Path::new(&request.abs_path),
            &request.backup_id,
            request.expected_mtime.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_global_instruction(abs_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().ok_or_else(|| "无法确定用户主目录".to_string())?;
        instructions::open_in_external_editor(&home, &abs_path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_cursor_instruction_settings() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(instructions::cursor::open_settings)
        .await
        .map_err(|e| e.to_string())?
}

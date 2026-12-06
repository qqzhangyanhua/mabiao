use tauri::Manager;

use crate::domain::{
    SessionCarryPreviewDto, SessionCarryResultDto, SessionCarryTargetOptionDto, Source,
    TerminalPlatform,
};
use crate::scan_paths::ScanEnv;
use crate::{ingest, session_carry, AppState};

#[tauri::command]
pub async fn list_session_carry_targets(
    source: String,
) -> Result<Vec<SessionCarryTargetOptionDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = Source::parse(&source).ok_or_else(|| format!("未知来源：{source}"))?;
        session_carry::list_targets(parsed)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn preview_session_carry(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    target: String,
) -> Result<SessionCarryPreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed_source = Source::parse(&source).ok_or_else(|| format!("未知来源：{source}"))?;
        let parsed_target =
            Source::parse(&target).ok_or_else(|| format!("未知目标来源：{target}"))?;
        let state = app.state::<AppState>();
        let prepared = {
            let conn = state.lock_read()?;
            session_carry::prepare_source_session(&conn, parsed_source, &session_id)?
        };
        let env = ScanEnv::capture_for_home(&ingest::default_home());
        session_carry::preview_session_carry_prepared(
            &prepared,
            &env,
            parsed_target,
            &state.session_carry_cache,
            &session_carry::SystemOpenCodeImportExecutor,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn execute_session_carry(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    target: String,
    expected_source_fingerprint: Option<String>,
) -> Result<SessionCarryResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed_source = Source::parse(&source).ok_or_else(|| format!("未知来源：{source}"))?;
        let parsed_target =
            Source::parse(&target).ok_or_else(|| format!("未知目标来源：{target}"))?;
        let state = app.state::<AppState>();
        let prepared = {
            let conn = state.lock_read()?;
            session_carry::prepare_source_session(&conn, parsed_source, &session_id)?
        };
        let env = ScanEnv::capture_for_home(&ingest::default_home());
        session_carry::execute_session_carry_prepared(
            &prepared,
            &env,
            parsed_target,
            expected_source_fingerprint.as_deref(),
            &state.session_carry_cache,
            &session_carry::SystemOpenCodeImportExecutor,
            TerminalPlatform::current(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

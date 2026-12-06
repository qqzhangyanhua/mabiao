use tauri::Manager;

use crate::domain::{OpenTerminalResultDto, Source, TerminalPlatform, TerminalPrefsView};
use crate::scan_paths::ScanEnv;
use crate::{conversation, ingest, terminal, AppState};

#[tauri::command]
pub async fn get_terminal_prefs() -> Result<TerminalPrefsView, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let platform = TerminalPlatform::current();
        let prefs = terminal::load_prefs(&terminal::prefs_path());
        Ok(terminal::prefs_view(
            &prefs,
            platform,
            &terminal::SystemTerminalProbe,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_terminal_prefs(
    preferred_terminal: Option<String>,
) -> Result<TerminalPrefsView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let platform = TerminalPlatform::current();
        let path = terminal::prefs_path();
        let prefs = terminal::save_prefs(&path, platform, preferred_terminal.as_deref())?;
        Ok(terminal::prefs_view(
            &prefs,
            platform,
            &terminal::SystemTerminalProbe,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn open_session_in_terminal(
    app: tauri::AppHandle,
    source: String,
    session_id: String,
    cwd: Option<String>,
) -> Result<OpenTerminalResultDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed_source = Source::parse(&source).ok_or_else(|| format!("未知来源：{source}"))?;
        let session = {
            let state = app.state::<AppState>();
            let conn = state.lock_read()?;
            conversation::load_session(&conn, parsed_source.as_str(), &session_id)?
        };
        let effective_cwd = session
            .as_ref()
            .map(|row| row.project.as_str())
            .filter(|dir| !dir.trim().is_empty())
            .map(str::to_string)
            .or(cwd);
        let source_files = session
            .as_ref()
            .map(terminal::session_source_files)
            .unwrap_or_default();
        let env = ScanEnv::capture_for_home(&ingest::default_home());
        terminal::open_session_in_terminal_with(
            &terminal::prefs_path(),
            &env,
            terminal::SessionResumeTarget {
                source: parsed_source,
                session_id: &session_id,
                cwd: effective_cwd.as_deref(),
                source_files: &source_files,
            },
            TerminalPlatform::current(),
            &terminal::SystemTerminalProbe,
            &terminal::SystemTerminalExecutor,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

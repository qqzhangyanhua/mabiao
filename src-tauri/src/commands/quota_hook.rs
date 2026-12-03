use tauri::Manager;

use crate::domain::OfficialQuotaHookDto;
use crate::official_quota::{hook, QuotaEnv};
use crate::AppState;

#[tauri::command]
pub async fn get_official_quota_hook(
    app: tauri::AppHandle,
) -> Result<OfficialQuotaHookDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let env = QuotaEnv::live(app.state::<AppState>().quota_paths.clone());
        hook::preview_in(&env, &hook::hook_command())
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn apply_official_quota_hook(
    app: tauri::AppHandle,
    settings_path: String,
    expected_mtime: Option<String>,
) -> Result<OfficialQuotaHookDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let env = QuotaEnv::live(app.state::<AppState>().quota_paths.clone());
        hook::apply_in(
            &env,
            &hook::hook_command(),
            &settings_path,
            expected_mtime.as_deref(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

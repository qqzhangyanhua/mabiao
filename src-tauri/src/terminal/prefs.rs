use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::{TerminalPlatform, TerminalPrefs};

use super::detect::find_spec;

pub const PREFS_NAME: &str = "terminal_prefs.json";

pub fn prefs_path() -> PathBuf {
    crate::paths::app_data_dir().join(PREFS_NAME)
}

pub fn load_prefs(path: &Path) -> TerminalPrefs {
    let mut prefs: TerminalPrefs = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    prefs.preferred_terminal = prefs
        .preferred_terminal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    prefs
}

pub fn save_prefs(
    path: &Path,
    platform: TerminalPlatform,
    preferred_terminal: Option<&str>,
) -> Result<TerminalPrefs, String> {
    let normalized = preferred_terminal
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "auto");
    if let Some(id) = normalized {
        if find_spec(platform, id).is_none() {
            return Err(format!("当前平台不支持终端：{id}"));
        }
    }
    let prefs = TerminalPrefs {
        preferred_terminal: normalized.map(str::to_string),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let parent = path.parent().ok_or("终端偏好路径无父目录")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut temp, &prefs).map_err(|error| error.to_string())?;
    temp.persist(path).map_err(|error| error.to_string())?;
    Ok(prefs)
}

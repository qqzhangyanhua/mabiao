//! 设置页里跟壳体有关、需要落盘的偏好。开机自启以操作系统为准，不写进这个文件。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckUpdatesPref {
    #[serde(default)]
    pub check_updates: bool,
}

pub fn load_check_updates(path: &Path) -> bool {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<CheckUpdatesPref>(&text).ok())
        .map(|prefs| prefs.check_updates)
        .unwrap_or(false)
}

pub fn save_check_updates(path: &Path, check_updates: bool) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string(&CheckUpdatesPref { check_updates })
        .map_err(|error| error.to_string())?;
    fs::write(path, text).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_stays_off_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shell_prefs.json");
        assert!(!load_check_updates(&path));
        save_check_updates(&path, true).unwrap();
        assert!(load_check_updates(&path));
        save_check_updates(&path, false).unwrap();
        assert!(!load_check_updates(&path));
    }
}

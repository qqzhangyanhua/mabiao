use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::Value;

pub(super) fn read_json(path: &Path) -> Result<Value, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    serde_json::from_reader(BufReader::new(file)).map_err(|error| error.to_string())
}

pub(crate) fn read_sidecar(path: &Path) -> Result<Option<Value>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => read_json(path).map(Some),
        Ok(_) => Err(format!("辅助文件必须为普通文件：{}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn sidecar_fingerprint(path: &Path) -> String {
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        crate::ingest::content_fingerprint(path)
    } else {
        crate::session_files::metadata_fingerprint(path)
    }
}

pub(crate) fn timestamp(value: &Value) -> String {
    value
        .as_str()
        .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
        .map(|time| time.with_timezone(&Utc))
        .or_else(|| value.as_i64().and_then(DateTime::from_timestamp_millis))
        .map(format_time)
        .unwrap_or_default()
}

pub(crate) fn file_modified(path: &Path) -> Result<String, String> {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map(system_time)
        .map_err(|error| error.to_string())
}

pub(crate) fn file_created(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|metadata| metadata.created())
        .map(system_time)
        .unwrap_or_default()
}

fn system_time(time: SystemTime) -> String {
    format_time(time.into())
}

fn format_time(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

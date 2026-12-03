use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{finish, has_billable_tokens, i64_field, plain_session, text_field};
use crate::domain::{Source, UsageRecord};

const MESSAGES: &str = "messages.jsonl";

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = super::discover_suffix(roots, MESSAGES)?;
    paths.retain(|path| is_event_log(path) && directory_id(path).starts_with("sess_"));
    let mut legacy = super::discover_suffix(roots, ".json")?;
    legacy.retain(|path| {
        path.file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(is_uuid)
            && !path.ancestors().any(|dir| {
                dir.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with("sess_") || matches!(name, "cli" | "snapshots" | ".index")
                    })
            })
    });
    paths.extend(legacy);
    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn is_uuid(stem: &str) -> bool {
    stem.len() == 36
        && stem.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

pub(crate) fn is_event_log(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == MESSAGES)
}

fn directory_id(path: &Path) -> &str {
    path.parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    if is_event_log(path) {
        plain_session::sidecar_fingerprint(&path.with_file_name("session.json"))
    } else {
        String::new()
    }
}

pub(crate) struct Session {
    pub id: String,
    pub title: String,
    pub project: String,
    pub model: String,
    pub metadata: Value,
}

pub(crate) fn metadata(path: &Path) -> Result<Session, String> {
    let sidecar = path.with_file_name("session.json");
    let metadata = match plain_session::read_sidecar(&sidecar)? {
        Some(value) if value.is_object() => value,
        Some(_) => return Err("无效的 Kiro session.json".into()),
        None => Value::Null,
    };
    let mut id = text_field(&metadata, &["id"]);
    if id.is_empty() {
        id = directory_id(path).to_owned();
    }
    if id.is_empty() {
        return Err("缺少 Kiro 会话 ID".into());
    }
    let model = text_field(&metadata, &["modelId"]);
    Ok(Session {
        id,
        title: text_field(&metadata, &["title"]),
        project: metadata["workspacePaths"][0]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        model,
        metadata,
    })
}

pub(crate) fn read_events(path: &Path, mut visit: impl FnMut(usize, Value)) -> Result<(), String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut seen = HashSet::new();
    for (sequence, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| error.to_string())?;
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let event: Value = serde_json::from_str(line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", sequence + 1))?;
        if !event["payload"].is_object() {
            return Err(format!("第 {} 行缺少 Kiro 事件 payload", sequence + 1));
        }
        if event["id"]
            .as_str()
            .is_none_or(|id| id.is_empty() || seen.insert(id.to_owned()))
        {
            visit(sequence, event);
        }
    }
    Ok(())
}

pub(crate) fn parse(path: &Path, _dir: &Path) -> Result<Vec<UsageRecord>, String> {
    if !is_event_log(path) {
        // Legacy workspace histories store text prompt logs. They do not supply measured token usage.
        super::continue_dev::read(path)?;
        return Ok(Vec::new());
    }
    let session = metadata(path)?;
    let mut turns = BTreeMap::new();
    read_events(path, |sequence, event| {
        let payload = &event["payload"];
        let Some(usage) = payload.get("tokenUsage").filter(|value| value.is_object()) else {
            return;
        };
        let call_id = text_field(payload, &["executionId"]);
        let key = if call_id.is_empty() {
            format!("line:{sequence}")
        } else {
            format!("execution:{call_id}")
        };
        let mut model = text_field(payload, &["modelId"]);
        if model.is_empty() {
            model.clone_from(&session.model);
        }
        let cache_read = i64_field(usage, &["cacheReadInputTokens"]).max(0);
        let cache_write = i64_field(usage, &["cacheCreationInputTokens"]).max(0);
        let output = i64_field(usage, &["outputTokens"]).max(0);
        let input = usage["inputTokens"]
            .as_i64()
            .unwrap_or_else(|| {
                i64_field(usage, &["totalTokens"])
                    .saturating_sub(output)
                    .saturating_sub(cache_read)
                    .saturating_sub(cache_write)
            })
            .max(0);
        let record = finish(UsageRecord {
            occurred_at: plain_session::timestamp(&event["timestamp"]),
            source: Source::Kiro,
            model,
            provider: String::new(),
            project: session.project.clone(),
            session_id: session.id.clone(),
            source_file: path.to_string_lossy().into_owned(),
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_creation_tokens: cache_write,
            cache_creation_1h_tokens: 0,
            reasoning_tokens: 0,
            total_tokens: 0,
            native_cost: None,
            ttft_ms: None,
            decode_ms: None,
        });
        if !record.occurred_at.is_empty() && has_billable_tokens(&record) {
            turns.insert(key, record);
        }
    })?;
    Ok(turns.into_values().collect())
}

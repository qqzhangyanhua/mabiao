//! GitHub Copilot Chat 明文会话。
//!
//! 扫描 VS Code 家族的 `User/globalStorage/emptyWindowChatSessions`，以及已经
//! 存在的 `User/workspaceStorage/*/chatSessions`。`COPILOT_CHAT_DIR` 替换整组目录。
//! JSONL 是对象变更日志：首条 `kind == 0` 是全量对象，后面的 `kind` 1/2/3
//! 按路径赋值、按索引截断后追加，或删除。同一 `requestId` 保留最后一条用量，不累加。
//! 没有快照行时，把整个文件当成一份会话 JSON。`prompt_tokens` 含 cache。
//! `result.timings` 不是三个流式锚点，不写耗时。没有明文美元费用时走价格表。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{finish, has_billable_tokens, i64_field, text_field};
use crate::domain::{Source, UsageRecord};
use crate::session_files;

const SKIP_NAMES: &[&str] = &["workspace.json", "sessions.json"];

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        for extension in ["json", "jsonl"] {
            for path in session_files::walk_files(root, extension)? {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if SKIP_NAMES.contains(&name) {
                    continue;
                }
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let snapshot = load_snapshot(path)?;
    Ok(records_from_snapshot(&snapshot, path))
}

pub(crate) fn load_snapshot(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let content = std::str::from_utf8(&bytes)
        .map_err(|error| error.to_string())?
        .trim_start_matches('\u{feff}');
    snapshot_from_text(content).ok_or_else(|| "缺少 Copilot Chat 会话快照".to_string())
}

fn records_from_snapshot(snapshot: &Value, path: &Path) -> Vec<UsageRecord> {
    let source_file = path.to_string_lossy().into_owned();
    let session_id = {
        let id = text_field(snapshot, &["sessionId", "id"]);
        if id.is_empty() {
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            id
        }
    };
    let project = project_from_workspace(path);
    let requests = snapshot
        .get("requests")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut index_by_id = HashMap::new();
    let mut records = Vec::new();
    for request in requests {
        let id = text_field(request, &["requestId", "id"]);
        let Some(usage) = request
            .pointer("/result/metadata/usage")
            .or_else(|| request.get("usage"))
        else {
            continue;
        };
        let occurred_at = crate::adapters::amp::rfc3339_from_unix(i64_field(
            request,
            &["timestamp", "creationDate"],
        ));
        if occurred_at.is_empty() {
            continue;
        }
        let model = model_name(&text_field(request, &["modelId", "model"]));
        if model.is_empty() {
            continue;
        }
        let record = finish(record_from_usage(
            usage,
            &session_id,
            &project,
            &source_file,
            &model,
            &occurred_at,
        ));
        if !has_billable_tokens(&record) {
            continue;
        }
        if id.is_empty() {
            records.push(record);
            continue;
        }
        if let Some(&slot) = index_by_id.get(&id) {
            records[slot] = record;
        } else {
            index_by_id.insert(id, records.len());
            records.push(record);
        }
    }
    records
}

fn record_from_usage(
    usage: &Value,
    session_id: &str,
    project: &str,
    source_file: &str,
    model: &str,
    occurred_at: &str,
) -> UsageRecord {
    let prompt = i64_field(usage, &["prompt_tokens", "promptTokens"]).max(0);
    let completion = i64_field(usage, &["completion_tokens", "completionTokens"]).max(0);
    let prompt_details = nested(usage, &["prompt_tokens_details", "promptTokensDetails"]);
    let completion_details = nested(
        usage,
        &["completion_tokens_details", "completionTokensDetails"],
    );
    let cache_read = i64_field(&prompt_details, &["cached_tokens", "cachedTokens"]).max(0);
    let cache_write =
        i64_field(&prompt_details, &["cache_write_tokens", "cacheWriteTokens"]).max(0);
    let reasoning = i64_field(
        &completion_details,
        &["reasoning_tokens", "reasoningTokens"],
    )
    .max(0);
    UsageRecord {
        occurred_at: occurred_at.to_string(),
        source: Source::CopilotChat,
        model: model.to_string(),
        provider: String::new(),
        project: project.to_string(),
        session_id: session_id.to_string(),
        source_file: source_file.to_string(),
        input_tokens: (prompt - cache_read - cache_write).max(0),
        output_tokens: (completion - reasoning).max(0),
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_write,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: reasoning,
        total_tokens: 0,
        native_cost: usd_cost(usage),
        ttft_ms: None,
        decode_ms: None,
    }
}

fn snapshot_from_text(content: &str) -> Option<Value> {
    let lines: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.iter().any(|line| line_is_log_entry(line)) {
        return replay_log(&lines);
    }
    session_value(serde_json::from_str(content.trim()).ok()?)
}

fn line_is_log_entry(line: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    value.get("kind").and_then(json_kind).is_some()
        || (value.get("kind").is_none() && value.get("requests").is_some())
}

fn session_value(value: Value) -> Option<Value> {
    if value.get("kind").and_then(json_kind) == Some(0) {
        return take_initial(value);
    }
    (value.get("requests").is_some() && value.is_object()).then_some(value)
}

fn replay_log(lines: &[&str]) -> Option<Value> {
    let mut state = None;
    for line in lines {
        let Ok(mut entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let kind = entry.get("kind").and_then(json_kind);
        match kind {
            Some(0) => state = take_initial(entry),
            None => {
                if entry.get("requests").is_some() {
                    state = Some(entry);
                }
            }
            Some(1) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    let value = take_field(&mut entry, "v");
                    apply_set(state, &path, value, false);
                }
            }
            Some(2) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    let start = entry.get("i").and_then(json_kind);
                    let values = entry.get_mut("v").map(std::mem::take);
                    apply_push(state, &path, values, start);
                }
            }
            Some(3) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    apply_set(state, &path, Value::Null, true);
                }
            }
            _ => {}
        }
    }
    state.filter(Value::is_object)
}

fn take_initial(mut value: Value) -> Option<Value> {
    if value.get("v").is_some_and(Value::is_object) {
        return value.get_mut("v").map(std::mem::take);
    }
    None
}

fn take_path(entry: &mut Value) -> Vec<Value> {
    entry
        .get_mut("k")
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .unwrap_or_default()
}

fn take_field(entry: &mut Value, key: &str) -> Value {
    entry
        .get_mut(key)
        .map(std::mem::take)
        .unwrap_or(Value::Null)
}

fn apply_set(state: &mut Value, path: &[Value], value: Value, delete: bool) {
    if path.is_empty() {
        return;
    }
    let Some(parent) = descend(state, &path[..path.len() - 1]) else {
        return;
    };
    let Some(key) = path.last().and_then(path_key) else {
        return;
    };
    match key {
        PathKey::Name(name) => {
            let Some(map) = parent.as_object_mut() else {
                return;
            };
            if delete {
                map.remove(&name);
            } else {
                map.insert(name, value);
            }
        }
        PathKey::Index(index) => match parent {
            Value::Array(items) if index < items.len() => {
                if delete {
                    items[index] = Value::Null;
                } else {
                    items[index] = value;
                }
            }
            Value::Object(map) => {
                let name = index.to_string();
                if delete {
                    map.remove(&name);
                } else {
                    map.insert(name, value);
                }
            }
            _ => {}
        },
    }
}

/// `i` 有值时先把数组截到该下标，再追加 `v`。和 VS Code `objectMutationLog` 的 Push 一致。
fn apply_push(state: &mut Value, path: &[Value], values: Option<Value>, start: Option<i64>) {
    if path.is_empty() {
        return;
    }
    let Some(parent) = descend(state, &path[..path.len() - 1]) else {
        return;
    };
    let Some(key) = path.last().and_then(path_key) else {
        return;
    };
    let Some(items) = array_slot(parent, key) else {
        return;
    };
    if let Some(start) = start.and_then(|index| usize::try_from(index).ok()) {
        if start <= items.len() {
            items.truncate(start);
        }
    }
    if let Some(Value::Array(extra)) = values {
        items.extend(extra);
    }
}

fn array_slot(parent: &mut Value, key: PathKey) -> Option<&mut Vec<Value>> {
    let slot = match key {
        PathKey::Name(name) => {
            let map = parent.as_object_mut()?;
            map.entry(name).or_insert_with(|| Value::Array(Vec::new()))
        }
        PathKey::Index(index) => match parent {
            Value::Array(items) => items.get_mut(index)?,
            Value::Object(map) => map
                .entry(index.to_string())
                .or_insert_with(|| Value::Array(Vec::new())),
            _ => return None,
        },
    };
    if !slot.is_array() {
        *slot = Value::Array(Vec::new());
    }
    slot.as_array_mut()
}

fn descend<'a>(current: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    if path.is_empty() {
        return Some(current);
    }
    let next = child_mut(current, &path[0])?;
    descend(next, &path[1..])
}

fn child_mut<'a>(current: &'a mut Value, key: &Value) -> Option<&'a mut Value> {
    match path_key(key)? {
        PathKey::Name(name) => current.get_mut(name),
        PathKey::Index(index) => match current {
            Value::Array(items) => items.get_mut(index),
            Value::Object(map) => map.get_mut(&index.to_string()),
            _ => None,
        },
    }
}

enum PathKey {
    Name(String),
    Index(usize),
}

fn path_key(value: &Value) -> Option<PathKey> {
    if let Some(name) = value.as_str() {
        return Some(PathKey::Name(name.to_string()));
    }
    json_kind(value)
        .and_then(|number| usize::try_from(number).ok())
        .map(PathKey::Index)
}

fn json_kind(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().map(|n| n as i64))
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn model_name(raw: &str) -> String {
    raw.trim()
        .strip_prefix("copilot/")
        .unwrap_or(raw.trim())
        .to_string()
}

pub(crate) fn project_from_workspace(path: &Path) -> String {
    let Some(workspace) = path
        .parent()
        .and_then(Path::parent)
        .map(|dir| dir.join("workspace.json"))
    else {
        return String::new();
    };
    let Ok(text) = std::fs::read_to_string(workspace) else {
        return String::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return String::new();
    };
    let folder = text_field(&value, &["folder"]);
    if folder.is_empty() {
        String::new()
    } else {
        file_uri_or_path(&folder)
    }
}

fn file_uri_or_path(raw: &str) -> String {
    let Some(rest) = raw.trim().strip_prefix("file://") else {
        return raw.trim().to_string();
    };
    let rest = rest.strip_prefix("//localhost").unwrap_or(rest);
    crate::adapters::amp::percent_decode(rest)
}

fn usd_cost(usage: &Value) -> Option<f64> {
    for key in ["costUsd", "usd", "cost"] {
        if let Some(cost) = usage.get(key).and_then(Value::as_f64) {
            if cost > 0.0 {
                return Some(cost);
            }
        }
    }
    None
}

fn nested(value: &Value, keys: &[&str]) -> Value {
    for key in keys {
        if let Some(child) = value.get(*key) {
            return child.clone();
        }
    }
    Value::Null
}

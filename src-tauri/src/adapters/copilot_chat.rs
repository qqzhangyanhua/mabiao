use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{finish, has_billable_tokens, i64_field, plain_session, text_field};
use crate::domain::{Source, UsageRecord};

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut sessions = BTreeMap::new();
    for root in roots {
        for extension in ["jsonl", "json"] {
            let mut files = crate::session_files::walk_files(root, extension)?;
            files.sort();
            for path in files {
                let directory = path.parent().and_then(Path::file_name);
                if !directory
                    .is_some_and(|name| name == "chatSessions" || name == "emptyWindowChatSessions")
                {
                    continue;
                }
                let Some(id) = path.file_stem().map(|name| name.to_owned()) else {
                    continue;
                };
                // VS Code preserves the original when copying sessions between windows.
                let modified = fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .map_err(|error| format!("{}：{error}", path.display()))?;
                let rank = (modified, extension == "jsonl");
                let entry = sessions.entry(id).or_insert_with(|| (rank, path.clone()));
                if rank > entry.0 {
                    *entry = (rank, path);
                }
            }
        }
    }
    Ok(sessions.into_values().map(|(_, path)| path).collect())
}

pub(crate) fn read(path: &Path) -> Result<Value, String> {
    let state = if path.extension().is_some_and(|ext| ext == "jsonl") {
        read_operation_log(path)?
    } else {
        plain_session::read_json(path)?
    };
    if text_field(&state, &["sessionId"]).is_empty() || !state["requests"].is_array() {
        return Err("缺少 VS Code 会话 ID 或 requests 数组".into());
    }
    Ok(state)
}

fn read_operation_log(path: &Path) -> Result<Value, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut state = None;
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| error.to_string())?;
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let mut entry: Value = serde_json::from_str(line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", index + 1))?;
        if !entry.is_object() {
            return Err(format!("第 {} 行缺少 VS Code 会话更新对象", index + 1));
        }
        let kind = entry["kind"].as_u64();
        if kind == Some(0) {
            state = Some(entry["v"].take());
            continue;
        }
        let current = state.as_mut().ok_or("VS Code 会话日志缺少初始状态")?;
        apply_operation(current, &mut entry)
            .map_err(|error| format!("第 {} 行更新无效：{error}", index + 1))?;
    }
    state.ok_or_else(|| "VS Code 会话日志为空".into())
}

fn apply_operation(state: &mut Value, entry: &mut Value) -> Result<(), &'static str> {
    let value = entry["v"].take();
    let kind = entry["kind"].as_u64();
    let path = entry["k"].as_array().ok_or("缺少更新路径")?;
    let (key, parents) = path.split_last().ok_or("更新路径为空")?;
    let parent = parents
        .iter()
        .try_fold(state, |node, key| {
            if let Some(key) = key.as_str() {
                node.get_mut(key)
            } else {
                node.get_mut(array_index(key)?)
            }
        })
        .ok_or("更新路径不存在")?;

    if let Some(key) = key.as_str() {
        let object = parent.as_object_mut().ok_or("更新目标不是对象")?;
        if kind == Some(3) {
            object.remove(key);
            return Ok(());
        }
        return update_value(
            object.entry(key).or_insert(Value::Null),
            kind,
            value,
            &entry["i"],
        );
    }
    let index = array_index(key).ok_or("无效的数组索引")?;
    let target = parent.get_mut(index).ok_or("数组索引不存在")?;
    if kind == Some(3) {
        *target = Value::Null;
        return Ok(());
    }
    update_value(target, kind, value, &entry["i"])
}

fn array_index(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

fn update_value(
    target: &mut Value,
    kind: Option<u64>,
    value: Value,
    start: &Value,
) -> Result<(), &'static str> {
    match kind {
        Some(1) => *target = value,
        Some(2) => {
            if target.is_null() {
                *target = Value::Array(Vec::new());
            }
            let array = target.as_array_mut().ok_or("更新目标不是数组")?;
            if !start.is_null() {
                let index = array_index(start)
                    .filter(|index| *index <= array.len())
                    .ok_or("数组替换位置超出范围")?;
                array.truncate(index);
            }
            match value {
                Value::Array(values) => array.extend(values),
                Value::Null => (),
                _ => return Err("追加内容不是数组"),
            }
        }
        _ => return Err("未知的会话更新类型"),
    }
    Ok(())
}

pub(crate) fn requests(session: &Value) -> impl Iterator<Item = &Value> {
    let mut seen = HashSet::new();
    session["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |request| {
            if let Some(extension) = extension_id(request) {
                if !extension.eq_ignore_ascii_case("github.copilot-chat") {
                    return false;
                }
            }
            request["requestId"]
                .as_str()
                .is_none_or(|id| seen.insert(id))
        })
}

fn extension_id(request: &Value) -> Option<&str> {
    let extension = &request["agent"]["extensionId"];
    extension.as_str().or_else(|| extension["value"].as_str())
}

pub(crate) fn request_model(request: &Value) -> String {
    request["response"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find_map(|part| part.pointer("/resolved/id").and_then(Value::as_str))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            text_field(request, &["modelId"])
                .trim_start_matches("copilot/")
                .to_owned()
        })
}

pub(crate) fn project(session: &Value, path: &Path) -> Result<String, String> {
    let recorded = text_field(session, &["workingDirectory"]);
    if !recorded.is_empty() {
        return Ok(local_path(&recorded));
    }
    let workspace = path
        .parent()
        .and_then(Path::parent)
        .map(|dir| dir.join("workspace.json"));
    let Some(workspace) = workspace else {
        return Ok(String::new());
    };
    let Some(value) = plain_session::read_sidecar(&workspace)? else {
        return Ok(String::new());
    };
    if !value.is_object() {
        return Err("无效的 VS Code workspace.json".into());
    }
    Ok(local_path(&text_field(&value, &["folder", "workspace"])))
}

fn local_path(uri: &str) -> String {
    url::Url::parse(uri)
        .ok()
        .and_then(|url| url.to_file_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| uri.to_owned())
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    path.parent()
        .and_then(Path::parent)
        .map(|dir| dir.join("workspace.json"))
        .map(|file| plain_session::sidecar_fingerprint(&file))
        .unwrap_or_default()
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let session = read(path)?;
    let project = project(&session, path)?;
    let mut records = Vec::new();
    for request in requests(&session) {
        let mut time = plain_session::timestamp(&request["responseTimestamp"]);
        if time.is_empty() {
            time = plain_session::timestamp(&request["timestamp"]);
        }
        if time.is_empty() {
            time = plain_session::file_modified(path)?;
        }
        let mut add_record = |model, input, cache_read, output| {
            let record = finish(UsageRecord {
                occurred_at: time.clone(),
                source: Source::CopilotChat,
                model,
                provider: "copilot".into(),
                project: project.clone(),
                session_id: text_field(&session, &["sessionId"]),
                source_file: path.to_string_lossy().into_owned(),
                input_tokens: input,
                output_tokens: output,
                cache_read_tokens: cache_read,
                cache_creation_tokens: 0,
                cache_creation_1h_tokens: 0,
                reasoning_tokens: 0,
                total_tokens: 0,
                native_cost: None,
                ttft_ms: None,
                decode_ms: None,
            });
            if has_billable_tokens(&record) {
                records.push(record);
            }
        };
        if let Some(totals) = request["modelTotals"]
            .as_array()
            .filter(|totals| !totals.is_empty())
        {
            for usage in totals {
                let cached = i64_field(usage, &["cachedTokens"]).max(0);
                add_record(
                    text_field(usage, &["model"]),
                    i64_field(usage, &["inputTokens"])
                        .saturating_sub(cached)
                        .max(0),
                    cached,
                    i64_field(usage, &["outputTokens"]).max(0),
                );
            }
        } else {
            // These fields report the latest input and the accumulated output, respectively.
            // Prompt token breakdowns contain category percentages, not cache token counts.
            add_record(
                request_model(request),
                i64_field(request, &["promptTokens"]).max(0),
                0,
                i64_field(request, &["completionTokens"]).max(0),
            );
        }
    }
    Ok(records)
}

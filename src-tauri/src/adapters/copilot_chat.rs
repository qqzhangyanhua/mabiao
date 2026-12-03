//! GitHub Copilot Chat 明文会话。
//!
//! 扫描 VS Code 家族的 `User/globalStorage/emptyWindowChatSessions`，以及已经
//! 存在的 `User/workspaceStorage/*/chatSessions`。`COPILOT_CHAT_DIR` 替换整组目录。
//! JSONL 是补丁日志：只取最后一条 `kind == 0` 全量快照（或没有 kind 的裸会话对象），
//! 同一快照里的 `requestId` 只保留第一条。`prompt_tokens` 含 cache。
//! `result.timings` 不是三个流式锚点，不写耗时。没有明文美元费用时走价格表。

use std::collections::HashSet;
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
        .cloned()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut records = Vec::new();
    for request in &requests {
        let id = text_field(request, &["requestId", "id"]);
        if !id.is_empty() && !seen.insert(id) {
            continue;
        }
        let Some(usage) = request
            .pointer("/result/metadata/usage")
            .or_else(|| request.get("usage"))
        else {
            continue;
        };
        let occurred_at = rfc3339_from_unix(i64_field(request, &["timestamp", "creationDate"]));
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
        if has_billable_tokens(&record) {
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
    if lines.len() > 1 {
        let mut last = None;
        for line in lines {
            if let Some(snapshot) = line_snapshot(line) {
                last = Some(snapshot);
            }
        }
        return last;
    }
    let value: Value = serde_json::from_str(content.trim()).ok()?;
    snapshot_value(value)
}

fn line_snapshot(line: &str) -> Option<Value> {
    snapshot_value(serde_json::from_str(line).ok()?)
}

fn snapshot_value(value: Value) -> Option<Value> {
    let kind = value.get("kind").and_then(json_kind);
    if kind == Some(0) {
        return Some(
            value
                .get("v")
                .cloned()
                .filter(Value::is_object)
                .unwrap_or(value),
        );
    }
    if kind.is_none() && value.get("requests").is_some() {
        return Some(value);
    }
    None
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
    percent_decode(rest)
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(
                std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or(""),
                16,
            ) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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

fn rfc3339_from_unix(raw: i64) -> String {
    if raw <= 0 {
        return String::new();
    }
    let millis = if raw > 1_000_000_000_000 {
        raw
    } else {
        raw.saturating_mul(1000)
    };
    crate::adapters::amp::millis_to_rfc3339(millis)
}

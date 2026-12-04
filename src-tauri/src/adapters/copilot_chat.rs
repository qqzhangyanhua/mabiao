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

mod replay;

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
    replay::snapshot_from_text(content).ok_or_else(|| "缺少 Copilot Chat 会话快照".to_string())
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
        let Some(turn) = turn_usage(request) else {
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
        let record = finish(match turn {
            TurnUsage::Nested(usage) => record_from_usage(
                usage,
                &session_id,
                &project,
                &source_file,
                &model,
                &occurred_at,
            ),
            TurnUsage::OnRequest => record_from_request_fields(
                request,
                &session_id,
                &project,
                &source_file,
                &model,
                &occurred_at,
            ),
        });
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

enum TurnUsage<'a> {
    Nested(&'a Value),
    OnRequest,
}

/// 嵌套 `result.metadata.usage` 优先。没有它时，VS Code 把本轮 token 写在 request 上：
/// `modelTotals` 已是整轮合计（含子代理），不再叠 `promptTokens`；否则用
/// `promptTokens` / `completionTokens`，并把 `latestModelCall` 的推理和 cache write 拆开。
/// `copilotCredits` 与 `result.timings` 不进费用和耗时。
fn turn_usage(request: &Value) -> Option<TurnUsage<'_>> {
    if let Some(usage) = request
        .pointer("/result/metadata/usage")
        .or_else(|| request.get("usage"))
        .filter(|usage| usage.is_object())
    {
        return Some(TurnUsage::Nested(usage));
    }
    let has_totals = request
        .get("modelTotals")
        .and_then(Value::as_array)
        .is_some_and(|rows| !rows.is_empty());
    if has_totals
        || request.get("promptTokens").is_some()
        || request.get("completionTokens").is_some()
    {
        Some(TurnUsage::OnRequest)
    } else {
        None
    }
}

fn record_from_request_fields(
    request: &Value,
    session_id: &str,
    project: &str,
    source_file: &str,
    model: &str,
    occurred_at: &str,
) -> UsageRecord {
    let (input, output, cache_read, cache_write, reasoning) = request_token_parts(request);
    UsageRecord {
        occurred_at: occurred_at.to_string(),
        source: Source::CopilotChat,
        model: model.to_string(),
        provider: String::new(),
        project: project.to_string(),
        session_id: session_id.to_string(),
        source_file: source_file.to_string(),
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_write,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: reasoning,
        total_tokens: 0,
        native_cost: None,
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    }
}

fn request_token_parts(request: &Value) -> (i64, i64, i64, i64, i64) {
    if let Some(rows) = request
        .get("modelTotals")
        .and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
    {
        let mut input = 0i64;
        let mut cached = 0i64;
        let mut output = 0i64;
        for row in rows {
            input += i64_field(row, &["inputTokens"]).max(0);
            cached += i64_field(row, &["cachedTokens"]).max(0);
            output += i64_field(row, &["outputTokens"]).max(0);
        }
        return (input, output, cached, 0, 0);
    }
    let prompt = i64_field(request, &["promptTokens"]).max(0);
    let completion = i64_field(request, &["completionTokens"]).max(0);
    let cache_write = request
        .get("latestModelCall")
        .map(|call| i64_field(call, &["cacheWriteTokens"]).max(0))
        .unwrap_or(0);
    let reasoning = request
        .get("latestModelCall")
        .map(|call| i64_field(call, &["reasoningTokens"]).max(0))
        .unwrap_or(0);
    (
        (prompt - cache_write).max(0),
        (completion - reasoning).max(0),
        0,
        cache_write,
        reasoning,
    )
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
        service_tier: String::new(),
    }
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

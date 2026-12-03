//! VS Code 扩展任务目录（Cline / Roo Code / Kilo Code 共用）。
//!
//! 每个任务一个文件夹，主文件是 `ui_messages.json`。`say == "api_req_started"`
//! 的 `text` 是嵌套 JSON，含 `tokensIn` / `tokensOut` / `cacheReads` /
//! `cacheWrites` / `cost` / `apiProtocol`。
//!
//! Roo Code / Kilo Code 的 `tokensIn` 是含 cache 的 `totalInputTokens`（Roo Code PR #8954、Kilo
//! `src/shared/cost.ts` / `openai-native.ts` / Gemini `uncachedInputTokens =
//! inputTokens - cacheReadTokens`）：入账时拆出 cache，避免和
//! `cacheReads`/`cacheWrites` 重复计数。模型名从同目录
//! `api_conversation_history.json` 的 `<model>` 环境标签按请求顺序配对。
//! Kilo 另有 `usageMissing`：为 true 时该轮没有用量，跳过。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{finish, has_billable_tokens, i64_field, plain_session, text_field};
use crate::domain::{Source, UsageRecord};
use crate::session_files;

pub(crate) const UI_MESSAGES: &str = "ui_messages.json";
pub(crate) const API_HISTORY: &str = "api_conversation_history.json";
pub(crate) const HISTORY_ITEM: &str = "history_item.json";
const CLINE_METADATA: &str = "task_metadata.json";

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    crate::adapters::discover_suffix(roots, UI_MESSAGES)
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    [API_HISTORY, HISTORY_ITEM]
        .into_iter()
        .filter_map(|name| {
            let sidecar = parent.join(name);
            sidecar
                .exists()
                .then(|| session_files::metadata_fingerprint(&sidecar))
        })
        .collect::<Vec<_>>()
        .join("|")
}

pub(crate) fn parse(path: &Path, source: Source) -> Result<Vec<UsageRecord>, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let content = std::str::from_utf8(&bytes)
        .map_err(|error| error.to_string())?
        .trim_start_matches('\u{feff}');
    serde_json::from_str::<serde::de::IgnoredAny>(content).map_err(|error| error.to_string())?;
    Ok(parse_ui_messages(content, path, source))
}

pub(crate) fn parse_cline(path: &Path, _dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let messages: Vec<Value> = serde_json::from_str(content.trim_start_matches('\u{feff}'))
        .map_err(|error| error.to_string())?;
    let history = plain_session::read_sidecar(&path.with_file_name(API_HISTORY))?;
    if history.as_ref().is_some_and(|value| !value.is_array()) {
        return Err("无效的 Cline api_conversation_history.json".into());
    }
    let item = cline_history_item(path)?;
    let models = cline_model_usage(path)?;
    Ok(parse_messages(
        &messages,
        path,
        Source::ClineIde,
        history.as_ref(),
        item.as_ref(),
        &models,
    ))
}

pub(crate) fn cline_sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    [API_HISTORY, HISTORY_ITEM, CLINE_METADATA]
        .iter()
        .map(|name| plain_session::sidecar_fingerprint(&path.with_file_name(name)))
        .collect::<Vec<_>>()
        .join("|")
}

pub(crate) fn parse_ui_messages(content: &str, path: &Path, source: Source) -> Vec<UsageRecord> {
    let value: Value = match serde_json::from_str(content.trim_start_matches('\u{feff}')) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let messages = match value.as_array() {
        Some(messages) => messages,
        None => return Vec::new(),
    };
    let history = read_json(&path.with_file_name(API_HISTORY));
    let history_item = read_json(&path.with_file_name(HISTORY_ITEM));
    parse_messages(
        messages,
        path,
        source,
        history.as_ref(),
        history_item.as_ref(),
        &[],
    )
}

fn parse_messages(
    messages: &[Value],
    path: &Path,
    source: Source,
    history: Option<&Value>,
    history_item: Option<&Value>,
    cline_models: &[Value],
) -> Vec<UsageRecord> {
    let parent = path.parent();
    let models = history.map(models_from_history).unwrap_or_default();
    let cline = source == Source::ClineIde;
    let project = project_from_sidecars(history_item, history);
    let session_id = parent
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let source_file = path.to_string_lossy().into_owned();

    let mut model_index = 0usize;
    let mut last_model = String::new();
    let mut records = Vec::new();
    for message in messages {
        let Some(info) = api_req_info(message) else {
            continue;
        };
        if info.get("usageMissing").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let cache_read = i64_field(&info, &["cacheReads", "cache_reads"]).max(0);
        let cache_write = i64_field(&info, &["cacheWrites", "cache_writes"]).max(0);
        let raw_input = i64_field(&info, &["tokensIn", "tokens_in"]).max(0);
        let output = i64_field(&info, &["tokensOut", "tokens_out"]).max(0);
        let occurred_at = occurred_at_from_message(message);
        if occurred_at.is_empty() {
            continue;
        }
        let tagged_model = next_model(&models, &mut model_index, &mut last_model);
        let (model, provider, input) = if cline {
            let ts = i64_field(message, &["ts"]);
            let active = cline_models
                .iter()
                .rev()
                .find(|entry| i64_field(entry, &["ts"]) <= ts)
                .unwrap_or(&Value::Null);
            let mut model = text_field(&message["modelInfo"], &["modelId"]);
            if model.is_empty() {
                model = text_field(active, &["model_id"]);
            }
            let mut provider = text_field(&message["modelInfo"], &["providerId"]);
            if provider.is_empty() {
                provider = text_field(active, &["model_provider_id"]);
            }
            let protocol = provider_from_info(&info);
            let interface = if protocol.is_empty() {
                provider.as_str()
            } else {
                protocol.as_str()
            };
            // Native Anthropic reports uncached input. These routes emit OpenAI-style inclusive prompt counts.
            let has_inclusive_cache_reads = matches!(
                interface,
                "openai" | "openai-native" | "openrouter" | "azure" | "litellm" | "gemini"
            );
            let input = raw_input
                .saturating_sub(if has_inclusive_cache_reads {
                    cache_read
                } else {
                    0
                })
                .max(0);
            let model = if model.is_empty() {
                tagged_model
            } else {
                model
            };
            let provider = if provider.is_empty() {
                protocol
            } else {
                provider
            };
            (model, provider, input)
        } else {
            (
                tagged_model,
                provider_from_info(&info),
                (raw_input - cache_read - cache_write).max(0),
            )
        };
        if model.is_empty() && !cline {
            continue;
        }
        let record = finish(UsageRecord {
            occurred_at,
            source,
            model,
            provider,
            project: project.clone(),
            session_id: session_id.clone(),
            source_file: source_file.clone(),
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_creation_tokens: cache_write,
            cache_creation_1h_tokens: 0,
            reasoning_tokens: 0,
            total_tokens: 0,
            native_cost: native_cost_from_info(&info),
            ttft_ms: None,
            decode_ms: None,
        });
        if has_billable_tokens(&record) {
            records.push(record);
        }
    }
    records
}

pub(crate) fn cline_history_item(path: &Path) -> Result<Option<Value>, String> {
    let item = plain_session::read_sidecar(&path.with_file_name(HISTORY_ITEM))?;
    if item.as_ref().is_some_and(|value| !value.is_object()) {
        return Err("无效的 Cline history_item.json".into());
    }
    Ok(item)
}

pub(crate) fn cline_model_usage(path: &Path) -> Result<Vec<Value>, String> {
    let Some(mut metadata) = plain_session::read_sidecar(&path.with_file_name(CLINE_METADATA))?
    else {
        return Ok(Vec::new());
    };
    if !metadata.is_object() {
        return Err("无效的 Cline task_metadata.json".into());
    }
    let mut usage = match metadata["model_usage"].take() {
        Value::Array(entries) => entries,
        Value::Null => Vec::new(),
        _ => return Err("无效的 Cline model_usage 数组".into()),
    };
    usage.sort_by_key(|entry| i64_field(entry, &["ts"]));
    Ok(usage)
}

fn api_req_info(message: &Value) -> Option<Value> {
    let say = text_field(message, &["say"]);
    let kind = text_field(message, &["type", "entry_type"]);
    if say != "api_req_started" && kind != "api_req_started" {
        return None;
    }
    let text = match message.get("text") {
        Some(Value::String(text)) => text.as_str(),
        _ => return None,
    };
    serde_json::from_str(text).ok()
}

fn next_model(models: &[String], index: &mut usize, last: &mut String) -> String {
    if *index < models.len() {
        last.clone_from(&models[*index]);
        *index += 1;
    }
    last.clone()
}

pub(crate) fn models_from_history(history: &Value) -> Vec<String> {
    let mut models = Vec::new();
    let Some(messages) = history.as_array() else {
        return models;
    };
    for message in messages {
        if text_field(message, &["role"]) != "user" {
            continue;
        }
        let blob = content_blob(message.get("content").unwrap_or(&Value::Null));
        for model in extract_tags(&blob, "model") {
            if !model.is_empty() {
                models.push(model);
            }
        }
    }
    models
}

pub(crate) fn project_from_sidecars(
    history_item: Option<&Value>,
    history: Option<&Value>,
) -> String {
    if let Some(item) = history_item {
        let workspace = text_field(item, &["workspace", "cwd"]);
        if !workspace.is_empty() {
            return workspace;
        }
    }
    let Some(history) = history else {
        return String::new();
    };
    let Some(messages) = history.as_array() else {
        return String::new();
    };
    for message in messages {
        let blob = content_blob(message.get("content").unwrap_or(&Value::Null));
        if let Some(project) = workspace_from_environment(&blob) {
            return project;
        }
    }
    String::new()
}

pub(crate) fn workspace_from_environment(blob: &str) -> Option<String> {
    let marker = "# Current Workspace Directory (";
    let start = blob.find(marker)? + marker.len();
    let end = blob[start..].find(')')?;
    let path = blob[start..start + end].trim();
    (!path.is_empty()).then(|| path.to_string())
}

pub(crate) fn extract_tags(blob: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut values = Vec::new();
    let mut rest = blob;
    while let Some(start) = rest.find(&open) {
        rest = &rest[start + open.len()..];
        let Some(end) = rest.find(&close) else {
            break;
        };
        let value = rest[..end].trim();
        if !value.is_empty() {
            values.push(value.to_string());
        }
        rest = &rest[end + close.len()..];
    }
    values
}

pub(crate) fn content_blob(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text.clone()),
                Value::Object(_) => item.get("text").and_then(Value::as_str).map(str::to_string),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(_) => content
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn provider_from_info(info: &Value) -> String {
    let protocol = text_field(info, &["apiProtocol", "api_protocol"]);
    let raw = if protocol.is_empty() {
        text_field(info, &["inferenceProvider", "inference_provider"])
    } else {
        protocol
    };
    if raw.is_empty() {
        return String::new();
    }
    raw.split(['/', ':']).next().unwrap_or(&raw).to_string()
}

/// Roo / Kilo 的 `cost` 按上游约定是美元；正数才入账。
/// 嵌套 JSON 没有币种字段，不能像 Cherry 那样按 currency 门控。
fn native_cost_from_info(info: &Value) -> Option<f64> {
    let amount = info.get("cost").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_i64().map(|n| n as f64))
            .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
    })?;
    (amount > 0.0).then_some(amount)
}

fn occurred_at_from_message(message: &Value) -> String {
    let ts = i64_field(message, &["ts"]);
    if ts <= 0 {
        return String::new();
    }
    let millis = if ts > 1_000_000_000_000 {
        ts
    } else {
        ts * 1000
    };
    chrono::DateTime::from_timestamp_millis(millis)
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

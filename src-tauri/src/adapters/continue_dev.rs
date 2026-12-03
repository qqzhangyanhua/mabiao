//! Continue 明文会话：`$CONTINUE_GLOBAL_DIR/sessions/<id>.json`（默认 `~/.continue/sessions`）。
//!
//! `sessions/sessions.json` 只是索引，不解析成会话。助手轮次上的 `usage` 入账；
//! 文件级累计 `usage` 只在没有任何轮次用量时使用，避免和轮次重复计数。
//! OpenAI 形态的 `promptTokens` 含 cache，入账前拆出。没有明文美元费用时
//! `native_cost` 留空，查询阶段走价格表。没有三个流式锚点时不写耗时。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{finish, has_billable_tokens, i64_field, text_field};
use crate::domain::{Source, UsageRecord};
use crate::session_files;

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        for path in session_files::walk_files(root, "json")? {
            if path.file_name().and_then(|name| name.to_str()) == Some("sessions.json") {
                continue;
            }
            paths.push(path);
        }
    }
    Ok(paths)
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let content = std::str::from_utf8(&bytes)
        .map_err(|error| error.to_string())?
        .trim_start_matches('\u{feff}');
    serde_json::from_str::<serde::de::IgnoredAny>(content).map_err(|error| error.to_string())?;
    let value: Value = serde_json::from_str(content).map_err(|error| error.to_string())?;
    Ok(records_from_session(&value, path))
}

fn records_from_session(session: &Value, path: &Path) -> Vec<UsageRecord> {
    let source_file = path.to_string_lossy().into_owned();
    let session_id = session_id(session, path);
    let project = text_field(session, &["workspaceDirectory", "workspace"]);
    let history = session
        .get("history")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut records = Vec::new();
    for item in &history {
        let Some(record) = turn_record(
            session,
            item,
            &session_id,
            &project,
            &source_file,
            &mut seen,
        ) else {
            continue;
        };
        records.push(record);
    }
    if records.is_empty() {
        if let Some(record) = session_record(session, &session_id, &project, &source_file) {
            records.push(record);
        }
    }
    records
}

fn turn_record(
    session: &Value,
    item: &Value,
    session_id: &str,
    project: &str,
    source_file: &str,
    seen: &mut HashSet<String>,
) -> Option<UsageRecord> {
    let message = item.get("message").unwrap_or(item);
    if text_field(message, &["role"]) != "assistant" {
        return None;
    }
    let id = text_field(message, &["id"]);
    if !id.is_empty() && !seen.insert(id) {
        return None;
    }
    let usage = item.get("usage").or_else(|| message.get("usage"))?;
    let occurred_at = item_timestamp(item).or_else(|| item_timestamp(message))?;
    let model = model_of(session, item, message);
    if model.is_empty() {
        return None;
    }
    let record = finish(record_from_usage(
        usage,
        TurnMeta {
            session_id,
            project,
            source_file,
            model: &model,
            occurred_at: &occurred_at,
        },
        provider_of(item),
        usd_cost(usage),
    ));
    has_billable_tokens(&record).then_some(record)
}

fn session_record(
    session: &Value,
    session_id: &str,
    project: &str,
    source_file: &str,
) -> Option<UsageRecord> {
    let usage = session.get("usage")?;
    let occurred_at = item_timestamp(session)?;
    let model = text_field(session, &["chatModelTitle"]);
    if model.is_empty() {
        return None;
    }
    let record = finish(record_from_usage(
        usage,
        TurnMeta {
            session_id,
            project,
            source_file,
            model: &model,
            occurred_at: &occurred_at,
        },
        String::new(),
        None,
    ));
    has_billable_tokens(&record).then_some(record)
}

struct TurnMeta<'a> {
    session_id: &'a str,
    project: &'a str,
    source_file: &'a str,
    model: &'a str,
    occurred_at: &'a str,
}

fn record_from_usage(
    usage: &Value,
    meta: TurnMeta<'_>,
    provider: String,
    native_cost: Option<f64>,
) -> UsageRecord {
    let prompt = i64_field(usage, &["promptTokens", "prompt_tokens"]).max(0);
    let completion = i64_field(usage, &["completionTokens", "completion_tokens"]).max(0);
    let details = nested(usage, &["promptTokensDetails", "prompt_tokens_details"]);
    let completion_details = nested(
        usage,
        &["completionTokensDetails", "completion_tokens_details"],
    );
    let cache_read = i64_field(&details, &["cachedTokens", "cached_tokens"]).max(0);
    let cache_write = i64_field(&details, &["cacheWriteTokens", "cache_write_tokens"]).max(0);
    let reasoning = i64_field(
        &completion_details,
        &["reasoningTokens", "reasoning_tokens"],
    )
    .max(0);
    let input = (prompt - cache_read - cache_write).max(0);
    let output = (completion - reasoning).max(0);
    UsageRecord {
        occurred_at: meta.occurred_at.to_string(),
        source: Source::ContinueDev,
        model: meta.model.to_string(),
        provider,
        project: meta.project.to_string(),
        session_id: meta.session_id.to_string(),
        source_file: meta.source_file.to_string(),
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_write,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: reasoning,
        total_tokens: 0,
        native_cost,
        ttft_ms: None,
        decode_ms: None,
    }
}

fn model_of(session: &Value, item: &Value, message: &Value) -> String {
    if let Some(title) = item
        .get("promptLogs")
        .and_then(Value::as_array)
        .and_then(|logs| logs.first())
        .map(|log| text_field(log, &["modelTitle", "model"]))
        .filter(|title| !title.is_empty())
    {
        return title;
    }
    let from_message = text_field(message, &["model"]);
    if !from_message.is_empty() {
        return from_message;
    }
    text_field(session, &["chatModelTitle"])
}

fn provider_of(item: &Value) -> String {
    item.get("promptLogs")
        .and_then(Value::as_array)
        .and_then(|logs| logs.first())
        .map(|log| text_field(log, &["modelProvider", "provider"]))
        .unwrap_or_default()
}

fn usd_cost(usage: &Value) -> Option<f64> {
    for key in ["cost", "totalCost", "costUsd"] {
        if let Some(cost) = usage.get(key).and_then(Value::as_f64) {
            if cost > 0.0 {
                return Some(cost);
            }
        }
    }
    None
}

fn item_timestamp(value: &Value) -> Option<String> {
    if let Some(text) = value.get("timestamp").and_then(Value::as_str) {
        let parsed = crate::adapters::amp::parse_occurred_at(text);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    for key in ["timestamp", "createdAt"] {
        let raw = i64_field(value, &[key]);
        if raw > 0 {
            let parsed = rfc3339_from_unix(raw);
            if !parsed.is_empty() {
                return Some(parsed);
            }
        }
    }
    None
}

fn session_id(session: &Value, path: &Path) -> String {
    let id = text_field(session, &["sessionId", "session_id"]);
    if !id.is_empty() {
        return id;
    }
    path.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string()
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

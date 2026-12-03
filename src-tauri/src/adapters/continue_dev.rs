use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{finish, has_billable_tokens, i64_field, plain_session, text_field};
use crate::domain::{Source, UsageRecord};

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut sessions = super::discover_suffix(roots, ".json")?;
    sessions.retain(|path| {
        path.file_name().is_some_and(|name| name != "sessions.json")
            && path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "sessions")
    });
    Ok(sessions)
}

pub(crate) fn discover_usage(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = discover(roots)?;
    for file in super::discover_suffix(roots, "tokensGenerated.jsonl")? {
        if file
            .file_name()
            .is_some_and(|name| name == "tokensGenerated.jsonl")
        {
            paths.push(file);
        }
    }
    Ok(paths)
}

pub(crate) struct Session {
    pub id: String,
    pub title: String,
    pub project: String,
    pub model: String,
    pub provider: String,
    pub history: Vec<Value>,
    pub usage: Value,
}

pub(crate) fn read(path: &Path) -> Result<Session, String> {
    let mut root = plain_session::read_json(path)?;
    let id = text_field(&root, &["sessionId"]);
    if id.is_empty() {
        return Err("缺少会话 ID".into());
    }
    let Value::Array(history) = root["history"].take() else {
        return Err("缺少会话 history 数组".into());
    };
    // Prompt logs identify the model that actually ran. Labels alone can be user-defined.
    let prompt_log = history
        .iter()
        .rev()
        .find_map(|item| item["promptLogs"].as_array()?.last());
    let mut model = prompt_log
        .map(|log| text_field(log, &["modelTitle"]))
        .unwrap_or_default();
    if model.is_empty() {
        model = text_field(&root, &["chatModelTitle", "selectedModel"]);
    }
    Ok(Session {
        id,
        title: text_field(&root, &["title"]),
        project: text_field(&root, &["workspaceDirectory"]),
        model,
        provider: prompt_log
            .map(|log| text_field(log, &["modelProvider"]))
            .unwrap_or_default(),
        history,
        usage: root["usage"].take(),
    })
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    if path
        .extension()
        .is_some_and(|extension| extension == "jsonl")
    {
        return parse_token_log(path);
    }
    let session = read(path)?;
    let usage = &session.usage;
    if usage.is_null() {
        return Ok(Vec::new());
    }
    if !usage.is_object() {
        return Err("无效的 Continue 用量对象".into());
    }
    let details = &usage["promptTokensDetails"];
    let cache_read = i64_field(details, &["cachedTokens"]).max(0);
    let cache_write = i64_field(details, &["cacheWriteTokens"]).max(0);
    let reasoning = i64_field(&usage["completionTokensDetails"], &["reasoningTokens"]).max(0);
    let mut input = i64_field(usage, &["promptTokens"]).max(0);
    // Continue persists the adapter's counts: Anthropic input excludes cache.
    // In older sessions without provider identity, cache writes identify that native shape.
    if session.provider != "anthropic" && !(session.provider.is_empty() && cache_write > 0) {
        input = input
            .saturating_sub(cache_read)
            .saturating_sub(cache_write)
            .max(0);
    }
    let record = finish(UsageRecord {
        occurred_at: plain_session::file_modified(path)?,
        source: Source::ContinueDev,
        model: session.model,
        provider: session.provider,
        project: session.project,
        session_id: session.id,
        source_file: path.to_string_lossy().into_owned(),
        input_tokens: input,
        output_tokens: i64_field(usage, &["completionTokens"])
            .saturating_sub(reasoning)
            .max(0),
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_write,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: reasoning,
        total_tokens: 0,
        // Continue calculates totalCost locally, including a fallback tariff.
        native_cost: None,
        ttft_ms: None,
        decode_ms: None,
    });
    Ok(has_billable_tokens(&record)
        .then_some(record)
        .into_iter()
        .collect())
}

fn parse_token_log(path: &Path) -> Result<Vec<UsageRecord>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut records = Vec::new();
    for (sequence, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let data: Value = serde_json::from_str(&line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", sequence + 1))?;
        let occurred_at = plain_session::timestamp(&data["timestamp"]);
        let model = text_field(&data, &["model"]);
        if occurred_at.is_empty() || model.is_empty() {
            return Err(format!(
                "第 {} 行缺少 Continue 用量时间或模型",
                sequence + 1
            ));
        }
        // The IDE's local tokenizer measures whole prompts. This log has no cache or session identifiers.
        let record = finish(UsageRecord {
            occurred_at,
            source: Source::ContinueDev,
            model,
            provider: text_field(&data, &["provider"]),
            project: String::new(),
            session_id: String::new(),
            source_file: path.to_string_lossy().into_owned(),
            input_tokens: i64_field(&data, &["promptTokens"]).max(0),
            output_tokens: i64_field(&data, &["generatedTokens"]).max(0),
            cache_read_tokens: 0,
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
    }
    Ok(records)
}

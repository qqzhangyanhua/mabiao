use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::project::decode_url_dir;
use crate::adapters::{finish, has_billable_tokens, i64_field, parse_jsonl_values, text_field};
use crate::domain::{Source, UsageRecord};
use crate::ingest;
use crate::session_files;

mod timing;

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        for path in session_files::walk_files(root, "jsonl")? {
            if path.file_name().and_then(|name| name.to_str()) == Some("updates.jsonl") {
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

pub(crate) fn sidecar_fingerprint(path: &Path, _dirs: &[PathBuf]) -> String {
    format!(
        "{}:{}",
        ingest::content_fingerprint(&summary_path(path)),
        session_files::metadata_fingerprint(&path.with_file_name("events.jsonl"))
    )
}

pub(crate) fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let model = current_model(path)?;
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let content = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
    session_files::validate_jsonl(content)?;
    let events_path = path.with_file_name("events.jsonl");
    let events = match fs::read_to_string(&events_path) {
        Ok(events) => events,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}：{error}", events_path.display())),
    };
    session_files::validate_jsonl(&events)
        .map_err(|error| format!("{}：{error}", events_path.display()))?;
    Ok(parse_grok_updates(
        content,
        &path.to_string_lossy(),
        &model,
        &events,
    ))
}

fn summary_path(path: &Path) -> PathBuf {
    path.parent()
        .map(|parent| parent.join("summary.json"))
        .unwrap_or_default()
}

/// 摘要损坏时跳过当前会话文件，诊断路径指向 `summary.json`，不进入缓存命中/解析。
pub(crate) fn prepare_file(path: &Path) -> Result<(), (PathBuf, String)> {
    current_model(path)
        .map(|_| ())
        .map_err(|error| (summary_path(path), format!("Grok 模型摘要无效：{error}")))
}

/// 摘要缺失时回退空模型名；解析失败必须返回 Err，由 `prepare_file` 记来源级失败并跳过当前文件。
fn current_model(path: &Path) -> Result<String, String> {
    let summary_path = summary_path(path);
    if !summary_path.exists() {
        return Ok(String::new());
    }
    let text = fs::read_to_string(&summary_path).map_err(|error| error.to_string())?;
    let summary = serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())?;
    Ok(summary
        .get("current_model_id")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string())
}

/// `costUsdTicks`：1 tick = 1e-10 USD（与 Grok CLI / cc-switch 一致）。
const USD_TICKS_PER_DOLLAR: f64 = 10_000_000_000.0;

pub fn parse_grok_updates(
    content: &str,
    source_file: &str,
    fallback_model: &str,
    events: &str,
) -> Vec<UsageRecord> {
    let session_id = path_session_id(source_file);
    let project = path_project(source_file);
    let (turns, saw_turn_usage) = parse_turn_completed(
        content,
        source_file,
        &session_id,
        &project,
        fallback_model,
        events,
    );
    // 见过轮次用量就不再回退上下文占用，避免全零轮次再记成 `_meta.totalTokens`。
    if saw_turn_usage {
        return turns;
    }
    parse_context_totals(content, source_file, &session_id, &project, fallback_model)
}

/// 优先口径：`turn_completed` 的 `usage`（与 cc-switch 相同）。
/// 这是该 user prompt 一轮的独立用量，不是上下文占用，也不按相邻事件差分。
fn parse_turn_completed(
    content: &str,
    source_file: &str,
    session_id: &str,
    project: &str,
    fallback_model: &str,
    events: &str,
) -> (Vec<UsageRecord>, bool) {
    let mut last_by_key: HashMap<(String, String), UsageRecord> = HashMap::new();
    let mut order: Vec<(String, String)> = Vec::new();
    let timings = timing::turn_timings(events);
    let mut streams = HashMap::new();
    let mut saw_turn_usage = false;

    for value in parse_jsonl_values(content) {
        let params = &value["params"];
        let update = &params["update"];
        let meta = &params["_meta"];
        if !is_turn_completed(&value, update) {
            if !timings.is_empty() {
                if let Some((prompt_id, stream)) = timing::model_stream(update, meta) {
                    streams.entry(prompt_id.to_string()).or_insert(stream);
                }
            }
            continue;
        }
        let usage = match update.get("usage") {
            Some(usage) if usage.is_object() => usage,
            _ => continue,
        };
        saw_turn_usage = true;

        let prompt_id = text_field(update, &["prompt_id"]);
        let occurred = event_occurred_at(&value, params);
        let mut per_model = model_usages(usage);
        if per_model.is_empty() {
            per_model.push((fallback_model.to_string(), usage.clone()));
        }
        let (ttft_ms, decode_ms) = match (per_model.len(), streams.get(&prompt_id)) {
            (1, Some(stream)) => stream.response_timing(&timings, meta, usage),
            _ => (None, None),
        };
        per_model.sort_by(|a, b| a.0.cmp(&b.0));

        for (mut model, counters) in per_model {
            if model.is_empty() || model == "unknown" {
                model = fallback_model.to_string();
            }
            let input = i64_field(&counters, &["inputTokens"]);
            let output = i64_field(&counters, &["outputTokens"]);
            let cache_read = i64_field(&counters, &["cachedReadTokens"]);
            let cache_creation = i64_field(&counters, &["cacheCreationTokens"]);
            let reasoning = i64_field(&counters, &["reasoningTokens"]);
            let reported_total = i64_field(&counters, &["totalTokens"]);
            let spent = grok_spent(input, output, cache_read, cache_creation, reasoning);
            let record = finish(UsageRecord {
                occurred_at: occurred.clone(),
                source: Source::Grok,
                model,
                provider: String::new(),
                project: project.to_string(),
                session_id: session_id.to_string(),
                source_file: source_file.to_string(),
                input_tokens: spent.input,
                output_tokens: spent.output,
                cache_read_tokens: spent.cache_read,
                cache_creation_tokens: spent.cache_creation,
                cache_creation_1h_tokens: 0,
                reasoning_tokens: spent.reasoning,
                total_tokens: if reported_total > 0 {
                    reported_total
                } else {
                    input + output
                },
                native_cost: ticks_to_usd(&counters),
                ttft_ms,
                decode_ms,
                service_tier: String::new(),
            });
            // 拆分后没有可计费 token 的不入账，也不覆盖同一 prompt 上一条有效记录。
            if !has_billable_tokens(&record) {
                continue;
            }
            let key = (prompt_id.clone(), record.model.clone());
            if !last_by_key.contains_key(&key) {
                order.push(key.clone());
            }
            last_by_key.insert(key, record);
        }
    }

    (
        order
            .into_iter()
            .filter_map(|key| last_by_key.remove(&key))
            .collect(),
        saw_turn_usage,
    )
}

/// 旧日志兜底：只有 `_meta.totalTokens`（上下文占用），无分项。
fn parse_context_totals(
    content: &str,
    source_file: &str,
    session_id: &str,
    project: &str,
    fallback_model: &str,
) -> Vec<UsageRecord> {
    let mut last_by_prompt: HashMap<String, UsageRecord> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut model = fallback_model.to_string();

    for value in parse_jsonl_values(content) {
        let params = value.get("params").cloned().unwrap_or_default();
        let update = params.get("update").cloned().unwrap_or_default();
        let update_meta = update.get("_meta").cloned().unwrap_or_default();
        let next_model = text_field(&update_meta, &["modelId"]);
        if !next_model.is_empty() {
            model = next_model;
        }
        let meta = params.get("_meta").cloned().unwrap_or_default();
        let prompt_id = text_field(&meta, &["promptId"]);
        let Some(total) = meta
            .get("totalTokens")
            .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|n| n as i64)))
            .filter(|total| *total > 0)
        else {
            // 后来的 0 不能擦掉同一 prompt 上一条正的上下文占用。
            continue;
        };
        if prompt_id.is_empty() {
            continue;
        }
        let occurred = meta
            .get("agentTimestampMs")
            .and_then(|v| v.as_i64())
            .map(millis_to_rfc3339)
            .unwrap_or_default();
        if !last_by_prompt.contains_key(&prompt_id) {
            order.push(prompt_id.clone());
        }
        last_by_prompt.insert(
            prompt_id,
            finish(UsageRecord {
                occurred_at: occurred,
                source: Source::Grok,
                model: model.clone(),
                provider: String::new(),
                project: project.to_string(),
                session_id: session_id.to_string(),
                source_file: source_file.to_string(),
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                cache_creation_1h_tokens: 0,
                reasoning_tokens: 0,
                total_tokens: total,
                native_cost: None,
                ttft_ms: None,
                decode_ms: None,
                service_tier: String::new(),
            }),
        );
    }

    order
        .into_iter()
        .filter_map(|id| last_by_prompt.remove(&id))
        .collect()
}

fn is_turn_completed(record: &Value, update: &Value) -> bool {
    let kind = update.get("sessionUpdate").and_then(|v| v.as_str());
    if kind == Some("turn_completed") {
        return true;
    }
    // 与 cc-switch 一致：缺 sessionUpdate 时，只收官方 `_x.ai/session/update` 上的 usage。
    kind.is_none() && record.get("method").and_then(|v| v.as_str()) == Some("_x.ai/session/update")
}

fn model_usages(usage: &Value) -> Vec<(String, Value)> {
    usage
        .get("modelUsage")
        .and_then(|v| v.as_object())
        .map(|map| {
            map.iter()
                .filter(|(_, counters)| counters.is_object())
                .map(|(model, counters)| (model.clone(), counters.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// `inputTokens` 含 cache read/write；`reasoningTokens` ⊆ `outputTokens`。
/// 拆成互斥档后再入账；`costUsdTicks` 仍走 native_cost，不按拆后分项重算。
fn grok_spent(
    input: i64,
    output: i64,
    cache_read: i64,
    cache_creation: i64,
    reasoning: i64,
) -> GrokSpent {
    let input = input.max(0);
    let cache_read = cache_read.max(0).min(input);
    let cache_creation = cache_creation.max(0).min(input - cache_read);
    let output = output.max(0);
    let reasoning = reasoning.max(0).min(output);
    GrokSpent {
        input: input - cache_read - cache_creation,
        output: output - reasoning,
        cache_read,
        cache_creation,
        reasoning,
    }
}

struct GrokSpent {
    input: i64,
    output: i64,
    cache_read: i64,
    cache_creation: i64,
    reasoning: i64,
}

fn ticks_to_usd(usage: &Value) -> Option<f64> {
    let ticks = i64_field(usage, &["costUsdTicks"]);
    (ticks > 0).then_some(ticks as f64 / USD_TICKS_PER_DOLLAR)
}

fn event_occurred_at(record: &Value, params: &Value) -> String {
    if let Some(ts) = record.get("timestamp") {
        if let Some(n) = ts.as_i64().or_else(|| ts.as_u64().map(|n| n as i64)) {
            let ms = if n > 100_000_000_000 {
                n
            } else {
                n.saturating_mul(1000)
            };
            return millis_to_rfc3339(ms);
        }
        if let Some(text) = ts.as_str() {
            if !text.is_empty() {
                return text.to_string();
            }
        }
    }
    params
        .get("_meta")
        .and_then(|meta| meta.get("agentTimestampMs"))
        .and_then(|v| v.as_i64())
        .map(millis_to_rfc3339)
        .unwrap_or_default()
}

fn path_session_id(source_file: &str) -> String {
    std::path::Path::new(source_file)
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}

fn path_project(source_file: &str) -> String {
    std::path::Path::new(source_file)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(decode_url_dir)
        .unwrap_or_default()
}

fn millis_to_rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

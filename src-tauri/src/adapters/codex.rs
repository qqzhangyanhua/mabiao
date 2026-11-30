use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters::{
    finish, has_billable_tokens, i64_field, parse_jsonl_value_lines, parse_streaming_jsonl,
    text_field, LineFactory,
};
use crate::domain::{Source, UsageRecord};
use crate::session_files;

/// 同目录明文 `.jsonl` 已在 `present` 中时，这个路径是被跳过的 `.jsonl.zst`。
pub(crate) fn skipped_compressed_twin(path: &Path, present: &BTreeSet<PathBuf>) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(plain_name) = name.strip_suffix(".zst") else {
        return false;
    };
    plain_name.ends_with(".jsonl") && present.contains(&path.with_file_name(plain_name))
}

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        let mut plain = BTreeSet::new();
        for path in session_files::walk_files(root, "jsonl")? {
            plain.insert(path.clone());
            paths.push(path);
        }
        for path in session_files::walk_suffix(root, ".jsonl.zst")? {
            if skipped_compressed_twin(&path, &plain) {
                continue;
            }
            paths.push(path);
        }
    }
    Ok(paths)
}

pub fn parse(path: &Path, _scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let is_zst = path.extension().and_then(|ext| ext.to_str()) == Some("zst");
    if !is_zst {
        return parse_streaming_jsonl(path, parse_codex_jsonl);
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let decoded = zstd::decode_all(bytes.as_slice()).map_err(|error| error.to_string())?;
    let text = String::from_utf8(decoded).map_err(|error| error.to_string())?;
    let loc = path.to_string_lossy();
    let factory: &LineFactory<'_> = &|| Box::new(text.lines().map(str::to_string));
    Ok(parse_codex_jsonl(factory, loc.as_ref()))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct CodexUsage {
    input: i64,
    cached: i64,
    cache_write: i64,
    output: i64,
    reasoning: i64,
    total: i64,
}

impl CodexUsage {
    fn fingerprint(self) -> (i64, i64, i64, i64, i64, i64) {
        (
            self.input,
            self.cached,
            self.cache_write,
            self.output,
            self.reasoning,
            self.total,
        )
    }

    fn is_zero(self) -> bool {
        self.input == 0
            && self.cached == 0
            && self.cache_write == 0
            && self.output == 0
            && self.reasoning == 0
    }

    /// `input_tokens` 是整段 prompt，缓存读和 cache write 都算在里面。
    /// `reasoning_output_tokens` ⊆ `output_tokens`（tokscale / Codex 快照：
    /// `total == input + output`，推理不另加）。先做高水位差分，再拆成互斥档，
    /// 避免输入和缓存、输出和推理各计一次。
    fn spent(self) -> Self {
        let input = self.input.max(0);
        let cached = self.cached.max(0).min(input);
        let cache_write = self.cache_write.max(0).min(input - cached);
        let output = self.output.max(0);
        let reasoning = self.reasoning.max(0).min(output);
        Self {
            input: input - cached - cache_write,
            cached,
            cache_write,
            output: output - reasoning,
            reasoning,
            total: self.total,
        }
    }

    fn saturating_sub(self, prev: Self) -> Self {
        Self {
            input: self.input.saturating_sub(prev.input),
            cached: self.cached.saturating_sub(prev.cached),
            cache_write: self.cache_write.saturating_sub(prev.cache_write),
            output: self.output.saturating_sub(prev.output),
            reasoning: self.reasoning.saturating_sub(prev.reasoning),
            total: self.total.saturating_sub(prev.total),
        }
    }

    fn high_water(self, other: Self) -> Self {
        Self {
            input: self.input.max(other.input),
            cached: self.cached.max(other.cached),
            cache_write: self.cache_write.max(other.cache_write),
            output: self.output.max(other.output),
            reasoning: self.reasoning.max(other.reasoning),
            total: self.total.max(other.total),
        }
    }
}

pub fn parse_codex_jsonl(lines: &LineFactory<'_>, source_file: &str) -> Vec<UsageRecord> {
    let mut session_id = String::new();
    let mut project = String::new();
    let mut provider = String::new();
    let mut model = String::new();
    let mut last_usage: Option<(i64, i64, i64, i64, i64, i64)> = None;
    let mut total_high_water: Option<CodexUsage> = None;
    let mut trigger_ms: Option<i64> = None;
    let mut first_delta_ms: Option<i64> = None;
    let mut records = Vec::new();

    for value in parse_jsonl_value_lines(lines()) {
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let payload = value.get("payload").cloned().unwrap_or(Value::Null);
        let timestamp = text_field(&value, &["timestamp"]);

        match kind {
            "session_meta" => {
                session_id = text_field(&payload, &["id", "session_id"]);
                project = text_field(&payload, &["cwd"]);
                provider = text_field(&payload, &["model_provider"]);
            }
            "turn_context" => {
                let next_model = text_field(&payload, &["model"]);
                if !next_model.is_empty() {
                    model = next_model;
                }
                let cwd = text_field(&payload, &["cwd"]);
                if project.is_empty() && !cwd.is_empty() {
                    project = cwd;
                }
            }
            "response_item" => {
                if is_trigger_response_item(&payload) {
                    trigger_ms = parse_rfc3339_ms(&timestamp);
                    first_delta_ms = None;
                }
            }
            "message"
            | "function_call_output"
            | "custom_tool_call_output"
            | "tool_search_output" => {
                if is_trigger_response_item(&value) {
                    trigger_ms = parse_rfc3339_ms(&timestamp);
                    first_delta_ms = None;
                }
            }
            "event_msg" => {
                let event_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match event_type {
                    "user_message" | "task_started" => {
                        trigger_ms = parse_rfc3339_ms(&timestamp);
                        first_delta_ms = None;
                        continue;
                    }
                    kind if is_streaming_delta_event(kind) => {
                        if first_delta_ms.is_none() {
                            first_delta_ms = parse_rfc3339_ms(&timestamp);
                        }
                        continue;
                    }
                    "token_count" => {}
                    _ => continue,
                }
                let info = payload.get("info").cloned().unwrap_or(Value::Null);
                if info.is_null() {
                    continue;
                }
                let info_model = text_field(&info, &["model", "model_name"]);
                if !info_model.is_empty() {
                    model = info_model;
                }
                let last = parse_codex_usage(info.get("last_token_usage"));
                let total = parse_codex_usage(info.get("total_token_usage"));
                if last.is_none() && total.is_none() {
                    continue;
                }
                let usage = if let Some(last) = last {
                    last
                } else if let Some(total) = total {
                    match total_high_water {
                        Some(prev) => total.saturating_sub(prev),
                        None => total,
                    }
                } else {
                    continue;
                };
                if let Some(total) = total {
                    total_high_water = Some(match total_high_water {
                        Some(prev) => prev.high_water(total),
                        None => total,
                    });
                }
                let usage = usage.spent();
                if usage.is_zero() {
                    continue;
                }
                let fingerprint = usage.fingerprint();
                if last_usage == Some(fingerprint) {
                    continue;
                }
                last_usage = Some(fingerprint);
                let snapshot_ms = parse_rfc3339_ms(&timestamp);
                let (ttft_ms, decode_ms) =
                    compute_turn_timing(trigger_ms, first_delta_ms, snapshot_ms);
                let record = finish(UsageRecord {
                    occurred_at: timestamp,
                    source: Source::Codex,
                    model: model.clone(),
                    provider: provider.clone(),
                    project: project.clone(),
                    session_id: session_id.clone(),
                    source_file: source_file.to_string(),
                    input_tokens: usage.input,
                    output_tokens: usage.output,
                    cache_read_tokens: usage.cached,
                    cache_creation_tokens: usage.cache_write,
                    cache_creation_1h_tokens: 0,
                    reasoning_tokens: usage.reasoning,
                    total_tokens: usage.total,
                    native_cost: None,
                    ttft_ms,
                    decode_ms,
                });
                if !has_billable_tokens(&record) {
                    continue;
                }
                trigger_ms = None;
                first_delta_ms = None;
                records.push(record);
            }
            _ => {}
        }
    }

    records
}

fn parse_rfc3339_ms(timestamp: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

fn is_trigger_response_item(item: &Value) -> bool {
    match item.get("type").and_then(Value::as_str).unwrap_or("") {
        "message" => item.get("role").and_then(Value::as_str) == Some("user"),
        "function_call_output" | "custom_tool_call_output" | "tool_search_output" => true,
        _ => false,
    }
}

fn is_streaming_delta_event(event_type: &str) -> bool {
    matches!(
        event_type,
        "agent_message_delta"
            | "agent_message_content_delta"
            | "agent_reasoning_delta"
            | "agent_reasoning_raw_content_delta"
            | "reasoning_content_delta"
            | "reasoning_raw_content_delta"
    )
}

fn compute_turn_timing(
    trigger_ms: Option<i64>,
    first_delta_ms: Option<i64>,
    snapshot_ms: Option<i64>,
) -> (Option<i64>, Option<i64>) {
    let Some(t1) = first_delta_ms else {
        return (None, None);
    };
    let ttft_ms = trigger_ms
        .filter(|&t0| t0 < t1)
        .and_then(|t0| t1.checked_sub(t0));
    let decode_ms = snapshot_ms
        .filter(|&t2| t1 < t2)
        .and_then(|t2| t2.checked_sub(t1));
    (ttft_ms, decode_ms)
}

fn parse_codex_usage(value: Option<&Value>) -> Option<CodexUsage> {
    let value = value?;
    let object = value.as_object()?;
    if ![
        "input_tokens",
        "cached_input_tokens",
        "cache_read_input_tokens",
        "cache_write_input_tokens",
        "output_tokens",
        "reasoning_output_tokens",
        "total_tokens",
    ]
    .iter()
    .any(|key| object.contains_key(*key))
    {
        return None;
    }
    Some(CodexUsage {
        input: i64_field(value, &["input_tokens"]),
        cached: i64_field(value, &["cached_input_tokens", "cache_read_input_tokens"]),
        cache_write: i64_field(value, &["cache_write_input_tokens"]),
        output: i64_field(value, &["output_tokens"]),
        reasoning: i64_field(value, &["reasoning_output_tokens"]),
        total: i64_field(value, &["total_tokens"]),
    })
}

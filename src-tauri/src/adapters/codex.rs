use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::codex_fork::{self, ForkPrefix};
use crate::adapters::{
    finish, has_billable_tokens, i64_field, parse_jsonl_value_lines, parse_rfc3339_ms, text_field,
    LineFactory,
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

pub fn parse(path: &Path, scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let fork = codex_fork::prefix(path, scan_dir);
    let is_zst = path.extension().and_then(|ext| ext.to_str()) == Some("zst");
    if !is_zst {
        crate::session_files::validate_jsonl_file(path)?;
        let loc = path.to_string_lossy();
        let factory: &LineFactory<'_> = &|| crate::session_files::open_jsonl_lines(path);
        return Ok(parse_codex_jsonl_with(factory, loc.as_ref(), fork));
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let decoded = zstd::decode_all(bytes.as_slice()).map_err(|error| error.to_string())?;
    let text = String::from_utf8(decoded).map_err(|error| error.to_string())?;
    let loc = path.to_string_lossy();
    let factory: &LineFactory<'_> = &|| Box::new(text.lines().map(str::to_string));
    Ok(parse_codex_jsonl_with(factory, loc.as_ref(), fork))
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
    parse_codex_jsonl_with(lines, source_file, None)
}

fn parse_codex_jsonl_with(
    lines: &LineFactory<'_>,
    source_file: &str,
    fork: Option<ForkPrefix>,
) -> Vec<UsageRecord> {
    let mut inherited = fork.is_some();
    let mut session_id = String::new();
    let mut project = String::new();
    let mut provider = String::new();
    let mut model = String::new();
    let mut last_usage: Option<(i64, i64, i64, i64, i64, i64)> = None;
    let mut total_high_water: Option<CodexUsage> = None;
    let mut trigger_ms: Option<i64> = None;
    let mut first_delta_ms: Option<i64> = None;
    let mut first_visible_delta_ms: Option<i64> = None;
    let mut items = ItemTimer::default();
    let mut records = Vec::new();

    for value in parse_jsonl_value_lines(lines()) {
        if let Some(prefix) = &fork {
            if let Some(turn_id) = codex_fork::turn_id(&value) {
                if !prefix.turn_ids.contains(&turn_id) {
                    inherited = false;
                }
            }
        }
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let payload = value.get("payload").cloned().unwrap_or(Value::Null);
        let timestamp = text_field(&value, &["timestamp"]);

        match kind {
            "token_usage_record" => {
                items.on_usage_record(
                    parse_rfc3339_ms(&timestamp),
                    parse_codex_usage(payload.get("usage")),
                );
            }
            "session_meta" => {
                let next_id = text_field(&payload, &["id", "session_id"]);
                if !next_id.is_empty() && (session_id.is_empty() || fork.is_none()) {
                    session_id = next_id;
                }
                let next_project = text_field(&payload, &["cwd"]);
                if !next_project.is_empty() && (project.is_empty() || fork.is_none()) {
                    project = next_project;
                }
                let next_provider = text_field(&payload, &["model_provider"]);
                if !next_provider.is_empty() && (provider.is_empty() || fork.is_none()) {
                    provider = next_provider;
                }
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
                    items.on_trigger(false);
                    trigger_ms = parse_rfc3339_ms(&timestamp);
                    first_delta_ms = None;
                    first_visible_delta_ms = None;
                } else if is_model_output_item(&payload) {
                    items.observe_model_output(parse_rfc3339_ms(&timestamp));
                }
            }
            "message"
            | "function_call_output"
            | "custom_tool_call_output"
            | "tool_search_output" => {
                if is_trigger_response_item(&value) {
                    items.on_trigger(false);
                    trigger_ms = parse_rfc3339_ms(&timestamp);
                    first_delta_ms = None;
                    first_visible_delta_ms = None;
                }
            }
            "event_msg" => {
                let event_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match event_type {
                    "user_message" | "task_started" => {
                        items.on_trigger(event_type == "task_started");
                        trigger_ms = parse_rfc3339_ms(&timestamp);
                        first_delta_ms = None;
                        first_visible_delta_ms = None;
                        continue;
                    }
                    "turn_aborted" => {
                        items.abort();
                        continue;
                    }
                    "item_completed" => {
                        if let Some(started_at_ms) = output_item_started_ms(&payload) {
                            items.observe_output_item(started_at_ms, trigger_ms);
                        }
                        continue;
                    }
                    kind if is_streaming_delta_event(kind) => {
                        if first_delta_ms.is_none() {
                            first_delta_ms = parse_rfc3339_ms(&timestamp);
                        }
                        if first_visible_delta_ms.is_none() && is_visible_delta_event(kind) {
                            first_visible_delta_ms = parse_rfc3339_ms(&timestamp);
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
                if inherited {
                    if let Some(prefix) = &fork {
                        let copied = if let Some(last) = last {
                            prefix.incremental.contains(&last.fingerprint())
                        } else if let Some(total) = total {
                            prefix.cumulative.contains(&total.fingerprint())
                        } else {
                            false
                        };
                        if copied {
                            continue;
                        }
                    }
                }
                let usage = usage.spent();
                if usage.is_zero() {
                    continue;
                }
                let tier_usage = if last.is_some() {
                    info.get("last_token_usage")
                } else {
                    info.get("total_token_usage")
                };
                let service_tier = crate::domain::normalize_service_tier(
                    tier_usage
                        .and_then(|value| value.get("service_tier"))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                let fingerprint = usage.fingerprint();
                if last_usage == Some(fingerprint) {
                    continue;
                }
                last_usage = Some(fingerprint);
                let snapshot_ms = parse_rfc3339_ms(&timestamp);
                let (ttft_ms, decode_ms) = items.claim(snapshot_ms, last).unwrap_or_else(|| {
                    compute_turn_timing(
                        trigger_ms,
                        first_delta_ms,
                        first_visible_delta_ms,
                        snapshot_ms,
                    )
                });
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
                    service_tier,
                });
                if !has_billable_tokens(&record) {
                    continue;
                }
                if !items.take_trigger_follows_output() {
                    trigger_ms = None;
                    first_delta_ms = None;
                    first_visible_delta_ms = None;
                }
                records.push(record);
            }
            _ => {}
        }
    }

    records
}

fn is_trigger_response_item(item: &Value) -> bool {
    match item.get("type").and_then(Value::as_str).unwrap_or("") {
        "message" => item.get("role").and_then(Value::as_str) == Some("user"),
        "function_call_output" | "custom_tool_call_output" | "tool_search_output" => true,
        _ => false,
    }
}

/// 模型这次响应写出的项：思考、回复、各类工具调用。
fn is_model_output_item(item: &Value) -> bool {
    match item.get("type").and_then(Value::as_str).unwrap_or("") {
        "reasoning" => true,
        "message" => item.get("role").and_then(Value::as_str) == Some("assistant"),
        other => other.ends_with("_call"),
    }
}

/// `item_completed` 里思考 / 回复项开始生成的时刻；工具执行、用户消息等不是模型输出。
fn output_item_started_ms(payload: &Value) -> Option<Option<i64>> {
    let item_type = payload
        .get("item")
        .and_then(|item| item.get("type"))
        .and_then(Value::as_str)?;
    matches!(item_type, "Reasoning" | "AgentMessage")
        .then(|| payload.get("started_at_ms").and_then(Value::as_i64))
}

/// 新版 Codex 的计时：`item_completed` 给思考 / 回复项记了 `started_at_ms`（首字 t1），
/// 更新的版本还在响应结束时写 `token_usage_record`（完成点 t2）。`token_count` 常等工具
/// 跑完才写，排在下一次请求的起点（工具结果）之后，所以在用量记录或下一个起点处先结算，
/// 留给随后的 `token_count` 认领。没有用量记录时用最后一个模型输出项的写出时刻当 t2。
#[derive(Default)]
struct ItemTimer {
    start_ms: Option<i64>,
    first_output_ms: Option<i64>,
    last_output_ms: Option<i64>,
    output_since_trigger: bool,
    trigger_follows_output: bool,
    pending: Option<PendingTiming>,
}

#[derive(Clone, Copy)]
struct PendingTiming {
    timing: (Option<i64>, Option<i64>),
    usage: Option<CodexUsage>,
}

impl ItemTimer {
    fn observe_model_output(&mut self, at_ms: Option<i64>) {
        self.output_since_trigger = true;
        self.trigger_follows_output = false;
        if at_ms.is_some() {
            self.last_output_ms = at_ms;
        }
    }

    fn observe_output_item(&mut self, started_at_ms: Option<i64>, trigger_ms: Option<i64>) {
        // 早于当前起点的是上一次响应补写的项：不算这次的输出，也不能把首字钉回去。
        if let (Some(started), Some(t0)) = (started_at_ms, trigger_ms) {
            if started <= t0 {
                return;
            }
        }
        self.output_since_trigger = true;
        self.trigger_follows_output = false;
        let Some(started) = started_at_ms else {
            return;
        };
        if self.first_output_ms.is_none() {
            self.start_ms = trigger_ms;
        }
        self.first_output_ms = Some(self.first_output_ms.map_or(started, |at| at.min(started)));
    }

    fn settle_window(&mut self, end_ms: Option<i64>) -> Option<(Option<i64>, Option<i64>)> {
        let start_ms = self.start_ms.take();
        let first_output_ms = self.first_output_ms.take();
        self.last_output_ms = None;
        first_output_ms.map(|t1| compute_turn_timing(start_ms, Some(t1), Some(t1), end_ms))
    }

    fn on_usage_record(&mut self, at_ms: Option<i64>, usage: Option<CodexUsage>) {
        self.pending = self
            .settle_window(at_ms)
            .map(|timing| PendingTiming { timing, usage });
    }

    fn on_trigger(&mut self, turn_start: bool) {
        let end_ms = self.last_output_ms;
        if let Some(timing) = self.settle_window(end_ms) {
            self.pending = Some(PendingTiming {
                timing,
                usage: None,
            });
        }
        if turn_start {
            self.pending = None;
        }
        self.trigger_follows_output = self.output_since_trigger;
        self.output_since_trigger = false;
    }

    fn abort(&mut self) {
        self.settle_window(None);
        self.pending = None;
    }

    /// 给这条 `token_count` 认领耗时；`None` 表示新版锚点不适用，回落到流式增量事件。
    fn claim(
        &mut self,
        snapshot_ms: Option<i64>,
        last: Option<CodexUsage>,
    ) -> Option<(Option<i64>, Option<i64>)> {
        let end_ms = self.last_output_ms.or(snapshot_ms);
        if let Some(timing) = self.settle_window(end_ms) {
            self.pending = None;
            return Some(timing);
        }
        let pending = self.pending.take()?;
        let same_request = match (pending.usage, last) {
            (Some(record), Some(last)) => {
                record.input == last.input
                    && record.cached == last.cached
                    && record.output == last.output
            }
            _ => true,
        };
        Some(if same_request {
            pending.timing
        } else {
            (None, None)
        })
    }

    /// 结算后是否保留起点：起点出现在这次响应的输出之后，它属于下一次请求。
    fn take_trigger_follows_output(&mut self) -> bool {
        std::mem::take(&mut self.trigger_follows_output)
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

/// 回复正文的增量。思考增量只算首字，不开出字窗口：速度只按可见输出 token 算。
fn is_visible_delta_event(event_type: &str) -> bool {
    matches!(
        event_type,
        "agent_message_delta" | "agent_message_content_delta"
    )
}

/// 首字 = 起点到第一块输出（含思考）；出字时长 = 第一块可见输出到完成点。
fn compute_turn_timing(
    trigger_ms: Option<i64>,
    first_output_ms: Option<i64>,
    first_visible_ms: Option<i64>,
    snapshot_ms: Option<i64>,
) -> (Option<i64>, Option<i64>) {
    let ttft_ms = match (trigger_ms, first_output_ms) {
        (Some(t0), Some(t1)) if t0 < t1 => t1.checked_sub(t0),
        _ => None,
    };
    let decode_ms = match (first_visible_ms, snapshot_ms) {
        (Some(t1), Some(t2)) if t1 < t2 => t2.checked_sub(t1),
        _ => None,
    };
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

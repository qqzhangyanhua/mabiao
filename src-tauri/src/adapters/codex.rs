use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use super::codex_fork::{self, ForkPrefix};
use crate::adapters::{
    finish, has_billable_tokens, i64_field, parse_rfc3339_ms, text_field, LineFactory,
};
use crate::domain::{Source, UsageRecord};

mod discovery;
pub(crate) use discovery::{discover, skipped_compressed_twin};

pub fn parse(path: &Path, scan_dir: &Path) -> Result<Vec<UsageRecord>, String> {
    let fork = codex_fork::prefix(path, scan_dir);
    let is_zst = path.extension().and_then(|ext| ext.to_str()) == Some("zst");
    let loc = path.to_string_lossy();
    if !is_zst {
        crate::session_files::validate_jsonl_file(path)?;
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        return parse_codex_reader(
            BufReader::with_capacity(64 * 1024, file),
            loc.as_ref(),
            fork,
        );
    }
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let decoder = zstd::stream::read::Decoder::new(BufReader::with_capacity(64 * 1024, file))
        .map_err(|error| error.to_string())?;
    parse_codex_reader(
        BufReader::with_capacity(64 * 1024, decoder),
        loc.as_ref(),
        fork,
    )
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
    let mut state = CodexParserState::new(source_file, None);
    for line in lines() {
        state.process_line(&line);
    }
    state.records
}

fn parse_codex_reader<R: BufRead>(
    mut reader: R,
    source_file: &str,
    fork: Option<ForkPrefix>,
) -> Result<Vec<UsageRecord>, String> {
    let mut state = CodexParserState::new(source_file, fork);
    let mut buf = String::new();
    loop {
        buf.clear();
        let read = reader
            .read_line(&mut buf)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        state.process_line(&buf);
    }
    Ok(state.records)
}

struct CodexParserState<'a> {
    source_file: &'a str,
    fork: Option<ForkPrefix>,
    inherited: bool,
    session_id: String,
    project: String,
    provider: String,
    model: String,
    last_usage: Option<(i64, i64, i64, i64, i64, i64)>,
    total_high_water: Option<CodexUsage>,
    trigger_ms: Option<i64>,
    first_delta_ms: Option<i64>,
    first_visible_delta_ms: Option<i64>,
    items: ItemTimer,
    records: Vec<UsageRecord>,
}

impl<'a> CodexParserState<'a> {
    fn new(source_file: &'a str, fork: Option<ForkPrefix>) -> Self {
        let inherited = fork.is_some();
        Self {
            source_file,
            fork,
            inherited,
            session_id: String::new(),
            project: String::new(),
            provider: String::new(),
            model: String::new(),
            last_usage: None,
            total_high_water: None,
            trigger_ms: None,
            first_delta_ms: None,
            first_visible_delta_ms: None,
            items: ItemTimer::default(),
            records: Vec::new(),
        }
    }

    fn process_line(&mut self, line: &str) {
        let Some(value) = crate::usage_json::value_from_usage_line(line) else {
            return;
        };
        if let Some(prefix) = &self.fork {
            if let Some(turn_id) = codex_fork::turn_id(&value) {
                if !prefix.turn_ids.contains(&turn_id) {
                    self.inherited = false;
                }
            }
        }
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let payload = value.get("payload").unwrap_or(&Value::Null);
        let timestamp = text_field(&value, &["timestamp"]);

        match kind {
            "token_usage_record" => {
                self.items.on_usage_record(
                    parse_rfc3339_ms(&timestamp),
                    parse_codex_usage(payload.get("usage")),
                );
            }
            "session_meta" => {
                let next_id = text_field(payload, &["id", "session_id"]);
                if !next_id.is_empty() && (self.session_id.is_empty() || self.fork.is_none()) {
                    self.session_id = next_id;
                }
                let next_project = text_field(payload, &["cwd"]);
                if !next_project.is_empty() && (self.project.is_empty() || self.fork.is_none()) {
                    self.project = next_project;
                }
                let next_provider = text_field(payload, &["model_provider"]);
                if !next_provider.is_empty() && (self.provider.is_empty() || self.fork.is_none()) {
                    self.provider = next_provider;
                }
            }
            "turn_context" => {
                let next_model = text_field(payload, &["model"]);
                if !next_model.is_empty() {
                    self.model = next_model;
                }
                let cwd = text_field(payload, &["cwd"]);
                if self.project.is_empty() && !cwd.is_empty() {
                    self.project = cwd;
                }
            }
            "response_item" => {
                if is_trigger_response_item(payload) {
                    self.items.on_trigger(false);
                    self.trigger_ms = parse_rfc3339_ms(&timestamp);
                    self.first_delta_ms = None;
                    self.first_visible_delta_ms = None;
                } else if is_model_output_item(payload) {
                    self.items
                        .observe_model_output(parse_rfc3339_ms(&timestamp));
                }
            }
            "message"
            | "function_call_output"
            | "custom_tool_call_output"
            | "tool_search_output" => {
                if is_trigger_response_item(&value) {
                    self.items.on_trigger(false);
                    self.trigger_ms = parse_rfc3339_ms(&timestamp);
                    self.first_delta_ms = None;
                    self.first_visible_delta_ms = None;
                }
            }
            "event_msg" => {
                let event_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match event_type {
                    "user_message" | "task_started" => {
                        self.items.on_trigger(event_type == "task_started");
                        self.trigger_ms = parse_rfc3339_ms(&timestamp);
                        self.first_delta_ms = None;
                        self.first_visible_delta_ms = None;
                        return;
                    }
                    "turn_aborted" => {
                        self.items.abort();
                        return;
                    }
                    "item_completed" => {
                        if let Some(started_at_ms) = output_item_started_ms(payload) {
                            self.items
                                .observe_output_item(started_at_ms, self.trigger_ms);
                        }
                        return;
                    }
                    kind if is_streaming_delta_event(kind) => {
                        if self.first_delta_ms.is_none() {
                            self.first_delta_ms = parse_rfc3339_ms(&timestamp);
                        }
                        if self.first_visible_delta_ms.is_none() && is_visible_delta_event(kind) {
                            self.first_visible_delta_ms = parse_rfc3339_ms(&timestamp);
                        }
                        return;
                    }
                    "token_count" => {}
                    _ => return,
                }
                let Some(info) = payload.get("info").filter(|v| !v.is_null()) else {
                    return;
                };
                let info_model = text_field(info, &["model", "model_name"]);
                if !info_model.is_empty() {
                    self.model = info_model;
                }
                let last = parse_codex_usage(info.get("last_token_usage"));
                let total = parse_codex_usage(info.get("total_token_usage"));
                if last.is_none() && total.is_none() {
                    return;
                }
                let usage = if let Some(last) = last {
                    last
                } else if let Some(total) = total {
                    match self.total_high_water {
                        Some(prev) => total.saturating_sub(prev),
                        None => total,
                    }
                } else {
                    return;
                };
                if let Some(total) = total {
                    self.total_high_water = Some(match self.total_high_water {
                        Some(prev) => prev.high_water(total),
                        None => total,
                    });
                }
                if self.inherited {
                    if let Some(prefix) = &self.fork {
                        let copied = if let Some(last) = last {
                            prefix.incremental.contains(&last.fingerprint())
                        } else if let Some(total) = total {
                            prefix.cumulative.contains(&total.fingerprint())
                        } else {
                            false
                        };
                        if copied {
                            return;
                        }
                    }
                }
                let usage = usage.spent();
                if usage.is_zero() {
                    return;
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
                if self.last_usage == Some(fingerprint) {
                    return;
                }
                self.last_usage = Some(fingerprint);
                let snapshot_ms = parse_rfc3339_ms(&timestamp);
                let (ttft_ms, decode_ms) =
                    self.items.claim(snapshot_ms, last).unwrap_or_else(|| {
                        compute_turn_timing(
                            self.trigger_ms,
                            self.first_delta_ms,
                            self.first_visible_delta_ms,
                            snapshot_ms,
                        )
                    });
                let record = finish(UsageRecord {
                    occurred_at: timestamp,
                    source: Source::Codex,
                    model: self.model.clone(),
                    provider: self.provider.clone(),
                    project: self.project.clone(),
                    session_id: self.session_id.clone(),
                    source_file: self.source_file.to_string(),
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
                    return;
                }
                if !self.items.take_trigger_follows_output() {
                    self.trigger_ms = None;
                    self.first_delta_ms = None;
                    self.first_visible_delta_ms = None;
                }
                self.records.push(record);
            }
            _ => {}
        }
    }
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

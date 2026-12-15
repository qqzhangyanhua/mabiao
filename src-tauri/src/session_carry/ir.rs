//! 跨工具会话流转的统一中间表示（IR）与主干提取器。
//!
//! 规则（#528 / ADR 0037）：
//! - 保留 `user`、`assistant` 消息、原生 shell 调用与结果及图片；
//! - 非 shell 工具调用与结果转为清晰 Markdown 笔记；
//! - 单条工具输出截断至 64 KiB（UTF-8 字符边界安全）；
//! - 刻意丢弃思考块（`Plan` / `thinking` / `redacted_thinking`）与厂商加密签名；
//! - 所有历史工具内容严格仅作纯数据转换，绝不执行任何命令。

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::conversation::load_event_images;
use crate::domain::{
    ConversationEvent, ConversationEventActor as EventActor, ConversationEventKind as EventKind,
    ConversationSessionRow, SessionCarryStatsDto, Source,
};

/// 历史助手消息统一标记，防止下轮摄取产生用量记录或触发未定价诊断。
pub const SYNTHETIC_MODEL_TAG: &str = "<synthetic>";

/// 单条工具结果截断上限（64 KiB）。
pub const MAX_TOOL_RESULT_BYTES: usize = 64 * 1024;

const TRUNCATION_NOTICE_RESERVE: usize = 96;
const MAX_TOOL_INPUT_PREVIEW_BYTES: usize = 4 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarryImage {
    pub media_type: String,
    pub base64_data: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarryEntry {
    UserMessage {
        occurred_at: String,
        text: String,
        images: Vec<CarryImage>,
    },
    AssistantMessage {
        occurred_at: String,
        text: String,
        images: Vec<CarryImage>,
    },
    ShellTurn {
        occurred_at: String,
        result_occurred_at: String,
        call_id: String,
        command: String,
        output: String,
        is_error: bool,
    },
    ToolNote {
        occurred_at: String,
        tool_name: String,
        markdown: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarryTranscript {
    pub source: Source,
    pub source_session_id: String,
    pub title: String,
    pub cwd: String,
    pub started_at: String,
    pub ended_at: String,
    pub entries: Vec<CarryEntry>,
    pub stats: SessionCarryStatsDto,
}

/// 从已解析的对话事件中提取跨工具流转的统一中间表示（全程只读）。
pub fn extract_transcript(
    source: Source,
    session: &ConversationSessionRow,
    events: &[ConversationEvent],
    fallback_now: &str,
) -> Result<CarryTranscript, String> {
    let mut results_by_call_id: HashMap<String, Vec<usize>> = HashMap::new();
    let mut tool_result_texts_by_origin: HashMap<(&str, u32), Vec<String>> = HashMap::new();
    let mut plan_texts_by_origin: HashMap<(&str, u32), Vec<String>> = HashMap::new();
    for (idx, event) in events.iter().enumerate() {
        if is_tool_result_event(event) {
            if let Some(call_id) = event_call_id(event) {
                results_by_call_id.entry(call_id).or_default().push(idx);
            }
            let text = extract_tool_result_text(event);
            if !text.is_empty() {
                tool_result_texts_by_origin
                    .entry((event.source_file.as_str(), event.source_sequence))
                    .or_default()
                    .push(text);
            }
        } else if event.kind == EventKind::Plan {
            if let Some(plan_text) = event.text.as_deref().filter(|t| !t.trim().is_empty()) {
                plan_texts_by_origin
                    .entry((event.source_file.as_str(), event.source_sequence))
                    .or_default()
                    .push(plan_text.to_string());
            }
        }
    }

    let mut consumed_results: HashSet<usize> = HashSet::new();
    let mut entries: Vec<CarryEntry> = Vec::new();
    let mut stats = SessionCarryStatsDto::default();
    let mut shell_counter: u32 = 0;

    let base_ts = first_non_empty(&[&session.started_at, &session.ended_at, fallback_now]);

    for (idx, event) in events.iter().enumerate() {
        let occurred_at = event
            .occurred_at
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(base_ts)
            .to_string();

        match event.kind {
            EventKind::Plan => {
                stats.dropped_thinking_count = stats.dropped_thinking_count.saturating_add(1);
            }
            EventKind::Message => {
                let mut text = event.text.clone().unwrap_or_default();
                let origin = (event.source_file.as_str(), event.source_sequence);
                if event.actor != Some(EventActor::Assistant) {
                    if let Some(tool_texts) = tool_result_texts_by_origin.get(&origin) {
                        text = strip_projected_blocks(text, tool_texts);
                    }
                } else if let Some(plan_texts) = plan_texts_by_origin.get(&origin) {
                    text = strip_projected_blocks(text, plan_texts);
                }
                let images: Vec<CarryImage> =
                    load_event_images(source, &session.session_id, &session.project, event)
                        .into_iter()
                        .map(|img| CarryImage {
                            media_type: img.media_type,
                            base64_data: img.base64_data,
                            name: img.name,
                        })
                        .collect();
                if text.trim().is_empty() && images.is_empty() {
                    continue;
                }
                stats.image_count = stats
                    .image_count
                    .saturating_add(u32::try_from(images.len()).unwrap_or(u32::MAX));
                match event.actor {
                    Some(EventActor::Assistant) => {
                        stats.assistant_message_count =
                            stats.assistant_message_count.saturating_add(1);
                        entries.push(CarryEntry::AssistantMessage {
                            occurred_at,
                            text,
                            images,
                        });
                    }
                    _ => {
                        stats.user_message_count = stats.user_message_count.saturating_add(1);
                        entries.push(CarryEntry::UserMessage {
                            occurred_at,
                            text,
                            images,
                        });
                    }
                }
            }
            EventKind::ToolCall => {
                let tool_name = event
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .unwrap_or("tool")
                    .to_string();
                let call_id = event_call_id(event);
                let paired_result_idx = find_paired_result_index(
                    idx,
                    call_id.as_deref(),
                    events,
                    &results_by_call_id,
                    &consumed_results,
                );
                if let Some(result_idx) = paired_result_idx {
                    consumed_results.insert(result_idx);
                }
                let paired_result = paired_result_idx.map(|r| &events[r]);

                if is_native_shell_tool(&tool_name) {
                    if let Some(command) =
                        extract_shell_command(&event.details, event.text.as_deref())
                    {
                        shell_counter = shell_counter.saturating_add(1);
                        let synthetic_call_id = format!("carry_shell_{shell_counter}");
                        let (raw_output, is_error, result_ts) = match paired_result {
                            Some(res) => (
                                extract_tool_result_text(res),
                                res.kind == EventKind::Error,
                                res.occurred_at
                                    .as_deref()
                                    .filter(|v| !v.trim().is_empty())
                                    .unwrap_or(&occurred_at)
                                    .to_string(),
                            ),
                            None => ("(无输出记录)".to_string(), false, occurred_at.clone()),
                        };
                        let (output, truncated) = truncate_tool_result(&raw_output);
                        if truncated {
                            stats.truncated_tool_results =
                                stats.truncated_tool_results.saturating_add(1);
                        }
                        stats.shell_call_count = stats.shell_call_count.saturating_add(1);
                        entries.push(CarryEntry::ShellTurn {
                            occurred_at,
                            result_occurred_at: result_ts,
                            call_id: synthetic_call_id,
                            command,
                            output,
                            is_error,
                        });
                        continue;
                    }
                }

                let input_summary =
                    extract_tool_input_summary(&event.details, event.text.as_deref());
                let (result_text, is_error) = match paired_result {
                    Some(res) => {
                        let (truncated_text, truncated) =
                            truncate_tool_result(&extract_tool_result_text(res));
                        if truncated {
                            stats.truncated_tool_results =
                                stats.truncated_tool_results.saturating_add(1);
                        }
                        (Some(truncated_text), res.kind == EventKind::Error)
                    }
                    None => (None, false),
                };
                let markdown = format_tool_note_markdown(
                    &tool_name,
                    input_summary.as_deref(),
                    result_text.as_deref(),
                    is_error,
                );
                stats.tool_note_count = stats.tool_note_count.saturating_add(1);
                entries.push(CarryEntry::ToolNote {
                    occurred_at,
                    tool_name,
                    markdown,
                });
            }
            EventKind::ToolResult | EventKind::Error if is_tool_result_event(event) => {
                if consumed_results.contains(&idx) {
                    continue;
                }
                let tool_name = event
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .unwrap_or("tool")
                    .to_string();
                let (truncated_text, truncated) =
                    truncate_tool_result(&extract_tool_result_text(event));
                if truncated {
                    stats.truncated_tool_results = stats.truncated_tool_results.saturating_add(1);
                }
                let markdown = format_tool_note_markdown(
                    &tool_name,
                    None,
                    Some(&truncated_text),
                    event.kind == EventKind::Error,
                );
                stats.tool_note_count = stats.tool_note_count.saturating_add(1);
                entries.push(CarryEntry::ToolNote {
                    occurred_at,
                    tool_name,
                    markdown,
                });
            }
            EventKind::ToolResult
            | EventKind::ModelChange
            | EventKind::SystemStatus
            | EventKind::Unadapted
            | EventKind::Error => {}
        }
    }

    if entries.is_empty() {
        return Err("该会话没有可流转的有效对话内容".to_string());
    }

    stats.message_count = stats
        .user_message_count
        .saturating_add(stats.assistant_message_count);

    let started_at = first_non_empty(&[&session.started_at, fallback_now]).to_string();
    let ended_at = first_non_empty(&[&session.ended_at, &started_at]).to_string();
    let title = if session.title.trim().is_empty() {
        format!("从 {} 流转的会话", source.application_name())
    } else {
        session.title.trim().to_string()
    };

    Ok(CarryTranscript {
        source,
        source_session_id: session.session_id.clone(),
        title,
        cwd: session.project.trim().to_string(),
        started_at,
        ended_at,
        entries,
        stats,
    })
}

/// UTF-8 字符边界安全的 64 KiB 截断。返回 `(文本, 是否发生截断)`。
pub fn truncate_tool_result(text: &str) -> (String, bool) {
    if text.len() <= MAX_TOOL_RESULT_BYTES {
        return (text.to_string(), false);
    }
    let notice = format!("\n\n…[输出已截断：原始 {} 字节，上限 64 KiB]", text.len());
    let budget = MAX_TOOL_RESULT_BYTES.saturating_sub(notice.len().max(TRUNCATION_NOTICE_RESERVE));
    let mut end = budget.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + notice.len());
    out.push_str(&text[..end]);
    out.push_str(&notice);
    (out, true)
}

fn is_tool_result_event(event: &ConversationEvent) -> bool {
    event.kind == EventKind::ToolResult
        || (event.kind == EventKind::Error && event.actor == Some(EventActor::Tool))
}

fn event_call_id(event: &ConversationEvent) -> Option<String> {
    for key in ["call_id", "tool_use_id", "toolCallId", "id"] {
        if let Some(value) = event
            .details
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return Some(value.to_string());
        }
    }
    None
}

fn find_paired_result_index(
    call_idx: usize,
    call_id: Option<&str>,
    events: &[ConversationEvent],
    results_by_call_id: &HashMap<String, Vec<usize>>,
    consumed: &HashSet<usize>,
) -> Option<usize> {
    if let Some(id) = call_id {
        if let Some(indices) = results_by_call_id.get(id) {
            if let Some(&found) = indices
                .iter()
                .find(|&&pos| pos > call_idx && !consumed.contains(&pos))
            {
                return Some(found);
            }
            if let Some(&found) = indices.iter().find(|&&pos| !consumed.contains(&pos)) {
                return Some(found);
            }
        }
    }
    // 无 call_id 时仅向后看紧邻的一条未配对工具结果，避免跨轮误配。
    let next = call_idx + 1;
    if next < events.len()
        && is_tool_result_event(&events[next])
        && !consumed.contains(&next)
        && event_call_id(&events[next]).is_none()
    {
        return Some(next);
    }
    None
}

fn is_native_shell_tool(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "bash"
            | "shell"
            | "shell_command"
            | "exec_command"
            | "local_shell_call"
            | "exec"
            | "run_terminal_command"
            | "run_terminal_cmd"
            | "terminal"
            | "sh"
    )
}

fn extract_shell_command(details: &Value, fallback_text: Option<&str>) -> Option<String> {
    for container_key in ["input", "arguments", "rawInput", "action"] {
        if let Some(container) = details.get(container_key) {
            if let Some(cmd) = extract_command_from_value(container) {
                return Some(cmd);
            }
        }
    }
    if let Some(cmd) = extract_command_from_value(details) {
        return Some(cmd);
    }
    if let Some(text) = fallback_text.map(str::trim).filter(|t| !t.is_empty()) {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            if let Some(cmd) = extract_command_from_value(&parsed) {
                return Some(cmd);
            }
        }
        return Some(text.to_string());
    }
    None
}

fn extract_command_from_value(value: &Value) -> Option<String> {
    match value {
        Value::String(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            if trimmed.starts_with('{') {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    return extract_command_from_value(&parsed);
                }
            }
            None
        }
        Value::Object(map) => {
            for key in ["command", "cmd", "script"] {
                if let Some(field) = map.get(key) {
                    if let Some(cmd) = command_field_to_string(field) {
                        return Some(cmd);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn command_field_to_string(field: &Value) -> Option<String> {
    match field {
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Array(parts) => {
            let strings: Vec<&str> = parts
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .collect();
            if strings.is_empty() {
                None
            } else {
                Some(strings.join(" "))
            }
        }
        _ => None,
    }
}

fn extract_tool_result_text(event: &ConversationEvent) -> String {
    if let Some(text) = event.text.as_deref().filter(|t| !t.is_empty()) {
        return text.to_string();
    }
    for key in ["output", "result", "error", "content"] {
        if let Some(value) = event.details.get(key) {
            match value {
                Value::String(s) if !s.is_empty() => return s.clone(),
                Value::Object(_) | Value::Array(_) => {
                    let rendered = serde_json::to_string(value).unwrap_or_default();
                    if !rendered.is_empty() {
                        return rendered;
                    }
                }
                _ => {}
            }
        }
    }
    String::new()
}

fn extract_tool_input_summary(details: &Value, fallback_text: Option<&str>) -> Option<String> {
    let raw = ["input", "arguments", "rawInput"]
        .iter()
        .find_map(|key| details.get(*key))
        .and_then(|val| match val {
            Value::String(s) => {
                let trimmed = s.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            Value::Null => None,
            other => serde_json::to_string(other).ok(),
        })
        .or_else(|| {
            fallback_text
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })?;
    Some(truncate_utf8_preview(&raw, MAX_TOOL_INPUT_PREVIEW_BYTES))
}

fn truncate_utf8_preview(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn format_tool_note_markdown(
    tool_name: &str,
    input_summary: Option<&str>,
    result: Option<&str>,
    is_error: bool,
) -> String {
    let mut lines = Vec::new();
    lines.push(format!("### 工具记录：{tool_name}"));
    if let Some(input) = input_summary.filter(|s| !s.trim().is_empty()) {
        lines.push(format!("参数：`{}`", input.replace('`', "'")));
    }
    if let Some(body) = result {
        let heading = if is_error {
            "错误输出："
        } else {
            "结果："
        };
        lines.push(heading.to_string());
        let trimmed = body.trim_end();
        if trimmed.is_empty() {
            lines.push("（无输出）".to_string());
        } else {
            let fence = safe_markdown_fence(trimmed);
            lines.push(format!("{fence}text"));
            lines.push(trimmed.to_string());
            lines.push(fence);
        }
    }
    lines.join("\n")
}

fn safe_markdown_fence(body: &str) -> String {
    let mut count = 3usize;
    while body.contains(&"`".repeat(count)) {
        count += 1;
    }
    "`".repeat(count)
}

fn first_non_empty<'a>(candidates: &[&'a str]) -> &'a str {
    candidates
        .iter()
        .copied()
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
}

/// 剔除 `content_text()` 在同一行把 `tool_result` 或 `thinking` 块折叠进 `Message` 的重复正文，
/// 同时完整保留同一行内真实的用户/助手文本。
fn strip_projected_blocks(mut text: String, blocks: &[String]) -> String {
    if text.trim().is_empty() || blocks.is_empty() {
        return text;
    }
    let joined = blocks.join("\n");
    if text.trim() == joined.trim() {
        return String::new();
    }
    if let Some(rest) = text.strip_prefix(&format!("{joined}\n")) {
        return rest.trim().to_string();
    }
    if let Some(rest) = text.strip_suffix(&format!("\n{joined}")) {
        return rest.trim().to_string();
    }
    for block in blocks {
        let trimmed_block = block.trim();
        if trimmed_block.is_empty() {
            continue;
        }
        if text.trim() == trimmed_block {
            return String::new();
        }
        if let Some(rest) = text.strip_prefix(&format!("{block}\n")) {
            text = rest.to_string();
        } else if let Some(rest) = text.strip_suffix(&format!("\n{block}")) {
            text = rest.to_string();
        }
    }
    text.trim().to_string()
}

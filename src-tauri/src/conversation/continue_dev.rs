//! Continue 会话正文：与用量适配器读同一份 `sessions/<id>.json`。

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::discover::{single_detail, single_index};
use super::normalize::{
    finish_source_conversation, first_text, normalize_tool_call_details,
    normalize_tool_result_details, optional_text, push_projected_message, semantic_event,
    tool_result_event, update_time_bounds, CapabilityDegradationPrep, ConversationFinishPrep,
    NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{amp::parse_occurred_at, i64_field, text_field};
use crate::domain::{
    ConversationEvent, ConversationEventActor as EventActor, ConversationEventKind as EventKind,
    Source,
};

pub(super) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    crate::adapters::continue_dev::discover(roots)
}

pub(super) fn index(path: &Path) -> Result<ConversationIndexBatch, ConversationIndexIssue> {
    single_index(path, parse)
}

pub(super) fn detail(
    path: &Path,
    session_id: &str,
    include_deferred_content: bool,
) -> Result<ParsedConversation, String> {
    single_detail(path, session_id, include_deferred_content, parse)
}

fn parse(path: &Path, include_deferred_content: bool) -> Result<ParsedConversation, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("读取原始文件失败：{error}"))?;
    let session: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("JSON 无效：{error}"))?;
    let session_id = {
        let id = text_field(&session, &["sessionId", "session_id"]);
        if id.is_empty() {
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            id
        }
    };
    let title = text_field(&session, &["title"]);
    let project = text_field(&session, &["workspaceDirectory", "workspace"]);
    let mut model = text_field(&session, &["chatModelTitle"]);
    let mut started_at = String::new();
    let mut ended_at = String::new();
    let mut messages = Vec::new();
    let mut events = Vec::new();
    let history = session
        .get("history")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (index, item) in history.iter().enumerate() {
        let message = item.get("message").unwrap_or(item);
        if let Some(next) = item
            .get("promptLogs")
            .and_then(Value::as_array)
            .and_then(|logs| logs.first())
            .map(|log| text_field(log, &["modelTitle", "model"]))
            .filter(|name| !name.is_empty())
        {
            model = next;
        }
        let timestamp = timestamp_of(item).or_else(|| timestamp_of(message));
        let timestamp = timestamp.unwrap_or_default();
        update_time_bounds(&timestamp, &mut started_at, &mut ended_at);
        push_item_events(
            index,
            message,
            &timestamp,
            include_deferred_content,
            &mut messages,
            &mut events,
        );
    }
    finish_source_conversation(
        Source::ContinueDev,
        path,
        session_id,
        title,
        project,
        model,
        started_at,
        ended_at,
        messages,
        events,
        true,
        ConversationFinishPrep {
            native_ids: NativeEventIdPrep::Skip,
            degradation: CapabilityDegradationPrep::Inferred {
                sequence: history.len(),
            },
        },
    )
}

fn push_item_events(
    index: usize,
    message: &Value,
    timestamp: &str,
    include_deferred_content: bool,
    messages: &mut Vec<crate::domain::ConversationMessage>,
    events: &mut Vec<ConversationEvent>,
) {
    let role = text_field(message, &["role"]);
    if role == "tool" {
        let mut payload = message.clone();
        if let Value::Object(object) = &mut payload {
            if !object.contains_key("tool_use_id") {
                if let Some(id) = object.get("toolCallId").cloned() {
                    object.insert("tool_use_id".to_string(), id);
                }
            }
        }
        events.push(tool_result_event(
            index,
            timestamp,
            &normalize_tool_result_details(&payload),
            include_deferred_content,
        ));
        return;
    }
    if role == "thinking" {
        let text = optional_text(message, &["content", "thinking", "text"]);
        if text.is_some() {
            events.push(semantic_event(
                index,
                EventKind::Plan,
                timestamp,
                Some(EventActor::Assistant),
                None,
                text,
                message.clone(),
            ));
        }
        return;
    }
    if !matches!(role.as_str(), "user" | "assistant") {
        return;
    }
    let content = message.get("content").cloned().unwrap_or(Value::Null);
    emit_parts(index, &role, &content, timestamp, events);
    let visible = visible_text(&content);
    if !visible.is_empty() {
        push_projected_message(
            index,
            timestamp,
            &role,
            &Value::String(visible),
            message.clone(),
            messages,
            events,
        );
    }
    if let Some(calls) = message.get("toolCalls").and_then(Value::as_array) {
        for call in calls {
            events.push(tool_call_event(index, timestamp, call));
        }
    }
}

fn emit_parts(
    index: usize,
    role: &str,
    content: &Value,
    timestamp: &str,
    events: &mut Vec<ConversationEvent>,
) {
    if role != "assistant" {
        return;
    }
    let Some(items) = content.as_array() else {
        return;
    };
    for item in items {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        if kind != "thinking" && kind != "reasoning" {
            continue;
        }
        let text = optional_text(item, &["thinking", "text", "reasoning"]);
        if text.is_some() {
            events.push(semantic_event(
                index,
                EventKind::Plan,
                timestamp,
                Some(EventActor::Assistant),
                None,
                text,
                item.clone(),
            ));
        }
    }
}

fn tool_call_event(index: usize, timestamp: &str, call: &Value) -> ConversationEvent {
    let name = call
        .pointer("/function/name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| optional_text(call, &["name"]));
    let input = call
        .pointer("/function/arguments")
        .cloned()
        .or_else(|| call.get("input").cloned());
    let mut details = call.clone();
    if let Value::Object(object) = &mut details {
        if let Some(name) = name.clone() {
            object.insert("name".to_string(), Value::String(name));
        }
        if let Some(input) = input.clone() {
            object.insert("input".to_string(), input);
        }
    }
    semantic_event(
        index,
        EventKind::ToolCall,
        timestamp,
        Some(EventActor::Assistant),
        name,
        input.as_ref().map(Value::to_string),
        normalize_tool_call_details(&details),
    )
}

fn visible_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter(|item| {
                !matches!(
                    item.get("type").and_then(Value::as_str),
                    Some("thinking" | "reasoning" | "tool_use" | "tool_call")
                )
            })
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => first_text(content, &["text"]),
    }
}

fn timestamp_of(value: &Value) -> Option<String> {
    if let Some(text) = value.get("timestamp").and_then(Value::as_str) {
        let parsed = parse_occurred_at(text);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    let raw = i64_field(value, &["timestamp"]);
    if raw <= 0 {
        return None;
    }
    let millis = if raw > 1_000_000_000_000 {
        raw
    } else {
        raw.saturating_mul(1000)
    };
    let parsed = crate::adapters::amp::millis_to_rfc3339(millis);
    (!parsed.is_empty()).then_some(parsed)
}

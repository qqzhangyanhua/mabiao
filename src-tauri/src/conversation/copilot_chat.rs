//! GitHub Copilot Chat 会话正文。导出的是发现到的那一份 json / jsonl。

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::discover::{single_detail, single_index};
use super::normalize::{
    finish_source_conversation, normalize_tool_call_details, normalize_tool_result_details,
    push_projected_message, semantic_event, tool_result_event, update_time_bounds,
    CapabilityDegradationPrep, ConversationFinishPrep, NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{copilot_chat, i64_field, text_field};
use crate::domain::{
    ConversationEvent, ConversationEventActor as EventActor, ConversationEventKind as EventKind,
    Source,
};

pub(super) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    copilot_chat::discover(roots)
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
    let snapshot = copilot_chat::load_snapshot(path)?;
    let session_id = {
        let id = text_field(&snapshot, &["sessionId", "id"]);
        if id.is_empty() {
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            id
        }
    };
    let title = text_field(&snapshot, &["customTitle", "title"]);
    let project = copilot_chat::project_from_workspace(path);
    let mut model = String::new();
    let mut started_at = String::new();
    let mut ended_at = String::new();
    let mut messages = Vec::new();
    let mut events = Vec::new();
    let requests = snapshot
        .get("requests")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (index, request) in requests.iter().enumerate() {
        let timestamp = rfc3339_from_unix(i64_field(request, &["timestamp"]));
        update_time_bounds(&timestamp, &mut started_at, &mut ended_at);
        let next_model = text_field(request, &["modelId", "model"]);
        let next_model = next_model
            .strip_prefix("copilot/")
            .unwrap_or(&next_model)
            .to_string();
        if !next_model.is_empty() {
            model = next_model;
        }
        let ask = request
            .pointer("/message/text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !ask.is_empty() {
            push_projected_message(
                index,
                &timestamp,
                "user",
                &Value::String(ask),
                request.clone(),
                &mut messages,
                &mut events,
            );
        }
        let parts = request
            .get("response")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for part in &parts {
            push_response_part(
                index,
                &timestamp,
                part,
                include_deferred_content,
                &mut messages,
                &mut events,
            );
        }
    }
    finish_source_conversation(
        Source::CopilotChat,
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
                sequence: requests.len(),
            },
        },
    )
}

fn push_response_part(
    index: usize,
    timestamp: &str,
    part: &Value,
    include_deferred_content: bool,
    messages: &mut Vec<crate::domain::ConversationMessage>,
    events: &mut Vec<ConversationEvent>,
) {
    let kind = text_field(part, &["kind", "type"]);
    match kind.as_str() {
        "thinking" | "reasoning" => {
            let text = part_text(part);
            if !text.is_empty() {
                events.push(semantic_event(
                    index,
                    EventKind::Plan,
                    timestamp,
                    Some(EventActor::Assistant),
                    None,
                    Some(text),
                    part.clone(),
                ));
            }
        }
        "markdownContent" | "text" | "markdown" => {
            let text = part_text(part);
            if !text.is_empty() {
                push_projected_message(
                    index,
                    timestamp,
                    "assistant",
                    &Value::String(text),
                    part.clone(),
                    messages,
                    events,
                );
            }
        }
        "toolInvocationSerialized" | "tool" => {
            let name = text_field(part, &["toolId", "toolName", "name"]);
            let mut details = part.clone();
            if let Value::Object(object) = &mut details {
                if !name.is_empty() {
                    object.insert("name".to_string(), Value::String(name.clone()));
                }
                if let Some(id) = object.get("toolCallId").cloned() {
                    object.insert("id".to_string(), id);
                }
            }
            events.push(semantic_event(
                index,
                EventKind::ToolCall,
                timestamp,
                Some(EventActor::Assistant),
                (!name.is_empty()).then_some(name),
                part.get("invocationMessage")
                    .map(|value| part_text(&serde_json::json!({"content": value})))
                    .filter(|text| !text.is_empty()),
                normalize_tool_call_details(&details),
            ));
            if part.get("result").is_some() {
                let mut payload = part.clone();
                if let Value::Object(object) = &mut payload {
                    if let Some(result) = object.get("result").cloned() {
                        object.insert("content".to_string(), result);
                    }
                    if let Some(id) = object.get("toolCallId").cloned() {
                        object.insert("tool_use_id".to_string(), id);
                    }
                }
                events.push(tool_result_event(
                    index,
                    timestamp,
                    &normalize_tool_result_details(&payload),
                    include_deferred_content,
                ));
            }
        }
        _ => {}
    }
}

fn part_text(part: &Value) -> String {
    if let Some(text) = part.as_str() {
        return text.to_string();
    }
    if let Some(text) = part.pointer("/content/value").and_then(Value::as_str) {
        return text.to_string();
    }
    if let Some(text) = part.get("content").and_then(Value::as_str) {
        return text.to_string();
    }
    if let Some(text) = part.get("value").and_then(Value::as_str) {
        return text.to_string();
    }
    text_field(part, &["thinking", "text"])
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

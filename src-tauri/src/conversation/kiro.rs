//! Kiro CLI 会话正文：索引 `sessions/cli/<id>.jsonl`，侧车 json 提供标题和模型。

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::discover::{single_detail, single_index};
use super::normalize::{
    finish_source_conversation, normalize_tool_call_details, normalize_tool_result_details,
    push_projected_message, semantic_event, tool_result_event, update_time_bounds,
    CapabilityDegradationPrep, ConversationFinishPrep, NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{i64_field, kiro, text_field};
use crate::domain::{
    ConversationEvent, ConversationEventActor as EventActor, ConversationEventKind as EventKind,
    Source,
};
use crate::session_files;

pub(super) fn source_revision(path: &Path) -> Result<String, String> {
    Ok(format!(
        "{}:{}",
        super::regular_source_revision(path)?,
        crate::adapters::kiro::json_sidecar_fingerprint(path)
    ))
}

pub(super) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        for path in session_files::walk_files(root, "jsonl")? {
            if kiro::cli_sidecar(&path).is_some() {
                paths.push(path);
            }
        }
    }
    Ok(paths)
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
    let sidecar = kiro::cli_sidecar(path).ok_or_else(|| "缺少 Kiro 会话侧车".to_string())?;
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("读取原始文件失败：{error}"))?;
    let session_id = {
        let id = text_field(&sidecar, &["session_id", "sessionId"]);
        if id.is_empty() {
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            id
        }
    };
    let title = text_field(&sidecar, &["title"]);
    let project = text_field(&sidecar, &["cwd", "workspace"]);
    let model = text_field(
        &sidecar
            .pointer("/session_state/rts_model_state/model_info")
            .cloned()
            .unwrap_or(Value::Null),
        &["model_id", "modelId"],
    );
    let mut started_at = String::new();
    let mut ended_at = String::new();
    let mut messages = Vec::new();
    let mut events = Vec::new();
    let mut last_timestamp = String::new();
    let mut count = 0usize;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        count += 1;
        if let Some(timestamp) = record_timestamp(&record) {
            last_timestamp = timestamp;
        }
        update_time_bounds(&last_timestamp, &mut started_at, &mut ended_at);
        push_record(
            index,
            &record,
            &last_timestamp,
            include_deferred_content,
            &mut messages,
            &mut events,
        );
    }
    finish_source_conversation(
        Source::Kiro,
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
            degradation: CapabilityDegradationPrep::Inferred { sequence: count },
        },
    )
}

fn push_record(
    index: usize,
    record: &Value,
    timestamp: &str,
    include_deferred_content: bool,
    messages: &mut Vec<crate::domain::ConversationMessage>,
    events: &mut Vec<ConversationEvent>,
) {
    let kind = text_field(record, &["kind"]);
    let data = record.get("data").cloned().unwrap_or(Value::Null);
    match kind.as_str() {
        "Prompt" => {
            let text = content_text(data.get("content").unwrap_or(&Value::Null));
            if !text.is_empty() {
                push_projected_message(
                    index,
                    timestamp,
                    "user",
                    &Value::String(text),
                    data,
                    messages,
                    events,
                );
            }
        }
        "AssistantMessage" => push_assistant(index, &data, timestamp, messages, events),
        "ToolResults" => {
            let mut payload = data.clone();
            if let Value::Object(object) = &mut payload {
                if let Some(id) = object.get("toolUseId").cloned() {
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
        _ => {}
    }
}

fn push_assistant(
    index: usize,
    data: &Value,
    timestamp: &str,
    messages: &mut Vec<crate::domain::ConversationMessage>,
    events: &mut Vec<ConversationEvent>,
) {
    let content = data.get("content").cloned().unwrap_or(Value::Null);
    let parts = match &content {
        Value::Array(items) => items.clone(),
        other => vec![other.clone()],
    };
    let mut visible = Vec::new();
    for part in parts {
        let kind = text_field(&part, &["kind", "type"]);
        match kind.as_str() {
            "thinking" | "reasoning" => {
                let text = content_text(&part);
                if !text.is_empty() {
                    events.push(semantic_event(
                        index,
                        EventKind::Plan,
                        timestamp,
                        Some(EventActor::Assistant),
                        None,
                        Some(text),
                        part,
                    ));
                }
            }
            "toolUse" | "tool_use" => {
                let mut details = part.clone();
                if let Value::Object(object) = &mut details {
                    if let Some(Value::Object(mut fields)) = object.get("input").cloned() {
                        fields.remove("__tool_use_purpose");
                        object.insert("input".to_string(), Value::Object(fields));
                    }
                    if let Some(id) = object.get("toolUseId").cloned() {
                        object.insert("id".to_string(), id);
                    }
                }
                let name = text_field(&details, &["name"]);
                events.push(semantic_event(
                    index,
                    EventKind::ToolCall,
                    timestamp,
                    Some(EventActor::Assistant),
                    (!name.is_empty()).then_some(name),
                    details.get("input").map(Value::to_string),
                    normalize_tool_call_details(&details),
                ));
            }
            _ => {
                let text = content_text(&part);
                if !text.is_empty() {
                    visible.push(text);
                }
            }
        }
    }
    let visible = visible.join("\n");
    if !visible.is_empty() {
        push_projected_message(
            index,
            timestamp,
            "assistant",
            &Value::String(visible),
            data.clone(),
            messages,
            events,
        );
    }
}

fn content_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Object(_) => {
            if let Some(text) = value.get("data").and_then(Value::as_str) {
                return text.to_string();
            }
            text_field(value, &["text", "thinking"])
        }
        _ => String::new(),
    }
}

fn record_timestamp(record: &Value) -> Option<String> {
    let raw = i64_field(record, &["timestamp"]);
    let raw = if raw > 0 {
        raw
    } else {
        record
            .pointer("/data/meta/timestamp")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    };
    let parsed = crate::adapters::amp::rfc3339_from_unix(raw);
    (!parsed.is_empty()).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::source_revision;
    use crate::conversation::regular_source_revision;

    #[test]
    fn revision_changes_when_only_the_json_sidecar_changes() {
        let dir = tempfile::tempdir().unwrap();
        let jsonl = dir.path().join("sess-kiro.jsonl");
        let json = dir.path().join("sess-kiro.json");
        std::fs::write(&jsonl, "{\"type\":\"prompt\"}\n").unwrap();
        std::fs::write(&json, r#"{"title":"old"}"#).unwrap();
        let file_only = regular_source_revision(&jsonl).unwrap();
        let first = source_revision(&jsonl).unwrap();
        assert!(first.starts_with(&file_only));
        assert_ne!(first, file_only);
        std::fs::write(&json, r#"{"title":"renamed session title"}"#).unwrap();
        let second = source_revision(&jsonl).unwrap();
        assert_ne!(first, second);
        assert_eq!(regular_source_revision(&jsonl).unwrap(), file_only);
    }
}

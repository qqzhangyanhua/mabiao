use std::path::Path;

use serde_json::{json, Value};

use super::continue_dev::parse_history;
use super::discover::{single_detail, single_index};
use super::normalize::{
    content_text, finish_source_conversation, optional_text, push_projected_message, push_thinking,
    semantic_event, tool_result_event, update_time_bounds, CapabilityDegradationPrep,
    ConversationFinishPrep, NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{kiro, plain_session};
use crate::domain::{ConversationEventActor as Actor, ConversationEventKind as Kind, Source};

pub(super) fn index(path: &Path) -> Result<ConversationIndexBatch, ConversationIndexIssue> {
    single_index(path, parse)
}

pub(super) fn detail(path: &Path, id: &str, deferred: bool) -> Result<ParsedConversation, String> {
    single_detail(path, id, deferred, parse)
}

pub(super) fn revision(path: &Path) -> Result<String, String> {
    let main = super::regular_source_revision(path)?;
    Ok(format!("{main}|{}", kiro::sidecar_fingerprint(path, &[])))
}

fn parse(path: &Path, deferred: bool) -> Result<ParsedConversation, String> {
    if !kiro::is_event_log(path) {
        return parse_history(path, deferred, Source::Kiro);
    }
    let session = kiro::metadata(path)?;
    let mut started = plain_session::timestamp(&session.metadata["createdAt"]);
    let mut ended = plain_session::timestamp(&session.metadata["lastModifiedAt"]);
    let mut messages = Vec::new();
    let mut events = Vec::new();
    kiro::read_events(path, |sequence, event| {
        let time = plain_session::timestamp(&event["timestamp"]);
        update_time_bounds(&time, &mut started, &mut ended);
        let payload = &event["payload"];
        let content = &payload["content"];
        let kind = payload["type"].as_str().unwrap_or_default();
        let call_id = payload
            .get("toolCallId")
            .or_else(|| payload.get("toolUseId"))
            .unwrap_or(&Value::Null);
        match kind {
            "assistant" if payload["operationType"].as_str() == Some("Reasoning") => {
                push_thinking(sequence, &time, content, &mut events)
            }
            "user" | "assistant" => push_projected_message(
                sequence,
                &time,
                kind,
                content,
                Value::Null,
                &mut messages,
                &mut events,
            ),
            "tool_call" => {
                let name = optional_text(payload, &["toolName", "name"]);
                let arguments = payload.get("args").or_else(|| payload.get("input"));
                let details = json!({"call_id": call_id, "arguments": arguments});
                events.push(semantic_event(
                    sequence,
                    Kind::ToolCall,
                    &time,
                    Some(Actor::Assistant),
                    name,
                    arguments.map(Value::to_string),
                    details,
                ));
            }
            "tool_result" => {
                let details = json!({
                    "call_id": call_id,
                    "output": content_text(content),
                    "is_error": payload["success"] == false || payload["isError"] == true,
                });
                events.push(tool_result_event(sequence, &time, &details, deferred));
            }
            _ => {}
        }
    })?;
    let sequence = events.len();
    finish_source_conversation(
        Source::Kiro,
        path,
        session.id,
        session.title,
        session.project,
        session.model,
        started,
        ended,
        messages,
        events,
        true,
        ConversationFinishPrep {
            native_ids: NativeEventIdPrep::Assign,
            degradation: CapabilityDegradationPrep::Inferred { sequence },
        },
    )
}

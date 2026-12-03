use std::path::Path;

use serde_json::{json, Value};

use super::discover::{single_detail, single_index};
use super::normalize::{
    content_text, finish_source_conversation, first_text, optional_text, push_projected_message,
    push_thinking, semantic_event, tool_result_event, update_time_bounds,
    CapabilityDegradationPrep, ConversationFinishPrep, NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{copilot_chat, plain_session};
use crate::domain::{
    ConversationEvent, ConversationEventActor as Actor, ConversationEventKind as Kind, Source,
};

pub(super) fn index(path: &Path) -> Result<ConversationIndexBatch, ConversationIndexIssue> {
    let mut batch = single_index(path, parse)?;
    batch.conversations.retain(|session| {
        session
            .events
            .iter()
            .any(|event| event.kind != Kind::SystemStatus)
    });
    Ok(batch)
}

pub(super) fn detail(path: &Path, id: &str, deferred: bool) -> Result<ParsedConversation, String> {
    single_detail(path, id, deferred, parse)
}

pub(super) fn revision(path: &Path) -> Result<String, String> {
    let main = super::regular_source_revision(path)?;
    Ok(format!(
        "{main}|{}",
        copilot_chat::sidecar_fingerprint(path, &[])
    ))
}

fn parse(path: &Path, deferred: bool) -> Result<ParsedConversation, String> {
    let root = copilot_chat::read(path)?;
    let mut messages = Vec::new();
    let mut events = Vec::new();
    let mut started = plain_session::timestamp(&root["creationDate"]);
    let mut ended = started.clone();
    let mut model = String::new();
    for request in copilot_chat::requests(&root) {
        let time = plain_session::timestamp(&request["timestamp"]);
        let response_time = plain_session::timestamp(&request["responseTimestamp"]);
        update_time_bounds(&time, &mut started, &mut ended);
        update_time_bounds(&response_time, &mut started, &mut ended);
        let request_model = copilot_chat::request_model(request);
        if !request_model.is_empty() {
            model = request_model;
        }
        if request["hiddenFromTranscript"] == true {
            continue;
        }
        if request["requestHiddenFromTranscript"] != true {
            push_projected_message(
                events.len(),
                &time,
                "user",
                &request["message"],
                Value::Null,
                &mut messages,
                &mut events,
            );
        }
        let response_time = if response_time.is_empty() {
            &time
        } else {
            &response_time
        };
        let mut reply = request["response"].as_str().unwrap_or_default().to_owned();
        for part in request["response"].as_array().into_iter().flatten() {
            let kind = part["kind"].as_str().unwrap_or_default();
            if matches!(kind, "" | "markdownContent" | "markdownVuln") {
                reply.push_str(&markdown(part.get("content").unwrap_or(part)));
                continue;
            }
            if !reply.is_empty() {
                push_projected_message(
                    events.len(),
                    response_time,
                    "assistant",
                    &Value::String(std::mem::take(&mut reply)),
                    Value::Null,
                    &mut messages,
                    &mut events,
                );
            }
            match kind {
                "thinking" => {
                    push_thinking(events.len(), response_time, &part["value"], &mut events)
                }
                "toolInvocationSerialized" => push_tool(part, response_time, deferred, &mut events),
                _ => {}
            }
        }
        push_projected_message(
            events.len(),
            response_time,
            "assistant",
            &Value::String(reply),
            Value::Null,
            &mut messages,
            &mut events,
        );
    }
    if ended.is_empty() {
        ended = plain_session::file_modified(path)?;
    }
    let sequence = events.len();
    finish_source_conversation(
        Source::CopilotChat,
        path,
        first_text(&root, &["sessionId"]),
        first_text(&root, &["customTitle"]),
        copilot_chat::project(&root, path)?,
        model,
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

fn markdown(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| first_text(value, &["value"]))
}

fn push_tool(part: &Value, time: &str, deferred: bool, events: &mut Vec<ConversationEvent>) {
    let name = optional_text(part, &["toolId"]);
    let details =
        json!({"call_id": part["toolCallId"], "arguments": part["resultDetails"]["input"]});
    let invocation = markdown(&part["invocationMessage"]);
    events.push(semantic_event(
        events.len(),
        Kind::ToolCall,
        time,
        Some(Actor::Assistant),
        name.clone(),
        Some(invocation),
        details,
    ));
    if part["isComplete"] == true {
        let result = &part["resultDetails"]["output"];
        let mut output = match result.as_array() {
            Some(parts) => parts
                .iter()
                .map(|part| markdown(&part["value"]))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            None => content_text(result),
        };
        if output.is_empty() {
            output = markdown(&part["pastTenseMessage"]);
        }
        let details = json!({
            "call_id": part["toolCallId"], "name": name,
            "output": output, "is_error": !part["resultError"].is_null(),
        });
        events.push(tool_result_event(events.len(), time, &details, deferred));
    }
}

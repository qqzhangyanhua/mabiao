use std::{collections::HashSet, path::Path};

use serde_json::{json, Value};

use super::discover::{single_detail, single_index};
use super::normalize::{
    content_text, finish_source_conversation, first_text, optional_text, push_projected_message,
    push_thinking, semantic_event, tool_result_event, CapabilityDegradationPrep,
    ConversationFinishPrep, NativeEventIdPrep, ParsedConversation,
};
use super::{ConversationIndexBatch, ConversationIndexIssue};
use crate::adapters::{continue_dev, plain_session};
use crate::domain::{
    ConversationEvent, ConversationEventActor as Actor, ConversationEventKind as Kind, Source,
};

pub(super) fn index(path: &Path) -> Result<ConversationIndexBatch, ConversationIndexIssue> {
    single_index(path, parse)
}

pub(super) fn detail(path: &Path, id: &str, deferred: bool) -> Result<ParsedConversation, String> {
    single_detail(path, id, deferred, parse)
}

fn parse(path: &Path, deferred: bool) -> Result<ParsedConversation, String> {
    parse_history(path, deferred, Source::ContinueDev)
}

pub(super) fn parse_history(
    path: &Path,
    deferred: bool,
    source: Source,
) -> Result<ParsedConversation, String> {
    let session = continue_dev::read(path)?;
    let mut messages = Vec::new();
    let mut events = Vec::new();
    let result_ids: HashSet<_> = session
        .history
        .iter()
        .filter_map(|item| {
            let message = &item["message"];
            (message["role"].as_str() == Some("tool"))
                .then(|| message["toolCallId"].as_str())
                .flatten()
        })
        .collect();

    for (sequence, item) in session.history.iter().enumerate() {
        let message = &item["message"];
        let role = message["role"].as_str().unwrap_or_default();
        let content = &message["content"];
        // The session history stores order. Reasoning timestamps alone cannot date surrounding messages.
        let timestamp = "";
        match role {
            "user" | "assistant" => push_projected_message(
                sequence,
                timestamp,
                role,
                content,
                Value::Null,
                &mut messages,
                &mut events,
            ),
            "thinking" => push_thinking(sequence, timestamp, content, &mut events),
            "tool" => {
                let result =
                    json!({"call_id": message["toolCallId"], "output": content_text(content)});
                events.push(tool_result_event(sequence, timestamp, &result, deferred));
            }
            _ => {}
        }
        push_thinking(sequence, timestamp, &item["reasoning"]["text"], &mut events);
        if role == "assistant" {
            push_tools(
                sequence,
                message,
                &item["toolCallStates"],
                &result_ids,
                deferred,
                &mut events,
            );
        }
    }

    finish_source_conversation(
        source,
        path,
        session.id,
        session.title,
        session.project,
        session.model,
        plain_session::file_created(path),
        plain_session::file_modified(path)?,
        messages,
        events,
        true,
        ConversationFinishPrep {
            native_ids: NativeEventIdPrep::Assign,
            degradation: CapabilityDegradationPrep::Inferred {
                sequence: session.history.len(),
            },
        },
    )
}

fn push_tools(
    sequence: usize,
    message: &Value,
    states: &Value,
    result_ids: &HashSet<&str>,
    deferred: bool,
    events: &mut Vec<ConversationEvent>,
) {
    let mut seen = HashSet::new();
    for call in message["toolCalls"].as_array().into_iter().flatten().chain(
        states
            .as_array()
            .into_iter()
            .flatten()
            .map(|state| &state["toolCall"]),
    ) {
        let id = call["id"].as_str().unwrap_or_default();
        if !id.is_empty() && !seen.insert(id) {
            continue;
        }
        let name = optional_text(&call["function"], &["name"]);
        let arguments = optional_text(&call["function"], &["arguments"]);
        if name.is_none() {
            continue;
        }
        let details = json!({"call_id": id, "arguments": arguments});
        events.push(semantic_event(
            sequence,
            Kind::ToolCall,
            "",
            Some(Actor::Assistant),
            name,
            arguments,
            details,
        ));
    }
    for state in states.as_array().into_iter().flatten() {
        let id = first_text(state, &["toolCallId"]);
        if result_ids.contains(id.as_str()) || state["output"].is_null() {
            continue;
        }
        let details = json!({
            "call_id": id,
            "output": content_text(&state["output"]),
            "is_error": state["status"].as_str() == Some("errored"),
        });
        events.push(tool_result_event(sequence, "", &details, deferred));
    }
}

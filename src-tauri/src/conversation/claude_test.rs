use super::super::normalize::{tool_payload_failed, ParsedConversation};
use super::parse;
use crate::domain::{
    ConversationEvent, ConversationEventActor as EventActor, ConversationEventKind as EventKind,
};
use crate::test_support::fixture;
use serde_json::{json, Value};

#[test]
fn adapter_maps_redacted_thinking_as_plan() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("claude-redacted.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"type":"user","sessionId":"claude-redacted","timestamp":"2026-09-01T10:00:00Z","message":{"role":"user","content":"hello"}}"#,
            "\n",
            r#"{"type":"assistant","sessionId":"claude-redacted","timestamp":"2026-09-01T10:00:01Z","message":{"role":"assistant","model":"claude-sonnet-test","content":[{"type":"redacted_thinking"},{"type":"text","text":"done"}]}}"#,
            "\n",
        ),
    )
    .unwrap();

    let parsed = parse(&path, false).unwrap();
    assert_eq!(parsed.session.session_id, "claude-redacted");
    let redacted = parsed
        .events
        .iter()
        .find(|event| event.name.as_deref() == Some("redacted_thinking"))
        .unwrap();
    assert_eq!(redacted.kind, EventKind::Plan);
    assert!(parsed
        .events
        .iter()
        .all(|event| event.kind != EventKind::Unadapted));
}

#[test]
fn adapter_maps_failed_tool_result_as_error_with_tool_name() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("claude-tool-fail.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"type":"user","sessionId":"claude-tool-fail","timestamp":"2026-09-01T10:00:00Z","cwd":"/workspace","message":{"role":"user","content":"run"}}"#,
            "\n",
            r#"{"type":"assistant","sessionId":"claude-tool-fail","timestamp":"2026-09-01T10:00:01Z","message":{"role":"assistant","model":"claude-sonnet-test","content":[{"type":"tool_use","id":"tool-1","name":"Bash","input":{"command":"false"}}]}}"#,
            "\n",
            r#"{"type":"user","sessionId":"claude-tool-fail","timestamp":"2026-09-01T10:00:02Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tool-1","is_error":true,"content":"Exit code 1"}]}}"#,
            "\n",
            r#"{"type":"future_claude","payload":{"secret":"keep-unadapted"}}"#,
            "\n",
        ),
    )
    .unwrap();

    let parsed = parse(&path, false).unwrap();
    let failed = parsed
        .events
        .iter()
        .find(|event| event.kind == EventKind::Error)
        .unwrap();
    assert_eq!(failed.name.as_deref(), Some("Bash"));
    assert_eq!(failed.actor, Some(EventActor::Tool));
    assert_eq!(failed.text.as_deref(), Some("Exit code 1"));
    assert!(parsed.events.iter().any(|event| {
        event.kind == EventKind::Unadapted && event.name.as_deref() == Some("future_claude")
    }));
    assert!(parsed
        .events
        .iter()
        .all(|event| event.kind != EventKind::ToolResult));
}

#[test]
fn tool_payload_failed_covers_status_error_and_is_error_flag() {
    assert!(tool_payload_failed(
        &serde_json::json!({ "is_error": true })
    ));
    assert!(tool_payload_failed(
        &serde_json::json!({ "status": "error" })
    ));
    assert!(tool_payload_failed(
        &serde_json::json!({ "status": "failed" })
    ));
    assert!(!tool_payload_failed(
        &serde_json::json!({ "status": "completed" })
    ));
}

fn parse_claude(lines: &[Value]) -> ParsedConversation {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("session.jsonl");
    let mut content = String::new();
    for line in lines {
        content.push_str(&line.to_string());
        content.push('\n');
    }
    std::fs::write(&path, content).unwrap();
    parse(&path, false).unwrap()
}

fn user_line(session_id: &str, timestamp: &str, content: &str) -> Value {
    json!({
        "type": "user",
        "sessionId": session_id,
        "timestamp": timestamp,
        "cwd": "/workspace",
        "message": { "role": "user", "content": content }
    })
}

fn meta_user_line(session_id: &str, timestamp: &str, content: &str) -> Value {
    json!({
        "type": "user",
        "isMeta": true,
        "sessionId": session_id,
        "timestamp": timestamp,
        "cwd": "/workspace",
        "message": { "role": "user", "content": content }
    })
}

fn named_status<'a>(parsed: &'a ParsedConversation, name: &str) -> &'a ConversationEvent {
    parsed
        .events
        .iter()
        .find(|event| event.kind == EventKind::SystemStatus && event.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing system status `{name}`"))
}

fn user_texts(parsed: &ParsedConversation) -> Vec<&str> {
    parsed
        .messages
        .iter()
        .filter(|message| message.role == "user")
        .map(|message| message.text.as_str())
        .collect()
}

#[test]
fn adapter_names_system_subtype_compact_boundary() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("claude-compact.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"type":"user","sessionId":"claude-compact","timestamp":"2026-09-01T03:00:00Z","cwd":"/workspace","message":{"role":"user","content":"hi"}}"#,
            "\n",
            r#"{"type":"system","subtype":"compact_boundary","sessionId":"claude-compact","timestamp":"2026-09-01T03:04:05Z"}"#,
            "\n",
        ),
    )
    .unwrap();

    let parsed = parse(&path, false).unwrap();
    let boundary = named_status(&parsed, "compact_boundary");
    assert_eq!(
        boundary.occurred_at.as_deref(),
        Some("2026-09-01T03:04:05Z")
    );
}

fn user_event_texts(parsed: &ParsedConversation) -> Vec<&str> {
    parsed
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Message && event.actor == Some(EventActor::User))
        .filter_map(|event| event.text.as_deref())
        .collect()
}

const CAVEAT: &str = "<local-command-caveat>Caveat: The messages below were generated by the user while running local commands.</local-command-caveat>";
const CLEAR_COMMAND: &str =
    "<command-name>/clear</command-name>\n<command-message>clear</command-message>";
const COMPACT_COMMAND: &str =
    "<command-name>/compact</command-name>\n<command-message>compact</command-message>";

#[test]
fn adapter_skips_local_command_caveat_for_title_and_marks_system_status() {
    let parsed = parse_claude(&[
        user_line("claude-caveat", "2026-09-01T10:00:00Z", CAVEAT),
        user_line(
            "claude-caveat",
            "2026-09-01T10:00:01Z",
            "帮我看看工作区的改动",
        ),
    ]);

    assert_eq!(parsed.session.title, "帮我看看工作区的改动");
    assert_eq!(user_texts(&parsed), vec!["帮我看看工作区的改动"]);
    let status = named_status(&parsed, "caveat");
    assert_eq!(status.actor, None);
    assert_eq!(status.text.as_deref(), Some(CAVEAT));
}

#[test]
fn adapter_skips_command_name_for_title_but_keeps_user_message() {
    let parsed = parse_claude(&[
        user_line("claude-clear", "2026-09-01T10:00:00Z", CLEAR_COMMAND),
        user_line("claude-clear", "2026-09-01T10:00:01Z", COMPACT_COMMAND),
        user_line("claude-clear", "2026-09-01T10:00:02Z", "修登录"),
    ]);

    assert_eq!(parsed.session.title, "修登录");
    assert_eq!(
        user_texts(&parsed),
        vec![CLEAR_COMMAND, COMPACT_COMMAND, "修登录"]
    );
    assert_eq!(
        user_event_texts(&parsed),
        vec![CLEAR_COMMAND, COMPACT_COMMAND, "修登录"]
    );
    assert!(parsed
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Message && event.actor == Some(EventActor::User))
        .all(|event| event.name.is_none()));
}

#[test]
fn adapter_skips_is_meta_for_title_and_marks_system_status() {
    let parsed = parse_claude(&[
        meta_user_line("claude-meta", "2026-09-01T10:00:00Z", "系统残渣"),
        user_line("claude-meta", "2026-09-01T10:00:01Z", "真提问"),
    ]);

    assert_eq!(parsed.session.title, "真提问");
    assert_eq!(user_texts(&parsed), vec!["真提问"]);
    let status = named_status(&parsed, "meta");
    assert_eq!(status.actor, None);
    assert_eq!(status.text.as_deref(), Some("系统残渣"));
}

#[test]
fn adapter_uses_last_nonempty_custom_or_ai_title() {
    let parsed = parse_claude(&[
        user_line("claude-titles", "2026-09-01T10:00:00Z", "首条真提问"),
        json!({
            "type": "ai-title",
            "sessionId": "claude-titles",
            "aiTitle": "AI 起的名字"
        }),
        json!({
            "type": "custom-title",
            "sessionId": "claude-titles",
            "customTitle": ""
        }),
        json!({
            "type": "custom-title",
            "sessionId": "claude-titles",
            "customTitle": "后来改的名字"
        }),
    ]);

    assert_eq!(parsed.session.title, "后来改的名字");
    assert_eq!(
        named_status(&parsed, "ai-title").text.as_deref(),
        Some("AI 起的名字")
    );
    let custom_titles: Vec<_> = parsed
        .events
        .iter()
        .filter(|event| {
            event.kind == EventKind::SystemStatus && event.name.as_deref() == Some("custom-title")
        })
        .map(|event| event.text.as_deref())
        .collect();
    assert_eq!(custom_titles, vec![None, Some("后来改的名字")]);
}

#[test]
fn adapter_prefers_custom_title_over_first_real_user_message() {
    let parsed = parse_claude(&[
        user_line("claude-named", "2026-09-01T10:00:00Z", "fix something"),
        json!({
            "type": "custom-title",
            "sessionId": "claude-named",
            "customTitle": "fix-login-bug"
        }),
    ]);

    assert_eq!(parsed.session.title, "fix-login-bug");
    assert_eq!(user_texts(&parsed), vec!["fix something"]);
}

#[test]
fn adapter_uses_ai_title_when_custom_title_is_absent() {
    let parsed = parse_claude(&[
        user_line("claude-ai-title", "2026-09-01T10:00:00Z", "首条真提问"),
        json!({
            "type": "ai-title",
            "sessionId": "claude-ai-title",
            "aiTitle": "Understanding Claude Code Architecture"
        }),
    ]);

    assert_eq!(
        parsed.session.title,
        "Understanding Claude Code Architecture"
    );
}

#[test]
fn adapter_falls_back_to_session_id_when_no_qualifying_title() {
    let parsed = parse_claude(&[
        user_line("only-residue", "2026-09-01T10:00:00Z", CAVEAT),
        user_line("only-residue", "2026-09-01T10:00:01Z", CLEAR_COMMAND),
        meta_user_line("only-residue", "2026-09-01T10:00:02Z", "系统残渣"),
    ]);

    assert_eq!(parsed.session.title, "only-residue");
    assert_eq!(user_texts(&parsed), vec![CLEAR_COMMAND]);
}

#[test]
fn adapter_keeps_user_message_that_only_mentions_caveat_tag() {
    let parsed = parse_claude(&[user_line(
        "claude-mention",
        "2026-09-01T10:00:00Z",
        "请解释 <local-command-caveat> 是什么",
    )]);

    assert_eq!(parsed.session.title, "请解释 <local-command-caveat> 是什么");
    assert_eq!(
        user_texts(&parsed),
        vec!["请解释 <local-command-caveat> 是什么"]
    );
    assert!(parsed
        .events
        .iter()
        .all(|event| event.name.as_deref() != Some("caveat")));
}

#[test]
fn adapter_falls_back_to_session_id_when_peeled_prompt_is_empty() {
    let parsed = parse_claude(&[
        user_line("empty-prompt", "2026-09-01T10:00:00Z", CLEAR_COMMAND),
        user_line(
            "empty-prompt",
            "2026-09-01T10:00:01Z",
            "<user_query>  </user_query>",
        ),
    ]);

    assert_eq!(parsed.session.title, "empty-prompt");
}

#[test]
fn adapter_keeps_ordinary_first_user_message_as_title() {
    let parsed = parse_claude(&[user_line(
        "claude-plain",
        "2026-09-01T10:00:00Z",
        "Inspect the project",
    )]);

    assert_eq!(parsed.session.title, "Inspect the project");
    assert_eq!(user_texts(&parsed), vec!["Inspect the project"]);
    assert!(parsed
        .events
        .iter()
        .all(|event| !matches!(event.name.as_deref(), Some("caveat" | "meta"))));
}

#[test]
fn adapter_keeps_existing_claude_fixture_title() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("claude-conversation.jsonl");
    std::fs::write(&path, fixture("claude-conversation.jsonl")).unwrap();
    let parsed = parse(&path, false).unwrap();
    assert_eq!(parsed.session.title, "Inspect the project");
}

fn chained(mut line: Value, uuid: &str, parent: Option<&str>) -> Value {
    line["uuid"] = json!(uuid);
    line["parentUuid"] = parent.map_or(Value::Null, |parent| json!(parent));
    line
}

#[test]
fn lineage_follows_main_chain_and_skips_sidechain_lines() {
    let mut sidechain = chained(
        user_line("s", "2026-09-01T10:00:02Z", "subagent prompt"),
        "side-1",
        Some("u1"),
    );
    sidechain["isSidechain"] = json!(true);
    let parsed = parse_claude(&[
        chained(user_line("s", "2026-09-01T10:00:00Z", "hello"), "u1", None),
        sidechain,
        chained(
            user_line("s", "2026-09-01T10:00:03Z", "again"),
            "u2",
            Some("u1"),
        ),
    ]);

    assert_eq!(
        parsed.lineage.chain,
        vec![
            super::super::lineage::node_key("u1"),
            super::super::lineage::node_key("u2"),
        ]
    );
    assert!(parsed.lineage.links.is_empty());
    assert_eq!(parsed.lineage.times.len(), 2);
}

#[test]
fn lineage_records_compaction_logical_parent_outside_the_file() {
    let boundary = json!({
        "type": "system",
        "subtype": "compact_boundary",
        "sessionId": "s",
        "timestamp": "2026-09-01T11:00:00Z",
        "uuid": "c1",
        "parentUuid": null,
        "logicalParentUuid": "old-tail",
        "content": "Conversation compacted"
    });
    let parsed = parse_claude(&[
        boundary,
        chained(
            user_line("s", "2026-09-01T11:00:01Z", "go on"),
            "c2",
            Some("c1"),
        ),
    ]);

    assert_eq!(parsed.lineage.root(), super::super::lineage::node_key("c2"));
    assert_eq!(
        parsed.lineage.links,
        vec![super::super::lineage::node_key("old-tail")]
    );
}

fn user_message_origin<'a>(parsed: &'a ParsedConversation, text: &str) -> Option<&'a str> {
    parsed
        .events
        .iter()
        .find(|event| {
            event.kind == EventKind::Message
                && event.actor == Some(EventActor::User)
                && event.text.as_deref() == Some(text)
        })
        .unwrap_or_else(|| panic!("missing user message `{text}`"))
        .prompt_origin
        .as_deref()
}

#[test]
fn programmatic_prompts_are_marked_and_human_prompts_are_not() {
    let parsed = parse_claude(&[
        user_line(
            "s",
            "2026-09-01T10:00:00Z",
            "please fix the <system-reminder> parser",
        ),
        user_line(
            "s",
            "2026-09-01T10:00:01Z",
            "<system-reminder>\nTodo list changed\n</system-reminder>",
        ),
        user_line(
            "s",
            "2026-09-01T10:00:02Z",
            "<task-notification>\n<task-id>b1</task-id>\n</task-notification>",
        ),
        user_line(
            "s",
            "2026-09-01T10:00:03Z",
            "<local-command-stdout>ok</local-command-stdout>",
        ),
        user_line(
            "s",
            "2026-09-01T10:00:04Z",
            "<command-name>/review</command-name>",
        ),
        meta_user_line("s", "2026-09-01T10:00:04Z", "Caveat: generated by hooks"),
    ]);

    assert_eq!(
        user_message_origin(&parsed, "please fix the <system-reminder> parser"),
        None
    );
    assert_eq!(
        user_message_origin(&parsed, "<command-name>/review</command-name>"),
        None
    );
    assert_eq!(
        user_message_origin(
            &parsed,
            "<system-reminder>\nTodo list changed\n</system-reminder>"
        ),
        Some("system_reminder")
    );
    assert_eq!(
        user_message_origin(
            &parsed,
            "<task-notification>\n<task-id>b1</task-id>\n</task-notification>"
        ),
        Some("task_notification")
    );
    assert_eq!(
        user_message_origin(&parsed, "<local-command-stdout>ok</local-command-stdout>"),
        Some("command_output")
    );
    assert_eq!(
        named_status(&parsed, "meta").prompt_origin.as_deref(),
        Some("meta")
    );
    assert_eq!(
        user_texts(&parsed).first().copied(),
        Some("please fix the <system-reminder> parser")
    );
    assert_eq!(
        parsed.session.title,
        "please fix the <system-reminder> parser"
    );
}

#[test]
fn sdk_entrypoint_alone_does_not_mark_human_prompts() {
    // SDK 入口只说明经哪条通道接入，人在 SDK 宿主里敲的话仍是人的提问；
    // 同一会话里带明确事件级证据的注入照样标注。
    let sdk = |line: Value| {
        let mut line = line;
        line["entrypoint"] = json!("sdk-ts");
        line
    };
    let parsed = parse_claude(&[
        sdk(user_line(
            "s",
            "2026-09-01T10:00:00Z",
            "Summarize yesterday's failures",
        )),
        sdk(user_line(
            "s",
            "2026-09-01T10:00:01Z",
            "<system-reminder>\nTodo list changed\n</system-reminder>",
        )),
        sdk(meta_user_line(
            "s",
            "2026-09-01T10:00:02Z",
            "Caveat: generated by hooks",
        )),
        sdk(user_line("s", "2026-09-01T10:00:03Z", "Now open a ticket")),
    ]);

    assert_eq!(
        user_message_origin(&parsed, "Summarize yesterday's failures"),
        None
    );
    assert_eq!(user_message_origin(&parsed, "Now open a ticket"), None);
    assert_eq!(
        user_message_origin(
            &parsed,
            "<system-reminder>\nTodo list changed\n</system-reminder>"
        ),
        Some("system_reminder")
    );
    assert_eq!(
        named_status(&parsed, "meta").prompt_origin.as_deref(),
        Some("meta")
    );
    assert_eq!(parsed.session.title, "Summarize yesterday's failures");
}

#[test]
fn interactive_entrypoint_prompts_stay_human() {
    let mut line = user_line("s", "2026-09-01T10:00:00Z", "hello from the terminal");
    line["entrypoint"] = json!("cli");
    let parsed = parse_claude(&[line]);

    assert_eq!(
        user_message_origin(&parsed, "hello from the terminal"),
        None
    );
}

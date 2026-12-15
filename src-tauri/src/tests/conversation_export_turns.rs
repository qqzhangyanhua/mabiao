use std::fs;
use std::path::Path;

use crate::conversation;
use crate::domain::{ConversationEventAnchor, ConversationExportFormat};
use crate::store;

fn seed_claude_rich_session(home: &Path) -> std::path::PathBuf {
    let dir = home.join(".claude/projects/demo-export");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("claude-dual-export.jsonl");
    let tool_input_with_3_ticks = "```rust\nfn main() {}\n```";
    let tool_output_with_4_ticks = "````md\n```ts\nconst x = 1;\n```\n````";
    let lines = [
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u1",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:00Z",
            "message": {
                "role": "user",
                "content": "请检查 src/main.rs 并解释这段 Markdown"
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u-rem",
            "parentUuid": "u1",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:01Z",
            "message": {
                "role": "user",
                "content": "<system-reminder>auto injected context</system-reminder>"
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u-task",
            "parentUuid": "u-rem",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:02Z",
            "message": {
                "role": "user",
                "content": "<task-notification>background task done</task-notification>"
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u-cmd",
            "parentUuid": "u-task",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:03Z",
            "message": {
                "role": "user",
                "content": "<local-command-stdout>cmd stdout residue</local-command-stdout>"
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u-meta",
            "parentUuid": "u-cmd",
            "isMeta": true,
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:04Z",
            "message": {
                "role": "user",
                "content": "meta residue hidden"
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-dual-export",
            "uuid": "a1",
            "parentUuid": "u-meta",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:05Z",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "thinking", "thinking": "先阅读 main.rs 的入口逻辑。" },
                    { "type": "redacted_thinking" },
                    {
                        "type": "tool_use",
                        "id": "call-1",
                        "name": "read_file",
                        "input": { "path": "src/main.rs", "snippet": tool_input_with_3_ticks }
                    }
                ]
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "tr1",
            "parentUuid": "a1",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:06Z",
            "message": {
                "role": "user",
                "content": [
                    {
                        "type": "tool_result",
                        "tool_use_id": "call-1",
                        "content": tool_output_with_4_ticks
                    }
                ]
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-dual-export",
            "uuid": "a2",
            "parentUuid": "tr1",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:07Z",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    {
                        "type": "tool_use",
                        "id": "call-2",
                        "name": "run_shell",
                        "input": { "cmd": "cargo test" }
                    }
                ]
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "tr2",
            "parentUuid": "a2",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:08Z",
            "message": {
                "role": "user",
                "content": [
                    {
                        "type": "tool_result",
                        "tool_use_id": "call-2",
                        "is_error": true,
                        "content": "exit code 1: failed test"
                    }
                ]
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-dual-export",
            "uuid": "a3",
            "parentUuid": "tr2",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:00:09Z",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "text", "text": "已检查完成，核心改动如下。" }
                ]
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-dual-export",
            "uuid": "u2",
            "parentUuid": "a3",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:01:00Z",
            "message": {
                "role": "user",
                "content": "再补充一个测试"
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-dual-export",
            "uuid": "a4",
            "parentUuid": "u2",
            "cwd": "/Users/alice/repos/mabiao",
            "timestamp": "2026-12-06T09:01:05Z",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "text", "text": "已补充单元测试。" }
                ]
            }
        }),
    ];
    let body = lines
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&file, body).unwrap();
    file
}

fn seed_codex_indexed_session(home: &Path) -> std::path::PathBuf {
    let dir = home.join(".codex/sessions/2026/12/06");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rollout-2026-12-06T09-00-00-codex-dual.jsonl");
    let lines = [
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:00Z",
            "type": "session_meta",
            "payload": {
                "id": "codex-dual",
                "cwd": "/Users/alice/repos/mabiao",
                "model": "gpt-5.4"
            }
        }),
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:01Z",
            "type": "event_msg",
            "payload": {
                "type": "user_message",
                "message": "帮我重构导出模块"
            }
        }),
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:02Z",
            "type": "response_item",
            "payload": {
                "type": "reasoning",
                "summary": [{ "type": "summary_text", "text": "先确认围栏长度。" }]
            }
        }),
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:03Z",
            "type": "response_item",
            "payload": {
                "type": "function_call",
                "name": "exec_command",
                "call_id": "call-c1",
                "arguments": "{\"cmd\":\"printf '```code```'\"}"
            }
        }),
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:04Z",
            "type": "response_item",
            "payload": {
                "type": "function_call_output",
                "call_id": "call-c1",
                "output": "```code```\nDONE"
            }
        }),
        serde_json::json!({
            "timestamp": "2026-12-06T09:00:05Z",
            "type": "event_msg",
            "payload": {
                "type": "agent_message",
                "message": "导出模块已重构完成。"
            }
        }),
    ];
    let body = lines
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&file, body).unwrap();
    file
}

#[test]
fn full_markdown_export_folds_thinking_and_tools_with_dynamic_fences_and_atomic_no_replace() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_claude_rich_session(home);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let exported = conversation::build_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::Markdown,
    )
    .unwrap();
    let parsed = conversation::parsed_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::Markdown,
    )
    .unwrap();
    assert_eq!(exported, parsed);
    assert!(exported.default_name.ends_with(".md"));
    assert!(!exported.default_name.ends_with("-messages.md"));

    let text = String::from_utf8(exported.content.clone()).unwrap();
    // Human and assistant messages are visible directly
    assert!(text.contains("请检查 src/main.rs 并解释这段 Markdown"));
    assert!(text.contains("已检查完成，核心改动如下。"));
    // Thinking, tool_call, tool_result, and failed tool error are folded inside <details>
    assert!(text.contains("<details>"));
    assert!(text.contains("先阅读 main.rs 的入口逻辑。"));
    assert!(text.contains("read_file"));
    assert!(text.contains("exit code 1: failed test"));
    assert!(
        text.contains("<summary>思考"),
        "thinking block should be folded in details: {text}"
    );
    assert!(
        text.contains("<summary>工具调用：read_file"),
        "tool call should be folded in details: {text}"
    );
    assert!(
        text.contains("<summary>工具结果：read_file"),
        "tool result should be folded in details: {text}"
    );
    assert!(
        text.contains("<summary>工具错误：run_shell"),
        "failed tool result should be folded in details: {text}"
    );

    // Dynamic fences must exceed inner backtick runs (``` -> ````, ```` -> `````)
    assert!(
        text.contains("````json\n") || text.contains("````\n"),
        "3-backtick tool call content must use >=4-backtick fence: {text}"
    );
    assert!(
        text.contains("`````\n````md\n```ts\nconst x = 1;\n```\n````\n`````"),
        "4-backtick tool result content must use 5-backtick fence: {text}"
    );

    // Controlled export entry writes atomically and refuses to overwrite an existing file
    let out = home.join("full-export.md");
    conversation::write_conversation_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::Markdown,
        &out,
        None,
    )
    .unwrap();
    assert_eq!(fs::read(&out).unwrap(), exported.content);

    let err = conversation::write_conversation_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::Markdown,
        &out,
        None,
    )
    .unwrap_err();
    assert!(err.contains("已存在"), "{err}");
    assert_eq!(fs::read(&out).unwrap(), exported.content);
}

#[test]
fn messages_only_markdown_export_keeps_human_and_assistant_prose_only_and_writes_no_replace() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_claude_rich_session(home);
    seed_codex_indexed_session(home);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();
    conversation::refresh_codex(&conn, home).unwrap();

    // 1. Claude session with #514 prompt_origin markers, thinking, and tools
    let claude = conversation::build_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::MarkdownMessages,
    )
    .unwrap();
    let claude_parsed = conversation::parsed_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::MarkdownMessages,
    )
    .unwrap();
    assert_eq!(claude, claude_parsed);
    assert!(claude.default_name.ends_with("-messages.md"));

    let text = String::from_utf8(claude.content.clone()).unwrap();
    assert!(text.contains("请检查 src/main.rs 并解释这段 Markdown"));
    assert!(text.contains("已检查完成，核心改动如下。"));
    assert!(text.contains("再补充一个测试"));
    assert!(text.contains("已补充单元测试。"));

    // Programmatic #514 prompts, thinking, tools, errors, and <details> must all be excluded
    assert!(!text.contains("auto injected context"), "{text}");
    assert!(!text.contains("background task done"), "{text}");
    assert!(!text.contains("cmd stdout residue"), "{text}");
    assert!(!text.contains("meta residue hidden"), "{text}");
    assert!(!text.contains("先阅读 main.rs 的入口逻辑。"), "{text}");
    assert!(!text.contains("read_file"), "{text}");
    assert!(!text.contains("run_shell"), "{text}");
    assert!(!text.contains("exit code 1: failed test"), "{text}");
    assert!(!text.contains("<details>"), "{text}");

    // Controlled no-replace export for messages-only tier
    let out = home.join("messages-only.md");
    conversation::write_conversation_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::MarkdownMessages,
        &out,
        None,
    )
    .unwrap();
    assert_eq!(fs::read(&out).unwrap(), claude.content);
    let err = conversation::write_conversation_export(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationExportFormat::MarkdownMessages,
        &out,
        None,
    )
    .unwrap_err();
    assert!(err.contains("已存在"), "{err}");

    // 2. Indexed Codex session streaming path must match parsed fallback byte-for-byte
    let codex_streamed = conversation::build_export(
        &conn,
        home,
        "codex",
        "codex-dual",
        ConversationExportFormat::MarkdownMessages,
    )
    .unwrap();
    let codex_parsed = conversation::parsed_export(
        &conn,
        home,
        "codex",
        "codex-dual",
        ConversationExportFormat::MarkdownMessages,
    )
    .unwrap();
    assert_eq!(codex_streamed, codex_parsed);
    let codex_text = String::from_utf8(codex_streamed.content).unwrap();
    assert!(codex_text.contains("帮我重构导出模块"));
    assert!(codex_text.contains("导出模块已重构完成。"));
    assert!(!codex_text.contains("先确认围栏长度。"), "{codex_text}");
    assert!(!codex_text.contains("exec_command"), "{codex_text}");
    assert!(!codex_text.contains("<details>"), "{codex_text}");
}

#[test]
fn detail_turn_anchors_exclude_programmatic_prompts_and_tool_shadows_in_indexed_and_fallback_paths()
{
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_claude_rich_session(home);
    let conn = store::open_memory().unwrap();
    conversation::refresh_claude(&conn, home).unwrap();

    let indexed = conversation::load_detail(&conn, home, "claude", "claude-dual-export").unwrap();
    assert_eq!(
        indexed.turn_anchors.len(),
        2,
        "only the 2 real human prompts should be anchors: {:?}",
        indexed.turn_anchors
    );
    assert!(indexed.turn_anchors[0].sequence < indexed.turn_anchors[1].sequence);

    // Verify each anchor actually points to the corresponding human question via paginated event load
    let first_page = conversation::load_events(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationEventAnchor::Around {
            sequence: indexed.turn_anchors[0].sequence,
        },
        10,
    )
    .unwrap();
    assert_eq!(
        first_page.events[0].event_id,
        indexed.turn_anchors[0].event_id
    );
    assert!(first_page.events[0]
        .text
        .as_deref()
        .unwrap_or("")
        .contains("请检查 src/main.rs"));

    let second_page = conversation::load_events(
        &conn,
        home,
        "claude",
        "claude-dual-export",
        ConversationEventAnchor::Around {
            sequence: indexed.turn_anchors[1].sequence,
        },
        10,
    )
    .unwrap();
    assert_eq!(
        second_page.events[0].event_id,
        indexed.turn_anchors[1].event_id
    );
    assert_eq!(
        second_page.events[0].text.as_deref(),
        Some("再补充一个测试")
    );

    // Mark session unready (ADR 0027 fallback path) and assert identical turn anchors
    conn.execute(
        "DELETE FROM conversation_events WHERE source = 'claude' AND session_id = 'claude-dual-export'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE conversation_sessions SET event_index_dirty = 1 WHERE source = 'claude' AND session_id = 'claude-dual-export'",
        [],
    )
    .unwrap();
    let fallback = conversation::load_detail(&conn, home, "claude", "claude-dual-export").unwrap();
    assert_eq!(fallback.turn_anchors, indexed.turn_anchors);
}

#[test]
fn detail_turn_anchors_cover_all_human_turns_across_multi_page_codex_session() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = home.join(".codex/sessions/2026/12/06");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rollout-2026-12-06T10-00-00-long-turns.jsonl");
    let mut lines = vec![serde_json::json!({
        "timestamp": "2026-12-06T10:00:00Z",
        "type": "session_meta",
        "payload": {
            "id": "long-turns",
            "cwd": "/Users/alice/repos/mabiao",
            "model": "gpt-5.4"
        }
    })];
    // 30 human turns × 9 events/turn = 270 events (> MAX_PAGE_SIZE = 200)
    let mut second = 1u32;
    for turn in 1..=30 {
        let ts = |s: u32| format!("2026-12-06T10:{:02}:{:02}Z", s / 60, s % 60);
        lines.push(serde_json::json!({
            "timestamp": ts(second),
            "type": "event_msg",
            "payload": { "type": "user_message", "message": format!("Human turn {turn}") }
        }));
        second += 1;
        for step in 0..4 {
            let call_id = format!("call-{turn}-{step}");
            lines.push(serde_json::json!({
                "timestamp": ts(second),
                "type": "response_item",
                "payload": {
                    "type": "function_call",
                    "name": "read_file",
                    "call_id": call_id,
                    "arguments": "{\"path\":\"src/lib.rs\"}"
                }
            }));
            second += 1;
            lines.push(serde_json::json!({
                "timestamp": ts(second),
                "type": "response_item",
                "payload": {
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": "ok"
                }
            }));
            second += 1;
        }
        lines.push(serde_json::json!({
            "timestamp": ts(second),
            "type": "event_msg",
            "payload": { "type": "agent_message", "message": format!("Reply {turn}") }
        }));
        second += 1;
    }
    let body = lines
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&file, body).unwrap();

    let conn = store::open_memory().unwrap();
    conversation::refresh_codex(&conn, home).unwrap();

    let indexed = conversation::load_detail(&conn, home, "codex", "long-turns").unwrap();
    assert!(
        indexed.event_count > 200,
        "session must span multiple pages"
    );
    assert_eq!(indexed.turn_anchors.len(), 30);

    // Jumping to turn 1 lands on "Human turn 1" even though default initial page is the last 200 events
    let page1 = conversation::load_events(
        &conn,
        home,
        "codex",
        "long-turns",
        ConversationEventAnchor::Around {
            sequence: indexed.turn_anchors[0].sequence,
        },
        200,
    )
    .unwrap();
    assert_eq!(page1.events[0].event_id, indexed.turn_anchors[0].event_id);
    assert_eq!(page1.events[0].text.as_deref(), Some("Human turn 1"));
    assert!(page1.has_more_after);

    // Unready fallback returns the exact same 30 anchors
    conn.execute(
        "DELETE FROM conversation_events WHERE source = 'codex' AND session_id = 'long-turns'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE conversation_sessions SET event_index_dirty = 1 WHERE source = 'codex' AND session_id = 'long-turns'",
        [],
    )
    .unwrap();
    let fallback = conversation::load_detail(&conn, home, "codex", "long-turns").unwrap();
    assert_eq!(fallback.turn_anchors, indexed.turn_anchors);
}

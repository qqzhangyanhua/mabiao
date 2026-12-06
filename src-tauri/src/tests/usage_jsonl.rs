use crate::conversation::parse_conversation_file;
use crate::domain::Source;
use crate::ingest;
use crate::store;
use crate::usage_json;

#[test]
fn short_json_and_escapes_round_trip_and_bad_tails_still_fail() {
    let short = r#"{"a":"b\"c"}"#;
    assert!(usage_json::truncate_oversized_strings(short)
        .unwrap()
        .is_none());
    assert_eq!(
        usage_json::value_from_usage_line(short).unwrap()["a"],
        "b\"c"
    );

    let kept = format!(r#"{{"a":"{}你"}}"#, "B".repeat(4093));
    assert!(usage_json::truncate_oversized_strings(&kept)
        .unwrap()
        .is_none());

    let cut = format!(r#"{{"a":"{}你{}"}}"#, "B".repeat(4093), "B".repeat(80));
    let truncated = usage_json::truncate_oversized_strings(&cut)
        .unwrap()
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&truncated).unwrap();
    assert_eq!(
        value["a"].as_str().unwrap(),
        format!("{}你", "B".repeat(4093))
    );

    let dropped = format!(r#"{{"a":"{}你"}}"#, "B".repeat(4094));
    let truncated = usage_json::truncate_oversized_strings(&dropped)
        .unwrap()
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&truncated).unwrap();
    assert_eq!(value["a"].as_str().unwrap(), "B".repeat(4094));

    let bad_escape = format!(r#"{{"a":"{}\q"}}"#, "B".repeat(5000));
    assert!(usage_json::truncate_oversized_strings(&bad_escape).is_err());
    let bad_control = format!("{{\"a\":\"{}\u{0001}\"}}", "B".repeat(5000));
    assert!(usage_json::truncate_oversized_strings(&bad_control).is_err());
}

#[test]
fn usage_truncates_huge_strings_while_conversation_keeps_body_tool_and_path() {
    let body = format!("甲{}", "B".repeat(64 * 1024));
    let tool = "T".repeat(64 * 1024);
    let path = format!("/work/{}", "p".repeat(5000));
    let blob = format!("data:image/png;base64,{}", "A".repeat(64 * 1024));
    let user = serde_json::json!({
        "type": "user",
        "sessionId": "sess-big",
        "timestamp": "2026-04-01T10:00:00.000Z",
        "cwd": "/work/demo",
        "message": {
            "role": "user",
            "content": [
                {"type": "text", "text": body},
                {"type": "image", "file_path": path, "data": blob},
                {"type": "tool_result", "name": "Read", "output": tool}
            ]
        }
    });
    let assistant = serde_json::json!({
        "type": "assistant",
        "sessionId": "sess-big",
        "timestamp": "2026-04-01T10:00:08.000Z",
        "cwd": "/work/demo",
        "message": {
            "id": "msg-1",
            "role": "assistant",
            "model": "claude-sonnet-5",
            "content": [{"type": "text", "text": "ok"}],
            "usage": {
                "input_tokens": 11,
                "output_tokens": 22,
                "cache_read_input_tokens": 33,
                "cache_creation_input_tokens": 44
            }
        }
    });
    let raw_user = serde_json::to_string(&user).unwrap();
    let file_body = format!(
        "{raw_user}\n{}\n",
        serde_json::to_string(&assistant).unwrap()
    );

    let home = tempfile::tempdir().unwrap();
    let session = home
        .path()
        .join(".claude/projects/work-demo/sess-big.jsonl");
    std::fs::create_dir_all(session.parent().unwrap()).unwrap();
    std::fs::write(&session, &file_body).unwrap();

    let usage_lines: Vec<String> = usage_json::open_usage_jsonl_lines(&session).collect();
    assert!(usage_lines[0].len() < raw_user.len());
    let parsed = usage_json::value_from_usage_line(&usage_lines[0]).unwrap();
    assert_eq!(
        parsed["message"]["content"][1]["data"]
            .as_str()
            .unwrap()
            .len(),
        4096
    );
    assert!(
        parsed["message"]["content"][1]["file_path"]
            .as_str()
            .unwrap()
            .len()
            <= 4096
    );

    let raw_lines: Vec<String> = crate::session_files::open_jsonl_lines(&session).collect();
    assert!(raw_lines[0].contains(&path));

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_usage(&conn, home.path()).unwrap();
    assert_eq!(report.files_failed, 0);
    let records: Vec<_> = store::load_all(&conn)
        .unwrap()
        .into_iter()
        .filter(|record| record.source == Source::Claude)
        .collect();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.model, "claude-sonnet-5");
    assert_eq!(record.session_id, "sess-big");
    assert_eq!(record.input_tokens, 11);
    assert_eq!(record.output_tokens, 22);
    assert_eq!(record.cache_read_tokens, 33);
    assert_eq!(record.cache_creation_tokens, 44);
    assert_eq!(record.total_tokens, 110);
    assert_eq!(record.native_cost, None);

    let conversation = parse_conversation_file(Source::Claude, &session, "sess-big", true).unwrap();
    let user_message = conversation
        .messages
        .iter()
        .find(|message| message.role == "user")
        .unwrap();
    assert!(user_message.text.contains(&body));
    assert!(user_message.text.contains(&tool));
    let tool_event = conversation
        .events
        .iter()
        .find(|event| event.kind == crate::domain::ConversationEventKind::ToolResult)
        .unwrap();
    assert_eq!(tool_event.text.as_deref(), Some(tool.as_str()));
    let attachment = conversation
        .events
        .iter()
        .flat_map(|event| event.attachments.iter())
        .find(|attachment| attachment.kind == crate::domain::ConversationAttachmentKind::Image)
        .unwrap();
    assert_eq!(attachment.original_path, path);
}

use std::path::{Path, PathBuf};

use crate::adapters::{cline_ide, continue_dev, copilot_chat, kiro};
use crate::domain::Source;
use crate::scan_paths::ScanEnv;
use crate::test_support::*;

fn write_cline_ide_task(home: &Path) -> PathBuf {
    let dir =
        home.join(".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks/task-cline-ide-1");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ui_messages.json"),
        fixture("cline_ide.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("api_conversation_history.json"),
        fixture("cline_ide.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("history_item.json"),
        fixture("cline_ide.history_item.json"),
    )
    .unwrap();
    dir.join("ui_messages.json")
}

#[test]
fn cline_ide_adapter_reuses_extension_task_token_split() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_cline_ide_task(dir.path());
    let records = cline_ide::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::ClineIde);
    assert_eq!(records[0].model, "anthropic/claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].project, "/work/cline-ide");
    assert_eq!(records[0].session_id, "task-cline-ide-1");
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 400);
    assert_eq!(records[0].cache_creation_tokens, 100);
    assert_eq!(records[0].total_tokens, 1580);
    assert_eq!(records[0].native_cost, Some(0.012));
    assert!(records[0].ttft_ms.is_none());
    assert!(records[0].decode_ms.is_none());
    assert!(records[0].occurred_at.starts_with("2025-10-09T08:53:21"));
    assert_eq!(records[1].model, "openai/gpt-4.1");
    assert_eq!(records[1].input_tokens, 200);
    assert_eq!(records[1].output_tokens, 40);
    assert_eq!(records[1].total_tokens, 240);
    assert_eq!(records[1].native_cost, Some(0.003));
    let summed: i64 = records.iter().map(|row| row.total_tokens).sum();
    assert_eq!(summed, 1820);
    assert_ne!(summed, 1500 + 80 + 400 + 100 + 200 + 40);
    assert_eq!(crate::store::ADAPTER_VERSION, 44);
}

#[test]
fn cline_ide_scan_dirs_cover_editors_and_env_override() {
    let home = Path::new("/home/example");
    let dirs = ScanEnv::new(home).usage_scan_dirs(Source::ClineIde);
    assert!(
        dirs.contains(&home.join(".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks"))
    );
    assert!(dirs.contains(&home.join(
        "Library/Application Support/Cursor/User/globalStorage/saoudrizwan.claude-dev/tasks"
    )));
    assert!(dirs.contains(
        &home.join("AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/tasks")
    ));
    let env = ScanEnv::new(home).with_env_override(
        "CLINE_IDE_TASKS_DIR",
        vec![PathBuf::from("/custom/cline-tasks")],
    );
    assert_eq!(
        env.usage_scan_dirs(Source::ClineIde),
        vec![PathBuf::from("/custom/cline-tasks")]
    );
}

#[test]
fn continue_adapter_splits_cache_and_ignores_session_total() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-continue-1.json");
    std::fs::write(&path, fixture("continue.session.json")).unwrap();
    let records = continue_dev::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::ContinueDev);
    assert_eq!(records[0].session_id, "sess-continue-1");
    assert_eq!(records[0].project, "/work/continue");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 450);
    assert_eq!(records[0].output_tokens, 30);
    assert_eq!(records[0].reasoning_tokens, 10);
    assert_eq!(records[0].cache_read_tokens, 300);
    assert_eq!(records[0].cache_creation_tokens, 50);
    assert_eq!(records[0].total_tokens, 840);
    assert_eq!(records[0].native_cost, None);
    assert!(records[0].ttft_ms.is_none());
    assert!(records[0].decode_ms.is_none());
    assert!(records[0].occurred_at.starts_with("2026-08-23T00:00:01"));
    assert_eq!(records[1].model, "gpt-4.1");
    assert_eq!(records[1].provider, "openai");
    assert_eq!(records[1].input_tokens, 200);
    assert_eq!(records[1].output_tokens, 20);
    assert_eq!(records[1].total_tokens, 220);
    assert!(records[1].occurred_at.starts_with("2026-08-23T00:00:05"));
    assert_eq!(
        records.iter().map(|row| row.total_tokens).sum::<i64>(),
        1060
    );
}

#[test]
fn continue_session_usage_is_fallback_when_turns_have_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-fallback.json");
    std::fs::write(
        &path,
        r#"{
          "sessionId": "sess-fallback",
          "title": "Fallback",
          "workspaceDirectory": "/work/continue",
          "chatModelTitle": "gpt-4.1",
          "timestamp": "2026-08-23T01:00:00Z",
          "usage": {"promptTokens": 40, "completionTokens": 10, "totalCost": 9.99},
          "history": [{"message": {"role": "user", "content": "hi"}, "timestamp": "2026-08-23T01:00:00Z"}]
        }"#,
    )
    .unwrap();
    let records = continue_dev::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 40);
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].native_cost, None);
    assert_eq!(records[0].model, "gpt-4.1");
}

#[test]
fn continue_scan_dirs_use_the_same_relative_path_and_env_leaf() {
    let home = Path::new("/home/example");
    let dirs = ScanEnv::new(home).usage_scan_dirs(Source::ContinueDev);
    assert_eq!(dirs, vec![home.join(".continue/sessions")]);
    let env = ScanEnv::new(home).with_env_override(
        "CONTINUE_GLOBAL_DIR",
        vec![PathBuf::from("/custom/continue")],
    );
    assert_eq!(
        env.usage_scan_dirs(Source::ContinueDev),
        vec![PathBuf::from("/custom/continue/sessions")]
    );
}

#[test]
fn copilot_chat_adapter_replays_patches_and_keeps_latest_request_usage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-copilot-chat-1.jsonl");
    std::fs::write(&path, fixture("copilot-chat.jsonl")).unwrap();
    let records = copilot_chat::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].source, Source::CopilotChat);
    assert_eq!(records[0].session_id, "sess-copilot-chat-1");
    assert_eq!(records[0].model, "gpt-4.1");
    assert_eq!(records[0].provider, "openai");
    assert_eq!(records[0].input_tokens, 700);
    assert_eq!(records[0].output_tokens, 45);
    assert_eq!(records[0].reasoning_tokens, 15);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].total_tokens, 960);
    assert_eq!(records[0].native_cost, None);
    assert!(records[0].ttft_ms.is_none());
    assert!(records[0].decode_ms.is_none());
    assert!(records[0].occurred_at.starts_with("2025-10-09T08:53:22"));
    assert_eq!(records[1].input_tokens, 100);
    assert_eq!(records[1].output_tokens, 25);
    assert_eq!(records[1].total_tokens, 125);
    assert_eq!(records[2].input_tokens, 70);
    assert_eq!(records[2].output_tokens, 16);
    assert_eq!(records[2].reasoning_tokens, 4);
    assert_eq!(records[2].cache_creation_tokens, 10);
    assert_eq!(records[2].total_tokens, 100);
    assert_eq!(records[2].native_cost, None);
    assert!(records[2].ttft_ms.is_none());
    assert!(records[2].decode_ms.is_none());
    assert_eq!(
        records.iter().map(|row| row.total_tokens).sum::<i64>(),
        1185
    );
}

#[test]
fn copilot_chat_bills_model_totals_without_adding_prompt_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("totals.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"kind":0,"v":{"version":3,"sessionId":"sess-totals","requests":[]}}"#,
            "\n",
            r#"{"kind":2,"k":["requests"],"v":[{"requestId":"req-totals","timestamp":1760000001000,"modelId":"copilot/gpt-4.1","promptTokens":5000,"completionTokens":5000,"latestModelCall":{"reasoningTokens":9,"cacheWriteTokens":9,"timeToFirstTokenMs":40},"copilotCredits":3,"modelTotals":[{"model":"gpt-4.1","inputTokens":40,"cachedTokens":10,"outputTokens":8},{"model":"gpt-4.1-mini","inputTokens":5,"cachedTokens":0,"outputTokens":2}],"result":{"timings":{"firstProgress":1,"totalElapsed":2}}}]}"#,
            "\n",
        ),
    )
    .unwrap();
    let records = copilot_chat::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 45);
    assert_eq!(records[0].cache_read_tokens, 10);
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].total_tokens, 65);
    assert_eq!(records[0].native_cost, None);
    assert!(records[0].ttft_ms.is_none());
    assert!(records[0].decode_ms.is_none());
}

#[test]
fn copilot_chat_pretty_json_is_one_session_when_no_line_is_a_log_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-pretty.json");
    std::fs::write(
        &path,
        r#"{
  "version": 3,
  "sessionId": "sess-pretty",
  "requests": [
    {
      "requestId": "req-pretty",
      "timestamp": 1760000001000,
      "modelId": "copilot/gpt-4.1",
      "result": {"metadata": {"usage": {"prompt_tokens": 12, "completion_tokens": 3}}}
    }
  ]
}
"#,
    )
    .unwrap();
    let records = copilot_chat::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "sess-pretty");
    assert_eq!(records[0].input_tokens, 12);
    assert_eq!(records[0].output_tokens, 3);
}

#[test]
fn copilot_chat_indexed_push_truncates_then_appends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("splice.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"kind":0,"v":{"version":3,"sessionId":"sess-splice","requests":["#,
            r#"{"requestId":"keep","timestamp":1760000001000,"modelId":"copilot/gpt-4.1","result":{"metadata":{"usage":{"prompt_tokens":10,"completion_tokens":1}}}},"#,
            r#"{"requestId":"drop","timestamp":1760000002000,"modelId":"copilot/gpt-4.1","result":{"metadata":{"usage":{"prompt_tokens":20,"completion_tokens":2}}}}]}}"#,
            "\n",
            r#"{"kind":2,"k":["requests"],"i":1,"v":[{"requestId":"added","timestamp":1760000003000,"modelId":"copilot/gpt-4.1","result":{"metadata":{"usage":{"prompt_tokens":30,"completion_tokens":3}}}}]}"#,
            "\n",
        ),
    )
    .unwrap();
    let records = copilot_chat::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[1].input_tokens, 30);
}

#[test]
fn copilot_chat_scan_adds_existing_workspace_sessions_and_env_replaces_them() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let chat = home.join(".config/Code/User/workspaceStorage/hash1/chatSessions");
    std::fs::create_dir_all(&chat).unwrap();
    let dirs = ScanEnv::new(home).usage_scan_dirs(Source::CopilotChat);
    assert!(dirs.contains(&chat));
    assert!(dirs.contains(&home.join(".config/Code/User/globalStorage/emptyWindowChatSessions")));
    assert!(dirs.contains(
        &home.join("Library/Application Support/Code/User/globalStorage/emptyWindowChatSessions")
    ));
    assert!(dirs
        .contains(&home.join("AppData/Roaming/Code/User/globalStorage/emptyWindowChatSessions")));
    let env = ScanEnv::new(home).with_env_override(
        "COPILOT_CHAT_DIR",
        vec![PathBuf::from("/custom/copilot-chat")],
    );
    assert_eq!(
        env.usage_scan_dirs(Source::CopilotChat),
        vec![PathBuf::from("/custom/copilot-chat")]
    );
}

#[test]
fn kiro_adapter_splits_inclusive_and_exclusive_input_and_ignores_credits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-kiro-1.json");
    std::fs::write(&path, fixture("kiro.session.json")).unwrap();
    let records = kiro::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Kiro);
    assert_eq!(records[0].session_id, "sess-kiro-1");
    assert_eq!(records[0].project, "/work/kiro");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 360);
    assert_eq!(records[0].output_tokens, 30);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].cache_creation_tokens, 40);
    assert_eq!(records[0].total_tokens, 630);
    assert_eq!(records[0].native_cost, None);
    assert!(records[0].ttft_ms.is_none());
    assert!(records[0].decode_ms.is_none());
    assert!(records[0].occurred_at.starts_with("2025-10-09T08:53:21"));
    assert_eq!(records[1].input_tokens, 80);
    assert_eq!(records[1].output_tokens, 15);
    assert_eq!(records[1].cache_read_tokens, 10);
    assert_eq!(records[1].total_tokens, 105);
    assert_eq!(records.iter().map(|row| row.total_tokens).sum::<i64>(), 735);
}

#[test]
fn kiro_child_session_is_not_discovered() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("sessions");
    std::fs::create_dir_all(&root).unwrap();
    let child = root.join("child.json");
    std::fs::write(
        &child,
        r#"{"session_id":"child","parent_session_id":"parent","session_state":{"rts_model_state":{"model_info":{"model_id":"claude-sonnet-4"}},"conversation_metadata":{"user_turn_metadatas":[{"message_id":"c1","end_timestamp":1760000001,"input_token_count":50,"output_token_count":5}]}}}"#,
    )
    .unwrap();
    assert!(kiro::discover(&[root]).unwrap().is_empty());
    assert!(kiro::parse(&child, dir.path()).unwrap().is_empty());
}

#[test]
fn kiro_scan_dirs_use_the_same_relative_path_and_env_leaf() {
    let home = Path::new("/home/example");
    let dirs = ScanEnv::new(home).usage_scan_dirs(Source::Kiro);
    assert_eq!(dirs, vec![home.join(".kiro/sessions")]);
    let env =
        ScanEnv::new(home).with_env_override("KIRO_HOME", vec![PathBuf::from("/custom/kiro")]);
    assert_eq!(
        env.usage_scan_dirs(Source::Kiro),
        vec![PathBuf::from("/custom/kiro/sessions")]
    );
}

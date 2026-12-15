//! 跨 Agent 会话流转（Session Carry）端到端测试（#528 / ADR 0037）。
//!
//! 全部在 `tempfile` 沙盒、内存 SQLite 与可注入外部 CLI 执行器中运行，
//! 不读取也不修改本机真实用户数据。

use std::fs;
use std::path::Path;

use crate::conversation;
use crate::domain::{
    ConversationAttachmentKind, ConversationAttachmentStatus, ConversationEventKind, Source,
};
use crate::scan_paths::ScanEnv;
use crate::store;

const SAMPLE_PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn embedded_images_are_readable_across_claude_pi_omp_grok_and_opencode() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let expected_data_url = format!("data:image/png;base64,{SAMPLE_PNG_BASE64}");

    // Claude Anthropic base64 image block
    let claude_path = home.join(".claude/projects/-work-demo/claude-img.jsonl");
    write_file(
        &claude_path,
        &format!(
            "{{\"type\":\"user\",\"sessionId\":\"claude-img\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"cwd\":\"/work/demo\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"看看截图\"}},{{\"type\":\"image\",\"source\":{{\"type\":\"base64\",\"media_type\":\"image/png\",\"data\":\"{SAMPLE_PNG_BASE64}\"}}}}]}}}}\n"
        ),
    );

    // Pi image block
    let pi_path = home.join(".pi/agent/sessions/--work-demo--/2026-10-01_pi-img.jsonl");
    write_file(
        &pi_path,
        &format!(
            "{{\"type\":\"session\",\"version\":3,\"id\":\"pi-img\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"cwd\":\"/work/demo\"}}\n{{\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-10-01T10:00:01Z\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"Pi 截图\"}},{{\"type\":\"image\",\"mimeType\":\"image/png\",\"data\":\"{SAMPLE_PNG_BASE64}\"}}]}}}}\n"
        ),
    );

    // OMP image block
    let omp_path = home.join(".omp/agent/sessions/--work-demo--/2026-10-01_omp-img.jsonl");
    write_file(
        &omp_path,
        &format!(
            "{{\"type\":\"session\",\"version\":3,\"id\":\"omp-img\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"cwd\":\"/work/demo\"}}\n{{\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-10-01T10:00:01Z\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"OMP 截图\"}},{{\"type\":\"image\",\"mimeType\":\"image/png\",\"data\":\"{SAMPLE_PNG_BASE64}\"}}]}}}}\n"
        ),
    );

    // Grok user_message_chunk with text + image
    let grok_dir = home.join(".grok/sessions/%2Fwork%2Fdemo/grok-img");
    write_file(
        &grok_dir.join("summary.json"),
        "{\"current_model_id\":\"<synthetic>\"}",
    );
    write_file(
        &grok_dir.join("updates.jsonl"),
        &format!(
            "{{\"timestamp\":1790848800000,\"method\":\"session/update\",\"params\":{{\"_meta\":{{\"eventId\":\"u1\",\"promptId\":\"p1\",\"agentTimestampMs\":1790848800000}},\"update\":{{\"sessionUpdate\":\"user_message_chunk\",\"message_id\":\"m1\",\"content\":[{{\"type\":\"text\",\"text\":\"Grok 截图\"}},{{\"type\":\"image\",\"mimeType\":\"image/png\",\"data\":\"{SAMPLE_PNG_BASE64}\"}}]}}}},\"extra\":null}}\n"
        ),
    );

    // OpenCode sqlite DB with file image part
    let oc_db_path = home.join(".local/share/opencode/opencode.db");
    fs::create_dir_all(oc_db_path.parent().unwrap()).unwrap();
    let oc_db = rusqlite::Connection::open(&oc_db_path).unwrap();
    oc_db
        .execute_batch(
            "CREATE TABLE session (id TEXT PRIMARY KEY, title TEXT, directory TEXT, time_created INTEGER, time_updated INTEGER);
             CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER, data TEXT NOT NULL);
             CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL, time_created INTEGER, data TEXT NOT NULL);",
        )
        .unwrap();
    oc_db
        .execute(
            "INSERT INTO session VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "ses-img",
                "OC 截图",
                "/work/demo",
                1790848800000_i64,
                1790848801000_i64
            ],
        )
        .unwrap();
    oc_db
        .execute(
            "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                "msg-1",
                "ses-img",
                1790848800000_i64,
                serde_json::json!({"role":"user","time":{"created":1790848800000_i64}}).to_string()
            ],
        )
        .unwrap();
    oc_db
        .execute(
            "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "prt-1",
                "msg-1",
                "ses-img",
                1790848800000_i64,
                serde_json::json!({"type":"text","text":"OpenCode 截图"}).to_string()
            ],
        )
        .unwrap();
    oc_db
        .execute(
            "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "prt-2",
                "msg-1",
                "ses-img",
                1790848800001_i64,
                serde_json::json!({"type":"file","filename":"shot.png","mime":"image/png","url":expected_data_url}).to_string()
            ],
        )
        .unwrap();
    drop(oc_db);

    let conn = store::open_memory().unwrap();
    let scan_env = ScanEnv::new(home);
    for source in [
        Source::Claude,
        Source::Pi,
        Source::Omp,
        Source::Grok,
        Source::Opencode,
    ] {
        let roots = scan_env.conversation_catalog_roots(source);
        let issues = conversation::refresh(&conn, source, &roots).unwrap();
        assert!(issues.is_empty(), "{source:?} refresh issues: {issues:?}");
    }

    for (source, session_id) in [
        ("claude", "claude-img"),
        ("pi", "pi-img"),
        ("omp", "omp-img"),
        ("grok", "grok-img"),
        ("opencode", "ses-img"),
    ] {
        let detail = conversation::load_parsed_detail(&conn, home, source, session_id).unwrap();
        let msg = detail
            .events
            .iter()
            .find(|event| event.kind == ConversationEventKind::Message)
            .unwrap_or_else(|| panic!("{source} 缺少消息事件"));
        assert_eq!(
            msg.attachments.len(),
            1,
            "{source} 应识别到 1 张内嵌图片附件：{:?}",
            msg.attachments
        );
        assert_eq!(msg.attachments[0].kind, ConversationAttachmentKind::Image);
        assert_eq!(
            msg.attachments[0].status,
            ConversationAttachmentStatus::Embedded
        );
        let loaded =
            conversation::load_attachment(&conn, home, source, session_id, &msg.attachments[0].id)
                .unwrap_or_else(|err| panic!("{source} 读取内嵌图片失败：{err}"));
        assert_eq!(
            loaded.data_url, expected_data_url,
            "{source} 图片内容不匹配"
        );
    }
}

#[test]
fn target_matrix_covers_bidirectional_pure_file_opencode_cli_gating_and_readonly_qoder() {
    use std::path::PathBuf;

    use crate::domain::SessionCarryMode;
    use crate::session_carry::{list_targets_with, OpenCodeImportExecutor};

    struct StubOpencode(Option<PathBuf>);
    impl OpenCodeImportExecutor for StubOpencode {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            self.0.clone()
        }
        fn run_import(&self, _program: &Path, _json_path: &Path) -> Result<String, String> {
            unreachable!("target listing must never invoke opencode CLI")
        }
    }

    let with_oc = StubOpencode(Some(PathBuf::from("/usr/local/bin/opencode")));
    let without_oc = StubOpencode(None);

    // 5 pure-file sources: exclude self, include other 4 pure-file + opencode
    for source in [
        Source::Claude,
        Source::Codex,
        Source::Grok,
        Source::Pi,
        Source::Omp,
    ] {
        let targets = list_targets_with(source, &with_oc).unwrap();
        assert_eq!(targets.len(), 5, "{source:?} should expose 5 other targets");
        assert!(targets.iter().all(|item| item.target != source));
        assert!(targets.iter().all(|item| item.available));
        let oc = targets
            .iter()
            .find(|item| item.target == Source::Opencode)
            .unwrap();
        assert_eq!(oc.mode, SessionCarryMode::OpencodeCli);
        assert!(oc.unavailable_reason.is_none());

        let targets_no_oc = list_targets_with(source, &without_oc).unwrap();
        let oc_missing = targets_no_oc
            .iter()
            .find(|item| item.target == Source::Opencode)
            .unwrap();
        assert!(!oc_missing.available);
        assert!(oc_missing.unavailable_reason.is_some());
    }

    // OpenCode as read-only source out -> 5 pure-file targets
    let oc_targets = list_targets_with(Source::Opencode, &without_oc).unwrap();
    assert_eq!(oc_targets.len(), 5);
    assert!(oc_targets
        .iter()
        .all(|item| item.target != Source::Opencode && item.available));

    // Qoder & Qoder CN as read-only source out -> all 6 targets
    for qoder in [Source::Qoder, Source::QoderCn] {
        let targets = list_targets_with(qoder, &with_oc).unwrap();
        assert_eq!(targets.len(), 6);
        assert!(targets.iter().all(|item| item.available));
    }

    // Unsupported sources rejected
    for unsupported in [
        Source::CursorAgent,
        Source::Hermes,
        Source::Aider,
        Source::Zed,
    ] {
        assert!(
            list_targets_with(unsupported, &with_oc).is_err(),
            "{unsupported:?} should not be supported as carry source"
        );
    }
}

#[test]
fn preview_extracts_trunk_truncates_64kib_drops_thinking_and_stays_strictly_readonly() {
    use std::path::PathBuf;

    use crate::domain::SessionCarryMode;
    use crate::session_carry::{
        preview_session_carry_with, OpenCodeImportExecutor, SessionCarryCache,
    };

    struct PreviewOnlyOpencode(Option<PathBuf>);
    impl OpenCodeImportExecutor for PreviewOnlyOpencode {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            self.0.clone()
        }
        fn run_import(&self, _program: &Path, _json_path: &Path) -> Result<String, String> {
            panic!("preview must never invoke opencode session import")
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let claude_path = home.join(".claude/projects/-work-alpha/claude-rich.jsonl");
    let huge_shell_output = "S".repeat(80 * 1024);
    let content = [
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-rich",
            "timestamp": "2026-10-02T10:00:00Z",
            "cwd": "/work/alpha",
            "message": {
                "role": "user",
                "content": [
                    { "type": "text", "text": "请检查构建失败原因并看截图" },
                    {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": "image/png",
                            "data": SAMPLE_PNG_BASE64
                        }
                    }
                ]
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-rich",
            "timestamp": "2026-10-02T10:00:05Z",
            "cwd": "/work/alpha",
            "message": {
                "id": "msg-rich-1",
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "thinking", "thinking": "SECRET_THOUGHT", "signature": "ENC_SIG_ABC123" },
                    { "type": "redacted_thinking", "data": "ENC_REDACTED_XYZ" },
                    { "type": "text", "text": "先跑一下检查命令并读取配置。" },
                    { "type": "tool_use", "id": "tu-bash-1", "name": "Bash", "input": { "command": "echo safe_marker" } },
                    { "type": "tool_use", "id": "tu-read-1", "name": "Read", "input": { "file_path": "Cargo.toml" } }
                ],
                "usage": { "input_tokens": 120, "output_tokens": 45 }
            }
        }),
        serde_json::json!({
            "type": "user",
            "sessionId": "claude-rich",
            "timestamp": "2026-10-02T10:00:08Z",
            "cwd": "/work/alpha",
            "message": {
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "tu-bash-1", "content": huge_shell_output },
                    { "type": "tool_result", "tool_use_id": "tu-read-1", "content": "[package]\nname = \"demo\"" }
                ]
            }
        }),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "claude-rich",
            "timestamp": "2026-10-02T10:00:12Z",
            "cwd": "/work/alpha",
            "message": {
                "id": "msg-rich-2",
                "role": "assistant",
                "model": "claude-sonnet-4-5",
                "content": [
                    { "type": "text", "text": "已经定位到问题。" }
                ],
                "usage": { "input_tokens": 150, "output_tokens": 30 }
            }
        }),
    ]
    .iter()
    .map(serde_json::Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    write_file(&claude_path, &content);
    let bytes_before = fs::read(&claude_path).unwrap();
    let mtime_before = fs::metadata(&claude_path).unwrap().modified().unwrap();

    let conn = store::open_memory().unwrap();
    let scan_env = ScanEnv::new(home);
    let roots = scan_env.conversation_catalog_roots(Source::Claude);
    conversation::refresh(&conn, Source::Claude, &roots).unwrap();

    let cache = SessionCarryCache::default();
    let opencode = PreviewOnlyOpencode(Some(PathBuf::from("/usr/local/bin/opencode")));

    let preview = preview_session_carry_with(
        &conn,
        &scan_env,
        Source::Claude,
        "claude-rich",
        Source::Codex,
        &cache,
        &opencode,
    )
    .unwrap();

    assert_eq!(preview.source, Source::Claude);
    assert_eq!(preview.target, Source::Codex);
    assert_eq!(preview.target_mode, SessionCarryMode::PureFile);
    assert_eq!(preview.cwd, "/work/alpha");
    assert_eq!(preview.stats.user_message_count, 1);
    assert_eq!(preview.stats.assistant_message_count, 2);
    assert_eq!(preview.stats.shell_call_count, 1);
    assert_eq!(preview.stats.tool_note_count, 1);
    assert_eq!(preview.stats.image_count, 1);
    assert_eq!(preview.stats.truncated_tool_results, 1);
    assert_eq!(preview.stats.dropped_thinking_count, 2);
    assert!(preview.target_root.is_some());
    assert!(preview.already_carried_session_id.is_none());
    assert!(!preview.source_fingerprint.is_empty());

    // OpenCode preview must not invoke CLI and sets OpencodeCli mode
    let oc_preview = preview_session_carry_with(
        &conn,
        &scan_env,
        Source::Claude,
        "claude-rich",
        Source::Opencode,
        &cache,
        &opencode,
    )
    .unwrap();
    assert_eq!(oc_preview.target_mode, SessionCarryMode::OpencodeCli);
    assert!(oc_preview.target_root.is_none());

    // Zero mutation on source file and zero files created in Codex root
    assert_eq!(fs::read(&claude_path).unwrap(), bytes_before);
    assert_eq!(
        fs::metadata(&claude_path).unwrap().modified().unwrap(),
        mtime_before
    );
    assert!(!home.join(".codex/sessions").exists());
}

struct RejectOpencodeExecutor;
impl crate::session_carry::OpenCodeImportExecutor for RejectOpencodeExecutor {
    fn find_opencode_binary(&self) -> Option<std::path::PathBuf> {
        None
    }
    fn run_import(&self, _program: &Path, _json_path: &Path) -> Result<String, String> {
        panic!("unavailable opencode executor must never be invoked")
    }
}

struct RichSourceFixture {
    session_id: String,
    source_path: std::path::PathBuf,
    cwd: String,
}

fn create_rich_source_fixture(home: &Path, source: Source) -> RichSourceFixture {
    let cwd = "/work/alpha".to_string();
    let huge_shell_output = "S".repeat(80 * 1024);
    match source {
        Source::Claude | Source::Qoder | Source::QoderCn => {
            let session_id = format!("{}-rich", source.as_str());
            let dir = match source {
                Source::Claude => home.join(".claude/projects/-work-alpha"),
                Source::Qoder => home.join(".qoder/projects/-work-alpha"),
                Source::QoderCn => home.join(".qoder-cn/projects/-work-alpha"),
                _ => unreachable!(),
            };
            let path = dir.join(format!("{session_id}.jsonl"));
            let lines = [
                serde_json::json!({
                    "type": "user",
                    "sessionId": session_id,
                    "timestamp": "2026-10-03T10:00:00Z",
                    "cwd": cwd,
                    "message": {
                        "role": "user",
                        "content": [
                            { "type": "text", "text": "请检查构建失败原因并看截图" },
                            {
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": "image/png",
                                    "data": SAMPLE_PNG_BASE64
                                }
                            }
                        ]
                    }
                }),
                serde_json::json!({
                    "type": "assistant",
                    "sessionId": session_id,
                    "timestamp": "2026-10-03T10:00:05Z",
                    "cwd": cwd,
                    "message": {
                        "id": "msg-rich-1",
                        "role": "assistant",
                        "model": "claude-sonnet-4-5",
                        "content": [
                            { "type": "thinking", "thinking": "SECRET_THOUGHT", "signature": "ENC_SIG_ABC123" },
                            { "type": "redacted_thinking", "data": "ENC_REDACTED_XYZ" },
                            { "type": "text", "text": "先跑一下检查命令并读取配置。" },
                            { "type": "tool_use", "id": "tu-bash-1", "name": "Bash", "input": { "command": "echo safe_marker" } },
                            { "type": "tool_use", "id": "tu-read-1", "name": "Read", "input": { "file_path": "Cargo.toml" } }
                        ],
                        "usage": { "input_tokens": 120, "output_tokens": 45 }
                    }
                }),
                serde_json::json!({
                    "type": "user",
                    "sessionId": session_id,
                    "timestamp": "2026-10-03T10:00:08Z",
                    "cwd": cwd,
                    "message": {
                        "role": "user",
                        "content": [
                            { "type": "tool_result", "tool_use_id": "tu-bash-1", "content": huge_shell_output },
                            { "type": "tool_result", "tool_use_id": "tu-read-1", "content": "[package]\nname = \"demo\"" }
                        ]
                    }
                }),
                serde_json::json!({
                    "type": "assistant",
                    "sessionId": session_id,
                    "timestamp": "2026-10-03T10:00:12Z",
                    "cwd": cwd,
                    "message": {
                        "id": "msg-rich-2",
                        "role": "assistant",
                        "model": "claude-sonnet-4-5",
                        "content": [
                            { "type": "text", "text": "已经定位到问题。" }
                        ],
                        "usage": { "input_tokens": 150, "output_tokens": 30 }
                    }
                }),
            ];
            let content = lines
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            write_file(&path, &content);
            RichSourceFixture {
                session_id,
                source_path: path,
                cwd,
            }
        }
        Source::Codex => {
            let session_id = "codex-rich".to_string();
            let path = home
                .join(".codex/sessions/2026/10/03/rollout-2026-10-03T10-00-00-codex-rich.jsonl");
            let data_url = format!("data:image/png;base64,{SAMPLE_PNG_BASE64}");
            let lines = [
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:00Z",
                    "type": "session_meta",
                    "payload": {
                        "id": session_id,
                        "timestamp": "2026-10-03T10:00:00Z",
                        "cwd": cwd,
                        "originator": "codex_cli_rs",
                        "cli_version": "0.42.0",
                        "source": "cli"
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:01Z",
                    "type": "turn_context",
                    "payload": { "cwd": cwd, "model": "gpt-5.4" }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:02Z",
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "user",
                        "content": [
                            { "type": "input_text", "text": "请检查构建失败原因并看截图" },
                            { "type": "input_image", "image_url": data_url }
                        ]
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:04Z",
                    "type": "response_item",
                    "payload": {
                        "type": "reasoning",
                        "summary": [{ "type": "summary_text", "text": "SECRET_THOUGHT" }],
                        "encrypted_content": "ENC_SIG_ABC123"
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:05Z",
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "assistant",
                        "content": [{ "type": "output_text", "text": "先跑一下检查命令并读取配置。" }]
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:06Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call",
                        "name": "exec_command",
                        "arguments": "{\"cmd\":\"echo safe_marker\"}",
                        "call_id": "call-sh-1"
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:07Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call_output",
                        "call_id": "call-sh-1",
                        "output": huge_shell_output
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:08Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call",
                        "name": "read_file",
                        "arguments": "{\"path\":\"Cargo.toml\"}",
                        "call_id": "call-rd-1"
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:09Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call_output",
                        "call_id": "call-rd-1",
                        "output": "[package]\nname = \"demo\""
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:10Z",
                    "type": "event_msg",
                    "payload": {
                        "type": "token_count",
                        "info": {
                            "total_token_usage": {
                                "input_tokens": 120,
                                "cached_input_tokens": 0,
                                "output_tokens": 45,
                                "reasoning_output_tokens": 0,
                                "total_tokens": 165
                            },
                            "last_token_usage": {
                                "input_tokens": 120,
                                "cached_input_tokens": 0,
                                "output_tokens": 45,
                                "reasoning_output_tokens": 0,
                                "total_tokens": 165
                            }
                        }
                    }
                }),
                serde_json::json!({
                    "timestamp": "2026-10-03T10:00:12Z",
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "assistant",
                        "content": [{ "type": "output_text", "text": "已经定位到问题。" }]
                    }
                }),
            ];
            let content = lines
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            write_file(&path, &content);
            RichSourceFixture {
                session_id,
                source_path: path,
                cwd,
            }
        }
        Source::Grok => {
            let session_id = "grok-rich".to_string();
            let dir = home
                .join(".grok/sessions/%2Fwork%2Falpha")
                .join(&session_id);
            let summary_path = dir.join("summary.json");
            let updates_path = dir.join("updates.jsonl");
            write_file(
                &summary_path,
                &serde_json::json!({
                    "id": session_id,
                    "title": "Grok Rich Session",
                    "current_model_id": "grok-4",
                    "created_at": "2026-10-03T10:00:00Z",
                    "updated_at": "2026-10-03T10:00:12Z"
                })
                .to_string(),
            );
            let lines = [
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "user_message_chunk",
                            "content": { "type": "text", "text": "请检查构建失败原因并看截图" },
                            "_meta": { "timestamp": "2026-10-03T10:00:00Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "user_message_chunk",
                            "content": { "type": "image", "mimeType": "image/png", "data": SAMPLE_PNG_BASE64 },
                            "_meta": { "timestamp": "2026-10-03T10:00:00Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "agent_thought_chunk",
                            "content": { "type": "text", "text": "SECRET_THOUGHT" },
                            "_meta": { "timestamp": "2026-10-03T10:00:04Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "content": { "type": "text", "text": "先跑一下检查命令并读取配置。" },
                            "_meta": { "timestamp": "2026-10-03T10:00:05Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call",
                            "toolCallId": "grok-sh-1",
                            "title": "bash",
                            "rawInput": { "command": "echo safe_marker" },
                            "_meta": { "timestamp": "2026-10-03T10:00:06Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "grok-sh-1",
                            "status": "completed",
                            "content": [{ "type": "content", "content": { "type": "text", "text": huge_shell_output } }],
                            "_meta": { "timestamp": "2026-10-03T10:00:07Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call",
                            "toolCallId": "grok-rd-1",
                            "title": "Read",
                            "rawInput": { "file_path": "Cargo.toml" },
                            "_meta": { "timestamp": "2026-10-03T10:00:08Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "grok-rd-1",
                            "status": "completed",
                            "content": [{ "type": "content", "content": { "type": "text", "text": "[package]\nname = \"demo\"" } }],
                            "_meta": { "timestamp": "2026-10-03T10:00:09Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "content": { "type": "text", "text": "已经定位到问题。" },
                            "_meta": { "timestamp": "2026-10-03T10:00:12Z" }
                        }
                    }
                }),
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": session_id,
                        "update": {
                            "sessionUpdate": "turn_completed",
                            "usage": {
                                "inputTokens": 120,
                                "outputTokens": 45
                            },
                            "_meta": { "timestamp": "2026-10-03T10:00:12Z", "totalTokens": 165 }
                        }
                    }
                }),
            ];
            let content = lines
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            write_file(&updates_path, &content);
            RichSourceFixture {
                session_id,
                source_path: updates_path,
                cwd,
            }
        }
        Source::Pi | Source::Omp => {
            let session_id = format!("{}-rich", source.as_str());
            let base = if source == Source::Pi {
                ".pi/agent/sessions/--work-alpha--"
            } else {
                ".omp/agent/sessions/--work-alpha--"
            };
            let path = home
                .join(base)
                .join(format!("2026-10-03T10-00-00-000Z_{session_id}.jsonl"));
            let lines = [
                serde_json::json!({
                    "type": "session",
                    "version": 3,
                    "id": session_id,
                    "timestamp": "2026-10-03T10:00:00Z",
                    "cwd": cwd
                }),
                serde_json::json!({
                    "type": "message",
                    "id": "m1",
                    "parentId": null,
                    "timestamp": "2026-10-03T10:00:01Z",
                    "message": {
                        "role": "user",
                        "content": [
                            { "type": "text", "text": "请检查构建失败原因并看截图" },
                            { "type": "image", "mimeType": "image/png", "data": SAMPLE_PNG_BASE64 }
                        ],
                        "timestamp": 1791021601000i64
                    }
                }),
                serde_json::json!({
                    "type": "message",
                    "id": "m2",
                    "parentId": "m1",
                    "timestamp": "2026-10-03T10:00:05Z",
                    "message": {
                        "role": "assistant",
                        "model": "claude-sonnet-4-5",
                        "provider": "anthropic",
                        "content": [
                            { "type": "thinking", "thinking": "SECRET_THOUGHT", "thinkingSignature": "ENC_SIG_ABC123" },
                            { "type": "text", "text": "先跑一下检查命令并读取配置。" },
                            { "type": "toolCall", "id": "pi-sh-1", "name": "bash", "arguments": { "command": "echo safe_marker" } },
                            { "type": "toolCall", "id": "pi-rd-1", "name": "read", "arguments": { "path": "Cargo.toml" } }
                        ],
                        "usage": { "input": 120, "output": 45, "totalTokens": 165 },
                        "timestamp": 1791021605000i64
                    }
                }),
                serde_json::json!({
                    "type": "message",
                    "id": "m3",
                    "parentId": "m2",
                    "timestamp": "2026-10-03T10:00:07Z",
                    "message": {
                        "role": "toolResult",
                        "toolCallId": "pi-sh-1",
                        "toolName": "bash",
                        "content": [{ "type": "text", "text": huge_shell_output }],
                        "isError": false,
                        "timestamp": 1791021607000i64
                    }
                }),
                serde_json::json!({
                    "type": "message",
                    "id": "m4",
                    "parentId": "m3",
                    "timestamp": "2026-10-03T10:00:09Z",
                    "message": {
                        "role": "toolResult",
                        "toolCallId": "pi-rd-1",
                        "toolName": "read",
                        "content": [{ "type": "text", "text": "[package]\nname = \"demo\"" }],
                        "isError": false,
                        "timestamp": 1791021609000i64
                    }
                }),
                serde_json::json!({
                    "type": "message",
                    "id": "m5",
                    "parentId": "m4",
                    "timestamp": "2026-10-03T10:00:12Z",
                    "message": {
                        "role": "assistant",
                        "model": "claude-sonnet-4-5",
                        "provider": "anthropic",
                        "content": [{ "type": "text", "text": "已经定位到问题。" }],
                        "usage": { "input": 150, "output": 30, "totalTokens": 180 },
                        "timestamp": 1791021612000i64
                    }
                }),
            ];
            let content = lines
                .iter()
                .map(serde_json::Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            write_file(&path, &content);
            RichSourceFixture {
                session_id,
                source_path: path,
                cwd,
            }
        }
        Source::Opencode => {
            let session_id = "ses_oc_rich".to_string();
            let db_path = home.join(".local/share/opencode/opencode.db");
            fs::create_dir_all(db_path.parent().unwrap()).unwrap();
            let db = rusqlite::Connection::open(&db_path).unwrap();
            init_opencode_schema(&db);
            let data_url = format!("data:image/png;base64,{SAMPLE_PNG_BASE64}");
            db.execute(
                "INSERT INTO session (id, title, directory, time_created, time_updated) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![&session_id, "OpenCode Rich", &cwd, 1791021600000i64, 1791021612000i64],
            )
            .unwrap();
            db.execute(
                "INSERT INTO message (id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    "msg_u1",
                    &session_id,
                    1791021601000i64,
                    serde_json::json!({ "role": "user", "time": { "created": 1791021601000i64 } })
                        .to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_u1_t",
                    "msg_u1",
                    &session_id,
                    1791021601000i64,
                    serde_json::json!({ "type": "text", "text": "请检查构建失败原因并看截图" }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_u1_img",
                    "msg_u1",
                    &session_id,
                    1791021601001i64,
                    serde_json::json!({ "type": "file", "mime": "image/png", "filename": "shot.png", "url": data_url }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO message (id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    "msg_a1",
                    &session_id,
                    1791021605000i64,
                    serde_json::json!({
                        "role": "assistant",
                        "modelID": "claude-sonnet-4-5",
                        "providerID": "anthropic",
                        "tokens": { "input": 120, "output": 45, "reasoning": 0, "cache": { "read": 0, "write": 0 } },
                        "time": { "created": 1791021605000i64, "completed": 1791021609000i64 }
                    }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_a1_think",
                    "msg_a1",
                    &session_id,
                    1791021605000i64,
                    serde_json::json!({ "type": "reasoning", "text": "SECRET_THOUGHT" }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_a1_text",
                    "msg_a1",
                    &session_id,
                    1791021605001i64,
                    serde_json::json!({ "type": "text", "text": "先跑一下检查命令并读取配置。" }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_a1_sh",
                    "msg_a1",
                    &session_id,
                    1791021606000i64,
                    serde_json::json!({
                        "type": "tool",
                        "callID": "oc-sh-1",
                        "tool": "bash",
                        "state": {
                            "status": "completed",
                            "input": { "command": "echo safe_marker" },
                            "output": huge_shell_output,
                            "time": { "start": 1791021606000i64, "end": 1791021607000i64 }
                        }
                    }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_a1_rd",
                    "msg_a1",
                    &session_id,
                    1791021608000i64,
                    serde_json::json!({
                        "type": "tool",
                        "callID": "oc-rd-1",
                        "tool": "read",
                        "state": {
                            "status": "completed",
                            "input": { "filePath": "Cargo.toml" },
                            "output": "[package]\nname = \"demo\"",
                            "time": { "start": 1791021608000i64, "end": 1791021609000i64 }
                        }
                    }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO message (id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    "msg_a2",
                    &session_id,
                    1791021612000i64,
                    serde_json::json!({
                        "role": "assistant",
                        "modelID": "claude-sonnet-4-5",
                        "providerID": "anthropic",
                        "tokens": { "input": 150, "output": 30, "reasoning": 0, "cache": { "read": 0, "write": 0 } },
                        "time": { "created": 1791021612000i64, "completed": 1791021612000i64 }
                    }).to_string(),
                ],
            )
            .unwrap();
            db.execute(
                "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    "prt_a2_text",
                    "msg_a2",
                    &session_id,
                    1791021612000i64,
                    serde_json::json!({ "type": "text", "text": "已经定位到问题。" }).to_string(),
                ],
            )
            .unwrap();
            drop(db);
            RichSourceFixture {
                session_id,
                source_path: db_path,
                cwd,
            }
        }
        other => panic!("unsupported test fixture source: {other:?}"),
    }
}

fn init_opencode_schema(db: &rusqlite::Connection) {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS session (
            id TEXT PRIMARY KEY,
            title TEXT,
            directory TEXT,
            time_created INTEGER,
            time_updated INTEGER
        );
        CREATE TABLE IF NOT EXISTS message (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            time_created INTEGER,
            data TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS part (
            id TEXT PRIMARY KEY,
            message_id TEXT NOT NULL,
            session_id TEXT NOT NULL,
            time_created INTEGER,
            data TEXT NOT NULL
        );",
    )
    .unwrap();
}

fn assert_carried_target_reingest_clean(
    home: &Path,
    scan_env: &ScanEnv,
    target: Source,
    result: &crate::domain::SessionCarryResultDto,
    expected_cwd: &str,
) {
    use crate::domain::{PriceTable, SessionCarryMode};
    use crate::ingest;
    use crate::query;
    use crate::session_carry::MAX_TOOL_RESULT_BYTES;

    let expected_data_url = format!("data:image/png;base64,{SAMPLE_PNG_BASE64}");
    assert_eq!(result.target, target);
    assert_eq!(result.cwd, expected_cwd);
    let resume_cmd = result
        .resume
        .command
        .as_deref()
        .expect("carried session must produce resume command");
    assert!(
        resume_cmd.contains(&result.target_session_id),
        "resume command `{resume_cmd}` must reference target session id `{}`",
        result.target_session_id
    );

    if result.target_mode == SessionCarryMode::PureFile {
        let target_path = std::path::PathBuf::from(
            result
                .target_path
                .as_ref()
                .expect("pure file carry must return target_path"),
        );
        assert!(target_path.is_file(), "target file must exist on disk");
        let canonical_target = fs::canonicalize(&target_path).unwrap();
        let trusted_roots = crate::user_files::trusted_pure_file_session_roots(scan_env, target)
            .unwrap_or_default();
        assert!(
            trusted_roots.iter().any(|root| {
                fs::canonicalize(root)
                    .map(|canon_root| canonical_target.starts_with(&canon_root))
                    .unwrap_or(false)
            }),
            "target path {:?} must be inside trusted roots {:?}",
            canonical_target,
            trusted_roots
        );

        let raw = fs::read_to_string(&target_path).unwrap();
        assert!(
            !raw.contains("SECRET_THOUGHT"),
            "target {:?} leaked thinking text",
            target
        );
        assert!(
            !raw.contains("ENC_SIG_ABC123"),
            "target {:?} leaked encrypted signature",
            target
        );
        assert!(
            !raw.contains("ENC_REDACTED_XYZ"),
            "target {:?} leaked redacted thinking",
            target
        );
        if target == Source::Grok {
            assert!(
                !raw.contains("\"usage\""),
                "Grok target must omit usage field"
            );
            assert!(
                !raw.contains("\"totalTokens\""),
                "Grok target must omit _meta.totalTokens field"
            );
        }
    }

    // 1. Re-ingest with Mabiao's real usage pipeline -> 0 target usage records & 0 target unpriced diagnostics
    let fresh_conn = store::open_memory().unwrap();
    ingest::ingest_usage_with_env(&fresh_conn, scan_env).unwrap();
    let target_usage_count: i64 = fresh_conn
        .query_row(
            "SELECT COUNT(*) FROM usage_records WHERE source = ?1",
            [target.as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        target_usage_count, 0,
        "carried target {:?} produced {} usage records (expected 0)",
        target, target_usage_count
    );
    let target_unpriced: Vec<_> = query::unpriced_diagnosis(&fresh_conn, &PriceTable::default())
        .unwrap()
        .into_iter()
        .filter(|g| g.sources.iter().any(|s| s == target.as_str()))
        .collect();
    assert!(
        target_unpriced.is_empty(),
        "carried target {:?} triggered unpriced diagnosis: {:?}",
        target,
        target_unpriced
    );

    // 2. Re-read with Mabiao's real conversation catalog & detail parser
    let roots = scan_env.conversation_catalog_roots(target);
    conversation::refresh(&fresh_conn, target, &roots).unwrap();
    let parsed = conversation::load_parsed_detail(
        &fresh_conn,
        home,
        target.as_str(),
        &result.target_session_id,
    )
    .unwrap_or_else(|e| panic!("failed to re-read carried target {:?}: {e}", target));

    let all_messages: String = parsed
        .events
        .iter()
        .filter(|e| e.kind == ConversationEventKind::Message)
        .filter_map(|e| e.text.as_deref())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all_messages.contains("请检查构建失败原因并看截图"),
        "target {:?} missing user message: {all_messages}",
        target
    );
    assert!(
        all_messages.contains("已经定位到问题。"),
        "target {:?} missing final assistant message: {all_messages}",
        target
    );
    assert!(
        all_messages.contains("工具记录"),
        "target {:?} missing Markdown tool note: {all_messages}",
        target
    );
    assert!(
        !all_messages.contains("SECRET_THOUGHT"),
        "target {:?} re-read leaked thinking text",
        target
    );

    let shell_call = parsed
        .events
        .iter()
        .find(|e| e.kind == ConversationEventKind::ToolCall)
        .unwrap_or_else(|| panic!("target {:?} missing native shell ToolCall event", target));
    let call_repr = format!(
        "{} {}",
        shell_call.text.as_deref().unwrap_or(""),
        shell_call.details
    );
    assert!(
        call_repr.contains("echo safe_marker"),
        "target {:?} shell call lost command: {call_repr}",
        target
    );

    let shell_result = parsed
        .events
        .iter()
        .find(|e| e.kind == ConversationEventKind::ToolResult)
        .unwrap_or_else(|| panic!("target {:?} missing native shell ToolResult event", target));
    let full_result_text = conversation::load_event_content(
        &fresh_conn,
        home,
        target.as_str(),
        &result.target_session_id,
        &shell_result.event_id,
    )
    .unwrap_or_else(|e| panic!("target {:?} load_event_content failed: {e}", target))
    .text
    .unwrap_or_default();
    assert!(
        full_result_text.len() <= MAX_TOOL_RESULT_BYTES,
        "target {:?} shell result exceeded 64 KiB: {} bytes",
        target,
        full_result_text.len()
    );
    assert!(
        full_result_text.contains("输出已截断"),
        "target {:?} shell result missing truncation notice (len={})",
        target,
        full_result_text.len()
    );

    let image_att = parsed
        .events
        .iter()
        .flat_map(|e| &e.attachments)
        .find(|a| a.kind == ConversationAttachmentKind::Image)
        .unwrap_or_else(|| panic!("target {:?} missing image attachment on re-read", target));
    assert_eq!(image_att.status, ConversationAttachmentStatus::Embedded);
    let loaded_att = conversation::load_attachment(
        &fresh_conn,
        home,
        target.as_str(),
        &result.target_session_id,
        &image_att.id,
    )
    .unwrap_or_else(|e| panic!("target {:?} load_attachment failed: {e}", target));
    assert_eq!(loaded_att.data_url, expected_data_url);
}

#[test]
fn bidirectional_pure_file_matrix_round_trips_all_20_pairs_with_zero_usage_and_readable_media() {
    use crate::domain::TerminalPlatform;
    use crate::session_carry::{
        execute_session_carry_prepared, prepare_source_session, preview_session_carry_prepared,
        SessionCarryCache,
    };

    let pure_sources = [
        Source::Claude,
        Source::Codex,
        Source::Grok,
        Source::Pi,
        Source::Omp,
    ];
    let opencode = RejectOpencodeExecutor;

    for &source in &pure_sources {
        for &target in &pure_sources {
            let pair_tmp = tempfile::tempdir().unwrap();
            let home = pair_tmp.path();
            let scan_env = ScanEnv::new(home);
            let conn = store::open_memory().unwrap();
            let fx = create_rich_source_fixture(home, source);
            let bytes_before = fs::read(&fx.source_path).unwrap();
            let mtime_before = fs::metadata(&fx.source_path).unwrap().modified().unwrap();

            conversation::refresh(&conn, source, &scan_env.conversation_catalog_roots(source))
                .unwrap();
            crate::ingest::ingest_usage_with_env(&conn, &scan_env).unwrap();
            let usage_before: i64 = conn
                .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
                .unwrap();
            assert!(
                usage_before >= 1,
                "source {:?} fixture must produce billable usage before carry",
                source
            );

            let prepared = prepare_source_session(&conn, source, &fx.session_id).unwrap();
            let cache = SessionCarryCache::default();

            if target == source {
                let err = execute_session_carry_prepared(
                    &prepared,
                    &scan_env,
                    target,
                    None,
                    &cache,
                    &opencode,
                    TerminalPlatform::Macos,
                )
                .unwrap_err();
                assert!(err.contains("相同"), "unexpected same-source error: {err}");
                continue;
            }

            let preview =
                preview_session_carry_prepared(&prepared, &scan_env, target, &cache, &opencode)
                    .unwrap_or_else(|e| panic!("preview {:?} -> {:?} failed: {e}", source, target));

            let result = execute_session_carry_prepared(
                &prepared,
                &scan_env,
                target,
                Some(&preview.source_fingerprint),
                &cache,
                &opencode,
                TerminalPlatform::Macos,
            )
            .unwrap_or_else(|e| panic!("carry {:?} -> {:?} failed: {e}", source, target));

            assert!(!result.cached);

            // Re-ingest into the same DB -> total usage delta MUST be 0
            crate::ingest::ingest_usage_with_env(&conn, &scan_env).unwrap();
            let usage_after: i64 = conn
                .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                usage_after, usage_before,
                "carry {:?} -> {:?} increased total usage records from {} to {}",
                source, target, usage_before, usage_after
            );

            assert_carried_target_reingest_clean(home, &scan_env, target, &result, &fx.cwd);

            // Source file remains 0-byte untouched after carry
            assert_eq!(fs::read(&fx.source_path).unwrap(), bytes_before);
            assert_eq!(
                fs::metadata(&fx.source_path).unwrap().modified().unwrap(),
                mtime_before
            );
        }
    }
}

#[test]
fn opencode_source_and_injectable_cli_target_round_trip_and_reject_invalid_cli() {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use crate::domain::{SessionCarryMode, TerminalPlatform};
    use crate::session_carry::{
        execute_session_carry_prepared, prepare_source_session, preview_session_carry_prepared,
        OpenCodeImportExecutor, SessionCarryCache,
    };

    // 1. OpenCode as read-only source out -> Claude & Grok
    for target in [Source::Claude, Source::Grok] {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let scan_env = ScanEnv::new(home);
        let oc_fx = create_rich_source_fixture(home, Source::Opencode);
        let oc_bytes_before = fs::read(&oc_fx.source_path).unwrap();
        let oc_mtime_before = fs::metadata(&oc_fx.source_path)
            .unwrap()
            .modified()
            .unwrap();

        let oc_conn = store::open_memory().unwrap();
        conversation::refresh(
            &oc_conn,
            Source::Opencode,
            &scan_env.conversation_catalog_roots(Source::Opencode),
        )
        .unwrap();
        let oc_prepared =
            prepare_source_session(&oc_conn, Source::Opencode, &oc_fx.session_id).unwrap();
        let cache = SessionCarryCache::default();
        let preview = preview_session_carry_prepared(
            &oc_prepared,
            &scan_env,
            target,
            &cache,
            &RejectOpencodeExecutor,
        )
        .unwrap();
        let result = execute_session_carry_prepared(
            &oc_prepared,
            &scan_env,
            target,
            Some(&preview.source_fingerprint),
            &cache,
            &RejectOpencodeExecutor,
            TerminalPlatform::Macos,
        )
        .unwrap();
        assert_carried_target_reingest_clean(home, &scan_env, target, &result, &oc_fx.cwd);
        assert_eq!(fs::read(&oc_fx.source_path).unwrap(), oc_bytes_before);
        assert_eq!(
            fs::metadata(&oc_fx.source_path)
                .unwrap()
                .modified()
                .unwrap(),
            oc_mtime_before
        );
    }

    // 2. Claude -> OpenCode via injectable CLI executor that simulates `opencode session import`
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let scan_env = ScanEnv::new(home);
    let claude_fx = create_rich_source_fixture(home, Source::Claude);
    let claude_conn = store::open_memory().unwrap();
    conversation::refresh(
        &claude_conn,
        Source::Claude,
        &scan_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();
    let claude_prepared =
        prepare_source_session(&claude_conn, Source::Claude, &claude_fx.session_id).unwrap();

    let recorded_temp_paths: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));

    struct SimulatingOpenCodeExecutor {
        bin: PathBuf,
        dst_db: PathBuf,
        imported_id: String,
        recorded_temp_paths: Arc<Mutex<Vec<PathBuf>>>,
    }
    impl OpenCodeImportExecutor for SimulatingOpenCodeExecutor {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            Some(self.bin.clone())
        }
        fn run_import(&self, program: &Path, json_path: &Path) -> Result<String, String> {
            assert_eq!(program, self.bin);
            self.recorded_temp_paths
                .lock()
                .unwrap()
                .push(json_path.to_path_buf());
            let raw = fs::read_to_string(json_path).unwrap();
            assert!(!raw.contains("SECRET_THOUGHT"));
            assert!(!raw.contains("ENC_SIG_ABC123"));
            assert!(!raw.contains("\"tokens\""));
            assert!(!raw.contains("\"cost\""));
            assert!(!raw.contains("\"synthetic\": true"));
            assert!(raw.contains("\"<synthetic>\""));

            let doc: serde_json::Value = serde_json::from_str(&raw).unwrap();
            fs::create_dir_all(self.dst_db.parent().unwrap()).unwrap();
            let db = rusqlite::Connection::open(&self.dst_db).unwrap();
            init_opencode_schema(&db);
            let info = doc.get("info").unwrap();
            db.execute(
                "INSERT INTO session (id, title, directory, time_created, time_updated) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    &self.imported_id,
                    info.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    info.get("directory").and_then(|v| v.as_str()).unwrap_or(""),
                    info.pointer("/time/created").and_then(|v| v.as_i64()).unwrap_or(0),
                    info.pointer("/time/updated").and_then(|v| v.as_i64()).unwrap_or(0),
                ],
            )
            .unwrap();
            for message in doc.get("messages").and_then(|v| v.as_array()).unwrap() {
                let mut m_info = message.get("info").unwrap().clone();
                if let Some(obj) = m_info.as_object_mut() {
                    obj.insert(
                        "sessionID".to_string(),
                        serde_json::Value::String(self.imported_id.clone()),
                    );
                }
                let msg_id = m_info.get("id").and_then(|v| v.as_str()).unwrap();
                let created = m_info
                    .pointer("/time/created")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                db.execute(
                    "INSERT INTO message (id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![msg_id, &self.imported_id, created, m_info.to_string()],
                )
                .unwrap();
                for part in message.get("parts").and_then(|v| v.as_array()).unwrap() {
                    let mut p = part.clone();
                    if let Some(obj) = p.as_object_mut() {
                        obj.insert(
                            "sessionID".to_string(),
                            serde_json::Value::String(self.imported_id.clone()),
                        );
                    }
                    let part_id = p.get("id").and_then(|v| v.as_str()).unwrap();
                    db.execute(
                        "INSERT INTO part (id, message_id, session_id, time_created, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                        rusqlite::params![part_id, msg_id, &self.imported_id, created, p.to_string()],
                    )
                    .unwrap();
                }
            }
            Ok(self.imported_id.clone())
        }
    }

    let sim_exec = SimulatingOpenCodeExecutor {
        bin: PathBuf::from("/usr/local/bin/opencode"),
        dst_db: home.join(".local/share/opencode/opencode.db"),
        imported_id: "ses_imported_e2e_01".to_string(),
        recorded_temp_paths: Arc::clone(&recorded_temp_paths),
    };
    let cache = SessionCarryCache::default();
    let preview = preview_session_carry_prepared(
        &claude_prepared,
        &scan_env,
        Source::Opencode,
        &cache,
        &sim_exec,
    )
    .unwrap();
    let result = execute_session_carry_prepared(
        &claude_prepared,
        &scan_env,
        Source::Opencode,
        Some(&preview.source_fingerprint),
        &cache,
        &sim_exec,
        TerminalPlatform::Macos,
    )
    .unwrap();

    assert_eq!(result.target_mode, SessionCarryMode::OpencodeCli);
    assert_eq!(result.target_session_id, "ses_imported_e2e_01");
    assert!(result.target_path.is_none());
    assert!(result
        .resume
        .command
        .as_deref()
        .unwrap()
        .contains("opencode --session ses_imported_e2e_01"));
    // Temporary JSON payload must be deleted after import finishes
    let temp_paths = recorded_temp_paths.lock().unwrap().clone();
    assert_eq!(temp_paths.len(), 1);
    assert!(!temp_paths[0].exists());

    assert_carried_target_reingest_clean(
        home,
        &scan_env,
        Source::Opencode,
        &result,
        &claude_fx.cwd,
    );

    // 3. Unavailable OpenCode binary is rejected without touching SQLite
    let unavail_tmp = tempfile::tempdir().unwrap();
    let unavail_home = unavail_tmp.path();
    let unavail_env = ScanEnv::new(unavail_home);
    let unavail_fx = create_rich_source_fixture(unavail_home, Source::Claude);
    let unavail_conn = store::open_memory().unwrap();
    conversation::refresh(
        &unavail_conn,
        Source::Claude,
        &unavail_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();
    let unavail_prepared =
        prepare_source_session(&unavail_conn, Source::Claude, &unavail_fx.session_id).unwrap();

    let err = execute_session_carry_prepared(
        &unavail_prepared,
        &unavail_env,
        Source::Opencode,
        None,
        &SessionCarryCache::default(),
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap_err();
    assert!(err.contains("opencode"));
    assert!(!unavail_home
        .join(".local/share/opencode/opencode.db")
        .exists());

    // 4. Invalid returned session ID from CLI is rejected and NOT cached
    struct BadIdExecutor;
    impl OpenCodeImportExecutor for BadIdExecutor {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            Some(PathBuf::from("/usr/local/bin/opencode"))
        }
        fn run_import(&self, _program: &Path, _json_path: &Path) -> Result<String, String> {
            Ok("bad id\nwith spaces".to_string())
        }
    }
    let bad_cache = SessionCarryCache::default();
    let bad_err = execute_session_carry_prepared(
        &unavail_prepared,
        &unavail_env,
        Source::Opencode,
        None,
        &bad_cache,
        &BadIdExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap_err();
    assert!(bad_err.contains("无效") || bad_err.contains("会话 ID"));
}

#[test]
fn qoder_and_qoder_cn_are_readonly_sources_out_to_pure_file_and_opencode() {
    use std::path::PathBuf;

    use crate::domain::TerminalPlatform;
    use crate::session_carry::{
        execute_session_carry_prepared, prepare_source_session, preview_session_carry_prepared,
        OpenCodeImportExecutor, SessionCarryCache,
    };

    struct StubOpencodeExecutor;
    impl OpenCodeImportExecutor for StubOpencodeExecutor {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            Some(PathBuf::from("/usr/local/bin/opencode"))
        }
        fn run_import(&self, _program: &Path, json_path: &Path) -> Result<String, String> {
            let raw = fs::read_to_string(json_path).unwrap();
            assert!(raw.contains("\"<synthetic>\""));
            assert!(!raw.contains("SECRET_THOUGHT"));
            Ok("ses_from_qoder_01".to_string())
        }
    }

    for (readonly_src, targets) in [
        (Source::Qoder, vec![Source::Claude, Source::Opencode]),
        (Source::QoderCn, vec![Source::Codex, Source::Grok]),
    ] {
        for target in targets {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path();
            let scan_env = ScanEnv::new(home);
            let conn = store::open_memory().unwrap();
            let fx = create_rich_source_fixture(home, readonly_src);
            let bytes_before = fs::read(&fx.source_path).unwrap();
            let mtime_before = fs::metadata(&fx.source_path).unwrap().modified().unwrap();

            conversation::refresh(
                &conn,
                readonly_src,
                &scan_env.conversation_catalog_roots(readonly_src),
            )
            .unwrap();
            let prepared = prepare_source_session(&conn, readonly_src, &fx.session_id).unwrap();
            let cache = SessionCarryCache::default();
            let preview = preview_session_carry_prepared(
                &prepared,
                &scan_env,
                target,
                &cache,
                &StubOpencodeExecutor,
            )
            .unwrap();

            let result = execute_session_carry_prepared(
                &prepared,
                &scan_env,
                target,
                Some(&preview.source_fingerprint),
                &cache,
                &StubOpencodeExecutor,
                TerminalPlatform::Macos,
            )
            .unwrap();
            if target != Source::Opencode {
                assert_carried_target_reingest_clean(home, &scan_env, target, &result, &fx.cwd);
            } else {
                assert_eq!(result.target_session_id, "ses_from_qoder_01");
            }
            assert_eq!(fs::read(&fx.source_path).unwrap(), bytes_before);
            assert_eq!(
                fs::metadata(&fx.source_path).unwrap().modified().unwrap(),
                mtime_before
            );
        }
    }

    // Carrying INTO Qoder or QoderCn must be rejected
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let scan_env = ScanEnv::new(home);
    let conn = store::open_memory().unwrap();
    let claude_fx = create_rich_source_fixture(home, Source::Claude);
    conversation::refresh(
        &conn,
        Source::Claude,
        &scan_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();
    let claude_prepared =
        prepare_source_session(&conn, Source::Claude, &claude_fx.session_id).unwrap();
    for forbidden_target in [Source::Qoder, Source::QoderCn] {
        assert!(execute_session_carry_prepared(
            &claude_prepared,
            &scan_env,
            forbidden_target,
            None,
            &SessionCarryCache::default(),
            &RejectOpencodeExecutor,
            TerminalPlatform::Macos,
        )
        .is_err());
    }
}

#[test]
fn pre_write_secondary_verification_rejects_stale_fingerprint_and_midflight_mutation() {
    use crate::domain::TerminalPlatform;
    use crate::session_carry::{
        execute_session_carry_prepared, execute_session_carry_with_pre_write_hook,
        prepare_source_session, preview_session_carry_prepared, SessionCarryCache,
    };

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let scan_env = ScanEnv::new(home);
    let fx = create_rich_source_fixture(home, Source::Claude);
    let conn = store::open_memory().unwrap();
    conversation::refresh(
        &conn,
        Source::Claude,
        &scan_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();

    // Case 1: Stale expected_source_fingerprint rejected before write
    let prepared = prepare_source_session(&conn, Source::Claude, &fx.session_id).unwrap();
    let preview = preview_session_carry_prepared(
        &prepared,
        &scan_env,
        Source::Codex,
        &SessionCarryCache::default(),
        &RejectOpencodeExecutor,
    )
    .unwrap();
    let err = execute_session_carry_prepared(
        &prepared,
        &scan_env,
        Source::Codex,
        Some("stale-fingerprint-0000"),
        &SessionCarryCache::default(),
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap_err();
    assert!(
        err.contains("变化") || err.contains("重新预览"),
        "got: {err}"
    );
    assert!(!home.join(".codex/sessions").exists());

    // Case 2: Source mutates mid-flight right before atomic write -> pre-write secondary check blocks write
    let source_path_for_hook = fx.source_path.clone();
    let err = execute_session_carry_with_pre_write_hook(
        &prepared,
        &scan_env,
        Source::Codex,
        Some(&preview.source_fingerprint),
        &SessionCarryCache::default(),
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
        || {
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .append(true)
                .open(&source_path_for_hook)
                .unwrap();
            writeln!(
                file,
                "{{\"type\":\"user\",\"sessionId\":\"claude-rich\",\"timestamp\":\"2026-10-03T10:05:00Z\",\"cwd\":\"/work/alpha\",\"message\":{{\"role\":\"user\",\"content\":\"mutated midflight\"}}}}"
            )
            .unwrap();
        },
    )
    .unwrap_err();
    assert!(
        err.contains("变化") || err.contains("二次校验"),
        "got: {err}"
    );
    assert!(
        !home.join(".codex/sessions").exists(),
        "no target file may be written after secondary verification fails"
    );
}

#[test]
fn idempotency_cache_deduplicates_repeat_and_concurrent_clicks_and_invalidates_on_change() {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::time::Duration;

    use crate::domain::TerminalPlatform;
    use crate::session_carry::{
        execute_session_carry_prepared, execute_session_carry_with_pre_write_hook,
        prepare_source_session, preview_session_carry_prepared, OpenCodeImportExecutor,
        SessionCarryCache,
    };

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let scan_env = ScanEnv::new(home);
    let fx = create_rich_source_fixture(home, Source::Claude);
    let conn = store::open_memory().unwrap();
    conversation::refresh(
        &conn,
        Source::Claude,
        &scan_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();
    let prepared = prepare_source_session(&conn, Source::Claude, &fx.session_id).unwrap();
    let cache = Arc::new(SessionCarryCache::default());
    let preview = preview_session_carry_prepared(
        &prepared,
        &scan_env,
        Source::Codex,
        &cache,
        &RejectOpencodeExecutor,
    )
    .unwrap();
    let expected_fp = preview.source_fingerprint.clone();

    // 1. Concurrent clicks on PureFile target (4 threads racing simultaneously)
    let write_count = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(4));

    let results: Vec<_> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..4 {
            let prepared = &prepared;
            let scan_env = &scan_env;
            let expected_fp = expected_fp.as_str();
            let cache = Arc::clone(&cache);
            let write_count = Arc::clone(&write_count);
            let barrier = Arc::clone(&barrier);
            handles.push(scope.spawn(move || {
                barrier.wait();
                execute_session_carry_with_pre_write_hook(
                    prepared,
                    scan_env,
                    Source::Codex,
                    Some(expected_fp),
                    &cache,
                    &RejectOpencodeExecutor,
                    TerminalPlatform::Macos,
                    || {
                        write_count.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(60));
                    },
                )
                .unwrap()
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    assert_eq!(
        write_count.load(Ordering::SeqCst),
        1,
        "concurrent clicks must execute pure-file creation exactly once"
    );
    let first_id = results[0].target_session_id.clone();
    assert!(results.iter().all(|r| r.target_session_id == first_id));
    assert_eq!(results.iter().filter(|r| !r.cached).count(), 1);
    assert_eq!(results.iter().filter(|r| r.cached).count(), 3);

    // Count actual files created in Codex root -> exactly 1
    let codex_files =
        crate::session_files::walk_files(&home.join(".codex/sessions"), "jsonl").unwrap();
    assert_eq!(codex_files.len(), 1);

    // 2. Sequential repeat click hits cache directly
    let repeat = execute_session_carry_prepared(
        &prepared,
        &scan_env,
        Source::Codex,
        Some(&expected_fp),
        &cache,
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap();
    assert!(repeat.cached);
    assert_eq!(repeat.target_session_id, first_id);

    // 3. Deleting the cached pure-file target self-heals on next click
    fs::remove_file(&codex_files[0]).unwrap();
    let recreated = execute_session_carry_prepared(
        &prepared,
        &scan_env,
        Source::Codex,
        Some(&expected_fp),
        &cache,
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap();
    assert!(!recreated.cached);
    assert_ne!(recreated.target_session_id, first_id);
    assert!(std::path::Path::new(recreated.target_path.as_ref().unwrap()).is_file());

    // 4. Concurrent clicks on OpenCode CLI target invoke CLI exactly once
    struct CountingOpencodeExecutor(AtomicUsize);
    impl OpenCodeImportExecutor for CountingOpencodeExecutor {
        fn find_opencode_binary(&self) -> Option<PathBuf> {
            Some(PathBuf::from("/usr/local/bin/opencode"))
        }
        fn run_import(&self, _program: &Path, _json_path: &Path) -> Result<String, String> {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            std::thread::sleep(Duration::from_millis(50));
            Ok(format!("ses_concurrent_oc_{n}"))
        }
    }
    let oc_exec = CountingOpencodeExecutor(AtomicUsize::new(0));
    let oc_barrier = Arc::new(Barrier::new(4));
    let oc_results: Vec<_> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..4 {
            let prepared = &prepared;
            let scan_env = &scan_env;
            let expected_fp = expected_fp.as_str();
            let cache = Arc::clone(&cache);
            let oc_exec = &oc_exec;
            let oc_barrier = Arc::clone(&oc_barrier);
            handles.push(scope.spawn(move || {
                oc_barrier.wait();
                execute_session_carry_prepared(
                    prepared,
                    scan_env,
                    Source::Opencode,
                    Some(expected_fp),
                    &cache,
                    oc_exec,
                    TerminalPlatform::Macos,
                )
                .unwrap()
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(oc_exec.0.load(Ordering::SeqCst), 1);
    assert!(oc_results
        .iter()
        .all(|r| r.target_session_id == "ses_concurrent_oc_1"));
    assert_eq!(oc_results.iter().filter(|r| !r.cached).count(), 1);
    assert_eq!(oc_results.iter().filter(|r| r.cached).count(), 3);

    // 5. Mutating source file invalidates cache and creates a fresh target session ID
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&fx.source_path)
            .unwrap();
        writeln!(
            file,
            "{{\"type\":\"user\",\"sessionId\":\"claude-rich\",\"timestamp\":\"2026-10-03T10:10:00Z\",\"cwd\":\"/work/alpha\",\"message\":{{\"role\":\"user\",\"content\":\"新增追问\"}}}}"
        )
        .unwrap();
    }
    conversation::refresh(
        &conn,
        Source::Claude,
        &scan_env.conversation_catalog_roots(Source::Claude),
    )
    .unwrap();
    let updated_prepared = prepare_source_session(&conn, Source::Claude, &fx.session_id).unwrap();
    let updated_preview = preview_session_carry_prepared(
        &updated_prepared,
        &scan_env,
        Source::Codex,
        &cache,
        &RejectOpencodeExecutor,
    )
    .unwrap();
    let after_change = execute_session_carry_prepared(
        &updated_prepared,
        &scan_env,
        Source::Codex,
        Some(&updated_preview.source_fingerprint),
        &cache,
        &RejectOpencodeExecutor,
        TerminalPlatform::Macos,
    )
    .unwrap();
    assert!(!after_change.cached);
    assert_ne!(after_change.target_session_id, recreated.target_session_id);
}

#[test]
fn parse_opencode_import_session_id_accepts_valid_formats_and_rejects_malicious_output() {
    use crate::session_carry::parse_opencode_import_session_id;

    assert_eq!(
        parse_opencode_import_session_id("ses_abc_123").unwrap(),
        "ses_abc_123"
    );
    assert_eq!(
        parse_opencode_import_session_id(r#"{"id":"ses_json_1"}"#).unwrap(),
        "ses_json_1"
    );
    assert_eq!(
        parse_opencode_import_session_id(r#"{"info":{"id":"ses_nested_2"}}"#).unwrap(),
        "ses_nested_2"
    );
    assert_eq!(
        parse_opencode_import_session_id("Imported session: ses_line_3\n").unwrap(),
        "ses_line_3"
    );

    assert!(parse_opencode_import_session_id("").is_err());
    assert!(parse_opencode_import_session_id("   \n").is_err());
    assert!(parse_opencode_import_session_id("../escape").is_err());
    assert!(parse_opencode_import_session_id("bad;rm -rf /").is_err());
    assert!(parse_opencode_import_session_id("ok line\nanother random line").is_err());
}

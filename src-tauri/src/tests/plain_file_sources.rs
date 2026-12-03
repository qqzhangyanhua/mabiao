use std::{fs, path::Path};

use crate::conversation;
use crate::domain::{ConversationEventKind, ConversationExportFormat, ConversationQuery, Source};
use crate::scan_paths::ScanEnv;
use crate::{ingest, store};

const CLINE_UI: &str = include_str!("../../tests/fixtures/cline-ide.ui_messages.json");
const CLINE_HISTORY: &str =
    include_str!("../../tests/fixtures/cline-ide.api_conversation_history.json");

fn write(home: &Path, relative: &str, body: impl AsRef<[u8]>) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn cline_ide_ingests_task_usage_and_indexes_conversation() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let dir = ".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks/1786366800000";
    write(home, &format!("{dir}/ui_messages.json"), CLINE_UI);
    write(
        home,
        &format!("{dir}/api_conversation_history.json"),
        CLINE_HISTORY,
    );
    write(
        home,
        &format!("{dir}/task_metadata.json"),
        crate::test_support::fixture("cline-ide.task_metadata.json"),
    );
    let conn = store::open_memory().unwrap();
    let first = ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(first.files_failed, 0, "{first:?}");
    assert_eq!(first.records_written, 2);
    let second = ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(second.records_written, 0);
    assert_eq!(second.files_skipped, 1);
    assert!(Source::parse("cline_ide").is_some());

    let detail =
        conversation::load_parsed_detail(&conn, home, "cline_ide", "1786366800000").unwrap();
    assert!(detail
        .events
        .iter()
        .any(|event| event.kind == ConversationEventKind::Plan));
    let search = conversation::sessions_page(
        &conn,
        &ConversationQuery {
            search: Some("Cline fixture answer".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(search.rows.len(), 1);
    let raw = conversation::build_export(
        &conn,
        home,
        "cline_ide",
        "1786366800000",
        ConversationExportFormat::Json,
    )
    .unwrap();
    assert!(raw.default_name.ends_with(".json"));
    assert_eq!(raw.content, CLINE_HISTORY.as_bytes());
}

const CONTINUE_ID: &str = "abc00000-1111-4222-8333-444455556666";
const COPILOT_ID: &str = "cafe0000-1111-4222-8333-444455556666";
const KIRO_ID: &str = "sess_aaab0000-1111-4222-8333-444455556666";
const KIRO_DIR: &str = ".kiro/sessions/example/sess_aaab0000-1111-4222-8333-444455556666";

#[test]
fn four_plain_file_sources_publish_usage_search_event_pages_and_native_exports() {
    use crate::domain::{ConversationEventAnchor as Anchor, ConversationEventCategory as Category};
    use ConversationEventKind::{Message, Plan, ToolCall, ToolResult};

    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    crate::test_support::write_all_source_fixtures(home);
    let conn = store::open_memory().unwrap();
    let first = ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(first.files_failed, 0, "{first:?}");

    let fixtures = [
        (
            "cline_ide",
            "1786366800000",
            "Cline fixture answer",
            "json",
            "cline-ide.api_conversation_history.json",
        ),
        (
            "continue_dev",
            CONTINUE_ID,
            "Continue fixture answer",
            "json",
            "continue-session.json",
        ),
        (
            "copilot_chat",
            COPILOT_ID,
            "Copilot fixture answer",
            "jsonl",
            "copilot-chat-session.jsonl",
        ),
        (
            "kiro",
            KIRO_ID,
            "Kiro fixture answer",
            "jsonl",
            "kiro-messages.jsonl",
        ),
    ];
    for (source, id, answer, extension, fixture) in fixtures {
        let issues: Vec<_> = first
            .conversation_issues
            .iter()
            .filter(|issue| issue.source == source)
            .collect();
        assert!(issues.is_empty(), "{issues:?}");
        let sessions = conversation::sessions_page(
            &conn,
            &ConversationQuery {
                sources: vec![source.into()],
                search: Some(answer.into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sessions.rows.len(), 1, "{source}");
        assert_eq!(sessions.rows[0].session_id, id);
        let mut anchor = Anchor::First;
        let mut kinds = Vec::new();
        loop {
            let page = conversation::load_events_with_category(
                &conn,
                home,
                source,
                id,
                anchor,
                2,
                Category::All,
            )
            .unwrap();
            assert!(
                !page.events.is_empty() && page.events.len() <= 2,
                "{source}"
            );
            kinds.extend(page.events.iter().map(|event| event.kind));
            if !page.has_more_after {
                break;
            }
            anchor = Anchor::After {
                sequence: page.events.last().unwrap().sequence,
            };
        }
        kinds.retain(|kind| matches!(kind, Message | Plan | ToolCall | ToolResult));
        assert_eq!(
            kinds,
            [Message, Plan, ToolCall, ToolResult, Message],
            "{source}"
        );

        let raw =
            conversation::build_export(&conn, home, source, id, ConversationExportFormat::Json)
                .unwrap();
        assert!(
            raw.default_name.ends_with(&format!(".{extension}")),
            "{source}"
        );
        assert_eq!(
            raw.content,
            crate::test_support::fixture(fixture).as_bytes()
        );

        let parsed_source = Source::parse(source).unwrap();
        let mut usage: Vec<_> = store::load_all(&conn)
            .unwrap()
            .into_iter()
            .filter(|record| record.source == parsed_source)
            .collect();
        usage.sort_by_key(|record| record.input_tokens);
        let observed: Vec<_> = usage
            .iter()
            .map(|record| {
                assert_eq!((record.ttft_ms, record.decode_ms), (None, None), "{source}");
                (
                    record.input_tokens,
                    record.cache_read_tokens,
                    record.cache_creation_tokens,
                    record.output_tokens,
                    record.native_cost,
                )
            })
            .collect();
        let expected = match parsed_source {
            Source::ClineIde => vec![(50, 150, 0, 30, None), (100, 50, 10, 20, Some(0.01))],
            Source::ContinueDev => vec![(400, 120, 30, 60, None)],
            Source::CopilotChat => vec![(400, 200, 0, 80, None)],
            Source::Kiro => vec![],
            _ => unreachable!(),
        };
        assert_eq!(observed, expected, "{source}");
    }

    let second = ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(second.records_written, 0);
    assert_eq!(second.files_skipped, first.files_seen);
}

#[test]
fn scan_paths_discover_plain_file_sources_in_wsl_and_honor_environment_overrides() {
    let host = tempfile::tempdir().unwrap();
    let wsl = tempfile::tempdir().unwrap();
    let home = host.path();
    let linux = wsl.path();
    let cases = [
        (
            Source::ClineIde,
            "CLINE_IDE_TASKS_DIR",
            ".vscode-server/data/User/globalStorage/saoudrizwan.claude-dev/tasks",
            "task/ui_messages.json",
            "cline-ide.ui_messages.json",
            "",
        ),
        (
            Source::ContinueDev,
            "CONTINUE_GLOBAL_DIR",
            ".continue/sessions",
            "example.json",
            "continue-session.json",
            "sessions",
        ),
        (
            Source::CopilotChat,
            "COPILOT_CHAT_USER_DIR",
            ".vscode-server/data/User/workspaceStorage",
            "example/chatSessions/example.jsonl",
            "copilot-chat-session.jsonl",
            "workspaceStorage",
        ),
        (
            Source::Kiro,
            "KIRO_SESSIONS_DIR",
            ".kiro/sessions",
            "example/sess_kiro/messages.jsonl",
            "kiro-messages.jsonl",
            "",
        ),
    ];
    let mut projected = ScanEnv::new(home).with_wsl_homes([linux.to_path_buf()]);
    for (source, var, root, path, fixture, leaf) in cases {
        let body = crate::test_support::fixture(fixture);
        write(linux, &format!("{root}/{path}"), &body);
        let scans = projected.usage_scan_dirs(source);
        assert!(scans.contains(&linux.join(root)), "{source:?}");
        assert!(projected
            .conversation_catalog_roots(source)
            .contains(&linux.join(root)));

        let override_root = home.join(source.as_str());
        write(
            &override_root,
            format!("{leaf}/{path}").trim_start_matches('/'),
            body,
        );
        projected = projected.with_env_override(var, vec![override_root.clone()]);
        assert_eq!(
            projected.usage_scan_dirs(source).first(),
            Some(&override_root.join(leaf))
        );
        assert!(!projected
            .conversation_catalog_roots(source)
            .contains(&linux.join(root)));
    }

    for env in [
        ScanEnv::new(home).with_wsl_homes([linux.to_path_buf()]),
        projected,
    ] {
        let conn = store::open_memory().unwrap();
        let report = ingest::ingest_all_with_env(&conn, &env).unwrap();
        assert_eq!(report.files_failed, 0, "{report:?}");
        for (source, ..) in cases {
            let row = report
                .sources
                .iter()
                .find(|row| row.source == source.as_str())
                .unwrap();
            assert_eq!(row.files_parsed, 1, "{source:?}");
        }
    }
}

#[test]
fn kiro_keeps_last_token_snapshot_per_execution_and_ignores_credits() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let fixture = crate::test_support::fixture("kiro-messages.jsonl");
    write(
        home,
        &format!("{KIRO_DIR}/session.json"),
        crate::test_support::fixture("kiro-session.json"),
    );
    write(
        home,
        &format!("{KIRO_DIR}/messages.jsonl"),
        format!(
            r#"{fixture}{{"id":"kiro-9","timestamp":"2026-08-10T13:00:06Z","payload":{{"type":"usage_summary","executionId":"turn-kiro","tokenUsage":{{"inputTokens":170,"outputTokens":30}}}}}}
{{"id":"kiro-10","timestamp":"2026-08-10T13:00:07Z","payload":{{"type":"usage_summary","executionId":"turn-kiro","tokenUsage":{{"inputTokens":180,"outputTokens":40,"cacheReadInputTokens":75,"cacheCreationInputTokens":10}}}}}}
{{"id":"kiro-10","timestamp":"2026-08-10T13:00:07Z","payload":{{"type":"usage_summary","executionId":"turn-kiro","tokenUsage":{{"inputTokens":180,"outputTokens":40,"cacheReadInputTokens":75,"cacheCreationInputTokens":10}}}}}}
"#
        ),
    );
    let conn = store::open_memory().unwrap();
    ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.session_id, KIRO_ID);
    assert_eq!(
        (
            record.input_tokens,
            record.cache_read_tokens,
            record.cache_creation_tokens,
            record.output_tokens
        ),
        (180, 75, 10, 40)
    );
    assert_eq!(
        (record.native_cost, record.ttft_ms, record.decode_ms),
        (None, None, None)
    );
}

#[test]
fn continue_ide_token_log_has_usage_independent_of_its_conversation_files() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    write(
        home,
        ".continue/dev_data/0.2.0/tokensGenerated.jsonl",
        crate::test_support::fixture("continue-tokens-generated.jsonl"),
    );
    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all_with_env(&conn, &ScanEnv::new(home)).unwrap();
    assert_eq!(report.files_failed, 0, "{:?}", report.issues);
    let records = store::load_all(&conn).unwrap();
    let [usage] = records.as_slice() else {
        panic!("expected one Continue usage record")
    };
    assert_eq!(usage.source, Source::ContinueDev);
    assert_eq!(
        (
            usage.input_tokens,
            usage.output_tokens,
            usage.cache_read_tokens
        ),
        (80, 10, 0)
    );
    assert!(usage.session_id.is_empty());
    assert_eq!(usage.native_cost, None);
}

#[test]
fn copilot_replaces_usage_when_vscode_copies_the_session_to_a_workspace() {
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let old_path =
        format!(".config/Code/User/globalStorage/emptyWindowChatSessions/{COPILOT_ID}.json");
    let new_path =
        format!(".config/Code/User/workspaceStorage/example/chatSessions/{COPILOT_ID}.jsonl");
    let snapshot = json!({
        "sessionId": COPILOT_ID,
        "creationDate": 1786366800000_i64,
        "requests": [{
            "requestId": "request-copilot",
            "modelId": "copilot/gpt-4.1",
            "message": "Read the sample",
            "response": "Legacy sample answer",
            "promptTokens": 125,
            "completionTokens": 40,
        }],
    });
    write(home, &old_path, snapshot.to_string());
    let old = fs::OpenOptions::new()
        .write(true)
        .open(home.join(&old_path))
        .unwrap();
    old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_786_366_800))
        .unwrap();

    let conn = store::open_memory().unwrap();
    let env = ScanEnv::new(home);
    ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(store::load_all(&conn).unwrap()[0].total_tokens, 165);
    let raw = conversation::build_export(
        &conn,
        home,
        "copilot_chat",
        COPILOT_ID,
        ConversationExportFormat::Json,
    )
    .unwrap();
    assert!(raw.default_name.ends_with(".json"));
    let search = conversation::sessions_page(
        &conn,
        &ConversationQuery {
            search: Some("Legacy sample answer".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(search.rows.len(), 1);

    let upgraded = crate::test_support::fixture("copilot-chat-session.jsonl");
    write(home, &new_path, &upgraded);
    let report = ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(report.files_seen, 1);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].total_tokens, 680);

    // A valid JSON value of the wrong shape cannot overwrite a trusted cached session.
    write(home, &new_path, format!("{upgraded}[]\n"));
    let report = ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(report.files_failed, 1);
    assert_eq!(store::load_all(&conn).unwrap(), records);
}

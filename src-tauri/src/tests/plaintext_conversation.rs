use crate::conversation::{self, conversation_adapter};
use crate::domain::{
    ConversationEventAnchor, ConversationEventKind, ConversationExportFormat, ConversationQuery,
    Source,
};
use crate::test_support::*;

struct Expect {
    source: Source,
    session_id: &'static str,
    title: &'static str,
    project: &'static str,
    phrase: &'static str,
    extension: &'static str,
}

const SESSIONS: [Expect; 4] = [
    Expect {
        source: Source::ClineIde,
        session_id: "task-cline-ide-1",
        title: "Implement the Cline IDE adapter",
        project: "/work/cline-ide",
        phrase: "Implement the Cline IDE adapter",
        extension: "json",
    },
    Expect {
        source: Source::ContinueDev,
        session_id: "sess-continue-1",
        title: "Wire the Continue adapter",
        project: "/work/continue",
        phrase: "Wire the Continue adapter",
        extension: "json",
    },
    Expect {
        source: Source::CopilotChat,
        session_id: "sess-copilot-chat-1",
        title: "Explain the Copilot chat log",
        project: "",
        phrase: "Explain the Copilot chat log",
        extension: "jsonl",
    },
    Expect {
        source: Source::Kiro,
        session_id: "sess-kiro-1",
        title: "Inspect the Kiro session",
        project: "/work/kiro",
        phrase: "Inspect the Kiro session",
        extension: "jsonl",
    },
];

#[test]
fn plaintext_sessions_feed_catalog_search_events_and_native_export() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_all_source_fixtures(home);
    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all_with_overrides(&conn, home, &Default::default()).unwrap();
    assert_eq!(report.files_failed, 0, "{report:?}");
    assert_eq!(conversation::CONVERSATION_ADAPTER_VERSION, 20);

    for expect in SESSIONS {
        let adapter = conversation_adapter(expect.source).unwrap();
        assert!(adapter.has_conversation_body);

        let page = conversation::sessions_page(
            &conn,
            &ConversationQuery {
                sources: vec![expect.source.as_str().into()],
                ..ConversationQuery::default()
            },
        )
        .unwrap();
        let row = page
            .rows
            .iter()
            .find(|row| row.session_id == expect.session_id)
            .unwrap_or_else(|| panic!("{} missing from catalog: {page:?}", expect.source.as_str()));
        assert_eq!(row.title, expect.title);
        assert_eq!(row.project, expect.project);

        let detail = conversation::load_parsed_detail(
            &conn,
            home,
            expect.source.as_str(),
            expect.session_id,
        )
        .unwrap();
        assert!(detail
            .events
            .iter()
            .any(|event| event.kind == ConversationEventKind::Message));
        assert!(detail
            .events
            .iter()
            .any(|event| event.kind == ConversationEventKind::Plan));
        assert!(detail
            .events
            .iter()
            .any(|event| event.kind == ConversationEventKind::ToolCall));
        assert!(detail
            .events
            .iter()
            .any(|event| event.kind == ConversationEventKind::ToolResult));

        let search = conversation::sessions_page(
            &conn,
            &ConversationQuery {
                search: Some(expect.phrase.to_string()),
                ..ConversationQuery::default()
            },
        )
        .unwrap();
        assert!(
            search
                .rows
                .iter()
                .any(|row| row.source == expect.source.as_str()
                    && row.session_id == expect.session_id),
            "{} search missed {}",
            expect.source.as_str(),
            expect.phrase
        );

        let first = conversation::load_events(
            &conn,
            home,
            expect.source.as_str(),
            expect.session_id,
            ConversationEventAnchor::First,
            1,
        )
        .unwrap();
        assert_eq!(first.events.len(), 1);
        assert!(first.has_more_after);
        let next = conversation::load_events(
            &conn,
            home,
            expect.source.as_str(),
            expect.session_id,
            ConversationEventAnchor::After {
                sequence: first.events[0].sequence,
            },
            50,
        )
        .unwrap();
        assert!(!next.events.is_empty());
        assert!(next.events[0].sequence > first.events[0].sequence);

        let exported = conversation::build_export(
            &conn,
            home,
            expect.source.as_str(),
            expect.session_id,
            ConversationExportFormat::Json,
        )
        .unwrap();
        assert!(exported
            .default_name
            .ends_with(&format!(".{}", expect.extension)));
        let body = String::from_utf8(exported.content).unwrap();
        assert!(body.contains(expect.phrase));
        assert_conversation_index_matches_parse(
            &conn,
            home,
            expect.source.as_str(),
            expect.session_id,
        );
    }
}

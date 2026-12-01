use crate::domain::{ConversationEventAnchor, ConversationEventCategory};
use crate::test_support::*;

fn seed_codex_named(
    home: &std::path::Path,
    file_name: &str,
    fixture_name: &str,
) -> std::path::PathBuf {
    write_home_fixture(
        home,
        &format!(".codex/sessions/2026/08/{file_name}"),
        fixture_name,
    )
}

fn mark_session_unready(conn: &rusqlite::Connection, source: &str, session_id: &str) {
    conn.execute(
        "DELETE FROM conversation_events WHERE source = ?1 AND session_id = ?2",
        rusqlite::params![source, session_id],
    )
    .unwrap();
    conn.execute(
        r#"
        UPDATE conversation_sessions
        SET adapter_version = 0, event_index_generation = NULL
        WHERE source = ?1 AND session_id = ?2
        "#,
        rusqlite::params![source, session_id],
    )
    .unwrap();
    conn.execute(
        r#"
        UPDATE conversation_session_files
        SET adapter_version = 0
        WHERE source = ?1 AND session_id = ?2
        "#,
        rusqlite::params![source, session_id],
    )
    .unwrap();
}

fn strip_details(
    mut events: Vec<crate::domain::ConversationEvent>,
) -> Vec<crate::domain::ConversationEvent> {
    for event in &mut events {
        event.details = serde_json::Value::Null;
    }
    events
}

fn kinds_and_sequences(events: &[crate::domain::ConversationEvent]) -> Vec<(&str, u32)> {
    events
        .iter()
        .map(|event| (event.kind.as_str(), event.sequence))
        .collect()
}

fn load_page(
    conn: &rusqlite::Connection,
    home: &std::path::Path,
    anchor: ConversationEventAnchor,
    limit: u32,
) -> crate::domain::ConversationEventPage {
    crate::conversation::load_events(conn, home, "codex", "semantic-1", anchor, limit).unwrap()
}

#[test]
fn event_page_first_and_last_report_neighbors() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let detail = crate::conversation::load_detail(&conn, home, "codex", "semantic-1").unwrap();
    assert_eq!(detail.event_count, 10);

    let first = load_page(&conn, home, ConversationEventAnchor::First, 3);
    assert_eq!(
        kinds_and_sequences(&first.events),
        vec![("system_status", 0), ("model_change", 1), ("message", 2),]
    );
    assert!(!first.has_more_before);
    assert!(first.has_more_after);

    let last = load_page(&conn, home, ConversationEventAnchor::Last, 3);
    assert_eq!(
        kinds_and_sequences(&last.events),
        vec![("model_change", 7), ("error", 8), ("unadapted", 9),]
    );
    assert!(last.has_more_before);
    assert!(!last.has_more_after);
}

#[test]
fn event_page_before_and_after_walk_by_sequence() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let earlier = load_page(
        &conn,
        home,
        ConversationEventAnchor::Before { sequence: 7 },
        3,
    );
    assert_eq!(
        kinds_and_sequences(&earlier.events),
        vec![("plan", 4), ("tool_call", 5), ("tool_result", 6)]
    );
    assert!(earlier.has_more_before);
    assert!(earlier.has_more_after);

    let later = load_page(
        &conn,
        home,
        ConversationEventAnchor::After { sequence: 2 },
        3,
    );
    assert_eq!(
        kinds_and_sequences(&later.events),
        vec![("message", 3), ("plan", 4), ("tool_call", 5)]
    );
    assert!(later.has_more_before);
    assert!(later.has_more_after);
}

#[test]
fn event_page_exact_page_and_multiple_of_limit_have_no_trailing_neighbor() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let whole = load_page(&conn, home, ConversationEventAnchor::First, 10);
    assert_eq!(whole.events.len(), 10);
    assert!(!whole.has_more_before);
    assert!(!whole.has_more_after);

    let first_half = load_page(&conn, home, ConversationEventAnchor::First, 5);
    assert_eq!(
        first_half
            .events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 4]
    );
    assert!(!first_half.has_more_before);
    assert!(first_half.has_more_after);

    let second_half = load_page(
        &conn,
        home,
        ConversationEventAnchor::After { sequence: 4 },
        5,
    );
    assert_eq!(
        second_half
            .events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![5, 6, 7, 8, 9]
    );
    assert!(second_half.has_more_before);
    assert!(!second_half.has_more_after);
}

#[test]
fn event_page_out_of_range_anchors_are_empty_with_the_other_side_open() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let before_start = load_page(
        &conn,
        home,
        ConversationEventAnchor::Before { sequence: 0 },
        3,
    );
    assert!(before_start.events.is_empty());
    assert!(!before_start.has_more_before);
    assert!(before_start.has_more_after);

    let after_end = load_page(
        &conn,
        home,
        ConversationEventAnchor::After { sequence: 9 },
        3,
    );
    assert!(after_end.events.is_empty());
    assert!(after_end.has_more_before);
    assert!(!after_end.has_more_after);
}

#[test]
fn event_page_with_no_rows_has_no_neighbors() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    conn.execute(
        "DELETE FROM conversation_events WHERE source = 'codex' AND session_id = 'semantic-1'",
        [],
    )
    .unwrap();

    let detail = crate::conversation::load_detail(&conn, home, "codex", "semantic-1").unwrap();
    assert_eq!(detail.event_count, 0);

    let page = crate::conversation::load_events(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::Last,
        200,
    )
    .unwrap();
    assert!(page.events.is_empty());
    assert!(!page.has_more_before);
    assert!(!page.has_more_after);
}

#[test]
fn event_page_fallback_matches_index_after_stripping_details() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    mark_session_unready(&conn, "codex", "semantic-1");

    let fallback = crate::conversation::load_events(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::Last,
        4,
    )
    .unwrap();
    assert!(
        fallback.events.iter().any(|event| !event.details.is_null()),
        "未就绪时应走整份解析，details 仍在"
    );

    crate::conversation::backfill_event_index(&conn, home).unwrap();
    let indexed = crate::conversation::load_events(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::Last,
        4,
    )
    .unwrap();
    assert!(
        indexed.events.iter().all(|event| event.details.is_null()),
        "就绪后应走索引，details 不在库里"
    );
    assert_eq!(indexed.has_more_before, fallback.has_more_before);
    assert_eq!(indexed.has_more_after, fallback.has_more_after);
    assert_eq!(indexed.events, strip_details(fallback.events));
}

#[test]
fn event_page_filters_all_five_categories_with_total_count_and_neighbors() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let load_cat =
        |anchor: ConversationEventAnchor, limit: u32, category: ConversationEventCategory| {
            crate::conversation::load_events_with_category(
                &conn,
                home,
                "codex",
                "semantic-1",
                anchor,
                limit,
                category,
            )
            .unwrap()
        };

    let all = load_cat(
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::All,
    );
    assert_eq!(all.total_count, 10);
    assert_eq!(all.events.len(), 10);

    let user = load_cat(
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::User,
    );
    assert_eq!(user.total_count, 1);
    assert_eq!(kinds_and_sequences(&user.events), vec![("message", 2)]);
    assert!(!user.has_more_before);
    assert!(!user.has_more_after);

    let assistant_all = load_cat(
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::Assistant,
    );
    assert_eq!(assistant_all.total_count, 2);
    assert_eq!(
        kinds_and_sequences(&assistant_all.events),
        vec![("message", 3), ("plan", 4)]
    );

    let assistant_first = load_cat(
        ConversationEventAnchor::First,
        1,
        ConversationEventCategory::Assistant,
    );
    assert_eq!(assistant_first.total_count, 2);
    assert_eq!(
        kinds_and_sequences(&assistant_first.events),
        vec![("message", 3)]
    );
    assert!(!assistant_first.has_more_before);
    assert!(assistant_first.has_more_after);

    let assistant_after = load_cat(
        ConversationEventAnchor::After { sequence: 3 },
        1,
        ConversationEventCategory::Assistant,
    );
    assert_eq!(assistant_after.total_count, 2);
    assert_eq!(
        kinds_and_sequences(&assistant_after.events),
        vec![("plan", 4)]
    );
    assert!(assistant_after.has_more_before);
    assert!(!assistant_after.has_more_after);

    let assistant_before_empty = load_cat(
        ConversationEventAnchor::Before { sequence: 3 },
        2,
        ConversationEventCategory::Assistant,
    );
    assert!(assistant_before_empty.events.is_empty());
    assert_eq!(assistant_before_empty.total_count, 2);
    assert!(!assistant_before_empty.has_more_before);
    assert!(assistant_before_empty.has_more_after);

    let assistant_after_empty = load_cat(
        ConversationEventAnchor::After { sequence: 4 },
        2,
        ConversationEventCategory::Assistant,
    );
    assert!(assistant_after_empty.events.is_empty());
    assert_eq!(assistant_after_empty.total_count, 2);
    assert!(assistant_after_empty.has_more_before);
    assert!(!assistant_after_empty.has_more_after);

    let tool = load_cat(
        ConversationEventAnchor::Last,
        1,
        ConversationEventCategory::Tool,
    );
    assert_eq!(tool.total_count, 2);
    assert_eq!(kinds_and_sequences(&tool.events), vec![("tool_result", 6)]);
    assert!(tool.has_more_before);
    assert!(!tool.has_more_after);

    let tool_around = load_cat(
        ConversationEventAnchor::Around { sequence: 5 },
        1,
        ConversationEventCategory::Tool,
    );
    assert_eq!(tool_around.total_count, 2);
    assert_eq!(
        kinds_and_sequences(&tool_around.events),
        vec![("tool_call", 5)]
    );
    assert!(!tool_around.has_more_before);
    assert!(tool_around.has_more_after);

    let err = load_cat(
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::Error,
    );
    assert_eq!(err.total_count, 1);
    assert_eq!(kinds_and_sequences(&err.events), vec![("error", 8)]);
    assert!(!err.has_more_before);
    assert!(!err.has_more_after);
}

#[test]
fn event_page_user_category_includes_null_actor_messages_and_excludes_tool_actor() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    // Put seq 2 (user message) actor = NULL and seq 3 (assistant message) actor = 'tool'
    // to verify SQLite NULL semantics match Rust predicate semantics.
    conn.execute(
        "UPDATE conversation_events SET actor = NULL WHERE session_id = 'semantic-1' AND sequence = 2",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE conversation_events SET actor = 'tool' WHERE session_id = 'semantic-1' AND sequence = 3",
        [],
    )
    .unwrap();

    let user = crate::conversation::load_events_with_category(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::User,
    )
    .unwrap();
    assert_eq!(user.total_count, 1);
    assert_eq!(kinds_and_sequences(&user.events), vec![("message", 2)]);

    let assistant = crate::conversation::load_events_with_category(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::Assistant,
    )
    .unwrap();
    assert_eq!(assistant.total_count, 1);
    assert_eq!(kinds_and_sequences(&assistant.events), vec![("plan", 4)]);
}

#[test]
fn event_page_category_filter_matches_across_inline_referenced_and_pending_backfill_states() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let path = seed_codex_named(
        home,
        "rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    );

    // State 1: ADR 0027 pending backfill (full-source parse fallback)
    let pending_conn = store::open_memory().unwrap();
    let roots = ingest::source_scan_dirs(home, Source::Codex);
    let issues =
        crate::conversation::refresh_catalog(&pending_conn, Source::Codex, &roots).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert!(crate::conversation::session_needs_event_backfill(
        &pending_conn,
        "codex",
        "semantic-1"
    )
    .unwrap());

    // State 2: ADR 0025 text-by-reference indexed
    let referenced_conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&referenced_conn, home).unwrap();

    // State 3: Inline legacy index (full event_id & inline text)
    let inline_conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&inline_conn, home).unwrap();
    let all_indexed =
        crate::conversation::indexed_events(&inline_conn, "codex", "semantic-1").unwrap();
    for event in all_indexed {
        inline_conn
            .execute(
                "UPDATE conversation_events
                 SET event_id = ?1, text = ?2, line_offset = NULL, text_hash = NULL
                 WHERE session_id = 'semantic-1' AND sequence = ?3",
                rusqlite::params![event.event_id, event.text, event.sequence],
            )
            .unwrap();
    }

    let categories = [
        ConversationEventCategory::All,
        ConversationEventCategory::User,
        ConversationEventCategory::Assistant,
        ConversationEventCategory::Tool,
        ConversationEventCategory::Error,
    ];
    let anchors = [
        ConversationEventAnchor::First,
        ConversationEventAnchor::Last,
        ConversationEventAnchor::Before { sequence: 5 },
        ConversationEventAnchor::After { sequence: 3 },
        ConversationEventAnchor::Around { sequence: 4 },
        ConversationEventAnchor::Before { sequence: 0 },
        ConversationEventAnchor::After { sequence: 99 },
    ];

    for category in categories {
        for anchor in &anchors {
            for limit in [1_u32, 2, 20] {
                let pending = crate::conversation::load_events_with_category(
                    &pending_conn,
                    home,
                    "codex",
                    "semantic-1",
                    anchor.clone(),
                    limit,
                    category,
                )
                .unwrap();
                let referenced = crate::conversation::load_events_with_category(
                    &referenced_conn,
                    home,
                    "codex",
                    "semantic-1",
                    anchor.clone(),
                    limit,
                    category,
                )
                .unwrap();
                let inline = crate::conversation::load_events_with_category(
                    &inline_conn,
                    home,
                    "codex",
                    "semantic-1",
                    anchor.clone(),
                    limit,
                    category,
                )
                .unwrap();

                assert_eq!(
                    referenced.total_count, pending.total_count,
                    "{category:?} {anchor:?}"
                );
                assert_eq!(
                    referenced.has_more_before, pending.has_more_before,
                    "{category:?} {anchor:?}"
                );
                assert_eq!(
                    referenced.has_more_after, pending.has_more_after,
                    "{category:?} {anchor:?}"
                );
                assert_eq!(
                    referenced.events,
                    strip_details(pending.events.clone()),
                    "{category:?} {anchor:?}"
                );
                assert_eq!(
                    inline, referenced,
                    "inline vs referenced {category:?} {anchor:?}"
                );
            }
        }
    }

    // Also verify ADR 0025 text_hash mismatch fallback under a filtered category
    let original = std::fs::read_to_string(&path).unwrap();
    let rewritten = original.replace("实现语义时间线", "实现语义时间轴");
    assert_eq!(rewritten.len(), original.len());
    std::fs::write(&path, rewritten).unwrap();

    let user_after_rewrite = crate::conversation::load_events_with_category(
        &referenced_conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::First,
        20,
        ConversationEventCategory::User,
    )
    .unwrap();
    assert_eq!(user_after_rewrite.total_count, 1);
    assert_eq!(
        user_after_rewrite.events[0].text.as_deref(),
        Some("实现语义时间轴")
    );
}

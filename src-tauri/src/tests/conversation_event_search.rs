use crate::domain::{
    ConversationEventAnchor, ConversationEventCategory, ConversationEventSearchHit,
};
use crate::test_support::*;

fn seed_semantic(home: &std::path::Path) -> std::path::PathBuf {
    write_home_fixture(
        home,
        ".codex/sessions/2026/08/rollout-semantic-1.jsonl",
        "codex-semantic-events.jsonl",
    )
}

fn search(
    conn: &rusqlite::Connection,
    home: &std::path::Path,
    query: &str,
    category: ConversationEventCategory,
) -> Vec<ConversationEventSearchHit> {
    crate::conversation::search_session_events(conn, home, "codex", "semantic-1", query, category)
        .unwrap()
}

fn sequences(hits: &[ConversationEventSearchHit]) -> Vec<u32> {
    hits.iter().map(|hit| hit.sequence).collect()
}

#[test]
fn in_session_search_matches_short_queries_special_chars_and_case_insensitive_text_and_name() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed_semantic(home);
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    assert!(search(&conn, home, "", ConversationEventCategory::All).is_empty());
    assert!(search(&conn, home, "   \t\n ", ConversationEventCategory::All).is_empty());

    // 1-2 char short words & ascending sequence order
    let one_char = search(&conn, home, "现", ConversationEventCategory::All);
    assert_eq!(sequences(&one_char), vec![2, 3, 4]);
    let two_char = search(&conn, home, "fn", ConversationEventCategory::All);
    assert_eq!(sequences(&two_char), vec![6]);

    // Special punctuation
    let parens = search(&conn, home, "()", ConversationEventCategory::All);
    assert_eq!(sequences(&parens), vec![6]);
    assert!(parens[0].snippet.contains("fn main() {}"));

    // Case-insensitive match on event.name (Codex attaches tool name to both tool_call and tool_result) and event.text
    let by_name = search(&conn, home, "READ_FILE", ConversationEventCategory::All);
    assert_eq!(sequences(&by_name), vec![5, 6]);
    assert!(by_name[0].snippet.contains("read_file"));
    assert!(by_name[1].snippet.contains("read_file"));

    let by_text = search(&conn, home, "FN MAIN", ConversationEventCategory::All);
    assert_eq!(sequences(&by_text), vec![6]);
    assert!(by_text[0].snippet.contains("fn main"));

    // Restored event_id matches canonical load_events output
    let all_events = crate::conversation::load_events(
        &conn,
        home,
        "codex",
        "semantic-1",
        ConversationEventAnchor::First,
        20,
    )
    .unwrap()
    .events;
    assert_eq!(by_name[0].event_id, all_events[5].event_id);
    assert_eq!(by_name[1].event_id, all_events[6].event_id);
    assert_eq!(by_text[0].event_id, all_events[6].event_id);

    // Category filtering
    assert_eq!(
        sequences(&search(&conn, home, "实现", ConversationEventCategory::All)),
        vec![2, 3, 4]
    );
    assert_eq!(
        sequences(&search(
            &conn,
            home,
            "实现",
            ConversationEventCategory::User
        )),
        vec![2]
    );
    assert_eq!(
        sequences(&search(
            &conn,
            home,
            "实现",
            ConversationEventCategory::Assistant
        )),
        vec![3, 4]
    );
    assert!(search(&conn, home, "实现", ConversationEventCategory::Tool).is_empty());
    assert_eq!(
        sequences(&search(
            &conn,
            home,
            "read_file",
            ConversationEventCategory::Tool
        )),
        vec![5, 6]
    );
    assert_eq!(
        sequences(&search(
            &conn,
            home,
            "工具",
            ConversationEventCategory::Error
        )),
        vec![8]
    );
    assert!(search(&conn, home, "工具", ConversationEventCategory::Tool).is_empty());
}

#[test]
fn in_session_search_matches_identically_across_inline_referenced_pending_backfill_and_rewritten_states(
) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let path = seed_semantic(home);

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

    // State 3: Legacy inline index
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

    let queries = ["现", "实现", "READ_FILE", "()", "工具", "gpt-5"];
    let categories = [
        ConversationEventCategory::All,
        ConversationEventCategory::User,
        ConversationEventCategory::Assistant,
        ConversationEventCategory::Tool,
        ConversationEventCategory::Error,
    ];

    for query in queries {
        for category in categories {
            let pending = search(&pending_conn, home, query, category);
            let referenced = search(&referenced_conn, home, query, category);
            let inline = search(&inline_conn, home, query, category);
            assert_eq!(
                referenced, pending,
                "referenced vs pending for {query:?} {category:?}"
            );
            assert_eq!(
                inline, referenced,
                "inline vs referenced for {query:?} {category:?}"
            );
        }
    }

    // ADR 0025 text_hash mismatch fallback on same-length rewrite
    let original = std::fs::read_to_string(&path).unwrap();
    let rewritten = original.replace("实现语义时间线", "实现语义时间轴");
    assert_eq!(rewritten.len(), original.len());
    std::fs::write(&path, rewritten).unwrap();

    assert!(search(
        &referenced_conn,
        home,
        "时间线",
        ConversationEventCategory::User
    )
    .is_empty());
    let updated = search(
        &referenced_conn,
        home,
        "时间轴",
        ConversationEventCategory::User,
    );
    assert_eq!(sequences(&updated), vec![2]);
    assert!(updated[0].snippet.contains("时间轴"));
}

#[test]
fn in_session_search_excerpts_long_text_and_handles_unicode_case_folding_safely() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let long_prefix = "甲乙丙丁".repeat(30);
    let long_suffix = "戊己庚辛".repeat(30);
    let body = format!("{long_prefix} İstanbul ÜBER-Marker {long_suffix}");
    let jsonl = format!(
        concat!(
            "{{\"type\":\"session_meta\",\"timestamp\":\"2026-08-21T00:00:00Z\",\"payload\":{{\"id\":\"unicode-1\",\"cwd\":\"/workspace/u\",\"model_provider\":\"openai\"}}}}\n",
            "{{\"type\":\"response_item\",\"timestamp\":\"2026-08-21T00:00:02Z\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"{}\"}}]}}}}\n"
        ),
        body
    );
    let file = home.join(".codex/sessions/2026/08/rollout-unicode-1.jsonl");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, jsonl).unwrap();

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();

    let hits = crate::conversation::search_session_events(
        &conn,
        home,
        "codex",
        "unicode-1",
        "über-marker",
        ConversationEventCategory::User,
    )
    .unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].snippet.starts_with('…'));
    assert!(hits[0].snippet.ends_with('…'));
    assert!(hits[0].snippet.contains("ÜBER-Marker"));
}

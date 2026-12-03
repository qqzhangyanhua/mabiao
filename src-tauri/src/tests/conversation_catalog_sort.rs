use crate::domain::{ConversationCatalogExportRow, ConversationQuery, PriceTable};
use crate::test_support::*;

fn insert_session(conn: &rusqlite::Connection, session_id: &str, ended_at: &str) {
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
        ) VALUES ('claude', ?1, ?1, '/p', 'claude-sonnet', ?2, ?2, ?3)",
        rusqlite::params![session_id, ended_at, format!("{session_id}.jsonl")],
    )
    .unwrap();
}

fn insert_usage(
    conn: &rusqlite::Connection,
    session_id: &str,
    total_tokens: i64,
    native_cost: f64,
    ttft_ms: i64,
    decode_ms: i64,
) {
    conn.execute(
        "INSERT INTO usage_records (
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens, native_cost, ttft_ms, decode_ms
        ) VALUES (
            '2026-08-01T00:30:00Z', 'claude', 'claude-sonnet', '', '/p', ?1, ?2,
            1, 200, 0, 0, 0, ?3, ?4, ?5, ?6
        )",
        rusqlite::params![
            session_id,
            format!("{session_id}.jsonl"),
            total_tokens,
            native_cost,
            ttft_ms,
            decode_ms
        ],
    )
    .unwrap();
}

fn ids(sort_by: &str, sort_dir: &str) -> Vec<String> {
    let conn = seeded();
    let page = crate::conversation::sessions_page(
        &conn,
        &ConversationQuery {
            sort_by: Some(sort_by.to_string()),
            sort_dir: Some(sort_dir.to_string()),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    page.rows.into_iter().map(|row| row.session_id).collect()
}

fn seeded() -> rusqlite::Connection {
    let conn = store::open_memory().unwrap();
    insert_session(&conn, "early", "2026-08-01T01:00:00Z");
    insert_usage(&conn, "early", 10, 0.5, 400, 2000);
    insert_session(&conn, "late", "2026-08-03T01:00:00Z");
    insert_usage(&conn, "late", 100, 2.0, 100, 1000);
    insert_session(&conn, "blank", "");
    conn
}

#[test]
fn catalog_sort_puts_empty_metrics_after_valid_values() {
    assert_eq!(ids("tokens", "asc"), vec!["early", "late", "blank"]);
    assert_eq!(ids("tokens", "desc"), vec!["late", "early", "blank"]);
    assert_eq!(ids("cost", "asc"), vec!["early", "late", "blank"]);
    assert_eq!(ids("ttft", "asc"), vec!["late", "early", "blank"]);
    assert_eq!(ids("speed", "asc"), vec!["early", "late", "blank"]);
    assert_eq!(ids("ended_at", "asc"), vec!["early", "late", "blank"]);
    assert_eq!(ids("ended_at", "desc"), vec!["late", "early", "blank"]);
}

#[test]
fn catalog_metric_sort_pages_before_returning_rows() {
    let conn = seeded();
    let page = crate::conversation::sessions_page(
        &conn,
        &ConversationQuery {
            sort_by: Some("tokens".into()),
            sort_dir: Some("desc".into()),
            page: Some(1),
            page_size: Some(1),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].session_id, "late");
    assert_eq!(page.rows[0].total_tokens, 100);
    assert_eq!(page.rows[0].timing.ttft_ms, Some(100.0));
    assert_eq!(page.rows[0].timing.tokens_per_second, Some(200.0));
}

#[test]
fn catalog_export_rows_are_metadata_only_and_follow_the_sort() {
    let conn = seeded();
    let rows = crate::conversation::catalog_export_rows(
        &conn,
        &ConversationQuery {
            sort_by: Some("tokens".into()),
            sort_dir: Some("asc".into()),
            ..ConversationQuery::default()
        },
        &PriceTable::default(),
    )
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["early", "late", "blank"]
    );
    let value = serde_json::to_value(&rows[0]).unwrap();
    let object = value.as_object().unwrap();
    assert!(object.get("source_file").is_none());
    assert!(object.get("text").is_none());
    assert!(object.get("match_snippet").is_none());
    let parsed: ConversationCatalogExportRow = serde_json::from_value(value).unwrap();
    assert_eq!(parsed.session_id, "early");
    assert_eq!(parsed.total_tokens, 10);
    assert_eq!(parsed.cost, Some(0.5));
    assert!(rows[2].cost.is_none());
    assert!(rows[2].ttft_ms.is_none());
}

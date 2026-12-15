use std::io::Cursor;
use std::path::Path;

use crate::domain::{
    ConversationCompactionMark, PriceEntry, PriceOrigin, PriceTable, Source, UsageRecord,
};
use crate::scan_paths::ScanEnv;
use crate::test_support::{rec, store};

fn prices() -> PriceTable {
    PriceTable {
        prices: vec![
            PriceEntry {
                model: "wide-model".into(),
                input: 1.0,
                max_input_tokens: Some(1),
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "my-wide".into(),
                alias_of: Some("wide-model".into()),
                max_input_tokens: Some(9),
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "no-window".into(),
                input: 1.0,
                max_input_tokens: Some(999),
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    }
}

fn snapshot() -> Vec<PriceEntry> {
    vec![
        PriceEntry {
            model: "wide-model".into(),
            max_input_tokens: Some(200_000),
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        },
        PriceEntry {
            model: "no-window".into(),
            input: 1.0,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        },
    ]
}

fn turn(
    minute: u32,
    model: &str,
    input: i64,
    cache_read: i64,
    cache_creation: i64,
    cache_creation_1h: i64,
    tier: &str,
) -> UsageRecord {
    let mut record = rec(
        &format!("2026-08-21T00:{minute:02}:00Z"),
        Source::Codex,
        model,
        "openai",
        "/workspace/app",
        "sess-window",
        input,
    );
    record.input_tokens = input;
    record.cache_read_tokens = cache_read;
    record.cache_creation_tokens = cache_creation;
    record.cache_creation_1h_tokens = cache_creation_1h;
    record.service_tier = tier.into();
    record.source_file = format!("turn-{minute}.jsonl");
    record
}

#[test]
fn context_series_uses_snapshot_window_and_returns_every_turn() {
    let conn = store::open_memory().unwrap();
    let mut records = vec![
        turn(0, "wide-model", 100_000, 30_000, 20_000, 20_000, "fast"),
        turn(1, "my-wide", 100_000, 30_000, 20_000, 0, ""),
        turn(2, "no-window", 10, 0, 0, 0, ""),
    ];
    for minute in 3..21 {
        records.push(turn(minute, "wide-model", 1, 0, 0, 0, ""));
    }
    store::insert_records(&conn, &records).unwrap();

    let series = crate::conversation::context_series(
        &conn,
        Path::new("/tmp"),
        "codex",
        "sess-window",
        &prices(),
        &snapshot(),
    )
    .unwrap();

    assert_eq!(series.turns.len(), 21);
    assert!(series.compactions.is_empty());

    let wide = &series.turns[0];
    assert_eq!(wide.active_tokens, 150_000);
    assert_eq!(wide.max_input_tokens, Some(200_000));
    assert_eq!(wide.percent, Some(75.0));
    assert_eq!(wide.service_tier, "fast");

    let alias = &series.turns[1];
    assert_eq!(alias.model, "my-wide");
    assert_eq!(alias.active_tokens, 150_000);
    assert_eq!(alias.max_input_tokens, Some(200_000));
    assert_eq!(alias.percent, Some(75.0));

    let missing = &series.turns[2];
    assert_eq!(missing.max_input_tokens, None);
    assert_eq!(missing.percent, None);
}

#[test]
fn context_series_reads_compaction_from_the_index_and_the_source_file() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_claude(home);
    write_codex(home);
    write_dsh(home);
    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_claude(&conn, home).unwrap();
    crate::conversation::refresh_codex(&conn, home).unwrap();
    crate::conversation::refresh_dsh(&conn, home).unwrap();

    let prices = PriceTable::default();
    assert_eq!(
        marks(&conn, home, "claude", "claude-compact", &prices),
        vec![mark("2026-09-01T03:04:05Z", "compact_boundary")]
    );
    assert_eq!(
        marks(&conn, home, "codex", "codex-compact", &prices),
        vec![mark("2026-09-01T03:04:05Z", "compact")]
    );
    assert_eq!(
        marks(&conn, home, "dsh", "dsh-compact", &prices),
        vec![mark("2025-06-15T15:06:42+00:00", "compaction/start")]
    );

    conn.execute("DELETE FROM conversation_events", []).unwrap();
    conn.execute(
        "UPDATE conversation_sessions SET event_index_dirty = 1, event_index_generation = NULL",
        [],
    )
    .unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM conversation_events", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(left, 0);

    assert_eq!(
        marks(&conn, home, "claude", "claude-compact", &prices),
        vec![mark("2026-09-01T03:04:05Z", "compact_boundary")]
    );
    assert_eq!(
        marks(&conn, home, "codex", "codex-compact", &prices),
        vec![mark("2026-09-01T03:04:05Z", "compact")]
    );
    assert_eq!(
        marks(&conn, home, "dsh", "dsh-compact", &prices),
        vec![mark("2025-06-15T15:06:42+00:00", "compaction/start")]
    );
}

#[test]
fn context_series_marks_stored_compaction_names() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    write_grok_compactions(home);
    write_gemini_compression(home);
    write_droid_compaction_state(home);
    write_codex_wire_compactions(home);
    let conn = store::open_memory().unwrap();
    refresh(&conn, home, Source::Grok);
    refresh(&conn, home, Source::Gemini);
    refresh(&conn, home, Source::Factory);
    refresh(&conn, home, Source::Codex);

    let prices = PriceTable::default();
    assert_eq!(
        marks(&conn, home, "grok", "grok-checkpoint", &prices),
        vec![
            mark("2026-09-01T03:04:05Z", "compaction_checkpoint"),
            mark("2026-09-01T03:04:06Z", "auto_compact_started"),
            mark("2026-09-01T03:04:07Z", "auto_compact_completed"),
        ]
    );
    assert_eq!(
        marks(&conn, home, "gemini", "gemini-compression", &prices),
        vec![mark("2026-09-03T08:00:10Z", "compression")]
    );
    assert_eq!(
        marks(&conn, home, "factory", "droid-compact", &prices),
        vec![mark("2025-10-10T08:47:00Z", "compaction_state")]
    );
    assert_eq!(
        marks(&conn, home, "codex", "codex-wire", &prices),
        vec![
            mark("2026-09-02T03:04:05Z", "context_compacted"),
            mark("2026-09-02T03:05:00Z", "compacted"),
        ]
    );
    assert_eq!(crate::conversation::CONVERSATION_ADAPTER_VERSION, 20);
}

#[test]
fn compact_revision_suffix_does_not_bump_the_adapter_version() {
    assert_eq!(crate::conversation::CONVERSATION_ADAPTER_VERSION, 20);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("session.jsonl");
    std::fs::write(&path, "{}\n").unwrap();
    let base = crate::conversation::regular_source_revision(&path).unwrap();
    assert_eq!(
        revision(Source::Claude, &path),
        format!("{base}:compact-v1:lineage-v1")
    );
    assert_eq!(revision(Source::Codex, &path), format!("{base}:compact-v1"));
    assert!(!revision(Source::Pi, &path).ends_with(":compact-v1"));

    let legacy = temp.path().join("session.jsonl.zstd");
    let v4 = temp.path().join("session.v4.jsonl.zstd");
    write_compressed(&legacy, "{}\n");
    write_compressed(&v4, "{}\n");
    let legacy_revision = revision(Source::Dsh, &legacy);
    let v4_revision = revision(Source::Dsh, &v4);
    assert!(legacy_revision.ends_with(":compact-v1"));
    assert!(!legacy_revision.contains(":range-v2"));
    assert!(v4_revision.contains(":range-v2"));
    assert!(v4_revision.ends_with(":compact-v1"));
}

fn marks(
    conn: &rusqlite::Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    prices: &PriceTable,
) -> Vec<ConversationCompactionMark> {
    crate::conversation::context_series(conn, home, source, session_id, prices, &[])
        .unwrap()
        .compactions
}

fn mark(occurred_at: &str, name: &str) -> ConversationCompactionMark {
    ConversationCompactionMark {
        occurred_at: occurred_at.to_string(),
        name: name.to_string(),
    }
}

fn revision(source: Source, path: &Path) -> String {
    crate::conversation::source_revision_for(source, path).unwrap()
}

fn write_claude(home: &Path) {
    let path = home.join(".claude/projects/-workspace/claude-compact.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        concat!(
            r#"{"type":"user","sessionId":"claude-compact","timestamp":"2026-09-01T03:00:00Z","cwd":"/workspace","message":{"role":"user","content":"hi"}}"#,
            "\n",
            r#"{"type":"system","subtype":"compact_boundary","sessionId":"claude-compact","timestamp":"2026-09-01T03:04:05Z"}"#,
            "\n",
        ),
    )
    .unwrap();
}

fn write_codex(home: &Path) {
    let path = home.join(".codex/sessions/2026/09/codex-compact.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        concat!(
            r#"{"type":"session_meta","timestamp":"2026-09-01T03:00:00Z","payload":{"id":"codex-compact","cwd":"/workspace"}}"#,
            "\n",
            r#"{"type":"response_item","timestamp":"2026-09-01T03:04:05Z","payload":{"type":"compact"}}"#,
            "\n",
        ),
    )
    .unwrap();
}

fn write_dsh(home: &Path) {
    let path = home.join(".dsh/sessions/-workspace-project/session-dsh/session.jsonl.zstd");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_compressed(
        &path,
        concat!(
            "{\"type\":\"session\",\"id\":\"dsh-compact\",\"cwd\":\"/workspace\",\"createdAt\":1750000000000}\n",
            "{\"type\":\"compaction/start\",\"seq\":1,\"time\":1750000002000,\"data\":{}}\n",
        ),
    );
}

fn write_compressed(path: &Path, content: &str) {
    let compressed = zstd::stream::encode_all(Cursor::new(content.as_bytes()), 1).unwrap();
    std::fs::write(path, compressed).unwrap();
}

fn refresh(conn: &rusqlite::Connection, home: &Path, source: Source) {
    let roots = ScanEnv::new(home).conversation_catalog_roots(source);
    crate::conversation::refresh(conn, source, &roots).unwrap();
}

fn write_grok_compactions(home: &Path) {
    let path = home.join(".grok/sessions/project/grok-checkpoint/updates.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        concat!(
            r#"{"timestamp":"2026-09-01T03:00:00Z","method":"session/update","params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"hi"}}}}"#,
            "\n",
            r#"{"timestamp":"2026-09-01T03:04:05Z","method":"session/update","params":{"update":{"sessionUpdate":"compaction_checkpoint","checkpoint_id":"cp-1"}}}"#,
            "\n",
            r#"{"timestamp":"2026-09-01T03:04:06Z","method":"session/update","params":{"update":{"sessionUpdate":"auto_compact_started","reason":"window"}}}"#,
            "\n",
            r#"{"timestamp":"2026-09-01T03:04:07Z","method":"session/update","params":{"update":{"sessionUpdate":"auto_compact_completed"}}}"#,
            "\n",
            r#"{"timestamp":"2026-09-01T03:04:08Z","method":"session/update","params":{"update":{"sessionUpdate":"session_recap","summary":"not a compaction"}}}"#,
            "\n",
        ),
    )
    .unwrap();
}

fn write_gemini_compression(home: &Path) {
    let path = home.join(".gemini/tmp/proj/chats/session-gemini-compression.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        r#"{"sessionId":"gemini-compression","messages":[{"id":"u1","timestamp":"2026-09-03T08:00:00Z","type":"user","content":"hi"},{"id":"c1","timestamp":"2026-09-03T08:00:10Z","type":"compression","compression":{"originalTokenCount":120000,"newTokenCount":18000}},{"id":"i1","timestamp":"2026-09-03T08:00:11Z","type":"info","status":"session_info"},{"id":"i2","timestamp":"2026-09-03T08:00:12Z","type":"info","status":"branch_summary"}]}"#,
    )
    .unwrap();
}

fn write_droid_compaction_state(home: &Path) {
    let path = home.join(".factory/sessions/-workspace/droid-compact.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        concat!(
            r#"{"role":"user","timestamp":"2025-10-10T08:46:00Z","content":[{"type":"text","text":"hi"}]}"#,
            "\n",
            r#"{"type":"compaction_state","timestamp":"2025-10-10T08:47:00Z"}"#,
            "\n",
            r#"{"type":"session","timestamp":"2025-10-10T08:48:00Z"}"#,
            "\n",
        ),
    )
    .unwrap();
    std::fs::write(path.with_file_name("droid-compact.settings.json"), "{}").unwrap();
}

fn write_codex_wire_compactions(home: &Path) {
    let path = home.join(".codex/sessions/2026/09/codex-wire.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        concat!(
            r#"{"type":"session_meta","timestamp":"2026-09-02T03:00:00Z","payload":{"id":"codex-wire","cwd":"/workspace"}}"#,
            "\n",
            r#"{"type":"event_msg","timestamp":"2026-09-02T03:01:00Z","payload":{"type":"session_info"}}"#,
            "\n",
            r#"{"type":"event_msg","timestamp":"2026-09-02T03:02:00Z","payload":{"type":"branch_summary"}}"#,
            "\n",
            r#"{"type":"event_msg","timestamp":"2026-09-02T03:04:05Z","payload":{"type":"context_compacted"}}"#,
            "\n",
            r#"{"type":"compacted","timestamp":"2026-09-02T03:05:00Z","payload":{"message":"handoff"}}"#,
            "\n",
        ),
    )
    .unwrap();
}

use rusqlite::params;

use crate::conversation::run_session_checkup;
use crate::conversation::session_checkup::{
    find_cache_drop, find_high_reasoning, find_tool_loops, is_file_edit_tool, rank_noise,
    rank_unused, CheckEvent, NoiseSighting, UsageSnap,
};
use crate::domain::{ConversationQuery, PriceTable, SessionCheckupKind};

fn event(
    seq: u32,
    kind: &str,
    actor: Option<&str>,
    name: Option<&str>,
    text: Option<&str>,
) -> CheckEvent {
    CheckEvent {
        event_id: format!("e{seq}"),
        sequence: seq,
        kind: kind.to_string(),
        actor: actor.map(str::to_string),
        name: name.map(str::to_string),
        occurred_at: None,
        tool_text: text.map(str::to_string),
    }
}

fn user(seq: u32) -> CheckEvent {
    event(seq, "message", Some("user"), None, None)
}

fn tool(seq: u32, name: &str, text: Option<&str>) -> CheckEvent {
    event(seq, "tool_call", Some("assistant"), Some(name), text)
}

fn usage(
    input: i64,
    cache_read: i64,
    cache_creation: i64,
    reasoning: i64,
    total: i64,
    cost: Option<f64>,
) -> UsageSnap {
    UsageSnap {
        input,
        cache_read,
        cache_creation,
        reasoning,
        total,
        cost,
    }
}

fn sighting(session_id: &str, injected: bool, called: bool) -> NoiseSighting {
    NoiseSighting {
        kind: "skill".to_string(),
        item_id: "review".to_string(),
        label: "review".to_string(),
        source: "claude".to_string(),
        session_id: session_id.to_string(),
        session_title: session_id.to_string(),
        injected,
        called,
    }
}

#[test]
fn tool_loop_hits_five_same_calls_and_three_errors() {
    let reads = (1..=5)
        .map(|seq| tool(seq, "Read", Some(r#"{"file_path":"src/a.rs"}"#)))
        .collect::<Vec<_>>();
    let hit = find_tool_loops("claude", "s", "title", &reads);
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].kind, SessionCheckupKind::ToolLoop);
    assert_eq!(hit[0].summary, "连续 5 次调用 Read，目标 src/a.rs");
    assert_eq!(hit[0].event_id.as_deref(), Some("e1"));
    assert_eq!(hit[0].event_sequence, Some(1));

    let four = (1..=4)
        .map(|seq| tool(seq, "Read", Some(r#"{"file_path":"src/a.rs"}"#)))
        .collect::<Vec<_>>();
    assert!(find_tool_loops("claude", "s", "title", &four).is_empty());

    let mut split = (1..=3)
        .map(|seq| tool(seq, "Read", Some(r#"{"path":"src/a.rs"}"#)))
        .collect::<Vec<_>>();
    split.push(user(4));
    split.extend((5..=6).map(|seq| tool(seq, "Read", Some(r#"{"path":"src/a.rs"}"#))));
    assert!(find_tool_loops("claude", "s", "title", &split).is_empty());

    let mut switched = (1..=4)
        .map(|seq| tool(seq, "Read", Some(r#"{"file_path":"src/a.rs"}"#)))
        .collect::<Vec<_>>();
    switched.push(tool(5, "Read", Some(r#"{"file_path":"src/b.rs"}"#)));
    assert!(find_tool_loops("claude", "s", "title", &switched).is_empty());

    let unknown = (1..=5)
        .map(|seq| tool(seq, "Read", Some(r#"{"foo":1}"#)))
        .collect::<Vec<_>>();
    let unknown_hit = find_tool_loops("claude", "s", "title", &unknown);
    assert_eq!(unknown_hit[0].summary, "连续 5 次调用 Read");

    let errors = (1..=3)
        .map(|seq| {
            event(
                seq,
                "error",
                Some("tool"),
                Some("Read"),
                Some("SECRET_ERROR_BODY"),
            )
        })
        .collect::<Vec<_>>();
    let error_hit = find_tool_loops("claude", "s", "title", &errors);
    assert_eq!(error_hit.len(), 1);
    assert_eq!(error_hit[0].summary, "连续 3 次工具执行错误");
    assert!(!error_hit[0].summary.contains("SECRET_ERROR_BODY"));

    let mut reset = (1..=2)
        .map(|seq| event(seq, "error", Some("tool"), None, None))
        .collect::<Vec<_>>();
    reset.push(tool(3, "Read", None));
    reset.extend((4..=5).map(|seq| event(seq, "error", Some("tool"), None, None)));
    assert!(find_tool_loops("claude", "s", "title", &reset).is_empty());
}

#[test]
fn cache_drop_uses_size_rate_and_gap_edges() {
    let low = usage(8_100, 1_900, 10_000, 0, 0, None);
    let mut spaced = user(1);
    spaced.occurred_at = Some("2026-01-01T00:00:00Z".to_string());
    let mut later = user(2);
    later.occurred_at = Some("2026-01-01T01:00:00Z".to_string());
    let found = find_cache_drop("claude", "s", "title", &low, &[spaced, later]).unwrap();
    assert_eq!(found.kind, SessionCheckupKind::CacheDrop);
    assert_eq!(found.clues, vec!["轮次间隔超过 5 分钟".to_string()]);
    assert!(found.summary.contains("输入加缓存 20000"));
    assert!(found.summary.contains("命中率 19%"));
    assert!(!found.summary.contains("1 小时"));
    assert_eq!(found.event_id.as_deref(), Some("e2"));
    assert_eq!(found.event_sequence, Some(2));

    let mut hour = user(2);
    hour.occurred_at = Some("2026-01-01T01:00:01Z".to_string());
    let over = find_cache_drop(
        "claude",
        "s",
        "title",
        &low,
        &[
            {
                let mut first = user(1);
                first.occurred_at = Some("2026-01-01T00:00:00Z".to_string());
                first
            },
            hour,
        ],
    )
    .unwrap();
    assert_eq!(
        over.clues,
        vec![
            "轮次间隔超过 5 分钟".to_string(),
            "轮次间隔超过 1 小时".to_string(),
        ]
    );

    let exact = usage(8_000, 2_000, 10_000, 0, 0, None);
    assert!(find_cache_drop("claude", "s", "title", &exact, &[]).is_none());
    let small = usage(10_000, 1, 9_998, 0, 0, None);
    assert!(find_cache_drop("claude", "s", "title", &small, &[]).is_none());
    let no_cache = usage(20_000, 0, 0, 0, 0, None);
    assert!(find_cache_drop("claude", "s", "title", &no_cache, &[]).is_none());
}

#[test]
fn high_reasoning_requires_share_turns_and_no_edit() {
    let turns = vec![user(1), user(2), user(3), tool(4, "Read", None)];
    let hit = find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(40, 0, 0, 60, 100, Some(0.50)),
        &turns,
    )
    .unwrap();
    assert_eq!(hit.kind, SessionCheckupKind::HighReasoningZeroEdit);
    assert!(hit.summary.contains("费用 $0.50"));
    assert!(hit.summary.contains("没有文件写入"));
    assert_eq!(hit.event_id.as_deref(), Some("e1"));

    let by_tokens = find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(13_333, 0, 0, 20_000, 33_333, None),
        &turns,
    );
    assert!(by_tokens.is_some());

    assert!(find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(40, 0, 0, 19_999, 33_331, Some(0.49)),
        &turns,
    )
    .is_none());
    assert!(find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(40, 0, 0, 60, 100, Some(0.50)),
        &[user(1), user(2)],
    )
    .is_none());
    assert!(find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(40, 0, 0, 60, 100, Some(0.50)),
        &[
            user(1),
            user(2),
            user(3),
            tool(4, "mcp__fs__write_file", None)
        ],
    )
    .is_none());
    assert!(find_high_reasoning(
        "claude",
        "s",
        "title",
        &usage(0, 0, 0, 0, 0, Some(1.0)),
        &turns,
    )
    .is_none());
}

#[test]
fn file_edit_tool_names_use_the_last_segment() {
    assert!(is_file_edit_tool("Write"));
    assert!(is_file_edit_tool("mcp__fs__write_file"));
    assert!(is_file_edit_tool("StrReplace"));
    assert!(!is_file_edit_tool("Read"));
    assert!(!is_file_edit_tool("Bash"));
}

#[test]
fn noise_and_unused_rollup_rank_by_session() {
    assert!(rank_noise(&[sighting("a", true, false)]).is_empty());
    let same = rank_noise(&[sighting("a", true, false), sighting("a", true, false)]);
    assert!(same.is_empty());
    let called = rank_noise(&[sighting("a", true, false), sighting("b", true, true)]);
    assert!(called.is_empty());

    let noise = rank_noise(&[sighting("b", true, false), sighting("a", true, false)]);
    assert_eq!(noise.len(), 1);
    assert_eq!(noise[0].kind, SessionCheckupKind::ContextNoise);
    assert_eq!(noise[0].session_id, "a");
    assert_eq!(noise[0].summary, "review 在 2 场注入、0 次调用");
    assert_eq!(
        noise[0].context_item_key.as_deref(),
        Some("injected:skill:review")
    );

    let unused = rank_unused(&[sighting("b", true, false), sighting("a", true, false)]);
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].kind, SessionCheckupKind::UnusedInstall);
    assert_eq!(unused[0].session_id, "a");
    assert_eq!(unused[0].summary, "review 白装 2 场");
    assert_eq!(
        unused[0].context_item_key.as_deref(),
        Some("on_disk_possible:skill:review")
    );
}

#[test]
fn run_follows_the_catalog_filter_and_skips_error_text() {
    let conn = crate::store::open_memory().unwrap();
    insert_session(&conn, "keep", "keep");
    insert_session(&conn, "short", "keep-short");
    insert_session(&conn, "drop", "other");
    insert_session(&conn, "noise", "keep-noise");
    insert_usage(
        &conn,
        "keep",
        UsageSeed {
            input: 10_000,
            cache_read: 1,
            cache_creation: 9_999,
            cache_creation_1h: 0,
            reasoning: 60,
            total: 100,
            cost: Some(0.50),
        },
    );
    insert_usage(
        &conn,
        "short",
        UsageSeed {
            input: 10_000,
            cache_read: 1,
            cache_creation: 9_998,
            cache_creation_1h: 100_000,
            reasoning: 0,
            total: 0,
            cost: None,
        },
    );
    for seq in 1..=3 {
        insert_event(&conn, "keep", seq, "message", Some("user"), None, None);
    }
    for seq in 4..=8 {
        insert_event(
            &conn,
            "keep",
            seq,
            "tool_call",
            Some("assistant"),
            Some("Read"),
            Some(r#"{"file_path":"src/a.rs"}"#),
        );
    }
    insert_event(
        &conn,
        "keep",
        9,
        "error",
        Some("tool"),
        Some("Read"),
        Some("SECRET_ERROR_BODY"),
    );
    for seq in 1..=4 {
        insert_event(
            &conn,
            "short",
            seq,
            "tool_call",
            Some("assistant"),
            Some("Read"),
            Some(r#"{"file_path":"src/a.rs"}"#),
        );
    }
    for seq in 1..=5 {
        insert_event(
            &conn,
            "drop",
            seq,
            "tool_call",
            Some("assistant"),
            Some("Read"),
            Some(r#"{"file_path":"src/a.rs"}"#),
        );
    }
    let item = r#"[{"layer":"injected","kind":"skill","id":"review","label":"review"}]"#;
    insert_metrics(&conn, "keep", item);
    insert_metrics(&conn, "noise", item);

    let report = run_session_checkup(
        &conn,
        std::path::Path::new("/tmp"),
        &PriceTable::default(),
        &ConversationQuery {
            search: Some("keep".to_string()),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    let dumped = serde_json::to_string(&report).unwrap();
    assert!(!dumped.contains("SECRET_ERROR_BODY"));
    assert!(!report.findings.iter().any(|item| item.session_id == "drop"));
    assert!(!report
        .findings
        .iter()
        .any(|item| item.session_id == "short"));
    let kinds: Vec<_> = report.findings.iter().map(|item| item.kind).collect();
    assert_eq!(
        kinds,
        vec![
            SessionCheckupKind::ToolLoop,
            SessionCheckupKind::CacheDrop,
            SessionCheckupKind::HighReasoningZeroEdit,
            SessionCheckupKind::ContextNoise,
        ]
    );
    assert_eq!(report.findings[0].event_id.as_deref(), Some("keep-4"));
    assert!(report.findings[1].summary.contains("输入加缓存 20000"));
    assert!(report.findings[2].summary.contains("费用 $0.50"));
    assert_eq!(report.findings[3].summary, "review 在 2 场注入、0 次调用");
}

fn insert_session(conn: &rusqlite::Connection, id: &str, title: &str) {
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file,
            is_top_level, event_index_generation
         ) VALUES('claude', ?1, ?2, '/p', '', '2026-01-01T00:00:00Z', '2026-01-01T01:00:00Z', ?3, 1, 1)",
        params![id, title, format!("/tmp/{id}")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_files(path) VALUES(?1)",
        params![format!("/tmp/{id}")],
    )
    .unwrap();
}

fn file_id(conn: &rusqlite::Connection, id: &str) -> i64 {
    conn.query_row(
        "SELECT file_id FROM conversation_files WHERE path = ?1",
        params![format!("/tmp/{id}")],
        |row| row.get(0),
    )
    .unwrap()
}

fn insert_event(
    conn: &rusqlite::Connection,
    id: &str,
    seq: i64,
    kind: &str,
    actor: Option<&str>,
    name: Option<&str>,
    text: Option<&str>,
) {
    conn.execute(
        "INSERT INTO conversation_events(
            source, session_id, event_id, sequence, file_id, source_sequence, kind, actor, name,
            occurred_at, occurred_at_sort, text, capability_status, content_status,
            identity_hash, identity_occurrence, index_generation
         ) VALUES(
            'claude', ?1, ?2, ?3, ?4, ?3, ?5, ?6, ?7, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', ?8,
            'complete', 'complete', ?2, 0, 1
         )",
        params![
            id,
            format!("{id}-{seq}"),
            seq,
            file_id(conn, id),
            kind,
            actor,
            name,
            text,
        ],
    )
    .unwrap();
}

struct UsageSeed {
    input: i64,
    cache_read: i64,
    cache_creation: i64,
    cache_creation_1h: i64,
    reasoning: i64,
    total: i64,
    cost: Option<f64>,
}

fn insert_usage(conn: &rusqlite::Connection, id: &str, usage: UsageSeed) {
    conn.execute(
        "INSERT INTO usage_records(
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost
         ) VALUES(
            '2026-01-01T00:00:00Z', 'claude', '', '', '/p', ?1, ?2,
            ?3, 0, ?4, ?5, ?6, ?7, ?8, ?9
         )",
        params![
            id,
            format!("/tmp/{id}"),
            usage.input,
            usage.cache_read,
            usage.cache_creation,
            usage.cache_creation_1h,
            usage.reasoning,
            usage.total,
            usage.cost,
        ],
    )
    .unwrap();
}

fn insert_metrics(conn: &rusqlite::Connection, id: &str, items: &str) {
    conn.execute(
        "INSERT INTO conversation_context_metrics(source, session_id, items_json) VALUES('claude', ?1, ?2)",
        params![id, items],
    )
    .unwrap();
}

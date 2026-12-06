use crate::conversation;
use crate::test_support::*;

fn write_dsh_session(
    home: &std::path::Path,
    relative_dir: &str,
    jsonl: &str,
) -> std::path::PathBuf {
    let dir = home.join(".dsh").join("sessions").join(relative_dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("session.jsonl.zstd");
    let compressed = zstd::encode_all(jsonl.as_bytes(), 0).unwrap();
    std::fs::write(&path, compressed).unwrap();
    path
}

#[test]
fn dsh_ingest_exposes_response_timing_on_both_usage_tables_and_degrades_non_dsh() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_dsh_session(home, "--Users-dev-proj--/session-1", &fixture("dsh.jsonl"));
    write_home_fixture(
        home,
        ".gemini/tmp/demo/chats/session-2026-03-07.json",
        "gemini-session.json",
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // 1. 「明细调用」分页查询 (newest first)
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 3);
    let dsh_rows: Vec<_> = calls.rows.iter().filter(|r| r.source == "dsh").collect();
    assert_eq!(dsh_rows.len(), 2);
    // newest first: Turn 1 (no preceding request/header or chunk) comes before Turn 0 (3 anchors)
    assert_eq!(dsh_rows[0].ttft_ms, None);
    assert_eq!(dsh_rows[0].tokens_per_second, None);
    assert_eq!(
        dsh_rows[0].speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::MissingStreamAnchors)
    );
    assert_eq!(dsh_rows[1].ttft_ms, Some(3258));
    let tps = dsh_rows[1]
        .tokens_per_second
        .expect("DSH 3-anchor turn should expose tokens_per_second");
    assert!(
        (tps - 763.0).abs() < 1e-6,
        "expected 763.0 tok/s, got {tps}"
    );

    let gemini_row = calls
        .rows
        .iter()
        .find(|r| r.source == "gemini")
        .expect("gemini row");
    assert_eq!(gemini_row.ttft_ms, None);
    assert_eq!(gemini_row.tokens_per_second, None);
    assert_eq!(
        gemini_row.speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::SourceWithoutFirstTokenAnchor)
    );

    // 2. 会话详情「用量明细」分页查询 (oldest first)
    let conv = conversation::usage_records_page(
        &conn,
        "dsh",
        "session-f1cbbe01-e379-4152-8d13-46440f595d2d",
        1,
        50,
    )
    .unwrap();
    assert_eq!(conv.total, 2);
    assert_eq!(conv.rows[0].ttft_ms, Some(3258));
    let conv_tps = conv.rows[0]
        .tokens_per_second
        .expect("conversation usage row should expose tokens_per_second");
    assert!(
        (conv_tps - 763.0).abs() < 1e-6,
        "expected 763.0 tok/s, got {conv_tps}"
    );
    assert_eq!(conv.rows[1].ttft_ms, None);
    assert_eq!(conv.rows[1].tokens_per_second, None);
    assert_eq!(
        conv.rows[1].speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::MissingStreamAnchors)
    );
}

#[test]
fn dsh_adapter_handles_multiple_chunks_resets_and_non_monotonic_anchors() {
    let jsonl = [
        r#"{"type":"session","version":0,"id":"dsh-edge-session","createdAt":1786629300000,"cwd":"/proj"}"#,
        // Turn 1: multiple chunks -> must pick FIRST chunk (t1=10450, not second chunk 10800)
        r#"{"type":"request/header","seq":1,"time":1786629310000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":2,"time":1786629310450,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/chunk","seq":3,"time":1786629310800,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":4,"time":1786629311450,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":200,"reasoningTokens":50}}}"#,
        // Turn 2: usage-less assistant/message resets anchors so Turn 3 cannot borrow them
        r#"{"type":"request/header","seq":5,"time":1786629320000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":6,"time":1786629320500,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":7,"time":1786629321000,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        // Turn 3: assistant/message with usage but no fresh header/chunk -> must be None
        r#"{"type":"assistant/message","seq":8,"time":1786629325000,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":200,"reasoningTokens":0}}}"#,
        // Turn 4: aborted request/header+chunk superseded by new request/header+chunk
        r#"{"type":"request/header","seq":9,"time":1786629330000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":10,"time":1786629330200,"data":{"chunk":{}}}"#,
        r#"{"type":"request/header","seq":11,"time":1786629340000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":12,"time":1786629340600,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":13,"time":1786629342600,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":400,"reasoningTokens":0}}}"#,
        // Turn 5: new request/header without chunk -> clears stale chunk, yields None
        r#"{"type":"request/header","seq":14,"time":1786629350000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":15,"time":1786629350300,"data":{"chunk":{}}}"#,
        r#"{"type":"request/header","seq":16,"time":1786629360000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/message","seq":17,"time":1786629361000,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":300,"reasoningTokens":0}}}"#,
        // Turn 6: non-monotonic t0 == t1 -> both None
        r#"{"type":"request/header","seq":18,"time":1786629370000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":19,"time":1786629370000,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":20,"time":1786629372000,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":300,"reasoningTokens":0}}}"#,
        // Turn 7: non-monotonic t1 == t2 -> both None
        r#"{"type":"request/header","seq":21,"time":1786629380000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":22,"time":1786629381000,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":23,"time":1786629381000,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":300,"reasoningTokens":0}}}"#,
        // Turn 8: ttft > 600_000ms sanitized at normalization, valid decode_ms preserved
        r#"{"type":"request/header","seq":24,"time":1786629400000,"data":{"header":{"config":{"provider":"deepseek-official","model":"deepseek-v4"}}}}"#,
        r#"{"type":"assistant/chunk","seq":25,"time":1786630000001,"data":{"chunk":{}}}"#,
        r#"{"type":"assistant/message","seq":26,"time":1786630001001,"data":{"message":{"source":{"provider":"deepseek-official","model":"deepseek-v4"}},"usage":{"inputTokens":100,"outputTokens":250,"reasoningTokens":0}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    write_dsh_session(dir.path(), "--proj--/edge", &jsonl);
    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, dir.path()).unwrap();

    let persisted = store::load_all(&conn).unwrap();
    assert_eq!(persisted.len(), 7);
    assert_eq!(
        persisted[6].ttft_ms, None,
        "over-10m ttft must not be persisted"
    );
    assert_eq!(persisted[6].decode_ms, Some(1000));

    let page = conversation::usage_records_page(&conn, "dsh", "dsh-edge-session", 1, 50).unwrap();
    assert_eq!(page.total, 7);

    // Turn 1: ttft=450ms, decode=1000ms, generated=250 -> 250 tok/s
    assert_eq!(page.rows[0].ttft_ms, Some(450));
    assert!((page.rows[0].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);
    // Turn 3 (after usage-less Turn 2): None
    assert_eq!(page.rows[1].ttft_ms, None);
    assert_eq!(page.rows[1].tokens_per_second, None);
    // Turn 4 (after superseded header): ttft=600ms, decode=2000ms, generated=400 -> 200 tok/s
    assert_eq!(page.rows[2].ttft_ms, Some(600));
    assert!((page.rows[2].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    // Turn 5 (new header without chunk): None
    assert_eq!(page.rows[3].ttft_ms, None);
    assert_eq!(page.rows[3].tokens_per_second, None);
    // Turn 6 (t0 == t1): None
    assert_eq!(page.rows[4].ttft_ms, None);
    assert_eq!(page.rows[4].tokens_per_second, None);
    // Turn 7 (t1 == t2): None
    assert_eq!(page.rows[5].ttft_ms, None);
    assert_eq!(page.rows[5].tokens_per_second, None);
    // Turn 8 (ttft=600_001 -> None; decode=1000ms, generated=250 -> 250 tok/s)
    assert_eq!(page.rows[6].ttft_ms, None);
    assert!((page.rows[6].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    let catalog = conversation::sessions_page(&conn, &Default::default()).unwrap();
    let session = catalog
        .rows
        .iter()
        .find(|row| row.session_id == "dsh-edge-session")
        .unwrap();
    assert_eq!(session.timing.ttft_ms, Some(525.0));
    assert_eq!(session.timing.tokens_per_second, Some(700.0 / 3.0));

    let scoped = query::sessions_page(
        &conn,
        &PriceTable::default(),
        &crate::domain::SessionQuery {
            filter: Filter {
                from: Some(persisted[2].occurred_at.clone()),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(scoped.rows[0].timing.ttft_ms, Some(600.0));
    assert_eq!(scoped.rows[0].timing.tokens_per_second, Some(225.0));
}

#[test]
fn latency_guardrails_match_spec_boundaries_on_both_query_surfaces() {
    let conn = store::open_memory().unwrap();
    let make = |sec: u32,
                output_tokens: i64,
                reasoning_tokens: i64,
                ttft_ms: Option<i64>,
                decode_ms: Option<i64>| {
        let mut r = rec(
            &format!("2026-08-20T00:00:{sec:02}Z"),
            Source::Dsh,
            "deepseek-v4",
            "deepseek-official",
            "/proj",
            "guardrail-session",
            output_tokens + reasoning_tokens + 10,
        );
        r.input_tokens = 10;
        r.output_tokens = output_tokens;
        r.reasoning_tokens = reasoning_tokens;
        r.ttft_ms = ttft_ms;
        r.decode_ms = decode_ms;
        r
    };

    let cases: Vec<(UsageRecord, Option<i64>, Option<f64>)> = vec![
        // ttft boundaries: 0 (invalid), 1 (valid), 600_000 (valid), 600_001 (invalid), -5 (invalid)
        (make(1, 200, 0, Some(0), Some(1000)), None, Some(200.0)),
        (make(2, 200, 0, Some(1), Some(1000)), Some(1), Some(200.0)),
        (
            make(3, 200, 0, Some(600_000), Some(1000)),
            Some(600_000),
            Some(200.0),
        ),
        (
            make(4, 200, 0, Some(600_001), Some(1000)),
            None,
            Some(200.0),
        ),
        (make(5, 200, 0, Some(-5), Some(1000)), None, Some(200.0)),
        // decode_ms boundaries: 199 (invalid), 200 (valid)
        (make(6, 200, 0, Some(500), Some(199)), Some(500), None),
        (
            make(7, 200, 0, Some(500), Some(200)),
            Some(500),
            Some(1000.0),
        ),
        // generated = output + reasoning boundaries: 99 (invalid), 100 split across output+reasoning (valid)
        (make(8, 40, 59, Some(500), Some(1000)), Some(500), None),
        (
            make(9, 40, 60, Some(500), Some(1000)),
            Some(500),
            Some(100.0),
        ),
        // max TPS boundaries: 10_000.0 (valid, including 7000/700ms float edge), 10_005.0 (invalid)
        (
            make(10, 2000, 0, Some(500), Some(200)),
            Some(500),
            Some(10_000.0),
        ),
        (
            make(11, 7000, 0, Some(500), Some(700)),
            Some(500),
            Some(10_000.0),
        ),
        (make(12, 2001, 0, Some(500), Some(200)), Some(500), None),
    ];

    let records: Vec<_> = cases.iter().map(|(r, _, _)| r.clone()).collect();
    store::insert_records(&conn, &records).unwrap();

    // Check conversation::usage_records_page (ascending order matches `cases`)
    let conv = conversation::usage_records_page(&conn, "dsh", "guardrail-session", 1, 50).unwrap();
    assert_eq!(conv.rows.len(), cases.len());
    for (idx, ((_, expected_ttft, expected_tps), row)) in
        cases.iter().zip(conv.rows.iter()).enumerate()
    {
        assert_eq!(row.ttft_ms, *expected_ttft, "conv case {idx} ttft");
        match (expected_tps, row.tokens_per_second) {
            (None, None) => {}
            (Some(exp), Some(got)) => {
                assert!((got - exp).abs() < 1e-6, "conv case {idx}: {got} != {exp}");
            }
            (exp, got) => panic!("conv case {idx} tps mismatch: expected {exp:?}, got {got:?}"),
        }
    }

    // Check query::usage_calls_page (descending order = reversed `cases`)
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.rows.len(), cases.len());
    for (idx, ((_, expected_ttft, expected_tps), row)) in
        cases.iter().rev().zip(calls.rows.iter()).enumerate()
    {
        assert_eq!(row.ttft_ms, *expected_ttft, "calls case {idx} ttft");
        match (expected_tps, row.tokens_per_second) {
            (None, None) => {}
            (Some(exp), Some(got)) => {
                assert!((got - exp).abs() < 1e-6, "calls case {idx}: {got} != {exp}");
            }
            (exp, got) => panic!("calls case {idx} tps mismatch: expected {exp:?}, got {got:?}"),
        }
    }
}

#[test]
fn legacy_db_migration_and_backup_restore_are_idempotent_without_touching_rollup() {
    let dir = tempfile::tempdir().unwrap();
    let legacy_path = dir.path().join("legacy.sqlite");
    let legacy = rusqlite::Connection::open(&legacy_path).unwrap();
    legacy
        .execute_batch(
            r#"
            CREATE TABLE usage_records (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                occurred_at TEXT NOT NULL,
                source TEXT NOT NULL,
                model TEXT NOT NULL,
                provider TEXT NOT NULL,
                project TEXT NOT NULL,
                session_id TEXT NOT NULL,
                source_file TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                cache_read_tokens INTEGER NOT NULL,
                cache_creation_tokens INTEGER NOT NULL,
                cache_creation_1h_tokens INTEGER NOT NULL DEFAULT 0,
                reasoning_tokens INTEGER NOT NULL,
                total_tokens INTEGER NOT NULL,
                native_cost REAL
            );
            INSERT INTO usage_records (
                occurred_at, source, model, provider, project, session_id, source_file,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost
            ) VALUES (
                '2026-08-01T00:00:00Z', 'dsh', 'deepseek-v4', 'deepseek-official',
                '/proj', 'legacy-s1', '/legacy.zstd', 100, 200, 0, 0, 0, 50, 350, NULL
            );
            "#,
        )
        .unwrap();
    drop(legacy);

    // Open twice to confirm idempotent ensure_column migration
    for _ in 0..2 {
        let conn = store::open_db(legacy_path.to_str().unwrap()).unwrap();
        let usage_cols: Vec<String> = conn
            .prepare("PRAGMA table_info(usage_records)")
            .unwrap()
            .query_map([], |row| row.get(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(usage_cols.contains(&"ttft_ms".to_string()));
        assert!(usage_cols.contains(&"decode_ms".to_string()));

        let rollup_cols: Vec<String> = conn
            .prepare("PRAGMA table_info(usage_rollup)")
            .unwrap()
            .query_map([], |row| row.get(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(!rollup_cols.contains(&"ttft_ms".to_string()));
        assert!(!rollup_cols.contains(&"decode_ms".to_string()));

        let loaded = store::load_all(&conn).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].ttft_ms, None);
        assert_eq!(loaded[0].decode_ms, None);
    }

    // Legacy backup restore compatibility + round-trip of populated timing values
    let live = dir.path().join("live");
    let backup_dir = dir.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    std::fs::create_dir_all(&backup_dir).unwrap();
    let live_db = live.join("usage.sqlite");
    let paths = backup::AppDataPaths {
        db_path: live_db.clone(),
        prices_path: live.join("prices.json"),
        snapshot_path: live.join("litellm_prices.json"),
        budget_path: live.join("budget.json"),
        budget_notify_path: live.join("budget_notify_state.json"),
        official_quota_path: live.join("official_quota.json"),
        official_quota_notify_path: live.join("official_quota_notify_state.json"),
    };

    // Place a brand-new legacy DB (lacking ttft_ms/decode_ms) in backup_dir and restore it
    let raw_legacy_backup = backup_dir.join("usage.sqlite");
    let raw = rusqlite::Connection::open(&raw_legacy_backup).unwrap();
    raw.execute_batch(
        r#"
        CREATE TABLE usage_records (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            occurred_at TEXT NOT NULL,
            source TEXT NOT NULL,
            model TEXT NOT NULL,
            provider TEXT NOT NULL,
            project TEXT NOT NULL,
            session_id TEXT NOT NULL,
            source_file TEXT NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            cache_read_tokens INTEGER NOT NULL,
            cache_creation_tokens INTEGER NOT NULL,
            reasoning_tokens INTEGER NOT NULL,
            total_tokens INTEGER NOT NULL,
            native_cost REAL
        );
        INSERT INTO usage_records (
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens, native_cost
        ) VALUES (
            '2026-08-01T00:00:00Z', 'codex', 'gpt-5', 'openai',
            '/proj', 'old-bk', '/old.jsonl', 10, 20, 0, 0, 0, 30, NULL
        );
        "#,
    )
    .unwrap();
    drop(raw);
    std::fs::write(
        backup_dir.join(backup::MANIFEST_NAME),
        serde_json::to_string_pretty(&backup::BackupManifest {
            created_at: "2026-08-01T00:00:00Z".into(),
            files: vec![backup::DB_NAME.into()],
            note: "legacy backup".into(),
        })
        .unwrap(),
    )
    .unwrap();

    backup::restore_from(&backup_dir, &paths).unwrap();
    let restored = store::open_db(live_db.to_str().unwrap()).unwrap();
    let rows = store::load_all(&restored).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].ttft_ms, None);
    assert_eq!(rows[0].decode_ms, None);

    // Insert a record WITH timing, back up, wipe live DB, restore, and verify round-trip
    let mut timed = rec(
        "2026-08-02T00:00:00Z",
        Source::Dsh,
        "deepseek-v4",
        "deepseek-official",
        "/proj",
        "timed-s",
        300,
    );
    timed.output_tokens = 250;
    timed.ttft_ms = Some(450);
    timed.decode_ms = Some(1000);
    store::insert_records(&restored, &[timed]).unwrap();
    let backup_v2 = dir.path().join("backup-v2");
    backup::backup_to(&restored, &backup_v2, &paths).unwrap();
    drop(restored);

    std::fs::remove_file(&live_db).unwrap();
    let _ = std::fs::remove_file(live.join("usage.sqlite-wal"));
    let _ = std::fs::remove_file(live.join("usage.sqlite-shm"));

    backup::restore_from(&backup_v2, &paths).unwrap();
    let reopened = store::open_db(live_db.to_str().unwrap()).unwrap();
    let after = store::load_all(&reopened).unwrap();
    let timed_row = after
        .iter()
        .find(|r| r.session_id == "timed-s")
        .expect("timed row after restore");
    assert_eq!(timed_row.ttft_ms, Some(450));
    assert_eq!(timed_row.decode_ms, Some(1000));
}

#[test]
fn stale_adapter_version_automatically_backfills_dsh_response_timing() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = write_dsh_session(home, "--Users-dev-proj--/session-1", &fixture("dsh.jsonl"));
    let source_file = path.to_string_lossy().to_string();

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    // Simulate pre-#446 cache: older adapter_version and NULL timing columns
    conn.execute(
        "UPDATE ingested_files SET adapter_version = ?1 WHERE path = ?2",
        rusqlite::params![40, source_file],
    )
    .unwrap();
    conn.execute(
        "UPDATE usage_records SET ttft_ms = NULL, decode_ms = NULL",
        [],
    )
    .unwrap();

    let before =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert!(before
        .rows
        .iter()
        .all(|r| r.ttft_ms.is_none() && r.tokens_per_second.is_none()));

    // Normal ingest must detect stale ADAPTER_VERSION and backfill timing
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);
    assert_eq!(report.files_parsed, 1);

    let cached = store::cached_ingested_files(&conn).unwrap();
    let entry = cached
        .iter()
        .find(|row| row.path == source_file)
        .expect("cached dsh entry");
    assert_eq!(entry.adapter_version, store::ADAPTER_VERSION);

    let after =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(after.total, 2);
    assert_eq!(after.rows[1].ttft_ms, Some(3258));
    assert!((after.rows[1].tokens_per_second.unwrap() - 763.0).abs() < 1e-6);

    // Subsequent ingest skips cleanly
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, 1);
}

#[test]
fn push_usage_fingerprint_is_invariant_to_response_timing_fields() {
    let prices = PriceTable::default();
    let mut base = rec(
        "2026-08-13T12:36:21+00:00",
        Source::Dsh,
        "deepseek-v4-flash",
        "deepseek-official",
        "/Users/zhangyanhua/AI/pi",
        "session-f1cbbe01-e379-4152-8d13-46440f595d2d",
        14435,
    );
    base.input_tokens = 13672;
    base.output_tokens = 442;
    base.reasoning_tokens = 321;

    let mut with_timing = base.clone();
    with_timing.ttft_ms = Some(3258);
    with_timing.decode_ms = Some(1000);

    let mut different_timing = base.clone();
    different_timing.ttft_ms = Some(999);
    different_timing.decode_ms = Some(500);

    let built =
        crate::push::payload::build_usage(&[base.clone(), with_timing, different_timing], &prices);
    assert_eq!(
        built.records.len(),
        1,
        "records differing only in ttft_ms/decode_ms must produce identical fingerprint and deduplicate"
    );

    let tokens = push_protocol::UsageTokens {
        input: 13672,
        output: 442,
        cache_read: 0,
        cache_creation: 0,
        reasoning: 321,
        total: 14435,
    };
    assert_eq!(
        built.records[0].fingerprint,
        push_protocol::usage_fingerprint(
            "dsh",
            &base.source_file,
            &base.occurred_at,
            "deepseek-v4-flash",
            &tokens,
        )
    );
}

use rusqlite::params;

use crate::conversation;
use crate::test_support::*;

fn create_v1_opencode_db(home: &std::path::Path) -> (std::path::PathBuf, rusqlite::Connection) {
    let path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        r#"
        CREATE TABLE session (
            id TEXT PRIMARY KEY,
            parent_id TEXT,
            title TEXT,
            directory TEXT,
            time_created INTEGER,
            time_updated INTEGER
        );
        CREATE TABLE message (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            time_created INTEGER,
            data TEXT NOT NULL
        );
        CREATE TABLE part (
            id TEXT PRIMARY KEY,
            message_id TEXT NOT NULL,
            session_id TEXT NOT NULL,
            time_created INTEGER,
            data TEXT NOT NULL
        );
        "#,
    )
    .unwrap();
    (path, db)
}

#[test]
fn opencode_v1_db_substantive_parts_expose_timing_on_both_query_surfaces() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (_db_path, db) = create_v1_opencode_db(home);

    db.execute(
        "INSERT INTO session VALUES (?1, NULL, ?2, ?3, ?4, ?5)",
        params![
            "ses-v1-timing",
            "OpenCode v1 timing",
            "/work/opencode",
            1_780_000_000_000_i64,
            1_780_000_060_000_i64
        ],
    )
    .unwrap();

    // Turn 1: text part with data.time.start; generated = output(120) + reasoning(80) = 200
    // t0 = 1_780_000_001_000, t1 = +600ms, t2 = +1_600ms -> ttft = 600ms, decode = 1000ms -> 200 tok/s
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-text",
            "ses-v1-timing",
            1_780_000_001_000_i64,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": 1_780_000_001_000_i64, "completed": 1_780_000_002_600_i64 },
                "tokens": { "input": 500, "output": 120, "reasoning": 80, "cache": { "read": 50, "write": 10 } },
                "cost": 0.15
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-text-1",
            "msg-text",
            "ses-v1-timing",
            1_780_000_001_900_i64,
            serde_json::json!({
                "type": "text",
                "text": "Substantive answer",
                "time": { "start": 1_780_000_001_600_i64, "end": 1_780_000_002_500_i64 }
            })
            .to_string()
        ],
    )
    .unwrap();

    // Turn 2: reasoning part earlier than text part -> earliest substantive part wins
    // t0 = 1_780_000_010_000, reasoning start = +400ms, text start = +900ms, completed = +2_400ms
    // ttft = 400ms, decode = 2000ms, generated = 300 + 100 = 400 -> 200 tok/s
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-reasoning",
            "ses-v1-timing",
            1_780_000_010_000_i64,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": 1_780_000_010_000_i64, "completed": 1_780_000_012_400_i64 },
                "tokens": { "input": 600, "output": 300, "reasoning": 100, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-text-late",
            "msg-reasoning",
            "ses-v1-timing",
            1_780_000_010_900_i64,
            serde_json::json!({
                "type": "text",
                "text": "Final reply",
                "time": { "start": 1_780_000_010_900_i64 }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-reasoning-early",
            "msg-reasoning",
            "ses-v1-timing",
            1_780_000_010_400_i64,
            serde_json::json!({
                "type": "reasoning",
                "text": "Thinking...",
                "time": { "start": 1_780_000_010_400_i64 }
            })
            .to_string()
        ],
    )
    .unwrap();

    // Turn 3: tool part with state.time.start
    // t0 = 1_780_000_020_000, state.time.start = +500ms, completed = +1_500ms
    // ttft = 500ms, decode = 1000ms, generated = 150 -> 150 tok/s
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-tool",
            "ses-v1-timing",
            1_780_000_020_000_i64,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": 1_780_000_020_000_i64, "completed": 1_780_000_021_500_i64 },
                "tokens": { "input": 200, "output": 150, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-tool-1",
            "msg-tool",
            "ses-v1-timing",
            1_780_000_020_900_i64,
            serde_json::json!({
                "type": "tool",
                "callID": "call-1",
                "tool": "read",
                "state": {
                    "status": "completed",
                    "time": { "start": 1_780_000_020_500_i64, "end": 1_780_000_021_200_i64 }
                }
            })
            .to_string()
        ],
    )
    .unwrap();

    // Turn 4: tool-invocation part using SQL part.time_created fallback when JSON omits time
    // t0 = 1_780_000_030_000, part.time_created = +300ms, completed = +1_300ms
    // ttft = 300ms, decode = 1000ms, generated = 100 -> 100 tok/s
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-tool-inv",
            "ses-v1-timing",
            1_780_000_030_000_i64,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": 1_780_000_030_000_i64, "completed": 1_780_000_031_300_i64 },
                "tokens": { "input": 100, "output": 40, "reasoning": 60, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-tool-inv",
            "msg-tool-inv",
            "ses-v1-timing",
            1_780_000_030_300_i64,
            serde_json::json!({
                "type": "tool-invocation",
                "toolName": "grep"
            })
            .to_string()
        ],
    )
    .unwrap();
    drop(db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // Conversation usage明细 (oldest first: Turn 1, 2, 3, 4)
    let conv = conversation::usage_records_page(&conn, "opencode", "ses-v1-timing", 1, 50).unwrap();
    assert_eq!(conv.total, 4);
    let expected = [
        (Some(600), Some(200.0)),
        (Some(400), Some(200.0)),
        (Some(500), Some(150.0)),
        (Some(300), Some(100.0)),
    ];
    for (idx, ((exp_ttft, exp_tps), row)) in expected.iter().zip(conv.rows.iter()).enumerate() {
        assert_eq!(row.ttft_ms, *exp_ttft, "conv turn {idx} ttft");
        let got_tps = row.tokens_per_second.expect("conv turn tps");
        assert!(
            (got_tps - exp_tps.unwrap()).abs() < 1e-6,
            "conv turn {idx}: got {got_tps}, expected {:?}",
            exp_tps
        );
    }

    // 「明细调用」分页查询 (newest first: Turn 4, 3, 2, 1)
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 4);
    for (idx, ((exp_ttft, exp_tps), row)) in
        expected.iter().rev().zip(calls.rows.iter()).enumerate()
    {
        assert_eq!(row.ttft_ms, *exp_ttft, "calls row {idx} ttft");
        let got_tps = row.tokens_per_second.expect("calls row tps");
        assert!(
            (got_tps - exp_tps.unwrap()).abs() < 1e-6,
            "calls row {idx}: got {got_tps}, expected {:?}",
            exp_tps
        );
    }
}

#[test]
fn opencode_v1_tool_part_picks_earliest_positive_timestamp_including_sql_time_created() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (_db_path, db) = create_v1_opencode_db(home);

    let base = 1_780_007_000_000_i64;
    db.execute(
        "INSERT INTO session VALUES (?1, NULL, ?2, ?3, ?4, ?5)",
        params![
            "ses-v1-tool-earliest",
            "OpenCode tool earliest timestamp",
            "/work/opencode",
            base,
            base + 60_000
        ],
    )
    .unwrap();

    // Turn 1: tool part has SQL part.time_created strictly between msg.created and state.time.start.
    // t0 = base, sql part.time_created = base + 300, state.time.start = base + 800, t2 = base + 2_300
    // Earliest t1 = base + 300 -> ttft = 300ms, decode = 2000ms, output = 200 -> 100 tok/s
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-tool-sql-earlier",
            "ses-v1-tool-earliest",
            base,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": base, "completed": base + 2_300 },
                "tokens": { "input": 300, "output": 200, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-tool-sql-earlier",
            "msg-tool-sql-earlier",
            "ses-v1-tool-earliest",
            base + 300,
            serde_json::json!({
                "type": "tool",
                "callID": "call-early",
                "tool": "bash",
                "state": {
                    "status": "completed",
                    "time": { "start": base + 800, "end": base + 2_000 }
                }
            })
            .to_string()
        ],
    )
    .unwrap();

    // Turn 2: non-positive SQL part.time_created (0) must be ignored in favor of positive state.time.start.
    // t0 = base + 10_000, state.time.start = +500ms, t2 = +1_500ms -> ttft = 500ms, decode = 1000ms, output = 150 -> 150 tok/s
    let base2 = base + 10_000;
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-tool-zero-sql",
            "ses-v1-tool-earliest",
            base2,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                "time": { "created": base2, "completed": base2 + 1_500 },
                "tokens": { "input": 200, "output": 150, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-tool-zero-sql",
            "msg-tool-zero-sql",
            "ses-v1-tool-earliest",
            0_i64,
            serde_json::json!({
                "type": "tool",
                "callID": "call-zero-sql",
                "tool": "read",
                "state": {
                    "status": "completed",
                    "time": { "start": base2 + 500, "end": base2 + 1_200 }
                }
            })
            .to_string()
        ],
    )
    .unwrap();
    drop(db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv =
        conversation::usage_records_page(&conn, "opencode", "ses-v1-tool-earliest", 1, 50).unwrap();
    assert_eq!(conv.total, 2);
    assert_eq!(conv.rows[0].ttft_ms, Some(300));
    assert!((conv.rows[0].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);
    assert_eq!(conv.rows[1].ttft_ms, Some(500));
    assert!((conv.rows[1].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);

    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 2);
    assert_eq!(calls.rows[0].ttft_ms, Some(500));
    assert!((calls.rows[0].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    assert_eq!(calls.rows[1].ttft_ms, Some(300));
    assert!((calls.rows[1].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);
}

#[test]
fn opencode_v1_db_excludes_non_substantive_parts_enforces_strict_order_and_handles_minimal_schema()
{
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (_db_path, db) = create_v1_opencode_db(home);

    db.execute(
        "INSERT INTO session VALUES (?1, NULL, ?2, ?3, ?4, ?5)",
        params![
            "ses-v1-filter",
            "Filter & monotonicity",
            "/work/opencode",
            1_780_001_000_000_i64,
            1_780_002_000_000_i64
        ],
    )
    .unwrap();

    let insert_msg = |id: &str, created: i64, completed: i64, output: i64, reasoning: i64| {
        db.execute(
            "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
            params![
                id,
                "ses-v1-filter",
                created,
                serde_json::json!({
                    "role": "assistant",
                    "modelID": "claude-sonnet-4-5",
                    "providerID": "anthropic",
                    "path": { "cwd": "/work/opencode", "root": "/work/opencode" },
                    "time": { "created": created, "completed": completed },
                    "tokens": { "input": 100, "output": output, "reasoning": reasoning, "cache": { "read": 0, "write": 0 } }
                })
                .to_string()
            ],
        )
        .unwrap();
    };
    let insert_part = |id: &str, msg_id: &str, ts: i64, data: serde_json::Value| {
        db.execute(
            "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, msg_id, "ses-v1-filter", ts, data.to_string()],
        )
        .unwrap();
    };

    // 1. Metadata-only parts (step-start, step-finish, snapshot, patch, compaction, file, unknown) -> None
    let base = 1_780_001_000_000_i64;
    insert_msg("msg-meta-only", base, base + 2_000, 200, 0);
    for (idx, kind) in [
        "step-start",
        "step-finish",
        "snapshot",
        "patch",
        "compaction",
        "file",
        "custom-unknown",
    ]
    .iter()
    .enumerate()
    {
        insert_part(
            &format!("p-meta-{idx}"),
            "msg-meta-only",
            base + 100 + (idx as i64) * 50,
            serde_json::json!({
                "type": kind,
                "time": { "start": base + 100 + (idx as i64) * 50 }
            }),
        );
    }

    // 2. Earlier metadata + synthetic/ignored parts MUST be ignored in favor of real text part at +700ms
    let base2 = 1_780_001_010_000_i64;
    insert_msg("msg-skip-noise", base2, base2 + 1_700, 150, 50);
    insert_part(
        "p-step-start",
        "msg-skip-noise",
        base2 + 100,
        serde_json::json!({ "type": "step-start", "time": { "start": base2 + 100 } }),
    );
    insert_part(
        "p-snapshot",
        "msg-skip-noise",
        base2 + 150,
        serde_json::json!({ "type": "snapshot", "time": { "created": base2 + 150 } }),
    );
    insert_part(
        "p-synth",
        "msg-skip-noise",
        base2 + 200,
        serde_json::json!({ "type": "text", "synthetic": true, "text": "injected", "time": { "start": base2 + 200 } }),
    );
    insert_part(
        "p-ignored",
        "msg-skip-noise",
        base2 + 250,
        serde_json::json!({ "type": "reasoning", "ignored": true, "text": "hidden", "time": { "start": base2 + 250 } }),
    );
    // Corrupt JSON part should be ignored safely without breaking ingest
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "p-corrupt",
            "msg-skip-noise",
            "ses-v1-filter",
            base2 + 50,
            "{not-json"
        ],
    )
    .unwrap();
    insert_part(
        "p-real-text",
        "msg-skip-noise",
        base2 + 700,
        serde_json::json!({ "type": "text", "text": "Real reply", "time": { "start": base2 + 700 } }),
    );

    // 3. Earliest substantive part has t1 == t0, second has t1 > t0 -> strict t0 < t1 fails -> None
    let base3 = 1_780_001_020_000_i64;
    insert_msg("msg-eq-t0", base3, base3 + 2_000, 200, 0);
    insert_part(
        "p-eq-t0-first",
        "msg-eq-t0",
        base3,
        serde_json::json!({ "type": "reasoning", "time": { "start": base3 } }),
    );
    insert_part(
        "p-eq-t0-second",
        "msg-eq-t0",
        base3 + 500,
        serde_json::json!({ "type": "text", "time": { "start": base3 + 500 } }),
    );

    // 4. t1 == t2 -> strict t1 < t2 fails -> None
    let base4 = 1_780_001_030_000_i64;
    insert_msg("msg-eq-t2", base4, base4 + 1_000, 200, 0);
    insert_part(
        "p-eq-t2",
        "msg-eq-t2",
        base4 + 1_000,
        serde_json::json!({ "type": "text", "time": { "start": base4 + 1_000 } }),
    );

    // 5. Guardrail: generated_tokens = 99 (< 100) -> ttft shown, speed None
    let base5 = 1_780_001_040_000_i64;
    insert_msg("msg-short-out", base5, base5 + 1_500, 50, 49);
    insert_part(
        "p-short-out",
        "msg-short-out",
        base5 + 500,
        serde_json::json!({ "type": "text", "time": { "start": base5 + 500 } }),
    );

    // 6. Guardrail: ttft = 600_001ms (> 10min) -> ttft None, valid decode speed preserved
    let base6 = 1_780_001_050_000_i64;
    insert_msg("msg-long-ttft", base6, base6 + 601_001, 200, 50);
    insert_part(
        "p-long-ttft",
        "msg-long-ttft",
        base6 + 600_001,
        serde_json::json!({ "type": "text", "time": { "start": base6 + 600_001 } }),
    );
    drop(db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv = conversation::usage_records_page(&conn, "opencode", "ses-v1-filter", 1, 50).unwrap();
    assert_eq!(conv.total, 6);
    // 1. metadata-only
    assert_eq!(conv.rows[0].ttft_ms, None);
    assert_eq!(conv.rows[0].tokens_per_second, None);
    // 2. skip noise -> ttft = 700ms, decode = 1000ms, generated = 200 -> 200 tok/s
    assert_eq!(conv.rows[1].ttft_ms, Some(700));
    assert!((conv.rows[1].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    // 3. t1 == t0
    assert_eq!(conv.rows[2].ttft_ms, None);
    assert_eq!(conv.rows[2].tokens_per_second, None);
    // 4. t1 == t2
    assert_eq!(conv.rows[3].ttft_ms, None);
    assert_eq!(conv.rows[3].tokens_per_second, None);
    // 5. short output (< 100)
    assert_eq!(conv.rows[4].ttft_ms, Some(500));
    assert_eq!(conv.rows[4].tokens_per_second, None);
    // 6. ttft > 600_000ms -> ttft None, speed = 250 tok/s
    assert_eq!(conv.rows[5].ttft_ms, None);
    assert!((conv.rows[5].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    // Minimal schema DB (no message.id, no part table) degrades cleanly to None
    let min_dir = tempfile::tempdir().unwrap();
    let min_home = min_dir.path();
    let min_db_path = min_home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(min_db_path.parent().unwrap()).unwrap();
    let min_db = rusqlite::Connection::open(&min_db_path).unwrap();
    min_db
        .execute_batch(
            r#"
            CREATE TABLE message (session_id TEXT NOT NULL, data TEXT NOT NULL);
            INSERT INTO message VALUES (
                'ses-minimal',
                '{"role":"assistant","modelID":"claude-sonnet-4-5","providerID":"anthropic","time":{"created":1780000001000,"completed":1780000003000},"tokens":{"input":100,"output":200,"reasoning":0,"cache":{"read":0,"write":0}}}'
            );
            "#,
        )
        .unwrap();
    drop(min_db);

    let min_conn = store::open_memory().unwrap();
    let min_report = ingest::ingest_all(&min_conn, min_home).unwrap();
    assert_eq!(min_report.files_failed, 0, "issues={:?}", min_report.issues);
    let min_calls =
        query::usage_calls_page(&min_conn, &Filter::default(), &PriceTable::default(), 1, 50)
            .unwrap();
    assert_eq!(min_calls.total, 1);
    assert_eq!(min_calls.rows[0].ttft_ms, None);
    assert_eq!(min_calls.rows[0].tokens_per_second, None);
}

#[test]
fn opencode_legacy_file_storage_extracts_substantive_part_timing_and_degrades_missing_part_times() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let storage = home.join(".local/share/opencode/storage");
    let session_file = storage.join("session/proj-hash/ses-legacy-timing.json");
    std::fs::create_dir_all(session_file.parent().unwrap()).unwrap();
    std::fs::write(
        &session_file,
        serde_json::json!({
            "id": "ses-legacy-timing",
            "directory": "/work/legacy-oc",
            "title": "Legacy timing",
            "time": { "created": 1_780_002_000_000_i64, "updated": 1_780_002_060_000_i64 }
        })
        .to_string(),
    )
    .unwrap();

    let msg_dir = storage.join("message/ses-legacy-timing");
    std::fs::create_dir_all(&msg_dir).unwrap();

    let write_msg = |file_stem: &str, created: i64, completed: i64, output: i64, reasoning: i64| {
        std::fs::write(
            msg_dir.join(format!("{file_stem}.json")),
            serde_json::json!({
                "id": file_stem,
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/legacy-oc", "root": "/work/legacy-oc" },
                "time": { "created": created, "completed": completed },
                "tokens": { "input": 300, "output": output, "reasoning": reasoning, "cache": { "read": 0, "write": 0 } },
                "cost": 0.08
            })
            .to_string(),
        )
        .unwrap();
    };
    let write_part = |msg_stem: &str, part_file: &str, body: serde_json::Value| {
        let part_dir = storage.join("part").join(msg_stem);
        std::fs::create_dir_all(&part_dir).unwrap();
        std::fs::write(part_dir.join(part_file), body.to_string()).unwrap();
    };

    // 1. Metadata + synthetic ignored; earliest substantive is reasoning at +350ms, completed +1350ms
    // ttft = 350ms, decode = 1000ms, generated = 120 + 80 = 200 -> 200 tok/s
    let t1 = 1_780_002_001_000_i64;
    write_msg("msg-1", t1, t1 + 1_350, 120, 80);
    write_part(
        "msg-1",
        "01-step.json",
        serde_json::json!({ "type": "step-start", "time": { "start": t1 + 50 } }),
    );
    write_part(
        "msg-1",
        "02-synth.json",
        serde_json::json!({ "type": "text", "synthetic": true, "time": { "start": t1 + 100 } }),
    );
    write_part(
        "msg-1",
        "03-reason.json",
        serde_json::json!({ "type": "reasoning", "text": "plan", "time": { "start": t1 + 350 } }),
    );
    write_part(
        "msg-1",
        "04-text.json",
        serde_json::json!({ "type": "text", "text": "done", "time": { "start": t1 + 600 } }),
    );

    // 2. Tool call part using state.time.start (+400ms, completed +2400ms, generated=300 -> 150 tok/s)
    let t2 = 1_780_002_010_000_i64;
    write_msg("msg-2", t2, t2 + 2_400, 300, 0);
    write_part(
        "msg-2",
        "01-tool.json",
        serde_json::json!({
            "type": "tool",
            "tool": "bash",
            "state": { "status": "completed", "time": { "start": t2 + 400, "end": t2 + 2_000 } }
        }),
    );

    // 3. Metadata-only parts (snapshot + patch) -> None
    let t3 = 1_780_002_020_000_i64;
    write_msg("msg-3", t3, t3 + 2_000, 200, 0);
    write_part(
        "msg-3",
        "01-snap.json",
        serde_json::json!({ "type": "snapshot", "time": { "created": t3 + 200 } }),
    );
    write_part(
        "msg-3",
        "02-patch.json",
        serde_json::json!({ "type": "patch", "time": { "created": t3 + 300 } }),
    );

    // 4. Substantive text part WITHOUT independent timestamp -> None
    let t4 = 1_780_002_030_000_i64;
    write_msg("msg-4", t4, t4 + 2_000, 200, 0);
    write_part(
        "msg-4",
        "01-notime.json",
        serde_json::json!({ "type": "text", "text": "No part timestamp" }),
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv =
        conversation::usage_records_page(&conn, "opencode", "ses-legacy-timing", 1, 50).unwrap();
    assert_eq!(conv.total, 4);
    assert_eq!(conv.rows[0].ttft_ms, Some(350));
    assert!((conv.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    assert_eq!(conv.rows[1].ttft_ms, Some(400));
    assert!((conv.rows[1].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    assert_eq!(conv.rows[2].ttft_ms, None);
    assert_eq!(conv.rows[2].tokens_per_second, None);
    assert_eq!(conv.rows[3].ttft_ms, None);
    assert_eq!(conv.rows[3].tokens_per_second, None);

    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 4);
    // newest first: msg-4, msg-3, msg-2, msg-1
    assert_eq!(calls.rows[0].ttft_ms, None);
    assert_eq!(calls.rows[1].ttft_ms, None);
    assert_eq!(calls.rows[2].ttft_ms, Some(400));
    assert!((calls.rows[2].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    assert_eq!(calls.rows[3].ttft_ms, Some(350));
    assert!((calls.rows[3].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
}

#[test]
fn opencode_v2_embedded_parts_and_zcode_stay_none_on_both_query_surfaces() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    // OpenCode v2 DB (migration completed): embedded parts without independent timestamps
    let oc_path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(oc_path.parent().unwrap()).unwrap();
    let oc_db = rusqlite::Connection::open(&oc_path).unwrap();
    oc_db
        .execute_batch(
            r#"
            CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT);
            CREATE TABLE session_message (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                type TEXT NOT NULL,
                seq INTEGER NOT NULL,
                time_created INTEGER NOT NULL,
                time_updated INTEGER NOT NULL,
                data TEXT NOT NULL
            );
            CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO kv VALUES ('migration.v1-v2', '{"phase":"completed"}');
            INSERT INTO session_v2 VALUES ('ses-v2-embedded', '/work/oc-v2');
            INSERT INTO session_message VALUES (
                'msg-v2-1', 'ses-v2-embedded', 'assistant', 1, 1780003000000, 1780003003000,
                '{"model":{"id":"gpt-5","providerID":"openai"},"cost":0.05,"tokens":{"input":800,"output":300,"reasoning":100,"cache":{"read":100,"write":0}},"time":{"created":1780003000000,"completed":1780003003000},"content":[{"type":"reasoning","text":"hmm","time":{"created":1780003000000}},{"type":"text","text":"answer"}]}'
            );
            INSERT INTO session_message VALUES (
                'msg-v2-compact', 'ses-v2-embedded', 'compaction', 2, 1780003010000, 1780003012000,
                '{"tokens":{"input":50,"output":120,"reasoning":0,"cache":{"read":0,"write":0}},"time":{"created":1780003010000}}'
            );
            "#,
        )
        .unwrap();
    drop(oc_db);

    // ZCode DB: even if a part table exists with timestamps between created and completed,
    // ZCode does not emit response timing estimates.
    let zcode_path = home.join(".zcode/cli/db/db.sqlite");
    std::fs::create_dir_all(zcode_path.parent().unwrap()).unwrap();
    let zcode_db = rusqlite::Connection::open(&zcode_path).unwrap();
    zcode_db
        .execute_batch(
            r#"
            CREATE TABLE session (
                id TEXT PRIMARY KEY,
                directory TEXT,
                time_created INTEGER,
                time_updated INTEGER
            );
            CREATE TABLE message (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                time_created INTEGER,
                data TEXT NOT NULL
            );
            CREATE TABLE part (
                id TEXT PRIMARY KEY,
                message_id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                time_created INTEGER,
                data TEXT NOT NULL
            );
            INSERT INTO session VALUES ('ses-zcode-none', '/work/zcode', 1780004000000, 1780004005000);
            INSERT INTO message VALUES (
                'zmsg-1', 'ses-zcode-none', 1780004000000,
                '{"role":"assistant","modelID":"zcode-model","providerID":"zcode","path":{"cwd":"/work/zcode","root":"/work/zcode"},"time":{"created":1780004000000,"completed":1780004003000},"tokens":{"input":1000,"output":250,"reasoning":50,"cache":{"read":100,"write":0}},"cost":0.12}'
            );
            INSERT INTO part VALUES (
                'zpart-1', 'zmsg-1', 'ses-zcode-none', 1780004000500,
                '{"type":"text","text":"zcode reply","time":{"start":1780004000500}}'
            );
            "#,
        )
        .unwrap();
    drop(zcode_db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // 「明细调用」: all OpenCode v2 + ZCode rows have None timing
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 3);
    for row in &calls.rows {
        assert_eq!(
            row.ttft_ms, None,
            "source={} should have None ttft",
            row.source
        );
        assert_eq!(
            row.tokens_per_second, None,
            "source={} should have None speed",
            row.source
        );
    }

    // 会话「用量明细」: both OpenCode v2 and ZCode sessions show None
    let oc_conv =
        conversation::usage_records_page(&conn, "opencode", "ses-v2-embedded", 1, 50).unwrap();
    assert_eq!(oc_conv.total, 2);
    assert!(oc_conv
        .rows
        .iter()
        .all(|r| r.ttft_ms.is_none() && r.tokens_per_second.is_none()));

    let zcode_conv =
        conversation::usage_records_page(&conn, "zcode", "ses-zcode-none", 1, 50).unwrap();
    assert_eq!(zcode_conv.total, 1);
    assert_eq!(zcode_conv.rows[0].ttft_ms, None);
    assert_eq!(zcode_conv.rows[0].tokens_per_second, None);
}

#[test]
fn stale_adapter_version_backfills_opencode_db_and_legacy_with_zero_drift() {
    // Part A: OpenCode SQLite v1 DB backfill + zero drift
    let db_dir = tempfile::tempdir().unwrap();
    let db_home = db_dir.path();
    let (db_path, db) = create_v1_opencode_db(db_home);
    let db_source_file = db_path.to_string_lossy().to_string();

    db.execute(
        "INSERT INTO session VALUES (?1, NULL, ?2, ?3, ?4, ?5)",
        params![
            "ses-backfill-db",
            "Backfill DB",
            "/work/backfill",
            1_780_005_000_000_i64,
            1_780_005_010_000_i64
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-bf-1",
            "ses-backfill-db",
            1_780_005_001_000_i64,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/backfill", "root": "/work/backfill" },
                "time": { "created": 1_780_005_001_000_i64, "completed": 1_780_005_002_500_i64 },
                "tokens": { "input": 1200, "output": 180, "reasoning": 70, "cache": { "read": 300, "write": 40 } },
                "cost": 0.42
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-bf-1",
            "msg-bf-1",
            "ses-backfill-db",
            1_780_005_001_500_i64,
            serde_json::json!({
                "type": "text",
                "text": "Backfilled response",
                "time": { "start": 1_780_005_001_500_i64 }
            })
            .to_string()
        ],
    )
    .unwrap();
    drop(db);

    assert_backfill_and_zero_drift(
        db_home,
        &db_source_file,
        "ses-backfill-db",
        Some(500),
        Some(250.0),
    );

    // Part B: OpenCode legacy file storage backfill + zero drift
    let legacy_dir = tempfile::tempdir().unwrap();
    let legacy_home = legacy_dir.path();
    let storage = legacy_home.join(".local/share/opencode/storage");
    let session_file = storage.join("session/proj-bf/ses-backfill-legacy.json");
    std::fs::create_dir_all(session_file.parent().unwrap()).unwrap();
    std::fs::write(
        &session_file,
        serde_json::json!({
            "id": "ses-backfill-legacy",
            "directory": "/work/legacy-bf",
            "title": "Backfill Legacy",
            "time": { "created": 1_780_006_000_000_i64, "updated": 1_780_006_010_000_i64 }
        })
        .to_string(),
    )
    .unwrap();
    let msg_dir = storage.join("message/ses-backfill-legacy");
    std::fs::create_dir_all(&msg_dir).unwrap();
    std::fs::write(
        msg_dir.join("msg-leg-1.json"),
        serde_json::json!({
            "id": "msg-leg-1",
            "role": "assistant",
            "modelID": "claude-sonnet-4-5",
            "providerID": "anthropic",
            "path": { "cwd": "/work/legacy-bf", "root": "/work/legacy-bf" },
            "time": { "created": 1_780_006_001_000_i64, "completed": 1_780_006_003_400_i64 },
            "tokens": { "input": 900, "output": 240, "reasoning": 60, "cache": { "read": 150, "write": 20 } },
            "cost": 0.25
        })
        .to_string(),
    )
    .unwrap();
    let part_dir = storage.join("part/msg-leg-1");
    std::fs::create_dir_all(&part_dir).unwrap();
    std::fs::write(
        part_dir.join("part-leg-1.json"),
        serde_json::json!({
            "type": "reasoning",
            "text": "Thinking",
            "time": { "start": 1_780_006_001_400_i64 }
        })
        .to_string(),
    )
    .unwrap();

    assert_backfill_and_zero_drift(
        legacy_home,
        &session_file.to_string_lossy(),
        "ses-backfill-legacy",
        Some(400),
        Some(150.0),
    );
}

fn assert_backfill_and_zero_drift(
    home: &std::path::Path,
    source_file: &str,
    session_id: &str,
    expected_ttft: Option<i64>,
    expected_tps: Option<f64>,
) {
    let conn = store::open_memory().unwrap();
    let initial = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(initial.files_failed, 0, "issues={:?}", initial.issues);

    // Simulate pre-#449 cache: stale adapter_version and NULL timing columns
    conn.execute(
        "UPDATE ingested_files SET adapter_version = ?1 WHERE path = ?2",
        params![store::ADAPTER_VERSION - 1, source_file],
    )
    .unwrap();
    conn.execute(
        "UPDATE usage_records SET ttft_ms = NULL, decode_ms = NULL",
        [],
    )
    .unwrap();

    let prices = PriceTable::default();
    let before_records = store::load_all(&conn).unwrap();
    assert_eq!(before_records.len(), 1);
    assert_eq!(before_records[0].ttft_ms, None);
    assert_eq!(before_records[0].decode_ms, None);
    let before_push = crate::push::payload::build_usage(&before_records, &prices);
    assert_eq!(before_push.records.len(), 1);

    // Normal ingest detects stale ADAPTER_VERSION and automatically backfills timing
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);
    assert_eq!(report.files_parsed, 1);

    let cached = store::cached_ingested_files(&conn).unwrap();
    let entry = cached
        .iter()
        .find(|row| row.path == source_file)
        .expect("cached opencode entry");
    assert_eq!(entry.adapter_version, store::ADAPTER_VERSION);

    let after_records = store::load_all(&conn).unwrap();
    assert_eq!(after_records.len(), before_records.len());
    let (before, after) = (&before_records[0], &after_records[0]);
    // Zero-drift invariants across all existing fields
    assert_eq!(after.occurred_at, before.occurred_at);
    assert_eq!(after.source, before.source);
    assert_eq!(after.model, before.model);
    assert_eq!(after.provider, before.provider);
    assert_eq!(after.project, before.project);
    assert_eq!(after.session_id, before.session_id);
    assert_eq!(after.source_file, before.source_file);
    assert_eq!(after.input_tokens, before.input_tokens);
    assert_eq!(after.output_tokens, before.output_tokens);
    assert_eq!(after.cache_read_tokens, before.cache_read_tokens);
    assert_eq!(after.cache_creation_tokens, before.cache_creation_tokens);
    assert_eq!(
        after.cache_creation_1h_tokens,
        before.cache_creation_1h_tokens
    );
    assert_eq!(after.reasoning_tokens, before.reasoning_tokens);
    assert_eq!(after.total_tokens, before.total_tokens);
    assert_eq!(after.native_cost, before.native_cost);

    // Push fingerprint zero drift
    let after_push = crate::push::payload::build_usage(&after_records, &prices);
    assert_eq!(after_push.records.len(), 1);
    assert_eq!(
        after_push.records[0].fingerprint,
        before_push.records[0].fingerprint
    );

    // Both query surfaces expose backfilled timing
    let calls = query::usage_calls_page(&conn, &Filter::default(), &prices, 1, 50).unwrap();
    assert_eq!(calls.total, 1);
    assert_eq!(calls.rows[0].ttft_ms, expected_ttft);
    assert!((calls.rows[0].tokens_per_second.unwrap() - expected_tps.unwrap()).abs() < 1e-6);

    let conv = conversation::usage_records_page(&conn, "opencode", session_id, 1, 50).unwrap();
    assert_eq!(conv.total, 1);
    assert_eq!(conv.rows[0].ttft_ms, expected_ttft);
    assert!((conv.rows[0].tokens_per_second.unwrap() - expected_tps.unwrap()).abs() < 1e-6);

    // Subsequent ingest skips cleanly
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, 1);
}

#[test]
fn opencode_v1_part_null_session_id_and_malformed_timestamps_resolve_cleanly() {
    // Part A: nullable part.session_id with NULL row, mismatched session_id row,
    // and non-integer timestamp strings inside part.data
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db_path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch(
        r#"
        CREATE TABLE session (
            id TEXT PRIMARY KEY,
            directory TEXT,
            time_created INTEGER,
            time_updated INTEGER
        );
        CREATE TABLE message (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            time_created INTEGER,
            data TEXT NOT NULL
        );
        CREATE TABLE part (
            id TEXT PRIMARY KEY,
            message_id TEXT NOT NULL,
            session_id TEXT,
            time_created INTEGER,
            data TEXT NOT NULL
        );
        "#,
    )
    .unwrap();

    let base = 1_780_008_000_000_i64;
    db.execute(
        "INSERT INTO session VALUES (?1, ?2, ?3, ?4)",
        params!["ses-null-part-sid", "/work/oc-null", base, base + 60_000],
    )
    .unwrap();

    // Turn 1: part.session_id IS NULL -> MUST resolve via message.id
    // t0 = base, t1 = base + 400, t2 = base + 2_400 -> ttft = 400ms, decode = 2000ms, output = 300 -> 150 tok/s
    // Also insert an earlier part for the same message_id with a MISMATCHED session_id -> MUST be ignored.
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-null-sid",
            "ses-null-part-sid",
            base,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/oc-null", "root": "/work/oc-null" },
                "time": { "created": base, "completed": base + 2_400 },
                "tokens": { "input": 300, "output": 300, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            "part-wrong-sid",
            "msg-null-sid",
            "ses-other",
            base + 100,
            serde_json::json!({
                "type": "text",
                "text": "wrong session",
                "time": { "start": base + 100 }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, NULL, ?3, ?4)",
        params![
            "part-null-sid",
            "msg-null-sid",
            base + 900,
            serde_json::json!({
                "type": "text",
                "text": "resolved via message.id",
                "time": { "start": base + 400 }
            })
            .to_string()
        ],
    )
    .unwrap();

    // Turn 2: part.data has non-integer garbage in time.start & state.time.start, valid time.created at +500ms
    // t0 = base + 10_000, t1 = +500ms, t2 = +1_500ms -> ttft = 500ms, decode = 1000ms, output = 200 -> 200 tok/s
    let base2 = base + 10_000;
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?4)",
        params![
            "msg-malformed-ts",
            "ses-null-part-sid",
            base2,
            serde_json::json!({
                "role": "assistant",
                "modelID": "claude-sonnet-4-5",
                "providerID": "anthropic",
                "path": { "cwd": "/work/oc-null", "root": "/work/oc-null" },
                "time": { "created": base2, "completed": base2 + 1_500 },
                "tokens": { "input": 200, "output": 200, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
            })
            .to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES (?1, ?2, NULL, ?3, ?4)",
        params![
            "part-malformed-ts",
            "msg-malformed-ts",
            base2 + 900,
            serde_json::json!({
                "type": "tool",
                "tool": "read",
                "time": { "start": "not-an-integer", "created": base2 + 500 },
                "state": { "time": { "start": { "nested": true }, "created": "bad" } }
            })
            .to_string()
        ],
    )
    .unwrap();
    drop(db);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv =
        conversation::usage_records_page(&conn, "opencode", "ses-null-part-sid", 1, 50).unwrap();
    assert_eq!(conv.total, 2);
    assert_eq!(conv.rows[0].ttft_ms, Some(400));
    assert!((conv.rows[0].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    assert_eq!(conv.rows[1].ttft_ms, Some(500));
    assert!((conv.rows[1].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // Part B: part table without session_id or time_created columns still resolves via message.id
    let min_dir = tempfile::tempdir().unwrap();
    let min_home = min_dir.path();
    let min_db_path = min_home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(min_db_path.parent().unwrap()).unwrap();
    let min_db = rusqlite::Connection::open(&min_db_path).unwrap();
    min_db
        .execute_batch(
            r#"
            CREATE TABLE message (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                data TEXT NOT NULL
            );
            CREATE TABLE part (
                message_id TEXT NOT NULL,
                data TEXT NOT NULL
            );
            INSERT INTO message VALUES (
                'msg-no-part-cols',
                'ses-no-part-cols',
                '{"role":"assistant","modelID":"claude-sonnet-4-5","providerID":"anthropic","time":{"created":1780009000000,"completed":1780009001600},"tokens":{"input":100,"output":200,"reasoning":0,"cache":{"read":0,"write":0}}}'
            );
            INSERT INTO part VALUES (
                'msg-no-part-cols',
                '{"type":"text","text":"ok","time":{"start":1780009000600}}'
            );
            "#,
        )
        .unwrap();
    drop(min_db);

    let min_conn = store::open_memory().unwrap();
    let min_report = ingest::ingest_all(&min_conn, min_home).unwrap();
    assert_eq!(min_report.files_failed, 0, "issues={:?}", min_report.issues);
    let min_calls =
        query::usage_calls_page(&min_conn, &Filter::default(), &PriceTable::default(), 1, 50)
            .unwrap();
    assert_eq!(min_calls.total, 1);
    assert_eq!(min_calls.rows[0].ttft_ms, Some(600));
    assert!((min_calls.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
}

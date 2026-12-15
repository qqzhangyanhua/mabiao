use std::path::PathBuf;

use crate::scan_paths::ScanEnv;
use crate::user_files;

use super::{past_safe_now, sample_claude_jsonl, write_bytes};

#[test]
fn claude_relocate_rekeys_all_five_tables_and_rollup_with_zero_double_count_after_rescan() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);
    let conn = crate::store::open_memory().unwrap();

    // Target project to relocate: 2 top-level sessions + 1 subagent + sessions-index.json
    let src_dir = home.join(".claude/projects/-workspace-old-app");
    let dst_dir = home.join(".claude/projects/-workspace-new-app");
    let s1 = src_dir.join("sess-1.jsonl");
    let s2 = src_dir.join("sess-2.jsonl");
    let sub = src_dir.join("sess-1/subagents/agent-c1.jsonl");
    write_bytes(
        &s1,
        sample_claude_jsonl("sess-1", "/workspace/old-app", "alpha").as_bytes(),
    );
    write_bytes(
        &s2,
        sample_claude_jsonl("sess-2", "/workspace/old-app", "beta").as_bytes(),
    );
    write_bytes(
        &sub,
        sample_claude_jsonl("agent-c1", "/workspace/old-app", "sub").as_bytes(),
    );
    write_bytes(
        &src_dir.join("sessions-index.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "version": 1,
            "originalPath": "/workspace/old-app",
            "entries": [
                {
                    "sessionId": "sess-1",
                    "fullPath": s1.to_string_lossy().to_string(),
                    "projectPath": "/workspace/old-app",
                    "fileMtime": 1_700_000_000_000_i64
                }
            ]
        }))
        .unwrap()
        .as_slice(),
    );

    // Prefix-trap sibling Claude project that MUST NOT be touched
    let keep_dir = home.join(".claude/projects/-workspace-old-app-keep");
    let keep_s = keep_dir.join("sess-keep.jsonl");
    write_bytes(
        &keep_s,
        sample_claude_jsonl("sess-keep", "/workspace/old-app-keep", "untouched").as_bytes(),
    );

    crate::ingest::ingest_all_with_env(&conn, &env).unwrap();

    // Add an ADR 0004 archived usage row under src_dir
    let archived_src_file = src_dir.join("rotated-old.jsonl");
    conn.execute(
        "INSERT INTO usage_records (
            occurred_at, source, model, provider, project, canonical_project, session_id,
            source_file, input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost, archived_at
        ) VALUES (
            '2026-08-15T12:00:00Z', 'claude', 'claude-sonnet-4', '', '/workspace/old-app',
            '/workspace/old-app', 'rotated-old', ?1, 200, 100, 0, 0, 0, 0, 300, 0.025, '2026-08-30T00:00:00Z'
        )",
        rusqlite::params![archived_src_file.to_string_lossy().to_string()],
    )
    .unwrap();

    // Seed a pre-existing stale conversation_files row at the target path to verify UNIQUE collision handling
    conn.execute(
        "INSERT INTO conversation_files(path) VALUES (?1)",
        rusqlite::params![dst_dir.join("sess-1.jsonl").to_string_lossy().to_string()],
    )
    .unwrap();

    crate::store::backfill_rollup(&conn).unwrap();

    let prices = crate::domain::PriceTable::default();
    let before_overview =
        crate::query::overview(&conn, &crate::domain::Filter::default(), &prices).unwrap();
    let before_usage_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .unwrap();
    let before_old_tokens: i64 = conn
        .query_row(
            "SELECT SUM(total_tokens) FROM usage_records WHERE project = '/workspace/old-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let before_old_cost: f64 = conn
        .query_row(
            "SELECT SUM(native_cost) FROM usage_records WHERE project = '/workspace/old-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();

    let now = past_safe_now(&keep_s);
    let preview = crate::claude_relocate::preview_with_env(
        &conn,
        &env,
        &data,
        &crate::domain::ClaudeRelocatePreviewRequest {
            source_project_path: "/workspace/old-app".to_string(),
            target_project_path: "/workspace/new-app".to_string(),
            source_storage_dir: None,
        },
        now,
    )
    .unwrap();

    let result = crate::claude_relocate::relocate_with_env(
        &conn,
        &env,
        &data,
        &crate::domain::ClaudeRelocateConfirmRequest {
            source_project_path: "/workspace/old-app".to_string(),
            target_project_path: "/workspace/new-app".to_string(),
            source_storage_dir: Some(preview.source_storage_dir.clone()),
            confirm_token: preview.confirm_token.clone(),
        },
        now,
    )
    .unwrap();

    assert_eq!(result.table_counts.ingested_files, 3);
    assert_eq!(result.table_counts.usage_records, 4);
    assert_eq!(result.table_counts.archived_usage_records, 1);
    assert_eq!(result.table_counts.conversation_sessions, 3);
    assert_eq!(result.table_counts.conversation_session_files, 3);
    assert_eq!(result.table_counts.conversation_files, 3);
    assert!(result.table_counts.usage_rollup_rows > 0);

    // Zero old paths remain in all 5 tables + usage_rollup for migrated project
    let old_prefix = format!("{}/%", src_dir.to_string_lossy());
    for (table, col) in [
        ("ingested_files", "path"),
        ("usage_records", "source_file"),
        ("conversation_sessions", "source_file"),
        ("conversation_session_files", "source_file"),
        ("conversation_files", "path"),
    ] {
        let leftover: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE {col} LIKE ?1"),
                rusqlite::params![&old_prefix],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leftover, 0, "{table}.{col} still has old path");
    }
    let old_rollup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usage_rollup WHERE project = '/workspace/old-app' OR canonical_project = '/workspace/old-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old_rollup, 0);

    // Prefix-trap sibling project untouched
    let keep_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usage_records WHERE project = '/workspace/old-app-keep'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(keep_rows, 1);

    // Archived row stays archived with new source_file, project, canonical_project
    let (arch_file, arch_proj, arch_canon, arch_at): (String, String, String, Option<String>) =
        conn.query_row(
            "SELECT source_file, project, canonical_project, archived_at FROM usage_records WHERE session_id = 'rotated-old'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(PathBuf::from(&arch_file), dst_dir.join("rotated-old.jsonl"));
    assert_eq!(arch_proj, "/workspace/new-app");
    assert_eq!(arch_canon, "/workspace/new-app");
    assert!(arch_at.is_some());

    // Conversation session & detail read cleanly from relocated path immediately
    let loaded = crate::conversation::load_session(&conn, "claude", "sess-1")
        .unwrap()
        .expect("relocated session exists");
    assert_eq!(loaded.project, "/workspace/new-app");
    assert_eq!(loaded.canonical_project, "/workspace/new-app");
    assert_eq!(
        PathBuf::from(&loaded.source_file),
        dst_dir.join("sess-1.jsonl")
    );
    assert_eq!(
        loaded.source_files,
        vec![dst_dir.join("sess-1.jsonl").to_string_lossy().to_string()]
    );
    let detail = crate::conversation::load_detail(&conn, &home, "claude", "sess-1").unwrap();
    assert_eq!(detail.session.project, "/workspace/new-app");
    assert!(detail.event_count > 0);
    assert!(detail.usage_record_count > 0);

    // Immediately run full ingest + reconciliation -> ZERO archive, ZERO re-parse, ZERO duplicates!
    let ingest_report = crate::ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(ingest_report.records_archived, 0, "{ingest_report:?}");
    assert_eq!(ingest_report.files_parsed, 0, "{ingest_report:?}");
    assert_eq!(ingest_report.records_written, 0, "{ingest_report:?}");

    let after_ingest_usage_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after_ingest_usage_count, before_usage_count);

    let after_ingest_overview =
        crate::query::overview(&conn, &crate::domain::Filter::default(), &prices).unwrap();
    assert_eq!(
        after_ingest_overview.total_tokens,
        before_overview.total_tokens
    );
    let before_cost = before_overview.cost.unwrap_or(0.0);
    let after_cost = after_ingest_overview.cost.unwrap_or(0.0);
    assert!(
        (after_cost - before_cost).abs() < 1e-9,
        "cost drift: {after_cost} vs {before_cost}"
    );

    // Project totals strictly equal before vs after on both usage_records and usage_rollup
    let new_tokens: i64 = conn
        .query_row(
            "SELECT SUM(total_tokens) FROM usage_records WHERE project = '/workspace/new-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let new_cost: f64 = conn
        .query_row(
            "SELECT SUM(native_cost) FROM usage_records WHERE project = '/workspace/new-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let rollup_tokens: i64 = conn
        .query_row(
            "SELECT SUM(total_tokens) FROM usage_rollup WHERE canonical_project = '/workspace/new-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(new_tokens, before_old_tokens);
    assert_eq!(rollup_tokens, before_old_tokens);
    assert!((new_cost - before_old_cost).abs() < 1e-9);

    // Now also force full rebuild_cache for Claude -> STILL zero duplicates & identical totals!
    let rebuild_report =
        crate::ingest::rebuild_cache_with_env(&conn, &env, Some(crate::domain::Source::Claude))
            .unwrap();
    assert_eq!(rebuild_report.records_archived, 0, "{rebuild_report:?}");
    let after_rebuild_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after_rebuild_count, before_usage_count);
    let after_rebuild_tokens: i64 = conn
        .query_row(
            "SELECT SUM(total_tokens) FROM usage_records WHERE project = '/workspace/new-app'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(after_rebuild_tokens, before_old_tokens);

    // Relocated backup directory is excluded from user backup bundles (ADR 0037)
    let backup_dest = tmp.path().join("user-backup-out");
    let app_paths = crate::backup::AppDataPaths {
        db_path: data.join("usage.sqlite"),
        prices_path: data.join("prices.json"),
        snapshot_path: data.join("litellm_prices.json"),
        budget_path: data.join("budget.json"),
        budget_notify_path: data.join("budget_notify_state.json"),
        official_quota_path: data.join("official_quota.json"),
        official_quota_notify_path: data.join("official_quota_notify_state.json"),
    };
    let manifest = crate::backup::backup_to(&conn, &backup_dest, &app_paths).unwrap();
    assert!(
        !manifest
            .files
            .iter()
            .any(|name| crate::backup::is_excluded_session_dir(name)),
        "{manifest:?}"
    );
    assert!(!backup_dest
        .join(user_files::SESSION_RELOCATE_BACKUP_DIR)
        .exists());
}

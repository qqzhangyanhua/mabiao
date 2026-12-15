use crate::test_support::*;

#[test]
fn backup_and_restore_round_trips_records_and_user_config() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();

    let db_path = live.join("usage.sqlite");
    let prices_path = live.join("prices.json");
    let snapshot_path = live.join("litellm_prices.json");
    let budget_path = live.join("budget.json");
    let budget_notify_path = live.join("budget_notify_state.json");
    let paths = backup::AppDataPaths {
        db_path: db_path.clone(),
        prices_path: prices_path.clone(),
        snapshot_path: snapshot_path.clone(),
        budget_path: budget_path.clone(),
        budget_notify_path: budget_notify_path.clone(),
        official_quota_path: live.join("official_quota.json"),
        official_quota_notify_path: live.join("official_quota_notify_state.json"),
    };

    let conn = store::open_db(db_path.to_str().unwrap()).unwrap();
    store::insert_records(
        &conn,
        &[rec(
            "2026-08-18T00:00:00.000Z",
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/proj",
            "s1",
            42,
        )],
    )
    .unwrap();

    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "claude-sonnet-5".into(),
            provider: Some("anthropic".into()),
            input: 0.003,
            output: 0.015,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    std::fs::write(&prices_path, serde_json::to_string_pretty(&prices).unwrap()).unwrap();
    budget::save_config(
        &budget_path,
        &BudgetConfig {
            monthly_usd: Some(20.0),
            ..Default::default()
        },
    )
    .unwrap();
    budget::save_notify_state(
        &budget_notify_path,
        &budget::NotifyState {
            month: "2026-08".into(),
            notified: vec![50, 80],
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(
        &snapshot_path,
        r#"{"as_of":"2026-01-01","source":"test","entries":[]}"#,
    )
    .unwrap();

    let manifest = backup::backup_to(&conn, &dest, &paths).unwrap();
    assert!(manifest.files.contains(&"usage.sqlite".to_string()));
    assert!(manifest.files.contains(&"prices.json".to_string()));
    assert!(manifest.files.contains(&"budget.json".to_string()));
    assert!(manifest
        .files
        .contains(&"budget_notify_state.json".to_string()));
    assert!(manifest.note.contains("钥匙串"));
    drop(conn);

    std::fs::write(&prices_path, "{\"prices\":[]}").unwrap();
    budget::save_config(
        &budget_path,
        &BudgetConfig {
            monthly_usd: None,
            ..Default::default()
        },
    )
    .unwrap();
    budget::save_notify_state(&budget_notify_path, &budget::NotifyState::default()).unwrap();
    std::fs::remove_file(&db_path).unwrap();
    let _ = std::fs::remove_file(live.join("usage.sqlite-wal"));
    let _ = std::fs::remove_file(live.join("usage.sqlite-shm"));

    backup::restore_from(&dest, &paths).unwrap();
    let restored = store::open_db(db_path.to_str().unwrap()).unwrap();
    let rows = store::load_all(&restored).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].total_tokens, 42);
    assert_eq!(budget::load_config(&budget_path).monthly_usd, Some(20.0));
    assert_eq!(
        budget::load_notify_state(&budget_notify_path),
        budget::NotifyState {
            month: "2026-08".into(),
            notified: vec![50, 80],
            ..Default::default()
        }
    );
    let restored_prices: PriceTable =
        serde_json::from_str(&std::fs::read_to_string(&prices_path).unwrap()).unwrap();
    assert_eq!(restored_prices.prices[0].model, "claude-sonnet-5");
}

#[test]
fn restore_rejects_invalid_backup_without_touching_live_files() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    std::fs::create_dir_all(&dest).unwrap();

    let db_path = live.join("usage.sqlite");
    let prices_path = live.join("prices.json");
    let snapshot_path = live.join("litellm_prices.json");
    let budget_path = live.join("budget.json");
    let paths = backup::AppDataPaths {
        db_path: db_path.clone(),
        prices_path: prices_path.clone(),
        snapshot_path,
        budget_path,
        budget_notify_path: live.join("budget_notify_state.json"),
        official_quota_path: live.join("official_quota.json"),
        official_quota_notify_path: live.join("official_quota_notify_state.json"),
    };

    let conn = store::open_db(db_path.to_str().unwrap()).unwrap();
    store::insert_records(
        &conn,
        &[rec(
            "2026-08-18T00:00:00.000Z",
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/proj",
            "s1",
            42,
        )],
    )
    .unwrap();
    drop(conn);
    std::fs::write(&prices_path, "{\"prices\":[]}").unwrap();

    assert!(backup::validate_restore(&dest).is_err());
    assert!(backup::restore_from(&dest, &paths).is_err());

    std::fs::write(
        dest.join("manifest.json"),
        "{\"created_at\":\"x\",\"files\":[],\"note\":\"\"}",
    )
    .unwrap();
    assert!(
        backup::restore_from(&dest, &paths)
            .unwrap_err()
            .contains("usage.sqlite"),
        "missing sqlite should fail before overwrite"
    );

    let still = store::open_db(db_path.to_str().unwrap()).unwrap();
    assert_eq!(store::load_all(&still).unwrap()[0].total_tokens, 42);
    assert_eq!(
        std::fs::read_to_string(&prices_path).unwrap(),
        "{\"prices\":[]}"
    );
}

#[test]
fn restore_rolls_back_live_files_when_a_later_replace_fails() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();

    let db_path = live.join("usage.sqlite");
    let prices_path = live.join("prices.json");
    let snapshot_path = live.join("litellm_prices.json");
    let budget_path = live.join("budget.json");
    let paths = backup::AppDataPaths {
        db_path: db_path.clone(),
        prices_path: prices_path.clone(),
        snapshot_path,
        budget_path,
        budget_notify_path: live.join("budget_notify_state.json"),
        official_quota_path: live.join("official_quota.json"),
        official_quota_notify_path: live.join("official_quota_notify_state.json"),
    };

    let conn = store::open_db(db_path.to_str().unwrap()).unwrap();
    store::insert_records(
        &conn,
        &[rec(
            "2026-08-18T00:00:00.000Z",
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/proj",
            "s1",
            42,
        )],
    )
    .unwrap();
    std::fs::write(&prices_path, "{\"prices\":[]}").unwrap();
    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    std::fs::remove_file(&prices_path).unwrap();
    std::fs::create_dir(&prices_path).unwrap();

    let error = backup::restore_from(&dest, &paths).unwrap_err();
    assert!(error.contains("写入") || error.contains("失败"), "{error}");

    let still = store::open_db(db_path.to_str().unwrap()).unwrap();
    assert_eq!(
        store::load_all(&still).unwrap()[0].total_tokens,
        42,
        "db should roll back when a later file cannot be replaced"
    );
}

fn backup_paths(live: &std::path::Path) -> backup::AppDataPaths {
    backup::AppDataPaths {
        db_path: live.join("usage.sqlite"),
        prices_path: live.join("prices.json"),
        snapshot_path: live.join("litellm_prices.json"),
        budget_path: live.join("budget.json"),
        budget_notify_path: live.join("budget_notify_state.json"),
        official_quota_path: live.join("official_quota.json"),
        official_quota_notify_path: live.join("official_quota_notify_state.json"),
    }
}

#[test]
fn backup_omits_conversation_event_bodies_and_restore_reads_via_fallback() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    write_home_fixture(
        &home,
        ".codex/sessions/2026/08/rollout-conv-1.jsonl",
        "codex-conversation.jsonl",
    );
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    crate::conversation::refresh_codex(&conn, &home).unwrap();
    let live_events = crate::conversation::indexed_events(&conn, "codex", "conv-1").unwrap();
    assert!(!live_events.is_empty());
    assert!(live_events
        .iter()
        .any(|event| event.text.as_deref() == Some("我先检查现有实现。")));

    let manifest = backup::backup_to(&conn, &dest, &paths).unwrap();
    assert!(manifest.note.contains("对话"));
    drop(conn);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    let has_events_table: bool = backup_db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'conversation_events')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!has_events_table, "备份产物不得包含事件索引表");
    for derived in [
        "conversation_session_tools",
        "conversation_session_stats",
        "conversation_session_skills",
    ] {
        let exists: bool = backup_db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                rusqlite::params![derived],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!exists, "备份产物不得包含派生汇总表 {derived}");
    }
    let has_fts_table: bool = backup_db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'conversation_events_fts')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!has_fts_table, "备份产物不得包含正文全文索引");
    let generations: i64 = backup_db
        .query_row(
            "SELECT COUNT(*) FROM conversation_sessions WHERE event_index_generation IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(generations, 0, "备份不得留下可被当成已索引的代次");
    let raw = std::fs::read(dest.join(backup::DB_NAME)).unwrap();
    let raw = String::from_utf8_lossy(&raw);
    assert!(
        !raw.contains("我先检查现有实现。"),
        "VACUUM 后备份文件不得残留对话正文"
    );

    std::fs::remove_file(&paths.db_path).unwrap();
    let _ = std::fs::remove_file(live.join("usage.sqlite-wal"));
    let _ = std::fs::remove_file(live.join("usage.sqlite-shm"));
    backup::restore_from(&dest, &paths).unwrap();

    let restored = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    assert!(
        crate::conversation::indexed_events(&restored, "codex", "conv-1")
            .unwrap()
            .is_empty()
    );
    let fallback = crate::conversation::load_events(
        &restored,
        &home,
        "codex",
        "conv-1",
        crate::domain::ConversationEventAnchor::First,
        200,
    )
    .unwrap();
    assert!(
        fallback
            .events
            .iter()
            .any(|event| event.text.as_deref() == Some("我先检查现有实现。")),
        "恢复后未索引会话必须经回退路径读到正确内容"
    );
    assert!(fallback
        .events
        .iter()
        .any(|event| event.text.as_deref() == Some("已完成提交。")));

    crate::conversation::backfill_event_index(&restored, &home).unwrap();
    assert_conversation_index_matches_parse(&restored, &home, "codex", "conv-1");
}

#[test]
fn backup_omits_context_metrics_cache() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    const BODY: &str = "UNIQUE_BACKUP_CONTEXT_BODY";
    let session_id = "sess-backup-ctx";
    let transcript = home
        .join(".cursor/projects/Users-workspace-project/agent-transcripts")
        .join(session_id)
        .join(format!("{session_id}.jsonl"));
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        "{\"role\":\"user\",\"timestamp\":\"2026-09-08T00:00:00Z\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
    )
    .unwrap();
    write_cursor_chat_store(
        &home,
        session_id,
        &[
            serde_json::json!({"role":"system","content":"sys"}),
            serde_json::json!({
                "role":"user",
                "content": format!("<user_rules>{BODY}</user_rules>")
            }),
        ],
    );
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    crate::conversation::refresh(&conn, Source::CursorAgent, &[home.join(".cursor/projects")])
        .unwrap();
    let cached: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_context_metrics",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(cached > 0, "refresh should persist context metrics");

    let manifest = backup::backup_to(&conn, &dest, &paths).unwrap();
    assert!(manifest.note.contains("上下文清单"));
    drop(conn);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    let has_metrics: bool = backup_db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'conversation_context_metrics')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!has_metrics, "备份产物不得包含上下文清单度量缓存");
    let raw = std::fs::read(dest.join(backup::DB_NAME)).unwrap();
    let raw = String::from_utf8_lossy(&raw);
    assert!(!raw.contains(BODY), "VACUUM 后备份文件不得残留注入正文");
}

#[test]
fn backup_strips_report_semantic_cache() {
    const SENTINEL: &str = "REPORT_SEMANTIC_DERIVED_PAYLOAD_SENTINEL_7391";
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    conn.execute(
        r#"
        INSERT INTO report_semantic_cache(
            period_key, session_set_fingerprint, analyzer_version, payload_json, created_at
        )
        VALUES('week:2026-08-03:2026-08-09', 'fp-1', 1, ?1, '2026-08-10T00:00:00Z')
        "#,
        rusqlite::params![format!("{{\"sentinel\":\"{SENTINEL}\"}}")],
    )
    .unwrap();
    let cached: i64 = conn
        .query_row("SELECT COUNT(*) FROM report_semantic_cache", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(cached, 1);

    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    let has_table: bool = backup_db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'report_semantic_cache')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!has_table, "备份产物不得包含报告对话语义派生缓存表");
    let raw = std::fs::read(dest.join(backup::DB_NAME)).unwrap();
    let raw = String::from_utf8_lossy(&raw);
    assert!(
        !raw.contains(SENTINEL),
        "VACUUM 后备份文件不得残留任何报告对话语义派生缓存内容"
    );
}

#[test]
fn backup_strips_report_narrative_cache() {
    const SENTINEL: &str = "REPORT_NARRATIVE_DERIVED_PAYLOAD_SENTINEL_8842";
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    conn.execute(
        r#"
        INSERT INTO report_narrative_cache(
            period_key, distilled_fingerprint, engine, model, language, payload_json, created_at
        )
        VALUES(
            'week:2026-08-03:2026-08-09',
            'fp-distilled-1',
            'codex',
            '',
            'zh-CN',
            ?1,
            '2026-08-10T00:00:00Z'
        )
        "#,
        rusqlite::params![format!("{{\"sentinel\":\"{SENTINEL}\"}}")],
    )
    .unwrap();
    let cached: i64 = conn
        .query_row("SELECT COUNT(*) FROM report_narrative_cache", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(cached, 1);

    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    let has_table: bool = backup_db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'report_narrative_cache')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!has_table, "备份产物不得包含报告叙事增强派生缓存表");
    let raw = std::fs::read(dest.join(backup::DB_NAME)).unwrap();
    let raw = String::from_utf8_lossy(&raw);
    assert!(
        !raw.contains(SENTINEL),
        "VACUUM 后备份文件不得残留任何报告叙事增强派生缓存内容"
    );
}

#[test]
fn restore_accepts_legacy_backup_without_conversation_events_table() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    std::fs::create_dir_all(&dest).unwrap();
    let paths = backup_paths(&live);

    let source = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    store::insert_records(
        &source,
        &[rec(
            "2026-08-18T00:00:00.000Z",
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/proj",
            "s1",
            42,
        )],
    )
    .unwrap();
    backup::backup_to(&source, &dest, &paths).unwrap();
    drop(source);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    backup_db
        .execute_batch("DROP TABLE IF EXISTS conversation_events;")
        .unwrap();
    drop(backup_db);

    backup::validate_restore(&dest).unwrap();
    std::fs::remove_file(&paths.db_path).unwrap();
    backup::restore_from(&dest, &paths).unwrap();
    let restored = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    assert_eq!(store::load_all(&restored).unwrap()[0].total_tokens, 42);
}

#[test]
fn backup_resets_pending_backfill_marks_and_restore_backfills_every_session() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    let rewritten = write_home_fixture(
        &home,
        ".codex/sessions/2026/08/rollout-conv-1.jsonl",
        "codex-conversation.jsonl",
    );
    std::fs::write(
        home.join(".codex/sessions/2026/08/rollout-conv-2.jsonl"),
        fixture("codex-conversation.jsonl").replace("conv-1", "conv-2"),
    )
    .unwrap();
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    crate::conversation::refresh_codex(&conn, &home).unwrap();
    let shorter = std::fs::read_to_string(&rewritten)
        .unwrap()
        .replace("已完成提交。", "改完了。");
    std::fs::write(&rewritten, shorter).unwrap();
    let roots = ingest::source_scan_dirs(&home, Source::Codex);
    crate::conversation::refresh_catalog(&conn, Source::Codex, &roots).unwrap();
    assert!(crate::conversation::session_needs_event_backfill(&conn, "codex", "conv-1").unwrap());
    assert!(!crate::conversation::session_needs_event_backfill(&conn, "codex", "conv-2").unwrap());

    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    let dirty: i64 = backup_db
        .query_row(
            "SELECT COUNT(*) FROM conversation_sessions WHERE event_index_dirty != 0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(dirty, 0, "备份产物不得带待补建标记");
    drop(backup_db);

    std::fs::remove_file(&paths.db_path).unwrap();
    let _ = std::fs::remove_file(live.join("usage.sqlite-wal"));
    let _ = std::fs::remove_file(live.join("usage.sqlite-shm"));
    backup::restore_from(&dest, &paths).unwrap();
    let restored = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    let progress = crate::conversation::event_index_progress(&restored).unwrap();
    assert_eq!(
        (progress.indexed, progress.total),
        (0, 2),
        "恢复后全部会话进补建"
    );

    assert_eq!(
        crate::conversation::backfill_event_index(&restored, &home).unwrap(),
        2
    );
    for session_id in ["conv-1", "conv-2"] {
        assert!(
            !crate::conversation::session_needs_event_backfill(&restored, "codex", session_id)
                .unwrap()
        );
        assert_conversation_index_matches_parse(&restored, &home, "codex", session_id);
    }
}

#[test]
fn restore_adds_the_pending_backfill_column_to_backups_from_older_versions() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();
    write_home_fixture(
        &home,
        ".codex/sessions/2026/08/rollout-conv-1.jsonl",
        "codex-conversation.jsonl",
    );
    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    crate::conversation::refresh_codex(&conn, &home).unwrap();
    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);
    let backup_db = rusqlite::Connection::open(dest.join(backup::DB_NAME)).unwrap();
    backup_db
        .execute_batch("ALTER TABLE conversation_sessions DROP COLUMN event_index_dirty;")
        .unwrap();
    drop(backup_db);

    backup::validate_restore(&dest).unwrap();
    std::fs::remove_file(&paths.db_path).unwrap();
    let _ = std::fs::remove_file(live.join("usage.sqlite-wal"));
    let _ = std::fs::remove_file(live.join("usage.sqlite-shm"));
    backup::restore_from(&dest, &paths).unwrap();
    let restored = store::open_db(paths.db_path.to_str().unwrap()).unwrap();

    assert!(
        crate::conversation::session_needs_event_backfill(&restored, "codex", "conv-1").unwrap()
    );
    crate::conversation::backfill_event_index(&restored, &home).unwrap();
    assert!(
        !crate::conversation::session_needs_event_backfill(&restored, "codex", "conv-1").unwrap()
    );
    assert_conversation_index_matches_parse(&restored, &home, "codex", "conv-1");
}

#[test]
fn explicit_backup_uses_a_new_directory_without_overwriting_existing_backup() {
    let root = tempfile::tempdir().unwrap();
    let existing = root.path().join("mabiao-example");
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join(backup::DB_NAME), b"existing").unwrap();
    crate::user_files::write_backup_directory(root.path(), "mabiao-example-", |dest| {
        assert_ne!(dest, existing);
        let conn = store::open_memory().unwrap();
        let paths = backup_paths(root.path());
        backup::backup_to(&conn, dest, &paths).map(|_| ())
    })
    .unwrap();
    assert_eq!(
        std::fs::read(existing.join(backup::DB_NAME)).unwrap(),
        b"existing"
    );
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn backup_excludes_session_trash_and_relocate_backup_dirs() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();

    assert!(backup::EXCLUDED_SESSION_DIRS.contains(&crate::user_files::SESSION_TRASH_DIR));
    assert!(backup::EXCLUDED_SESSION_DIRS.contains(&crate::user_files::SESSION_RELOCATE_BACKUP_DIR));
    assert!(backup::is_excluded_session_dir(
        crate::user_files::SESSION_TRASH_DIR
    ));
    assert!(backup::is_excluded_session_dir(
        crate::user_files::SESSION_RELOCATE_BACKUP_DIR
    ));
    assert!(!backup::is_excluded_session_dir(backup::DB_NAME));

    // 通过受控写入底座制造真实回收站条目，并构造项目迁移原件备份目录
    const TRASH_SENTINEL: &str = "TRASH_SENTINEL_NEVER_IN_BACKUP";
    const RELOCATE_SENTINEL: &str = "RELOCATE_SENTINEL_NEVER_IN_BACKUP";
    let session_file = home.join(".claude/projects/proj-x/sess-trash.jsonl");
    std::fs::create_dir_all(session_file.parent().unwrap()).unwrap();
    std::fs::write(
        &session_file,
        format!("{{\"body\":\"{TRASH_SENTINEL}\"}}\n"),
    )
    .unwrap();
    let now = std::fs::metadata(&session_file)
        .unwrap()
        .modified()
        .unwrap()
        + std::time::Duration::from_secs(120);
    let scan_env = crate::scan_paths::ScanEnv::new(&home);
    let trashed = crate::user_files::move_session_to_trash(
        &scan_env,
        &live,
        Source::Claude,
        "sess-trash",
        std::slice::from_ref(&session_file),
        now,
    )
    .unwrap();
    assert!(trashed.manifest_path.is_file());

    let relocate_backup = crate::user_files::session_relocate_backup_root(&live)
        .join("20261206T000000Z-proj-x/orig.jsonl");
    std::fs::create_dir_all(relocate_backup.parent().unwrap()).unwrap();
    std::fs::write(
        &relocate_backup,
        format!("{{\"body\":\"{RELOCATE_SENTINEL}\"}}\n"),
    )
    .unwrap();

    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    let manifest = backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    assert!(manifest.note.contains("回收站"), "{}", manifest.note);
    assert!(manifest.note.contains("迁移"), "{}", manifest.note);
    assert!(
        !manifest
            .files
            .iter()
            .any(|name| backup::is_excluded_session_dir(name)),
        "备份清单不得包含回收站或迁移原件备份：{manifest:?}"
    );
    assert!(!dest.join(crate::user_files::SESSION_TRASH_DIR).exists());
    assert!(!dest
        .join(crate::user_files::SESSION_RELOCATE_BACKUP_DIR)
        .exists());

    // 全量遍历备份目录，确认无任何回收站或迁移备份正文泄露
    let mut stack = vec![dest.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let raw = std::fs::read(&path).unwrap();
                let text = String::from_utf8_lossy(&raw);
                assert!(
                    !text.contains(TRASH_SENTINEL),
                    "备份文件 {} 不得包含回收站内容",
                    path.display()
                );
                assert!(
                    !text.contains(RELOCATE_SENTINEL),
                    "备份文件 {} 不得包含迁移原件备份内容",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn restore_preserves_local_session_trash_and_relocate_backups_and_ignores_injected_ones() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let dest = root.path().join("backup");
    std::fs::create_dir_all(&live).unwrap();

    let paths = backup_paths(&live);
    let conn = store::open_db(paths.db_path.to_str().unwrap()).unwrap();
    backup::backup_to(&conn, &dest, &paths).unwrap();
    drop(conn);

    // 本机已有回收站与迁移原件备份
    let local_trash =
        crate::user_files::session_trash_root(&live).join("claude/local-entry/session.json");
    let local_reloc =
        crate::user_files::session_relocate_backup_root(&live).join("local-reloc/orig.jsonl");
    std::fs::create_dir_all(local_trash.parent().unwrap()).unwrap();
    std::fs::create_dir_all(local_reloc.parent().unwrap()).unwrap();
    std::fs::write(&local_trash, b"LOCAL_TRASH_KEEP").unwrap();
    std::fs::write(&local_reloc, b"LOCAL_RELOCATE_KEEP").unwrap();

    // 即便有人手动向备份包塞入这两个目录，恢复也必须完全忽略
    let injected_trash = dest
        .join(crate::user_files::SESSION_TRASH_DIR)
        .join("claude/from-backup/session.json");
    let injected_reloc = dest
        .join(crate::user_files::SESSION_RELOCATE_BACKUP_DIR)
        .join("from-backup/orig.jsonl");
    std::fs::create_dir_all(injected_trash.parent().unwrap()).unwrap();
    std::fs::create_dir_all(injected_reloc.parent().unwrap()).unwrap();
    std::fs::write(&injected_trash, b"INJECTED_TRASH").unwrap();
    std::fs::write(&injected_reloc, b"INJECTED_RELOCATE").unwrap();

    backup::restore_from(&dest, &paths).unwrap();

    assert_eq!(std::fs::read(&local_trash).unwrap(), b"LOCAL_TRASH_KEEP");
    assert_eq!(std::fs::read(&local_reloc).unwrap(), b"LOCAL_RELOCATE_KEEP");
    assert!(!crate::user_files::session_trash_root(&live)
        .join("claude/from-backup")
        .exists());
    assert!(!crate::user_files::session_relocate_backup_root(&live)
        .join("from-backup")
        .exists());
}

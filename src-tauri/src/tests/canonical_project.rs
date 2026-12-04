use std::fs;

use crate::conversation;
use crate::domain::{ConversationQuery, Filter, PriceTable, Source};
use crate::query;
use crate::store;
use crate::test_support::rec;

const CLAUDE_WORKTREE: &str = "/mabiao-no-such-500/app/.claude/worktrees/feature-a";
const CLAUDE_MAIN: &str = "/mabiao-no-such-500/app";
const PLAIN: &str = "/mabiao-no-such-500/plain";

#[test]
fn opening_legacy_cache_backfills_canonical_project_after_older_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.sqlite");
    let legacy = rusqlite::Connection::open(&path).unwrap();
    legacy
        .execute_batch(&format!(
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
                native_cost REAL,
                archived_at TEXT
            );
            INSERT INTO usage_records (
                occurred_at, source, model, provider, project, session_id, source_file,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                reasoning_tokens, total_tokens, archived_at
            ) VALUES
                ('2026-01-01T00:00:00Z', 'claude', 'Claude-Opus', 'anthropic', '{claude}', 's-arch', '/arch.jsonl', 1, 0, 0, 0, 0, 1, '2026-02-01T00:00:00Z'),
                ('2026-01-02T00:00:00Z', 'codex', 'GPT-4o', 'openai', '{plain}', 's-plain', '/plain.jsonl', 2, 0, 0, 0, 0, 2, NULL);
            CREATE TABLE usage_rollup (
                day TEXT NOT NULL,
                source TEXT NOT NULL,
                model TEXT NOT NULL,
                provider TEXT NOT NULL,
                project TEXT NOT NULL,
                session_id TEXT NOT NULL,
                has_native INTEGER NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                cache_read_tokens INTEGER NOT NULL,
                cache_creation_tokens INTEGER NOT NULL,
                reasoning_tokens INTEGER NOT NULL,
                total_tokens INTEGER NOT NULL,
                native_cost REAL NOT NULL DEFAULT 0,
                record_count INTEGER NOT NULL,
                first_at TEXT NOT NULL,
                last_at TEXT NOT NULL,
                file_key TEXT,
                PRIMARY KEY (day, source, session_id, model, provider, project, has_native)
            );
            INSERT INTO usage_rollup (
                day, source, model, provider, project, session_id, has_native,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                reasoning_tokens, total_tokens, record_count, first_at, last_at
            ) VALUES ('2026-01-01', 'claude', 'claude-opus', 'anthropic', '{plain}', 's-plain', 0, 2, 0, 0, 0, 0, 2, 1, '2026-01-02T00:00:00Z', '2026-01-02T00:00:00Z');
            CREATE TABLE rollup_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                ready INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO rollup_state (id, ready) VALUES (1, 1);
            CREATE TABLE conversation_sessions (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                title TEXT NOT NULL,
                project TEXT NOT NULL,
                model TEXT NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT NOT NULL,
                source_file TEXT NOT NULL,
                capabilities_json TEXT NOT NULL DEFAULT '[]',
                support_status TEXT NOT NULL DEFAULT 'experimental',
                file_available INTEGER NOT NULL DEFAULT 1,
                source_file_mtime_ms INTEGER NOT NULL DEFAULT 0,
                source_file_mtime_ns INTEGER NOT NULL DEFAULT 0,
                source_file_size INTEGER NOT NULL DEFAULT 0,
                adapter_version INTEGER NOT NULL DEFAULT 0,
                source_revision TEXT NOT NULL DEFAULT '',
                is_top_level INTEGER NOT NULL DEFAULT 1,
                agent_metadata_json TEXT NOT NULL DEFAULT '{{}}',
                event_index_generation INTEGER,
                event_index_dirty INTEGER NOT NULL DEFAULT 0,
                event_count INTEGER,
                PRIMARY KEY(source, session_id)
            );
            INSERT INTO conversation_sessions (
                source, session_id, title, project, model, started_at, ended_at, source_file
            ) VALUES ('claude', 's-arch', 't', '{claude}', 'm', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '/x');
            CREATE TABLE cursor_sessions (
                source_file TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                project TEXT NOT NULL,
                turn_count INTEGER NOT NULL,
                success_count INTEGER NOT NULL,
                error_count INTEGER NOT NULL,
                aborted_count INTEGER NOT NULL,
                user_prompt_count INTEGER NOT NULL DEFAULT 0,
                subagent_count INTEGER NOT NULL DEFAULT 0,
                tool_calls_json TEXT NOT NULL,
                models_json TEXT NOT NULL DEFAULT '[]',
                sources_json TEXT NOT NULL DEFAULT '[]',
                extensions_json TEXT NOT NULL DEFAULT '{{}}',
                first_seen_at TEXT,
                last_seen_at TEXT,
                files_touched INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO cursor_sessions (
                source_file, session_id, project, turn_count, success_count, error_count,
                aborted_count, tool_calls_json
            ) VALUES ('/c.jsonl', 'c1', '{plain}', 1, 1, 0, 0, '[]');
            CREATE TABLE conversation_fts_maintenance (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                deleted_since_optimize INTEGER NOT NULL DEFAULT 0,
                rows_at_optimize INTEGER,
                index_bytes INTEGER
            );
            INSERT INTO conversation_fts_maintenance (id, rows_at_optimize) VALUES (1, 77);
            "#,
            claude = CLAUDE_WORKTREE,
            plain = PLAIN,
        ))
        .unwrap();
    drop(legacy);

    let conn = store::open_db(path.to_str().unwrap()).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);

    let model: String = conn
        .query_row(
            "SELECT model FROM usage_records WHERE session_id = 's-arch'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(model, "claude-opus");

    let baseline: Option<i64> = conn
        .query_row(
            "SELECT rows_at_optimize FROM conversation_fts_maintenance WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(baseline, None);

    let archived: (String, String, Option<String>) = conn
        .query_row(
            "SELECT project, canonical_project, archived_at FROM usage_records WHERE session_id = 's-arch'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(archived.0, CLAUDE_WORKTREE);
    assert_eq!(archived.1, CLAUDE_MAIN);
    assert_eq!(archived.2.as_deref(), Some("2026-02-01T00:00:00Z"));

    let plain: (String, String) = conn
        .query_row(
            "SELECT project, canonical_project FROM usage_records WHERE session_id = 's-plain'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(plain.0, PLAIN);
    assert_eq!(plain.1, PLAIN);

    let tier: String = conn
        .query_row(
            "SELECT service_tier FROM usage_records WHERE session_id = 's-arch'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(tier, "");

    let session: (String, String) = conn
        .query_row(
            "SELECT project, canonical_project FROM conversation_sessions WHERE session_id = 's-arch'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(session.0, CLAUDE_WORKTREE);
    assert_eq!(session.1, CLAUDE_MAIN);

    let cursor: (String, String) = conn
        .query_row(
            "SELECT project, canonical_project FROM cursor_sessions WHERE session_id = 'c1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(cursor.0, PLAIN);
    assert_eq!(cursor.1, PLAIN);

    let canonical_pk: i64 = conn
        .prepare("PRAGMA table_info(usage_rollup)")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .find_map(|(name, pk)| (name == "canonical_project").then_some(pk))
        .unwrap();
    assert!(canonical_pk > 0);
    let tier_pk: i64 = conn
        .prepare("PRAGMA table_info(usage_rollup)")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .find_map(|(name, pk)| (name == "service_tier").then_some(pk))
        .unwrap();
    assert!(tier_pk > 0);

    let ready: i64 = conn
        .query_row("SELECT ready FROM rollup_state WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(ready, 0);

    conn.execute("UPDATE rollup_state SET ready = 1 WHERE id = 1", [])
        .unwrap();
    drop(conn);

    let reopened = store::open_db(path.to_str().unwrap()).unwrap();
    let ready: i64 = reopened
        .query_row("SELECT ready FROM rollup_state WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(ready, 1);
    let version: i64 = reopened
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);
}

#[test]
fn insert_records_stores_service_tier() {
    let conn = store::open_memory().unwrap();
    let mut record = rec(
        "2026-08-01T00:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "openai",
        PLAIN,
        "s-tier",
        10,
    );
    record.service_tier = "fast".into();
    store::insert_records(&conn, &[record]).unwrap();
    let loaded = store::load_all(&conn).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].service_tier, "fast");
}

#[test]
fn insert_records_keeps_worktree_path_and_stores_main_repo() {
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("main");
    let git_dir = main.join(".git/worktrees/slug");
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    let worktree = root.path().join("wt");
    fs::create_dir_all(&worktree).unwrap();
    let gitdir = git_dir.to_string_lossy();
    fs::write(worktree.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();

    let conn = store::open_memory().unwrap();
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "placeholder",
        "s1",
        10,
    );
    record.project = worktree.to_string_lossy().into_owned();
    store::insert_records(&conn, &[record]).unwrap();

    let (project, canonical): (String, String) = conn
        .query_row(
            "SELECT project, canonical_project FROM usage_records",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(project, worktree.to_string_lossy());
    assert_eq!(canonical, main.to_string_lossy());
}

fn link_worktree(root: &std::path::Path, name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let main = root.join("main");
    let worktree = root.join(name);
    let git_dir = main.join(".git/worktrees").join(name);
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    fs::create_dir_all(&worktree).unwrap();
    let gitdir = git_dir.to_string_lossy();
    fs::write(worktree.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
    (main, worktree)
}

fn project_breakdown(conn: &rusqlite::Connection, projects: &[&str]) -> Vec<(String, i64)> {
    let filter = Filter {
        projects: projects
            .iter()
            .map(|project| (*project).to_string())
            .collect(),
        ..Filter::default()
    };
    query::breakdown(conn, &filter, &PriceTable::default(), "project")
        .unwrap()
        .into_iter()
        .map(|row| (row.name, row.total_tokens))
        .collect()
}

#[test]
fn breakdown_and_filter_options_merge_linked_worktrees() {
    let root = tempfile::tempdir().unwrap();
    let (main, wt_a) = link_worktree(root.path(), "wt-a");
    let (_, wt_b) = link_worktree(root.path(), "wt-b");
    let subdir = main.join("packages/app");
    fs::create_dir_all(&subdir).unwrap();
    let main_text = main.to_string_lossy().into_owned();
    let sub_text = subdir.to_string_lossy().into_owned();

    let conn = store::open_memory().unwrap();
    let mut records = vec![
        rec(
            "2026-08-01T10:00:00Z",
            Source::Codex,
            "gpt-5",
            "official",
            "x",
            "s1",
            10,
        ),
        rec(
            "2026-08-01T11:00:00Z",
            Source::Codex,
            "gpt-5",
            "official",
            "x",
            "s2",
            30,
        ),
        rec(
            "2026-08-01T12:00:00Z",
            Source::Codex,
            "gpt-5",
            "official",
            "x",
            "s3",
            7,
        ),
    ];
    records[0].project = wt_a.to_string_lossy().into_owned();
    records[1].project = wt_b.to_string_lossy().into_owned();
    records[2].project = sub_text.clone();
    store::insert_records(&conn, &records).unwrap();

    let assert_merged = || {
        assert_eq!(
            project_breakdown(&conn, &[]),
            vec![(main_text.clone(), 40), (sub_text.clone(), 7)]
        );
        assert_eq!(
            project_breakdown(&conn, &[&main_text]),
            vec![(main_text.clone(), 40)]
        );
        assert!(project_breakdown(&conn, &[&records[0].project]).is_empty());
        let options = query::filter_options(&conn).unwrap();
        assert_eq!(options.projects, vec![main_text.clone(), sub_text.clone()]);
    };
    assert!(!store::rollup_is_ready(&conn));
    assert_merged();
    store::backfill_rollup(&conn).unwrap();
    assert!(store::rollup_is_ready(&conn));
    assert_merged();
}

#[test]
fn conversation_catalog_filters_by_canonical_project_and_keeps_raw_path() {
    let conn = store::open_memory().unwrap();
    conn.execute(
        "INSERT INTO conversation_sessions (
            source, session_id, title, project, canonical_project, model,
            started_at, ended_at, source_file
         ) VALUES ('codex', 's1', 'title', '/raw/worktree', '/main/repo', 'gpt-5',
            '2026-08-01T00:00:00Z', '2026-08-01T01:00:00Z', '/x.jsonl')",
        [],
    )
    .unwrap();

    let matched = conversation::sessions_page(
        &conn,
        &ConversationQuery {
            projects: vec!["/main/repo".to_string()],
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert_eq!(matched.total, 1);
    assert_eq!(matched.rows[0].project, "/raw/worktree");
    assert_eq!(matched.rows[0].canonical_project, "/main/repo");

    let raw = conversation::sessions_page(
        &conn,
        &ConversationQuery {
            projects: vec!["/raw/worktree".to_string()],
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    assert_eq!(raw.total, 0);
}

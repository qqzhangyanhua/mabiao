use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use crate::scan_paths::ScanEnv;

use super::{past_safe_now, sample_claude_jsonl, write_bytes};

#[test]
fn claude_relocate_rolls_back_both_disk_and_sqlite_when_db_transaction_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);
    let conn = crate::store::open_memory().unwrap();

    let src_dir = home.join(".claude/projects/-workspace-txfail");
    let dst_dir = home.join(".claude/projects/-workspace-txfail-new");
    let s1 = src_dir.join("sess-1.jsonl");
    let orig_bytes = sample_claude_jsonl("sess-1", "/workspace/txfail", "hello").into_bytes();
    write_bytes(&s1, &orig_bytes);

    crate::ingest::ingest_all_with_env(&conn, &env).unwrap();
    crate::store::backfill_rollup(&conn).unwrap();

    let now = past_safe_now(&s1);
    let preview = crate::claude_relocate::preview_with_env(
        &conn,
        &env,
        &data,
        &crate::domain::ClaudeRelocatePreviewRequest {
            source_project_path: "/workspace/txfail".to_string(),
            target_project_path: "/workspace/txfail-new".to_string(),
            source_storage_dir: None,
        },
        now,
    )
    .unwrap();

    // Inject deterministic SQLite failure mid-transaction (after ingested_files update, on usage_records update)
    conn.execute_batch(
        "CREATE TRIGGER fail_usage_rekey BEFORE UPDATE ON usage_records
         BEGIN
             SELECT RAISE(ABORT, 'injected sqlite rekey failure');
         END;",
    )
    .unwrap();

    let err = crate::claude_relocate::relocate_with_env(
        &conn,
        &env,
        &data,
        &crate::domain::ClaudeRelocateConfirmRequest {
            source_project_path: "/workspace/txfail".to_string(),
            target_project_path: "/workspace/txfail-new".to_string(),
            source_storage_dir: Some(preview.source_storage_dir),
            confirm_token: preview.confirm_token,
        },
        now,
    )
    .unwrap_err();
    assert!(
        err.contains("回滚") && err.contains("injected sqlite rekey failure"),
        "{err}"
    );

    // Disk rolled back cleanly
    assert!(src_dir.is_dir());
    assert!(!dst_dir.exists());
    assert_eq!(fs::read(&s1).unwrap(), orig_bytes);

    // SQLite rolled back cleanly (including ingested_files updated BEFORE the failing trigger!)
    let cached_path: String = conn
        .query_row(
            "SELECT path FROM ingested_files WHERE source = 'claude'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(PathBuf::from(&cached_path), s1);
    let proj: String = conn
        .query_row(
            "SELECT project FROM usage_records WHERE source = 'claude'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(proj, "/workspace/txfail");
}

#[test]
fn claude_relocate_recomputes_canonical_project_for_linked_git_worktree_and_serializes_with_ingest()
{
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);

    // Create a real linked git worktree as target_project_path to verify ADR 0035 canonical_project
    let main_repo = tmp.path().join("repos/main-repo");
    let git_dir = main_repo.join(".git/worktrees/wt-1");
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    let target_wt = tmp.path().join("repos/wt-1");
    fs::create_dir_all(&target_wt).unwrap();
    fs::write(
        target_wt.join(".git"),
        format!("gitdir: {}\n", git_dir.display()),
    )
    .unwrap();

    let src_dir = home.join(".claude/projects/-workspace-plain-src");
    let s1 = src_dir.join("sess-1.jsonl");
    write_bytes(
        &s1,
        sample_claude_jsonl("sess-1", "/workspace/plain-src", "worktree test").as_bytes(),
    );

    let db_path = data.join("usage.sqlite");
    fs::create_dir_all(&data).unwrap();
    let conn = crate::store::open_db(&db_path.to_string_lossy()).unwrap();
    crate::ingest::ingest_all_with_env(&conn, &env).unwrap();
    crate::store::backfill_rollup(&conn).unwrap();

    let now = past_safe_now(&s1);
    let target_wt_str = target_wt.to_string_lossy().to_string();
    let preview = crate::claude_relocate::preview_with_env(
        &conn,
        &env,
        &data,
        &crate::domain::ClaudeRelocatePreviewRequest {
            source_project_path: "/workspace/plain-src".to_string(),
            target_project_path: target_wt_str.clone(),
            source_storage_dir: None,
        },
        now,
    )
    .unwrap();

    // Run relocation and concurrent ingest sharing the same write lock & WriteWaiters orchestration
    let shared_conn = Arc::new(Mutex::new(conn));
    let waiters = Arc::new(crate::staged::WriteWaiters::default());
    let barrier = Arc::new(Barrier::new(2));

    let c1 = Arc::clone(&shared_conn);
    let w1 = Arc::clone(&waiters);
    let b1 = Arc::clone(&barrier);
    let env1 = env.clone();
    let data1 = data.clone();
    let target1 = target_wt_str.clone();
    let src_storage = preview.source_storage_dir.clone();
    let token = preview.confirm_token.clone();

    let reloc_handle = std::thread::spawn(move || {
        b1.wait();
        let _waiting = w1.enter();
        let guard = c1.lock().unwrap();
        crate::claude_relocate::relocate_with_env(
            &guard,
            &env1,
            &data1,
            &crate::domain::ClaudeRelocateConfirmRequest {
                source_project_path: "/workspace/plain-src".to_string(),
                target_project_path: target1,
                source_storage_dir: Some(src_storage),
                confirm_token: token,
            },
            now,
        )
    });

    let c2 = Arc::clone(&shared_conn);
    let w2 = Arc::clone(&waiters);
    let b2 = Arc::clone(&barrier);
    let env2 = env.clone();
    let ingest_handle = std::thread::spawn(move || {
        b2.wait();
        w2.yield_to_waiters(Duration::from_millis(2), Duration::from_millis(100));
        let guard = c2.lock().unwrap();
        crate::ingest::ingest_all_with_env(&guard, &env2)
    });

    reloc_handle.join().unwrap().unwrap();
    let ingest_res = ingest_handle.join().unwrap().unwrap();
    assert_eq!(ingest_res.records_archived, 0);

    let guard = shared_conn.lock().unwrap();
    let (rec_count, proj, canon): (i64, String, String) = guard
        .query_row(
            "SELECT COUNT(*), MIN(project), MIN(canonical_project) FROM usage_records WHERE source = 'claude'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(rec_count, 1);
    assert_eq!(proj, target_wt_str);
    assert_eq!(canon, main_repo.to_string_lossy().to_string());

    let rollup_canon: String = guard
        .query_row(
            "SELECT canonical_project FROM usage_rollup WHERE source = 'claude'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rollup_canon, main_repo.to_string_lossy().to_string());
}

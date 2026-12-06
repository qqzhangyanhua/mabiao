use std::fs;
use std::path::PathBuf;

use crate::scan_paths::ScanEnv;
use crate::user_files;

use super::{past_safe_now, sample_claude_jsonl, write_bytes};

#[test]
fn claude_relocate_creates_byte_backup_rewrites_cwd_and_sessions_index_and_rolls_back_on_failures()
{
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);
    let src_dir = home.join(".claude/projects/-workspace-old-app");
    let target_dir = home.join(".claude/projects/-workspace-new-app");

    let s1_rel = "sess-1.jsonl";
    let sub_rel = "sess-1/subagents/agent-c1.jsonl";
    let mem_rel = "memory/MEMORY.md";
    let s1_orig = sample_claude_jsonl(
        "sess-1",
        "/workspace/old-app",
        "keep body literal /workspace/old-app intact",
    );
    let sub_orig = sample_claude_jsonl("agent-c1", "/workspace/old-app/packages/web", "sub");
    let mem_orig = b"# Project memory\nDo not corrupt binary/text bytes\n";
    let index_orig = serde_json::json!({
        "version": 1,
        "originalPath": "/workspace/old-app",
        "entries": [
            {
                "sessionId": "sess-1",
                "fullPath": src_dir.join(s1_rel).to_string_lossy().to_string(),
                "projectPath": "/workspace/old-app",
                "fileMtime": 1_700_000_000_000_i64
            }
        ]
    });
    let index_orig_bytes = serde_json::to_vec_pretty(&index_orig).unwrap();

    write_bytes(&src_dir.join(s1_rel), s1_orig.as_bytes());
    write_bytes(&src_dir.join(sub_rel), sub_orig.as_bytes());
    write_bytes(&src_dir.join(mem_rel), mem_orig);
    write_bytes(&src_dir.join("sessions-index.json"), &index_orig_bytes);

    let safe_now = past_safe_now(&src_dir.join("sessions-index.json"));
    let preview = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        safe_now,
    )
    .unwrap();

    // A. Publish failure must automatically roll back and restore exact original dir
    let pub_err = user_files::relocate_claude_project_dir_with_publisher(
        &env,
        &data,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        &preview.confirm_token,
        safe_now,
        |_staging, _target| Err("模拟目录发布失败".to_string()),
        |_snap| Ok(()),
    )
    .unwrap_err();
    assert!(
        pub_err.contains("回滚") && pub_err.contains("模拟目录发布失败"),
        "{pub_err}"
    );
    assert!(src_dir.is_dir());
    assert!(!target_dir.exists());
    assert_eq!(fs::read(src_dir.join(s1_rel)).unwrap(), s1_orig.as_bytes());
    assert_eq!(
        fs::read(src_dir.join("sessions-index.json")).unwrap(),
        index_orig_bytes
    );

    // B. DB callback failure after disk publish must automatically roll back disk to original dir
    let db_err = user_files::relocate_claude_project_dir(
        &env,
        &data,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        &preview.confirm_token,
        safe_now,
        |_snap| Err::<(), String>("模拟 SQLite 事务失败".to_string()),
    )
    .unwrap_err();
    assert!(
        db_err.contains("回滚") && db_err.contains("模拟 SQLite 事务失败"),
        "{db_err}"
    );
    assert!(src_dir.is_dir());
    assert!(!target_dir.exists());
    assert_eq!(fs::read(src_dir.join(s1_rel)).unwrap(), s1_orig.as_bytes());
    assert_eq!(fs::read(src_dir.join(mem_rel)).unwrap(), mem_orig);

    // C. Successful relocation: byte-for-byte original backup + rewritten cwd & sessions-index.json
    let outcome = user_files::relocate_claude_project_dir(
        &env,
        &data,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        &preview.confirm_token,
        safe_now,
        |snap| {
            // Live target dir must already exist when commit_db runs
            assert!(snap.storage.logical_target_dir.join(s1_rel).is_file());
            Ok(42usize)
        },
    )
    .unwrap();
    assert_eq!(outcome.tx_output, 42);
    assert_eq!(outcome.rewritten_jsonl_files, 2);
    assert!(outcome.rewritten_index_file);
    assert!(!src_dir.exists());
    assert!(target_dir.is_dir());

    // Byte-for-byte original backup verified under session-relocate-backups
    let canon_backup_root =
        dunce::canonicalize(user_files::session_relocate_backup_root(&data)).unwrap();
    assert!(
        outcome.backup_dir.starts_with(&canon_backup_root),
        "backup_dir={} root={}",
        outcome.backup_dir.display(),
        canon_backup_root.display()
    );
    assert_eq!(
        fs::read(outcome.backup_original_dir.join(s1_rel)).unwrap(),
        s1_orig.as_bytes()
    );
    assert_eq!(
        fs::read(outcome.backup_original_dir.join(sub_rel)).unwrap(),
        sub_orig.as_bytes()
    );
    assert_eq!(
        fs::read(outcome.backup_original_dir.join(mem_rel)).unwrap(),
        mem_orig
    );
    assert_eq!(
        fs::read(outcome.backup_original_dir.join("sessions-index.json")).unwrap(),
        index_orig_bytes
    );

    // Rewritten JSONL updates top-level cwd (incl. subpath) while preserving message content literal
    let new_s1_text = fs::read_to_string(target_dir.join(s1_rel)).unwrap();
    let new_s1_lines: Vec<serde_json::Value> = new_s1_text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(new_s1_lines[0]["cwd"], "/workspace/new-app");
    assert_eq!(
        new_s1_lines[0]["message"]["content"],
        "keep body literal /workspace/old-app intact"
    );
    assert_eq!(new_s1_lines[1]["costUSD"], 0.015);

    let new_sub_text = fs::read_to_string(target_dir.join(sub_rel)).unwrap();
    let new_sub_first: serde_json::Value =
        serde_json::from_str(new_sub_text.lines().next().unwrap()).unwrap();
    assert_eq!(new_sub_first["cwd"], "/workspace/new-app/packages/web");

    // Non-JSONL memory file preserved byte-for-byte
    assert_eq!(fs::read(target_dir.join(mem_rel)).unwrap(), mem_orig);

    // sessions-index.json paths rewritten cleanly
    let new_index: serde_json::Value =
        serde_json::from_slice(&fs::read(target_dir.join("sessions-index.json")).unwrap()).unwrap();
    assert_eq!(new_index["originalPath"], "/workspace/new-app");
    assert_eq!(new_index["entries"][0]["projectPath"], "/workspace/new-app");
    assert_eq!(
        PathBuf::from(new_index["entries"][0]["fullPath"].as_str().unwrap()),
        target_dir.join(s1_rel)
    );
}

#[test]
fn claude_relocate_preview_reports_counts_and_remote_server_fingerprint_warning_only_when_configured(
) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);
    let conn = crate::store::open_memory().unwrap();

    let src_dir = home.join(".claude/projects/-workspace-demo");
    let s1 = src_dir.join("sess-1.jsonl");
    let s2 = src_dir.join("sess-2.jsonl");
    let sub = src_dir.join("sess-1/subagents/agent-c1.jsonl");
    write_bytes(
        &s1,
        sample_claude_jsonl("sess-1", "/workspace/demo", "one").as_bytes(),
    );
    write_bytes(
        &s2,
        sample_claude_jsonl("sess-2", "/workspace/demo", "two").as_bytes(),
    );
    write_bytes(
        &sub,
        sample_claude_jsonl("agent-c1", "/workspace/demo", "sub").as_bytes(),
    );

    crate::ingest::ingest_all_with_env(&conn, &env).unwrap();

    // Seed an archived usage row under the same project storage dir (ADR 0004 rotated file)
    let rotated = src_dir.join("rotated-old.jsonl");
    conn.execute(
        "INSERT INTO usage_records (
            occurred_at, source, model, provider, project, canonical_project, session_id,
            source_file, input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost, archived_at
        ) VALUES (
            '2026-08-01T00:00:00Z', 'claude', 'claude-sonnet-4', '', '/workspace/demo',
            '/workspace/demo', 'rotated-old', ?1, 50, 25, 0, 0, 0, 0, 75, 0.005, '2026-08-20T00:00:00Z'
        )",
        rusqlite::params![rotated.to_string_lossy().to_string()],
    )
    .unwrap();

    let now = past_safe_now(&sub);
    let req = crate::domain::ClaudeRelocatePreviewRequest {
        source_project_path: "/workspace/demo".to_string(),
        target_project_path: "/workspace/demo-moved".to_string(),
        source_storage_dir: None,
    };

    // Without remote server configured -> no warning
    let preview_local =
        crate::claude_relocate::preview_with_env(&conn, &env, &data, &req, now).unwrap();
    assert_eq!(preview_local.affected_sessions, 2);
    assert_eq!(preview_local.file_count, 3);
    assert_eq!(preview_local.jsonl_file_count, 3);
    assert_eq!(preview_local.usage_record_count, 4);
    assert_eq!(preview_local.archived_usage_record_count, 1);
    assert_eq!(preview_local.confirm_token.len(), 64);
    assert!(!preview_local.remote_server_configured);
    assert!(preview_local.remote_fingerprint_warning.is_none());

    // With mock remote_server.json configured -> explicit ADR 0026 warning shown in preview
    let remote_paths = crate::remote_server::store::RemoteServerPaths::in_dir(&data);
    crate::remote_server::store::save_config(
        &remote_paths.config,
        &crate::remote_server::store::RemoteServerConfig {
            base_url: "https://team.example.com".to_string(),
            account: "alice".to_string(),
            device_id: "dev-1".to_string(),
            device_name: "laptop".to_string(),
        },
    )
    .unwrap();
    let preview_remote =
        crate::claude_relocate::preview_with_env(&conn, &env, &data, &req, now).unwrap();
    assert!(preview_remote.remote_server_configured);
    let warning = preview_remote
        .remote_fingerprint_warning
        .as_deref()
        .expect("remote warning expected");
    assert!(
        warning.contains("新指纹") && warning.contains("ADR 0026"),
        "{warning}"
    );
    assert_eq!(preview_remote.confirm_token, preview_local.confirm_token);
}

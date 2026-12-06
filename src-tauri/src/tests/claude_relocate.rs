use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::scan_paths::ScanEnv;
use crate::user_files;

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn past_safe_now(path: &Path) -> SystemTime {
    let mtime = fs::metadata(path).unwrap().modified().unwrap();
    mtime + Duration::from_secs(user_files::ACTIVE_WRITE_WINDOW_SECS + 60)
}

fn sample_claude_jsonl(session_id: &str, cwd: &str, body_mention: &str) -> String {
    format!(
        concat!(
            "{{\"type\":\"user\",\"sessionId\":\"{sid}\",\"timestamp\":\"2026-09-01T10:00:00Z\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"{body}\"}}}}\n",
            "{{\"type\":\"assistant\",\"sessionId\":\"{sid}\",\"timestamp\":\"2026-09-01T10:00:05Z\",\"costUSD\":0.015,\"message\":{{\"id\":\"msg-{sid}\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[{{\"type\":\"text\",\"text\":\"Done inspecting {body}\"}}],\"usage\":{{\"input_tokens\":100,\"output_tokens\":40,\"cache_read_input_tokens\":20,\"cache_creation_input_tokens\":10}}}}}}\n"
        ),
        sid = session_id,
        cwd = cwd,
        body = body_mention
    )
}

#[test]
fn claude_project_dir_encoding_and_preview_token_are_deterministic_and_state_bound() {
    assert_eq!(
        user_files::encode_claude_project_dir("/Users/alice/AI/TradingAgents-CN"),
        "-Users-alice-AI-TradingAgents-CN"
    );
    assert_eq!(
        user_files::encode_claude_project_dir("/workspace/my_repo.v1"),
        "-workspace-my-repo-v1"
    );

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let env = ScanEnv::new(&home);
    let src_dir = home.join(".claude/projects/-workspace-old-app");
    let s1 = src_dir.join("sess-1.jsonl");
    let sub = src_dir.join("sess-1/subagents/agent-c1.jsonl");
    write_bytes(
        &s1,
        sample_claude_jsonl("sess-1", "/workspace/old-app", "path /workspace/old-app").as_bytes(),
    );
    write_bytes(
        &sub,
        sample_claude_jsonl("agent-c1", "/workspace/old-app", "subagent").as_bytes(),
    );
    let now = past_safe_now(&sub);

    let snap1 = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        now,
    )
    .unwrap();
    let snap2 = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old-app/",
        "/workspace/new-app/",
        &src_dir,
        now,
    )
    .unwrap();

    assert_eq!(snap1.confirm_token.len(), 64);
    assert!(snap1
        .confirm_token
        .chars()
        .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()));
    assert_eq!(snap1.confirm_token, snap2.confirm_token);
    assert_eq!(snap1.file_count, 2);
    assert_eq!(snap1.jsonl_file_count, 2);
    assert_eq!(
        snap1.total_bytes,
        fs::metadata(&s1).unwrap().len() + fs::metadata(&sub).unwrap().len()
    );
    assert_eq!(
        snap1.storage.logical_target_dir,
        home.join(".claude/projects/-workspace-new-app")
    );

    // Changing target path must change SHA-256 confirm token
    let snap_other_target = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old-app",
        "/workspace/another-app",
        &src_dir,
        now,
    )
    .unwrap();
    assert_ne!(snap1.confirm_token, snap_other_target.confirm_token);

    // Modifying a file byte-for-byte with same length must change confirm token
    let orig = fs::read_to_string(&s1).unwrap();
    let edited = orig.replace("Done inspecting", "Done reviewing!");
    assert_eq!(orig.len(), edited.len());
    write_bytes(&s1, edited.as_bytes());
    let now_after = past_safe_now(&s1);
    let snap_after_edit = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old-app",
        "/workspace/new-app",
        &src_dir,
        now_after,
    )
    .unwrap();
    assert_ne!(snap1.confirm_token, snap_after_edit.confirm_token);
}

#[test]
fn claude_relocate_rejects_active_write_locks_target_exists_escape_db_and_stale_token() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);
    let src_dir = home.join(".claude/projects/-workspace-old");
    let s1 = src_dir.join("sess-1.jsonl");
    let orig_bytes = sample_claude_jsonl("sess-1", "/workspace/old", "hello").into_bytes();
    write_bytes(&s1, &orig_bytes);

    // 1. Active write within 60s rejected
    let active_now = fs::metadata(&s1).unwrap().modified().unwrap() + Duration::from_secs(10);
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        active_now,
    )
    .unwrap_err();
    assert!(err.contains("活跃写入"), "{err}");

    let safe_now = past_safe_now(&s1);

    // 2. Relative path and .. traversal rejected
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "relative/new",
        &src_dir,
        safe_now,
    )
    .unwrap_err();
    assert!(err.contains("绝对路径"), "{err}");

    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/../escape",
        &src_dir,
        safe_now,
    )
    .unwrap_err();
    assert!(err.contains(".."), "{err}");

    // 3. Same project path rejected
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/old/",
        &src_dir,
        safe_now,
    )
    .unwrap_err();
    assert!(err.contains("相同"), "{err}");

    // 4. Untrusted outside source dir rejected
    let outside = tmp.path().join("outside/-workspace-old");
    write_bytes(&outside.join("sess-1.jsonl"), &orig_bytes);
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &outside,
        past_safe_now(&outside.join("sess-1.jsonl")),
    )
    .unwrap_err();
    assert!(err.contains("受信任"), "{err}");

    // 5. Lock file inside source dir rejected
    let lock_file = src_dir.join("sess-1.jsonl.lock");
    write_bytes(&lock_file, b"pid");
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        past_safe_now(&lock_file),
    )
    .unwrap_err();
    assert!(err.contains("锁"), "{err}");
    fs::remove_file(&lock_file).unwrap();

    // 6. Third-party sqlite database inside source dir rejected
    let fake_db = src_dir.join("sneaky.bin");
    write_bytes(&fake_db, b"SQLite format 3\0extra");
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        past_safe_now(&fake_db),
    )
    .unwrap_err();
    assert!(err.contains("数据库"), "{err}");
    fs::remove_file(&fake_db).unwrap();

    // 7. Target directory already exists rejected
    let existing_target = home.join(".claude/projects/-workspace-new");
    write_bytes(&existing_target.join("other.jsonl"), b"{}\n");
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        past_safe_now(&s1),
    )
    .unwrap_err();
    assert!(err.contains("已存在"), "{err}");
    fs::remove_dir_all(&existing_target).unwrap();

    // 8. Preview token invalidated if file edited before confirm -> zero disk changes
    let safe_now = past_safe_now(&s1);
    let preview = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        safe_now,
    )
    .unwrap();
    let modified_bytes = sample_claude_jsonl("sess-1", "/workspace/old", "CHANGED").into_bytes();
    write_bytes(&s1, &modified_bytes);
    let confirm_now = past_safe_now(&s1);
    let err = user_files::relocate_claude_project_dir(
        &env,
        &data,
        "/workspace/old",
        "/workspace/new",
        &src_dir,
        &preview.confirm_token,
        confirm_now,
        |_| Ok(()),
    )
    .unwrap_err();
    assert!(err.contains("Token") || err.contains("变更"), "{err}");
    assert!(src_dir.is_dir());
    assert!(!existing_target.exists());
    assert_eq!(fs::read(&s1).unwrap(), modified_bytes);
    assert!(!user_files::session_relocate_backup_root(&data).exists());
}

#[cfg(unix)]
#[test]
fn claude_relocate_rejects_symlinks_in_source_descendants_or_target() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let env = ScanEnv::new(&home);
    let src_dir = home.join(".claude/projects/-workspace-sym");
    let s1 = src_dir.join("sess-1.jsonl");
    write_bytes(
        &s1,
        sample_claude_jsonl("sess-1", "/workspace/sym", "hi").as_bytes(),
    );

    // Symlink inside source dir
    let outside_file = tmp.path().join("outside.txt");
    write_bytes(&outside_file, b"secret");
    let inner_link = src_dir.join("leak.jsonl");
    symlink(&outside_file, &inner_link).unwrap();
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/sym",
        "/workspace/sym-new",
        &src_dir,
        past_safe_now(&s1),
    )
    .unwrap_err();
    assert!(err.contains("符号链接"), "{err}");
    fs::remove_file(&inner_link).unwrap();

    // Dangling symlink at target dir
    let target_dir = home.join(".claude/projects/-workspace-sym-new");
    symlink(tmp.path().join("nowhere"), &target_dir).unwrap();
    let err = user_files::inspect_claude_project_relocation(
        &env,
        "/workspace/sym",
        "/workspace/sym-new",
        &src_dir,
        past_safe_now(&s1),
    )
    .unwrap_err();
    assert!(err.contains("已存在") || err.contains("符号链接"), "{err}");
}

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
fn claude_relocate_user_files_module_contains_no_permanent_delete_calls() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/user_files/claude_relocate.rs",
        "src/user_files/claude_relocate_rewrite.rs",
    ] {
        let src = fs::read_to_string(manifest_dir.join(rel)).unwrap();
        for line in src.lines() {
            let code = line.split("//").next().unwrap_or("");
            assert!(
                !code.contains("remove_dir_all"),
                "{rel} 禁止 remove_dir_all：{line}"
            );
            assert!(
                !code.contains("remove_file"),
                "{rel} 禁止 remove_file：{line}"
            );
            assert!(
                !code.contains("remove_dir("),
                "{rel} 禁止 remove_dir：{line}"
            );
        }
    }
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
    use std::sync::{Arc, Barrier, Mutex};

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

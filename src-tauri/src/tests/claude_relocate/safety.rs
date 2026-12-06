use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::scan_paths::ScanEnv;
use crate::user_files;

use super::{past_safe_now, sample_claude_jsonl, write_bytes};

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
fn claude_relocate_user_files_module_contains_no_permanent_delete_calls() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/user_files/claude_relocate.rs",
        "src/user_files/claude_relocate_inspect.rs",
        "src/user_files/claude_relocate_backup.rs",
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

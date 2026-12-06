//! 受控会话文件操作底座测试（ADR 0037 / #523）。
//!
//! 全部在 `tempfile` 沙盒与内存 `ScanEnv` 中运行，不触碰真实用户家目录。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::domain::Source;
use crate::scan_paths::ScanEnv;
use crate::user_files;

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn pure_file_session_source_classification_rejects_all_database_sources() {
    for pure in [
        Source::Claude,
        Source::Codex,
        Source::Grok,
        Source::Pi,
        Source::Omp,
        Source::Dsh,
        Source::Kimi,
        Source::Gemini,
        Source::Qwen,
        Source::Factory,
        Source::Copilot,
        Source::Qoder,
        Source::QoderCn,
        Source::Cline,
        Source::WorkBuddy,
        Source::CodeBuddy,
        Source::CodeBuddyIde,
        Source::Trae,
        Source::Roo,
        Source::Kilo,
        Source::Amp,
        Source::OpenClaw,
        Source::ClineIde,
        Source::ContinueDev,
        Source::CopilotChat,
        Source::Kiro,
    ] {
        assert!(
            user_files::is_pure_file_session_source(pure),
            "{pure:?} 应判定为纯文件会话源"
        );
    }

    for rejected in [
        Source::CursorAgent,
        Source::Opencode,
        Source::Hermes,
        Source::Zed,
        Source::Alma,
        Source::Crush,
        Source::Goose,
        Source::Zcode,
        Source::Cherry,
        Source::Warp,
        Source::Agy,
        Source::Aider,
        Source::Windsurf,
    ] {
        assert!(
            !user_files::is_pure_file_session_source(rejected),
            "{rejected:?} 不得作为可写纯文件会话源"
        );
    }
}

#[test]
fn trusted_session_path_accepts_scan_env_roots_and_respects_overrides() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let custom_codex = tmp.path().join("custom-codex");

    let default_codex_file = home.join(".codex/sessions/2026/12/rollout-a.jsonl");
    let custom_codex_file = custom_codex.join("sessions/2026/12/rollout-b.jsonl");
    write_bytes(&default_codex_file, b"{\"type\":\"session_meta\"}\n");
    write_bytes(&custom_codex_file, b"{\"type\":\"session_meta\"}\n");

    let default_env = ScanEnv::new(&home);
    assert!(user_files::validate_trusted_session_path(
        &default_env,
        Source::Codex,
        &default_codex_file,
    )
    .is_ok());
    assert!(user_files::validate_trusted_session_path(
        &default_env,
        Source::Codex,
        &custom_codex_file,
    )
    .is_err());

    let overridden_env =
        ScanEnv::new(&home).with_env_override("CODEX_HOME", vec![custom_codex.clone()]);
    assert!(user_files::validate_trusted_session_path(
        &overridden_env,
        Source::Codex,
        &custom_codex_file,
    )
    .is_ok());
    let err = user_files::validate_trusted_session_path(
        &overridden_env,
        Source::Codex,
        &default_codex_file,
    )
    .unwrap_err();
    assert!(err.contains("受信任"), "unexpected error: {err}");

    // Kimi 与 Qwen 信任根收窄至会话子目录，禁止碰根下的 kimi.json / QWEN.md。
    let kimi_config = home.join(".kimi/kimi.json");
    let kimi_wire = home.join(".kimi/sessions/ws/s1/wire.jsonl");
    write_bytes(&kimi_config, b"{}");
    write_bytes(&kimi_wire, b"{}\n");
    assert!(
        user_files::validate_trusted_session_path(&default_env, Source::Kimi, &kimi_wire).is_ok()
    );
    assert!(
        user_files::validate_trusted_session_path(&default_env, Source::Kimi, &kimi_config)
            .is_err()
    );

    let qwen_md = home.join(".qwen/QWEN.md");
    let qwen_chat = home.join(".qwen/projects/p1/chats/s1.jsonl");
    write_bytes(&qwen_md, b"# rules");
    write_bytes(&qwen_chat, b"{}\n");
    assert!(
        user_files::validate_trusted_session_path(&default_env, Source::Qwen, &qwen_chat).is_ok()
    );
    assert!(
        user_files::validate_trusted_session_path(&default_env, Source::Qwen, &qwen_md).is_err()
    );
}

#[test]
fn trusted_session_path_rejects_out_of_root_parent_traversal_and_root_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let projects_root = home.join(".claude/projects");
    let valid = projects_root.join("proj-a/sess-1.jsonl");
    let outside = tmp.path().join("outside/sess-1.jsonl");
    write_bytes(&valid, b"{}\n");
    write_bytes(&outside, b"{}\n");
    let env = ScanEnv::new(&home);

    // 越界路径
    let err =
        user_files::validate_trusted_session_path(&env, Source::Claude, &outside).unwrap_err();
    assert!(err.contains("受信任"), "{err}");

    // 相对路径
    let err = user_files::validate_trusted_session_path(
        &env,
        Source::Claude,
        Path::new("proj-a/sess-1.jsonl"),
    )
    .unwrap_err();
    assert!(err.contains("绝对路径"), "{err}");

    // `..` 路径穿越（即使落点在根内也拒绝）
    let traversal = projects_root.join("proj-a/../proj-a/sess-1.jsonl");
    let err =
        user_files::validate_trusted_session_path(&env, Source::Claude, &traversal).unwrap_err();
    assert!(err.contains(".."), "{err}");

    // 信任根目录本身不得作为操作目标
    let err = user_files::validate_trusted_session_path(&env, Source::Claude, &projects_root)
        .unwrap_err();
    assert!(err.contains("根目录"), "{err}");

    // 跨来源路径不得放行（Claude 文件不能以 Codex 身份操作）
    let err = user_files::validate_trusted_session_path(&env, Source::Codex, &valid).unwrap_err();
    assert!(err.contains("受信任"), "{err}");
}

#[cfg(unix)]
#[test]
fn trusted_session_path_rejects_symlinks_in_file_parent_root_and_directory_tree() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let outside = tmp.path().join("outside");
    let secret = outside.join("secret.jsonl");
    write_bytes(&secret, b"{\"secret\":true}\n");
    let env = ScanEnv::new(&home);

    // 1. 目标文件本身是符号链接逃逸
    let claude_proj = home.join(".claude/projects/p1");
    fs::create_dir_all(&claude_proj).unwrap();
    let linked_file = claude_proj.join("escape.jsonl");
    symlink(&secret, &linked_file).unwrap();
    let err =
        user_files::validate_trusted_session_path(&env, Source::Claude, &linked_file).unwrap_err();
    assert!(err.contains("符号链接"), "{err}");

    // 2. 父目录是符号链接逃逸（含新建路径场景）
    let linked_dir = home.join(".claude/projects/linked-proj");
    symlink(&outside, &linked_dir).unwrap();
    let err = user_files::validate_trusted_session_path(
        &env,
        Source::Claude,
        &linked_dir.join("secret.jsonl"),
    )
    .unwrap_err();
    assert!(err.contains("符号链接"), "{err}");
    let err = user_files::validate_trusted_new_session_path(
        &env,
        Source::Claude,
        &linked_dir.join("brand-new.jsonl"),
    )
    .unwrap_err();
    assert!(err.contains("符号链接"), "{err}");

    // 3. 信任根自身是符号链接
    let codex_dir = home.join(".codex");
    fs::create_dir_all(&codex_dir).unwrap();
    symlink(&outside, codex_dir.join("sessions")).unwrap();
    let err = user_files::validate_trusted_session_path(
        &env,
        Source::Codex,
        &codex_dir.join("sessions/secret.jsonl"),
    )
    .unwrap_err();
    assert!(err.contains("符号链接"), "{err}");

    // 4. 目录型会话内部藏有符号链接
    let grok_session = home.join(".grok/sessions/s-symlink-inside");
    write_bytes(&grok_session.join("events.jsonl"), b"{}\n");
    symlink(&secret, grok_session.join("sneaky.jsonl")).unwrap();
    let err =
        user_files::validate_trusted_session_path(&env, Source::Grok, &grok_session).unwrap_err();
    assert!(err.contains("符号链接"), "{err}");

    // 5. 指向根内的内部符号链接也一并拒绝
    let internal_target = claude_proj.join("real.jsonl");
    write_bytes(&internal_target, b"{}\n");
    let internal_link = claude_proj.join("alias.jsonl");
    symlink(&internal_target, &internal_link).unwrap();
    let err = user_files::validate_trusted_session_path(&env, Source::Claude, &internal_link)
        .unwrap_err();
    assert!(err.contains("符号链接"), "{err}");

    // 原外部文件零改动
    assert_eq!(fs::read(&secret).unwrap(), b"{\"secret\":true}\n");
}

#[test]
fn trusted_session_path_rejects_third_party_databases_by_name_extension_leveldb_and_magic() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let env = ScanEnv::new(&home);

    // 各类第三方运行中数据库路径（含来源本身）
    let db_cases: Vec<(Source, PathBuf)> = vec![
        (
            Source::CursorAgent,
            home.join("Library/Application Support/Cursor/User/globalStorage/state.vscdb"),
        ),
        (
            Source::Opencode,
            home.join(".local/share/opencode/opencode.db"),
        ),
        (Source::Hermes, home.join(".hermes/state.db")),
        (
            Source::Zed,
            home.join(".local/share/zed/threads/threads.db"),
        ),
        (Source::Alma, home.join(".config/alma/chat_threads.db")),
        (Source::Crush, home.join(".local/share/crush/crush.db")),
        (
            Source::Goose,
            home.join(".local/share/goose/sessions/sessions.db"),
        ),
        (
            Source::Agy,
            home.join(".gemini/antigravity-cli/conversations/c1.db"),
        ),
    ];
    for (source, path) in &db_cases {
        write_bytes(path, b"SQLite format 3\0dummy");
        assert!(
            user_files::is_third_party_database_path(path),
            "应识别为数据库路径：{}",
            path.display()
        );
        let err = user_files::validate_trusted_session_path(&env, *source, path).unwrap_err();
        assert!(
            err.contains("数据库") || err.contains("只读"),
            "{source:?}: {err}"
        );
    }

    // 即使位于纯文件受信任根内，数据库后缀 / WAL / LevelDB / SQLite 魔数伪装也一律拒绝
    let claude_dir = home.join(".claude/projects/proj-db");
    let sqlite_in_claude = claude_dir.join("state.vscdb");
    let wal_in_claude = claude_dir.join("foo.sqlite-wal");
    let spoofed_jsonl = claude_dir.join("disguised.jsonl");
    let leveldb_dir = claude_dir.join("cache.leveldb");
    let leveldb_sst = leveldb_dir.join("000001.ldb");
    let leveldb_current = leveldb_dir.join("CURRENT");
    let leveldb_lock = leveldb_dir.join("LOCK");
    let leveldb_manifest = leveldb_dir.join("MANIFEST-000001");

    write_bytes(&sqlite_in_claude, b"vscdb");
    write_bytes(&wal_in_claude, b"wal");
    write_bytes(&spoofed_jsonl, b"SQLite format 3\0pretending-to-be-jsonl");
    write_bytes(&leveldb_sst, b"ldb");
    write_bytes(&leveldb_current, b"MANIFEST-000001\n");
    write_bytes(&leveldb_lock, b"");
    write_bytes(&leveldb_manifest, b"manifest");

    for bad in [
        &sqlite_in_claude,
        &wal_in_claude,
        &spoofed_jsonl,
        &leveldb_dir,
        &leveldb_sst,
        &leveldb_current,
        &leveldb_manifest,
    ] {
        assert!(
            user_files::is_third_party_database_path(bad),
            "应识别为数据库/LevelDB 路径：{}",
            bad.display()
        );
        let err = user_files::validate_trusted_session_path(&env, Source::Claude, bad).unwrap_err();
        assert!(err.contains("数据库"), "{}: {err}", bad.display());
    }

    // 正常 JSONL（含小写 current/ 项目子目录）不误伤
    let ok_jsonl = claude_dir.join("current/normal-session.jsonl");
    write_bytes(&ok_jsonl, b"{\"type\":\"user\",\"text\":\"hi\"}\n");
    assert!(!user_files::is_third_party_database_path(&ok_jsonl));
    assert!(user_files::validate_trusted_session_path(&env, Source::Claude, &ok_jsonl).is_ok());
}

#[test]
fn active_write_window_rejects_recent_or_future_mtime_and_allows_past_60s() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let file = home.join(".claude/projects/p1/s1.jsonl");
    write_bytes(&file, b"{\"line\":1}\n");
    let mtime = fs::metadata(&file).unwrap().modified().unwrap();

    // 0 秒、59 秒与未来 mtime（时钟偏移）均须拒绝
    for now in [
        mtime,
        mtime + Duration::from_secs(59),
        mtime - Duration::from_secs(5),
    ] {
        let err =
            user_files::check_active_write_window(std::slice::from_ref(&file), now).unwrap_err();
        assert!(
            err.contains("活跃写入"),
            "expected active-write error: {err}"
        );
    }

    // 达到或超过 60 秒放行
    assert!(user_files::check_active_write_window(
        std::slice::from_ref(&file),
        mtime + Duration::from_secs(user_files::ACTIVE_WRITE_WINDOW_SECS),
    )
    .is_ok());
    assert!(user_files::check_active_write_window(
        std::slice::from_ref(&file),
        mtime + Duration::from_secs(120),
    )
    .is_ok());

    // 目录型会话：父目录陈旧但内部文件 10 秒前刚写入也必须拒绝
    let grok_dir = home.join(".grok/sessions/sess-nested");
    let nested = grok_dir.join("events.jsonl");
    write_bytes(&nested, b"{\"event\":1}\n");
    let now = SystemTime::now();
    let recent_time = now - Duration::from_secs(10);
    let old_time = now - Duration::from_secs(300);
    fs::File::options()
        .write(true)
        .open(&nested)
        .unwrap()
        .set_modified(recent_time)
        .unwrap();
    let err =
        user_files::check_active_write_window(std::slice::from_ref(&grok_dir), now).unwrap_err();
    assert!(err.contains("活跃写入"), "{err}");

    // 内部文件也超过 60 秒后，以目录与文件最晚 mtime + 61s 判定放行
    fs::File::options()
        .write(true)
        .open(&nested)
        .unwrap()
        .set_modified(old_time)
        .unwrap();
    let dir_mtime = fs::metadata(&grok_dir).unwrap().modified().unwrap();
    assert!(user_files::check_active_write_window(
        std::slice::from_ref(&grok_dir),
        dir_mtime + Duration::from_secs(61),
    )
    .is_ok());
    assert_eq!(fs::read(&file).unwrap(), b"{\"line\":1}\n");
}

#[test]
fn native_lock_check_rejects_antigravity_presence_lock_and_codex_writer_locks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let env = ScanEnv::new(&home);

    // Antigravity: 空 presence 目录或非 .lock 文件放行；出现 *.lock 拒绝
    let agy_cli_presence = home.join(".gemini/antigravity-cli/presence");
    write_bytes(&agy_cli_presence.join("readme.txt"), b"ok");
    let agy_conv = home.join(".gemini/antigravity-cli/conversations/c1.db");
    write_bytes(&agy_conv, b"placeholder");
    assert!(
        user_files::check_native_locks(&env, Source::Agy, std::slice::from_ref(&agy_conv),).is_ok()
    );

    let agy_lock = agy_cli_presence.join("cli-1234.lock");
    write_bytes(&agy_lock, b"pid=1234");
    let err = user_files::check_native_locks(&env, Source::Agy, std::slice::from_ref(&agy_conv))
        .unwrap_err();
    assert!(err.contains("Antigravity") && err.contains("锁"), "{err}");

    // Antigravity IDE 目录与自定义 AGY_DATA_DIR 覆盖同样受检查
    let agy_ide_conv = home.join(".gemini/antigravity-ide/conversations/c2.db");
    let agy_ide_lock = home.join(".gemini/antigravity-ide/presence/ide.lock");
    write_bytes(&agy_ide_conv, b"placeholder");
    write_bytes(&agy_ide_lock, b"pid=5678");
    let err =
        user_files::check_native_locks(&env, Source::Agy, std::slice::from_ref(&agy_ide_conv))
            .unwrap_err();
    assert!(err.contains("Antigravity") && err.contains("锁"), "{err}");

    let custom_agy = tmp.path().join("custom-agy");
    let custom_agy_conv = custom_agy.join("conversations/c3.db");
    write_bytes(&custom_agy_conv, b"placeholder");
    write_bytes(&custom_agy.join("presence/custom.lock"), b"pid=99");
    let agy_override_env =
        ScanEnv::new(&home).with_env_override("AGY_DATA_DIR", vec![custom_agy.clone()]);
    let err = user_files::check_native_locks(
        &agy_override_env,
        Source::Agy,
        std::slice::from_ref(&custom_agy_conv),
    )
    .unwrap_err();
    assert!(err.contains("Antigravity") && err.contains("锁"), "{err}");

    // Codex: 空 thread-writer-locks 目录放行；有锁文件时拒绝
    let codex_file = home.join(".codex/sessions/2026/12/rollout-s1.jsonl");
    write_bytes(&codex_file, b"{\"type\":\"session_meta\"}\n");
    let codex_locks_dir = home.join(".codex/thread-writer-locks");
    fs::create_dir_all(&codex_locks_dir).unwrap();
    let old_now = fs::metadata(&codex_file).unwrap().modified().unwrap() + Duration::from_secs(120);
    assert!(user_files::check_session_mutation_safety(
        &env,
        Source::Codex,
        std::slice::from_ref(&codex_file),
        old_now,
    )
    .is_ok());

    let codex_lock_entry = codex_locks_dir.join("sess-1.lock");
    write_bytes(&codex_lock_entry, b"locked");
    let err = user_files::check_session_mutation_safety(
        &env,
        Source::Codex,
        std::slice::from_ref(&codex_file),
        old_now,
    )
    .unwrap_err();
    assert!(err.contains("Codex") && err.contains("锁"), "{err}");

    // 多 Codex 根隔离：root_a 持锁不误伤 root_b
    let root_a = tmp.path().join("codex-a");
    let root_b = tmp.path().join("codex-b");
    let file_a = root_a.join("sessions/2026/a.jsonl");
    let file_b = root_b.join("sessions/2026/b.jsonl");
    write_bytes(&file_a, b"{}\n");
    write_bytes(&file_b, b"{}\n");
    write_bytes(&root_a.join("thread-writer-locks/active.lock"), b"1");
    let multi_env =
        ScanEnv::new(&home).with_env_override("CODEX_HOME", vec![root_a.clone(), root_b.clone()]);
    let safe_now = fs::metadata(&file_b).unwrap().modified().unwrap() + Duration::from_secs(120);
    assert!(user_files::check_session_mutation_safety(
        &multi_env,
        Source::Codex,
        std::slice::from_ref(&file_a),
        safe_now,
    )
    .is_err());
    assert!(user_files::check_session_mutation_safety(
        &multi_env,
        Source::Codex,
        std::slice::from_ref(&file_b),
        safe_now,
    )
    .is_ok());

    // 同级 <file>.lock 与目录内 *.lock 同样拒绝
    let claude_file = home.join(".claude/projects/p1/locked.jsonl");
    write_bytes(&claude_file, b"{}\n");
    write_bytes(&home.join(".claude/projects/p1/locked.jsonl.lock"), b"1");
    let claude_now =
        fs::metadata(&claude_file).unwrap().modified().unwrap() + Duration::from_secs(120);
    let err = user_files::check_session_mutation_safety(
        &env,
        Source::Claude,
        std::slice::from_ref(&claude_file),
        claude_now,
    )
    .unwrap_err();
    assert!(err.contains("锁"), "{err}");

    let grok_dir = home.join(".grok/sessions/locked-dir");
    write_bytes(&grok_dir.join("events.jsonl"), b"{}\n");
    write_bytes(&grok_dir.join("writer.lock"), b"1");
    let grok_now = fs::metadata(&grok_dir).unwrap().modified().unwrap() + Duration::from_secs(120);
    let err = user_files::check_session_mutation_safety(
        &env,
        Source::Grok,
        std::slice::from_ref(&grok_dir),
        grok_now,
    )
    .unwrap_err();
    assert!(err.contains("锁"), "{err}");
}

#[test]
fn create_session_file_creates_atomically_and_rejects_existing_target_no_replace() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let env = ScanEnv::new(&home);

    // 1. 尚不存在的受信任子目录可安全创建并原子落盘
    let target = home.join(".codex/sessions/2026/12/06/rollout-carry-1.jsonl");
    let first_body = b"{\"type\":\"session_meta\",\"payload\":{\"id\":\"carry-1\"}}\n";
    let written =
        user_files::create_session_file(&env, Source::Codex, &target, first_body).unwrap();
    assert_eq!(written.byte_size, first_body.len() as u64);
    assert!(written.modified_at.is_some());
    assert_eq!(fs::read(&target).unwrap(), first_body);

    // 2. 再次创建同一路径必须被 no-replace 拒绝，原件零改动且无临时残留
    let err =
        user_files::create_session_file(&env, Source::Codex, &target, b"overwrite!").unwrap_err();
    assert!(err.contains("已存在"), "{err}");
    assert_eq!(fs::read(&target).unwrap(), first_body);
    let sibling_entries: Vec<_> = fs::read_dir(target.parent().unwrap())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(sibling_entries.len(), 1, "失败不得留下临时文件");

    // 3. 流式写入回调中途报错时不得创建目标或留下临时文件
    let aborted = home.join(".codex/sessions/2026/12/06/aborted.jsonl");
    let err = user_files::create_session_file_with(&env, Source::Codex, &aborted, |writer| {
        writer.write_all(b"partial").unwrap();
        Err("模拟序列化失败".to_string())
    })
    .unwrap_err();
    assert!(err.contains("模拟序列化失败"), "{err}");
    assert!(!aborted.exists());
    let sibling_entries: Vec<_> = fs::read_dir(target.parent().unwrap())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(sibling_entries.len(), 1, "回调失败不得留下临时文件");

    // 4. 拒绝写入 SQLite 魔数伪装文件、越界路径与数据库来源
    let spoofed = home.join(".codex/sessions/2026/12/06/spoofed.jsonl");
    let err = user_files::create_session_file(
        &env,
        Source::Codex,
        &spoofed,
        b"SQLite format 3\0hidden-db",
    )
    .unwrap_err();
    assert!(err.contains("SQLite") || err.contains("数据库"), "{err}");
    assert!(!spoofed.exists());

    let outside = tmp.path().join("outside-new.jsonl");
    assert!(user_files::create_session_file(&env, Source::Codex, &outside, b"{}\n").is_err());
    assert!(!outside.exists());

    let opencode_path = home.join(".local/share/opencode/opencode.db");
    assert!(
        user_files::create_session_file(&env, Source::Opencode, &opencode_path, b"db").is_err()
    );
    assert!(!opencode_path.exists());
}

#[test]
fn move_to_trash_writes_progressive_manifest_and_restores_files_and_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);

    // 1. 多文件 Claude 会话移入回收站与恢复
    let main_file = home.join(".claude/projects/proj-a/sess-1.jsonl");
    let sub_file = home.join(".claude/projects/proj-a/sess-1/subagents/agent-1.jsonl");
    write_bytes(&main_file, b"{\"role\":\"user\",\"text\":\"main\"}\n");
    write_bytes(&sub_file, b"{\"role\":\"assistant\",\"text\":\"sub\"}\n");
    let now = fs::metadata(&sub_file).unwrap().modified().unwrap() + Duration::from_secs(120);

    let trashed = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Claude,
        "../sess-1:bad/name",
        &[main_file.clone(), sub_file.clone()],
        now,
    )
    .unwrap();
    assert!(!main_file.exists());
    assert!(!sub_file.exists());
    let expected_claude_trash =
        dunce::canonicalize(data.join(user_files::SESSION_TRASH_DIR).join("claude")).unwrap();
    assert!(trashed.entry_dir.starts_with(&expected_claude_trash));
    assert_eq!(
        trashed.manifest_path,
        trashed
            .entry_dir
            .join(user_files::SESSION_TRASH_MANIFEST_NAME)
    );
    assert_eq!(
        trashed.manifest.status,
        user_files::SessionTrashStatus::Ready
    );
    assert_eq!(trashed.manifest.planned_count, 2);
    assert_eq!(trashed.manifest.items.len(), 2);
    assert_eq!(trashed.manifest.source, "claude");
    assert_eq!(trashed.manifest.session_id, "../sess-1:bad/name");

    // 列表与读取清单一致
    let listed = user_files::list_trashed_sessions(&data).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].entry_dir, trashed.entry_dir);
    let loaded = user_files::read_trash_manifest(&data, &trashed.entry_dir).unwrap();
    assert_eq!(loaded.manifest, trashed.manifest);

    // 同秒同 session_id 二次移入其它文件不碰撞覆写
    let other_file = home.join(".claude/projects/proj-a/sess-1-dup.jsonl");
    write_bytes(&other_file, b"{\"dup\":true}\n");
    let trashed_second = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Claude,
        "../sess-1:bad/name",
        std::slice::from_ref(&other_file),
        now,
    )
    .unwrap();
    assert_ne!(trashed_second.entry_dir, trashed.entry_dir);
    assert_eq!(user_files::list_trashed_sessions(&data).unwrap().len(), 2);

    // 恢复第一条后，原文件完整回位、该回收站条目清空，第二条不受影响
    let restored = user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap();
    assert_eq!(restored.source, Source::Claude);
    assert_eq!(restored.restored_paths.len(), 2);
    assert_eq!(
        fs::read(&main_file).unwrap(),
        b"{\"role\":\"user\",\"text\":\"main\"}\n"
    );
    assert_eq!(
        fs::read(&sub_file).unwrap(),
        b"{\"role\":\"assistant\",\"text\":\"sub\"}\n"
    );
    assert!(!trashed.entry_dir.exists());
    assert_eq!(user_files::list_trashed_sessions(&data).unwrap().len(), 1);

    // 2. 目录型 Grok 会话移入回收站与恢复
    let grok_dir = home.join(".grok/sessions/grok-sess-9");
    write_bytes(&grok_dir.join("events.jsonl"), b"{\"e\":1}\n");
    write_bytes(&grok_dir.join("summary.json"), b"{\"ok\":true}");
    let grok_now = fs::metadata(&grok_dir).unwrap().modified().unwrap() + Duration::from_secs(120);
    let trashed_dir = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Grok,
        "grok-sess-9",
        std::slice::from_ref(&grok_dir),
        grok_now,
    )
    .unwrap();
    assert!(!grok_dir.exists());
    assert_eq!(
        trashed_dir.manifest.items[0].kind,
        user_files::TrashedItemKind::Directory
    );
    user_files::restore_session_from_trash(&env, &data, &trashed_dir.entry_dir).unwrap();
    assert_eq!(
        fs::read(grok_dir.join("events.jsonl")).unwrap(),
        b"{\"e\":1}\n"
    );
    assert_eq!(
        fs::read(grok_dir.join("summary.json")).unwrap(),
        b"{\"ok\":true}"
    );
}

#[test]
fn move_to_trash_rejects_active_write_locked_and_db_with_zero_modification() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);

    // 60 秒内活跃写入拒绝
    let active = home.join(".claude/projects/p1/active.jsonl");
    write_bytes(&active, b"live-bytes\n");
    let recent_now = fs::metadata(&active).unwrap().modified().unwrap() + Duration::from_secs(15);
    let err = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Claude,
        "active",
        std::slice::from_ref(&active),
        recent_now,
    )
    .unwrap_err();
    assert!(err.contains("活跃写入"), "{err}");
    assert_eq!(fs::read(&active).unwrap(), b"live-bytes\n");
    assert!(user_files::list_trashed_sessions(&data).unwrap().is_empty());

    // Codex 持锁拒绝
    let codex_file = home.join(".codex/sessions/2026/locked.jsonl");
    write_bytes(&codex_file, b"codex-bytes\n");
    write_bytes(&home.join(".codex/thread-writer-locks/w.lock"), b"1");
    let old_now = fs::metadata(&codex_file).unwrap().modified().unwrap() + Duration::from_secs(120);
    let err = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Codex,
        "locked",
        std::slice::from_ref(&codex_file),
        old_now,
    )
    .unwrap_err();
    assert!(err.contains("锁"), "{err}");
    assert_eq!(fs::read(&codex_file).unwrap(), b"codex-bytes\n");
    assert!(user_files::list_trashed_sessions(&data).unwrap().is_empty());

    // 第三方数据库路径拒绝
    let opencode_db = home.join(".local/share/opencode/opencode.db");
    write_bytes(&opencode_db, b"SQLite format 3\0keep");
    let err = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Opencode,
        "oc-1",
        std::slice::from_ref(&opencode_db),
        old_now,
    )
    .unwrap_err();
    assert!(err.contains("数据库") || err.contains("只读"), "{err}");
    assert_eq!(fs::read(&opencode_db).unwrap(), b"SQLite format 3\0keep");
    assert!(user_files::list_trashed_sessions(&data).unwrap().is_empty());
}

#[test]
fn move_to_trash_rolls_back_all_moved_files_on_mid_move_failure_and_allows_clean_retry() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);

    let f1 = home.join(".claude/projects/p1/s-multi-1.jsonl");
    let f2 = home.join(".claude/projects/p1/s-multi-2.jsonl");
    let f3 = home.join(".claude/projects/p1/s-multi-3.jsonl");
    write_bytes(&f1, b"file-1\n");
    write_bytes(&f2, b"file-2\n");
    write_bytes(&f3, b"file-3\n");
    let now = fs::metadata(&f3).unwrap().modified().unwrap() + Duration::from_secs(120);

    let mut step = 0usize;
    let mut observed_progressive_manifest = None;
    let err = user_files::move_session_to_trash_with_mover(
        &env,
        &data,
        Source::Claude,
        "s-multi",
        &[f1.clone(), f2.clone(), f3.clone()],
        now,
        |src, dst| {
            step += 1;
            if step == 3 {
                // 在第 3 步失败瞬间，检查磁盘上渐进式 session.json 已准确记录前 2 个文件
                let entry_dir = dst.parent().unwrap().parent().unwrap();
                let manifest_raw =
                    fs::read_to_string(entry_dir.join(user_files::SESSION_TRASH_MANIFEST_NAME))
                        .unwrap();
                let manifest: user_files::SessionTrashManifest =
                    serde_json::from_str(&manifest_raw).unwrap();
                observed_progressive_manifest = Some(manifest);
                return Err("模拟第 3 个文件移动 I/O 失败".to_string());
            }
            fs::rename(src, dst).map_err(|e| e.to_string())
        },
    )
    .unwrap_err();

    let progressive = observed_progressive_manifest.expect("应已写出渐进式清单");
    assert_eq!(progressive.status, user_files::SessionTrashStatus::Moving);
    assert_eq!(progressive.items.len(), 2);
    assert!(err.contains("模拟第 3 个文件移动 I/O 失败"), "{err}");
    assert!(err.contains("回滚"), "{err}");

    // 全部 3 个原文件必须完整回滚至原位、字节零改动，且回收站不留空条目
    assert_eq!(fs::read(&f1).unwrap(), b"file-1\n");
    assert_eq!(fs::read(&f2).unwrap(), b"file-2\n");
    assert_eq!(fs::read(&f3).unwrap(), b"file-3\n");
    assert!(user_files::list_trashed_sessions(&data).unwrap().is_empty());

    // 重试移入与恢复必须 cleanly 成功
    let trashed = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Claude,
        "s-multi",
        &[f1.clone(), f2.clone(), f3.clone()],
        now,
    )
    .unwrap();
    assert_eq!(trashed.manifest.items.len(), 3);
    user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap();
    assert_eq!(fs::read(&f1).unwrap(), b"file-1\n");
    assert_eq!(fs::read(&f2).unwrap(), b"file-2\n");
    assert_eq!(fs::read(&f3).unwrap(), b"file-3\n");
}

#[test]
fn partial_rollback_crash_manifest_and_restore_no_replace_stay_recoverable() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);

    // 场景 A：第 2 个文件移入失败且第 1 个文件回滚也失败 -> 必须保留 PartialRollback 清单供后续恢复
    let f1 = home.join(".claude/projects/p-part/a.jsonl");
    let f2 = home.join(".claude/projects/p-part/b.jsonl");
    write_bytes(&f1, b"alpha\n");
    write_bytes(&f2, b"beta\n");
    let now = fs::metadata(&f2).unwrap().modified().unwrap() + Duration::from_secs(120);

    let mut calls = 0usize;
    let err = user_files::move_session_to_trash_with_mover(
        &env,
        &data,
        Source::Claude,
        "s-partial",
        &[f1.clone(), f2.clone()],
        now,
        |src, dst| {
            calls += 1;
            match calls {
                1 => fs::rename(src, dst).map_err(|e| e.to_string()),
                2 => Err("模拟第 2 项移入失败".to_string()),
                _ => Err("模拟回滚写回失败".to_string()),
            }
        },
    )
    .unwrap_err();
    assert!(err.contains("模拟第 2 项移入失败"), "{err}");
    assert!(err.contains("模拟回滚写回失败"), "{err}");
    assert_eq!(fs::read(&f2).unwrap(), b"beta\n");
    assert!(!f1.exists());

    let remaining = user_files::list_trashed_sessions(&data).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(
        remaining[0].manifest.status,
        user_files::SessionTrashStatus::PartialRollback
    );
    assert_eq!(remaining[0].manifest.items.len(), 1);

    // 故障解除后可通过恢复原语救回 f1，且不动 f2
    user_files::restore_session_from_trash(&env, &data, &remaining[0].entry_dir).unwrap();
    assert_eq!(fs::read(&f1).unwrap(), b"alpha\n");
    assert_eq!(fs::read(&f2).unwrap(), b"beta\n");
    assert!(user_files::list_trashed_sessions(&data).unwrap().is_empty());

    // 场景 B：恢复拒绝覆盖已存在原件（no-replace），以及恢复中途失败自动回滚到回收站
    let trashed = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Claude,
        "s-restore-guard",
        &[f1.clone(), f2.clone()],
        now,
    )
    .unwrap();
    write_bytes(&f2, b"new-user-file\n");
    let err = user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap_err();
    assert!(err.contains("已存在"), "{err}");
    assert_eq!(fs::read(&f2).unwrap(), b"new-user-file\n");
    assert!(!f1.exists(), "前置校验拒绝后不得移动任何文件");
    assert_eq!(user_files::list_trashed_sessions(&data).unwrap().len(), 1);

    // 清掉阻挡文件后，模拟恢复第 2 项失败 -> 第 1 项回滚回回收站，再次正常恢复成功
    fs::remove_file(&f2).unwrap();
    let mut restore_step = 0usize;
    let err = user_files::restore_session_from_trash_with_mover(
        &env,
        &data,
        &trashed.entry_dir,
        |src, dst| {
            restore_step += 1;
            if restore_step == 2 {
                return Err("模拟恢复第 2 项失败".to_string());
            }
            fs::rename(src, dst).map_err(|e| e.to_string())
        },
    )
    .unwrap_err();
    assert!(err.contains("模拟恢复第 2 项失败"), "{err}");
    assert!(!f1.exists(), "恢复中途失败后已恢复的第 1 项应回滚回回收站");
    assert!(!f2.exists());
    let after_rollback = user_files::read_trash_manifest(&data, &trashed.entry_dir).unwrap();
    assert_eq!(after_rollback.manifest.items.len(), 2);

    // 篡改清单原路径指向越界路径时拒绝恢复
    let mut tampered = after_rollback.manifest.clone();
    tampered.items[0].original_path = tmp
        .path()
        .join("outside-target.jsonl")
        .to_string_lossy()
        .into_owned();
    fs::write(
        &trashed.manifest_path,
        serde_json::to_string_pretty(&tampered).unwrap(),
    )
    .unwrap();
    let err = user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap_err();
    assert!(err.contains("受信任"), "{err}");
    assert!(!tmp.path().join("outside-target.jsonl").exists());

    // 还原有效清单并正常完成恢复；并额外验证崩溃遗留的 Moving 状态清单也可直接恢复
    let mut crash_manifest = after_rollback.manifest.clone();
    crash_manifest.status = user_files::SessionTrashStatus::Moving;
    fs::write(
        &trashed.manifest_path,
        serde_json::to_string_pretty(&crash_manifest).unwrap(),
    )
    .unwrap();
    user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap();
    assert_eq!(fs::read(&f1).unwrap(), b"alpha\n");
    assert_eq!(fs::read(&f2).unwrap(), b"beta\n");
}

#[test]
fn controlled_session_base_contains_no_permanent_delete_path_for_user_session_files() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let module_files = [
        "src/user_files/session_trust.rs",
        "src/user_files/session_locks.rs",
        "src/user_files/session_create.rs",
        "src/user_files/session_trash.rs",
        "src/user_files/session_trash_manifest.rs",
    ];
    let loaded: Vec<(&str, String)> = module_files
        .iter()
        .map(|rel| (*rel, fs::read_to_string(manifest_dir.join(rel)).unwrap()))
        .collect();

    for (name, src) in &loaded {
        for line in src.lines() {
            let code = line.split("//").next().unwrap_or("");
            assert!(
                !code.contains("remove_dir_all"),
                "{name} 不得调用 remove_dir_all：{line}"
            );
            assert!(
                !code.contains("pub fn delete")
                    && !code.contains("pub fn purge")
                    && !code.contains("pub fn empty_trash")
                    && !code.contains("pub fn remove_session"),
                "{name} 不得暴露永久删除用户会话的入口：{line}"
            );
        }
    }

    // 除 session_trash_manifest.rs 清理已清空的 session.json 外，其它受控底座模块严禁任何删除调用
    for (name, src) in &loaded[..4] {
        for line in src.lines() {
            let code = line.split("//").next().unwrap_or("");
            assert!(!code.contains("remove_file"), "{name}: {line}");
            assert!(!code.contains("remove_dir"), "{name}: {line}");
        }
    }

    // session_trash_manifest.rs 仅允许一处 remove_file（在验证 files/ 为空后清理自建 session.json）
    let manifest_src = &loaded[4].1;
    let remove_file_lines: Vec<_> = manifest_src
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or("");
            code.contains("remove_file")
        })
        .collect();
    assert_eq!(
        remove_file_lines.len(),
        1,
        "session_trash_manifest.rs 仅允许一处 remove_file（清理已清空的 session.json 清单），实际：{remove_file_lines:?}"
    );
    assert!(
        remove_file_lines[0].1.contains("manifest_path"),
        "唯一的 remove_file 必须只针对 manifest_path：{remove_file_lines:?}"
    );
}

#[cfg(unix)]
#[test]
fn restore_rejects_symlink_planted_inside_trashed_directory() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    let env = ScanEnv::new(&home);

    let grok_dir = home.join(".grok/sessions/grok-planted");
    write_bytes(&grok_dir.join("events.jsonl"), b"{}\n");
    let now = fs::metadata(&grok_dir).unwrap().modified().unwrap() + Duration::from_secs(120);
    let trashed = user_files::move_session_to_trash(
        &env,
        &data,
        Source::Grok,
        "grok-planted",
        std::slice::from_ref(&grok_dir),
        now,
    )
    .unwrap();

    // 在回收站目录内人工植入外部符号链接，恢复原语必须显式拒绝
    let outside = tmp.path().join("outside-secret.txt");
    write_bytes(&outside, b"secret");
    let trashed_dir_path = trashed
        .entry_dir
        .join(&trashed.manifest.items[0].trash_rel_path);
    symlink(&outside, trashed_dir_path.join("planted.link")).unwrap();

    let err = user_files::restore_session_from_trash(&env, &data, &trashed.entry_dir).unwrap_err();
    assert!(err.contains("符号链接"), "{err}");
    assert!(!grok_dir.exists());
    assert_eq!(fs::read(&outside).unwrap(), b"secret");
}

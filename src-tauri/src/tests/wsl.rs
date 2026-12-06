use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::domain::Source;
use crate::ingest;
use crate::store;
use crate::test_support::*;
use crate::wsl;

fn write_dir(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
}

#[test]
fn wsl_share_roots_list_distro_user_homes_and_skip_missing_shares() {
    let temp = tempfile::tempdir().unwrap();
    let share = temp.path().join("wsl.localhost");
    write_dir(&share.join("Ubuntu/home/alice"));
    write_dir(&share.join("Ubuntu/home/bob"));
    write_dir(&share.join("Debian/home/carol"));
    write_dir(&share.join("docker-desktop/home"));
    std::fs::write(share.join("Ubuntu/home/alice/.keep"), b"").unwrap();

    let missing = temp.path().join("wsl$");
    let homes = wsl::homes_from_share_roots(&[share.clone(), missing]);
    let mut names: Vec<String> = homes
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["alice", "bob", "carol"]);
    assert!(homes.iter().all(|path| path.ends_with("home/alice")
        || path.ends_with("home/bob")
        || path.ends_with("home/carol")));
}

#[test]
fn source_scan_dirs_append_wsl_homes_unless_path_is_overridden() {
    let temp = tempfile::tempdir().unwrap();
    let windows_home = temp.path().join("win-home");
    let wsl_home = temp.path().join("wsl-home");
    write_dir(&windows_home);
    write_dir(&wsl_home.join(".codex/sessions"));

    wsl::with_extra_scan_homes(vec![wsl_home.clone()], || {
        let dirs = ingest::source_scan_dirs_with(
            &ingest::PathOverrides::new(),
            &windows_home,
            Source::Codex,
        );
        assert!(dirs.contains(&windows_home.join(".codex/sessions")));
        assert!(dirs.contains(&wsl_home.join(".codex/sessions")));
        assert!(dirs.contains(&wsl_home.join(".codex/archived_sessions")));

        let claude = ingest::source_scan_dirs_with(
            &ingest::PathOverrides::new(),
            &windows_home,
            Source::Claude,
        );
        assert!(claude.contains(&wsl_home.join(".claude/projects")));
        assert!(claude.contains(&wsl_home.join(".config/claude/projects")));

        let overridden =
            ingest::PathOverrides::from([("CODEX_HOME", vec![windows_home.join("custom-codex")])]);
        assert_eq!(
            ingest::source_scan_dirs_with(&overridden, &windows_home, Source::Codex),
            vec![
                windows_home.join("custom-codex/sessions"),
                windows_home.join("custom-codex/archived_sessions"),
            ]
        );
    });
}

#[test]
fn missing_share_with_timeout_returns_empty() {
    let missing = PathBuf::from("/definitely-missing-wsl-share");
    let homes = wsl::homes_from_share_roots_timed(&[missing], Some(Duration::from_millis(50)));
    assert!(homes.is_empty());
}

#[test]
fn plaintext_sources_project_wsl_homes_unless_overridden() {
    let temp = tempfile::tempdir().unwrap();
    let windows_home = temp.path().join("win-home");
    let wsl_home = temp.path().join("wsl-home");
    write_dir(&windows_home);
    write_dir(&wsl_home.join(".continue/sessions"));
    write_dir(&wsl_home.join(".kiro/sessions"));
    write_dir(&wsl_home.join(".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks"));
    write_dir(&wsl_home.join(".config/Code/User/globalStorage/emptyWindowChatSessions"));
    let workspace = wsl_home.join(".config/Code/User/workspaceStorage/hash1/chatSessions");
    write_dir(&workspace);

    wsl::with_extra_scan_homes(vec![wsl_home.clone()], || {
        let none = ingest::PathOverrides::new();
        let cline = ingest::source_scan_dirs_with(&none, &windows_home, Source::ClineIde);
        assert!(cline.contains(
            &wsl_home.join(".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks")
        ));
        let continue_dirs =
            ingest::source_scan_dirs_with(&none, &windows_home, Source::ContinueDev);
        assert!(continue_dirs.contains(&wsl_home.join(".continue/sessions")));
        let kiro = ingest::source_scan_dirs_with(&none, &windows_home, Source::Kiro);
        assert!(kiro.contains(&wsl_home.join(".kiro/sessions")));
        let copilot = ingest::source_scan_dirs_with(&none, &windows_home, Source::CopilotChat);
        assert!(copilot
            .contains(&wsl_home.join(".config/Code/User/globalStorage/emptyWindowChatSessions")));
        assert!(copilot.contains(&workspace));

        let overridden = ingest::PathOverrides::from([
            (
                "CLINE_IDE_TASKS_DIR",
                vec![windows_home.join("custom-cline")],
            ),
            (
                "CONTINUE_GLOBAL_DIR",
                vec![windows_home.join("custom-continue")],
            ),
            (
                "COPILOT_CHAT_DIR",
                vec![windows_home.join("custom-copilot")],
            ),
            ("KIRO_HOME", vec![windows_home.join("custom-kiro")]),
        ]);
        assert_eq!(
            ingest::source_scan_dirs_with(&overridden, &windows_home, Source::ClineIde),
            vec![windows_home.join("custom-cline")]
        );
        assert_eq!(
            ingest::source_scan_dirs_with(&overridden, &windows_home, Source::ContinueDev),
            vec![windows_home.join("custom-continue/sessions")]
        );
        assert_eq!(
            ingest::source_scan_dirs_with(&overridden, &windows_home, Source::CopilotChat),
            vec![windows_home.join("custom-copilot")]
        );
        assert_eq!(
            ingest::source_scan_dirs_with(&overridden, &windows_home, Source::Kiro),
            vec![windows_home.join("custom-kiro/sessions")]
        );
        for source in [
            Source::ClineIde,
            Source::ContinueDev,
            Source::CopilotChat,
            Source::Kiro,
        ] {
            assert!(
                ingest::source_scan_dirs_with(&overridden, &windows_home, source)
                    .iter()
                    .all(|path| !path.starts_with(&wsl_home)),
                "{source:?} 覆盖后不应再扫 WSL"
            );
        }
    });
}

#[test]
fn extra_scan_homes_are_empty_without_injected_wsl_layout() {
    assert!(wsl::extra_scan_homes().is_empty());
}

#[test]
fn ingest_and_diagnostics_see_wsl_jsonl_when_extra_scan_homes_are_injected() {
    let temp = tempfile::tempdir().unwrap();
    let windows_home = temp.path().join("win-home");
    let wsl_home = temp.path().join("wsl-home");
    write_dir(&windows_home);
    let session_dir = wsl_home.join(".codex").join("sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("one.jsonl"), fixture("codex.jsonl")).unwrap();

    wsl::with_extra_scan_homes(vec![wsl_home.clone()], || {
        let conn = store::open_memory().unwrap();
        let overrides = ingest::PathOverrides::new();
        let report = ingest::ingest_all_with_overrides(&conn, &windows_home, &overrides).unwrap();
        let records = store::load_all(&conn).unwrap();
        assert_eq!(report.files_parsed, 1);
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|record| record.source == Source::Codex));
        assert_eq!(
            records
                .iter()
                .map(|record| record.total_tokens)
                .sum::<i64>(),
            19113
        );

        let diagnostics =
            ingest::source_diagnostics_with(&conn, &windows_home, &overrides).unwrap();
        let codex = diagnostics
            .iter()
            .find(|row| row.source == "codex")
            .expect("codex diagnostic");
        assert!(codex.detected, "WSL 家目录里的 Codex 会话应标成已检测到");

        let watched = ingest::watched_usage_paths(&windows_home, &overrides).unwrap();
        assert!(
            watched.iter().any(|path| path.ends_with("one.jsonl")),
            "托盘 stale 检查应看见 WSL 下的用量文件：{watched:?}"
        );
    });
}

#[test]
fn cursor_agent_conversation_roots_also_cover_wsl_homes() {
    let temp = tempfile::tempdir().unwrap();
    let windows_home = temp.path().join("win-home");
    let wsl_home = temp.path().join("wsl-home");
    write_dir(&windows_home);
    write_dir(&wsl_home.join(".cursor/projects"));

    wsl::with_extra_scan_homes(vec![wsl_home.clone()], || {
        let roots = crate::conversation::catalog_roots(
            &ingest::PathOverrides::new(),
            &windows_home,
            Source::CursorAgent,
        );
        assert_eq!(
            roots,
            vec![
                windows_home.join(".cursor/projects"),
                wsl_home.join(".cursor/projects"),
            ]
        );
    });
}

#[test]
fn running_distros_are_cached_for_thirty_seconds_including_failure() {
    let now = std::time::Instant::now();
    let ttl = Duration::from_secs(30);
    let mut calls = 0;
    let mut cache = None;
    let first = wsl::cached_running_distros(&mut cache, now, ttl, || {
        calls += 1;
        Ok(vec!["Ubuntu".to_string()])
    });
    let second =
        wsl::cached_running_distros(&mut cache, now + Duration::from_secs(29), ttl, || {
            calls += 1;
            Err(())
        });
    assert_eq!(calls, 1);
    assert_eq!(first.unwrap(), second.unwrap());

    let mut cache = None;
    let failed = wsl::cached_running_distros(&mut cache, now, ttl, || Err(()));
    let still = wsl::cached_running_distros(&mut cache, now + Duration::from_secs(29), ttl, || {
        Ok(vec!["Ubuntu".to_string()])
    });
    assert!(failed.is_err());
    assert!(still.is_err());
    let refreshed =
        wsl::cached_running_distros(&mut cache, now + Duration::from_secs(30), ttl, || {
            Ok(vec!["Debian".to_string()])
        });
    assert_eq!(refreshed.unwrap(), vec!["Debian".to_string()]);
}

#[test]
fn running_distro_filter_lists_only_that_home_and_fail_closed_reads_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let share = temp.path().join("wsl.localhost");
    write_dir(&share.join("Ubuntu/home/alice"));
    write_dir(&share.join("Debian/home/carol"));
    write_dir(&share.join("Ubuntu-22.04/home/dave"));

    let _ = wsl::take_read_dir_paths();
    let homes = wsl::homes_when_running_known(
        std::slice::from_ref(&share),
        Ok(vec!["Ubuntu".to_string(), "Ubuntu-22.04".to_string()]),
        None,
    );
    let mut names: Vec<String> = homes
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["alice", "dave"]);
    let logged = wsl::take_read_dir_paths();
    assert!(logged.iter().any(|path| path.ends_with("Ubuntu/home")));
    assert!(logged
        .iter()
        .any(|path| path.ends_with("Ubuntu-22.04/home")));
    assert!(logged.iter().all(|path| path != &share));
    assert!(logged.iter().all(|path| !path.ends_with("Debian/home")));

    let _ = wsl::take_read_dir_paths();
    assert!(wsl::homes_when_running_known(std::slice::from_ref(&share), Err(()), None).is_empty());
    assert!(
        wsl::homes_when_running_known(std::slice::from_ref(&share), Ok(vec![]), None).is_empty()
    );
    assert!(wsl::homes_when_running_known(
        &[share],
        Ok(vec![
            String::new(),
            ".".to_string(),
            "..".to_string(),
            "a/b".to_string(),
            r"a\b".to_string()
        ]),
        None,
    )
    .is_empty());
    assert!(wsl::take_read_dir_paths().is_empty());
}

#[test]
fn wsl_list_decodes_utf16le_and_utf8() {
    let mut utf16 = Vec::new();
    for unit in "Ubuntu\nDebian".encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    assert_eq!(
        wsl::decode_wsl_list(&utf16).unwrap(),
        vec!["Ubuntu".to_string(), "Debian".to_string()]
    );
    let mut bom = vec![0xFF, 0xFE];
    bom.extend(utf16);
    assert_eq!(
        wsl::decode_wsl_list(&bom).unwrap(),
        vec!["Ubuntu".to_string(), "Debian".to_string()]
    );
    assert_eq!(
        wsl::decode_wsl_list(b"Ubuntu\n\nDebian\n").unwrap(),
        vec!["Ubuntu".to_string(), "Debian".to_string()]
    );
    assert!(wsl::decode_wsl_list(b"").unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn command_timeout_kills_a_slow_process_without_waiting_it_out() {
    let started = std::time::Instant::now();
    let mut sleep = std::process::Command::new("/bin/sleep");
    sleep.arg("5");
    let timed_out = wsl::command_output_with_timeout(sleep, Duration::from_millis(200));
    assert!(timed_out.is_err(), "{timed_out:?}");
    assert!(started.elapsed() < Duration::from_secs(2));

    let mut echo = std::process::Command::new("/bin/echo");
    echo.arg("hi");
    let echoed = wsl::command_output_with_timeout(echo, Duration::from_secs(2)).unwrap();
    assert!(echoed.status.success());
    assert!(String::from_utf8_lossy(&echoed.stdout).contains("hi"));
}

#[test]
fn wsl_unc_share_candidates_are_windows_only() {
    let roots = wsl::unc_share_candidates();
    if cfg!(windows) {
        assert!(roots
            .iter()
            .any(|path| path == &PathBuf::from(r"\\wsl.localhost")));
        assert!(roots.iter().any(|path| path == &PathBuf::from(r"\\wsl$")));
    } else {
        assert!(roots.is_empty());
    }
}

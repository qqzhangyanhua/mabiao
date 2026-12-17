use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use base64::Engine as _;

use crate::domain::{CodexProviderResolutionStatus, Source, TerminalPlatform, TerminalPrefs};
use crate::scan_paths::ScanEnv;
use crate::terminal::{
    build_launch_spec, build_resume_plan, detect_terminals, detect_wsl_target, load_prefs,
    open_session_in_terminal_with, prefs_view, quote_posix, quote_powershell,
    read_codex_config_summary, read_rollout_model_provider, resolve_session_resume_with_env,
    resolve_terminal, save_prefs, SessionResumeTarget, TerminalExecutor, TerminalLaunchSpec,
    TerminalProbe, WslTarget,
};

struct RecordingExecutor {
    launched: Mutex<Vec<TerminalLaunchSpec>>,
}

impl RecordingExecutor {
    fn new() -> Self {
        Self {
            launched: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<TerminalLaunchSpec> {
        self.launched.lock().expect("recording executor").clone()
    }
}

impl TerminalExecutor for RecordingExecutor {
    fn spawn(&self, spec: &TerminalLaunchSpec) -> Result<(), String> {
        self.launched
            .lock()
            .expect("recording executor")
            .push(spec.clone());
        Ok(())
    }
}

fn decode_ps_encoded(encoded: &str) -> String {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .expect("valid base64");
    let (chunks, remainder) = bytes.as_chunks::<2>();
    assert!(remainder.is_empty());
    let units: Vec<u16> = chunks
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    String::from_utf16(&units)
        .expect("valid utf16le")
        .trim_end()
        .to_string()
}

struct FakeProbe {
    bundles: BTreeMap<String, PathBuf>,
    binaries: BTreeMap<String, PathBuf>,
}

impl FakeProbe {
    fn empty() -> Self {
        Self {
            bundles: BTreeMap::new(),
            binaries: BTreeMap::new(),
        }
    }

    fn with_bundle(mut self, name: &str, path: &str) -> Self {
        self.bundles.insert(name.to_string(), PathBuf::from(path));
        self
    }

    fn with_binary(mut self, name: &str, path: &str) -> Self {
        self.binaries.insert(name.to_string(), PathBuf::from(path));
        self
    }
}

impl TerminalProbe for FakeProbe {
    fn app_bundle_path(&self, bundle_names: &[&str]) -> Option<PathBuf> {
        bundle_names
            .iter()
            .find_map(|name| self.bundles.get(*name).cloned())
    }

    fn find_binary(&self, candidates: &[&str]) -> Option<PathBuf> {
        candidates
            .iter()
            .find_map(|name| self.binaries.get(*name).cloned())
    }
}

#[test]
fn terminal_prefs_roundtrip_and_rejects_unknown_terminal() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("terminal_prefs.json");

    assert_eq!(load_prefs(&path), TerminalPrefs::default());

    let saved = save_prefs(&path, TerminalPlatform::Macos, Some("iterm2")).expect("save iterm2");
    assert_eq!(saved.preferred_terminal.as_deref(), Some("iterm2"));
    assert_eq!(load_prefs(&path), saved);

    let reset = save_prefs(&path, TerminalPlatform::Macos, None).expect("reset to auto");
    assert_eq!(reset.preferred_terminal, None);
    assert_eq!(load_prefs(&path), reset);

    let blank = save_prefs(&path, TerminalPlatform::Macos, Some("   ")).expect("blank -> auto");
    assert_eq!(blank.preferred_terminal, None);

    let err = save_prefs(&path, TerminalPlatform::Macos, Some("windows_terminal"))
        .expect_err("windows terminal must be rejected on macos");
    assert!(err.contains("未知") || err.contains("不支持"), "{err}");
}

#[test]
fn detects_required_terminals_per_platform_via_injectable_probe() {
    let mac_probe = FakeProbe::empty()
        .with_bundle("Terminal", "/System/Applications/Utilities/Terminal.app")
        .with_bundle("iTerm", "/Applications/iTerm.app")
        .with_bundle("Warp", "/Applications/Warp.app");
    let mac = detect_terminals(TerminalPlatform::Macos, &mac_probe);
    let mac_ids: Vec<&str> = mac.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        mac_ids,
        vec![
            "terminal",
            "iterm2",
            "ghostty",
            "warp",
            "wezterm",
            "kitty",
            "alacritty"
        ]
    );
    assert!(mac.iter().find(|t| t.id == "iterm2").unwrap().available);
    assert!(!mac.iter().find(|t| t.id == "ghostty").unwrap().available);
    assert!(
        mac.iter()
            .find(|t| t.id == "warp")
            .unwrap()
            .manual_paste_required
    );

    let win_probe = FakeProbe::empty()
        .with_binary(
            "wt.exe",
            r"C:\Users\dev\AppData\Local\Microsoft\WindowsApps\wt.exe",
        )
        .with_binary("cmd.exe", r"C:\Windows\System32\cmd.exe");
    let win = detect_terminals(TerminalPlatform::Windows, &win_probe);
    let win_ids: Vec<&str> = win.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(win_ids, vec!["windows_terminal", "powershell", "cmd"]);
    assert!(
        win.iter()
            .find(|t| t.id == "windows_terminal")
            .unwrap()
            .available
    );
    assert!(!win.iter().find(|t| t.id == "powershell").unwrap().available);
    assert!(win.iter().find(|t| t.id == "cmd").unwrap().available);

    let linux_probe = FakeProbe::empty()
        .with_binary("kitty", "/usr/bin/kitty")
        .with_binary("xterm", "/usr/bin/xterm");
    let linux = detect_terminals(TerminalPlatform::Linux, &linux_probe);
    for expected in [
        "gnome_terminal",
        "konsole",
        "xfce4_terminal",
        "ghostty",
        "wezterm",
        "kitty",
        "alacritty",
        "foot",
        "tilix",
        "xterm",
    ] {
        assert!(
            linux.iter().any(|t| t.id == expected),
            "missing linux terminal {expected}"
        );
    }
    assert!(linux.iter().find(|t| t.id == "kitty").unwrap().available);
    assert!(!linux.iter().find(|t| t.id == "konsole").unwrap().available);
}

#[test]
fn resolves_preferred_and_auto_terminal_safely() {
    let probe = FakeProbe::empty()
        .with_bundle("Terminal", "/System/Applications/Utilities/Terminal.app")
        .with_bundle("Ghostty", "/Applications/Ghostty.app");

    let auto_view = prefs_view(&TerminalPrefs::default(), TerminalPlatform::Macos, &probe);
    assert_eq!(auto_view.preferred_terminal, None);
    assert_eq!(auto_view.effective_terminal.as_deref(), Some("terminal"));

    let chosen = TerminalPrefs {
        preferred_terminal: Some("ghostty".to_string()),
    };
    let resolved = resolve_terminal(&chosen, TerminalPlatform::Macos, &probe).expect("ghostty");
    assert_eq!(resolved.id, "ghostty");

    let missing = TerminalPrefs {
        preferred_terminal: Some("iterm2".to_string()),
    };
    let err = resolve_terminal(&missing, TerminalPlatform::Macos, &probe)
        .expect_err("unavailable preferred terminal should report clear error");
    assert!(err.contains("iTerm2"), "{err}");

    // Foreign OS preference stored on disk degrades cleanly to auto in view.
    let stale_view = prefs_view(
        &TerminalPrefs {
            preferred_terminal: Some("windows_terminal".to_string()),
        },
        TerminalPlatform::Macos,
        &probe,
    );
    assert_eq!(stale_view.preferred_terminal, None);
    assert_eq!(stale_view.effective_terminal.as_deref(), Some("terminal"));
}

#[test]
fn escapes_malicious_cwd_and_session_id_without_injection() {
    let evil_cwd = r#"/tmp/dir name; $(touch /tmp/pwn) `id` 'single' "double""#;
    let evil_id = r#"sess; rm -rf /; $(whoami) `uname` 'a' "b""#;

    let plan = build_resume_plan(
        Source::Codex,
        evil_id,
        Some(evil_cwd),
        &[],
        None,
        TerminalPlatform::Macos,
    )
    .expect("plan");

    assert_eq!(plan.argv, vec!["codex", "resume", evil_id]);
    assert_eq!(
        plan.display_command,
        format!(
            "cd {} && codex resume {}",
            quote_posix(evil_cwd),
            quote_posix(evil_id)
        )
    );
    assert!(plan.display_command.starts_with("cd '"));
    assert!(plan.display_command.contains("'\\''single'\\''"));

    // Leading dash cwd uses `cd --`.
    let dash_plan = build_resume_plan(
        Source::Claude,
        "s-1",
        Some("-weird-dir"),
        &[],
        None,
        TerminalPlatform::Linux,
    )
    .expect("dash cwd plan");
    assert_eq!(
        dash_plan.display_command,
        "cd -- -weird-dir && claude --resume s-1"
    );

    // Control chars like NUL / newline are rejected.
    assert!(build_resume_plan(
        Source::Codex,
        "ok\nevil",
        Some("/work"),
        &[],
        None,
        TerminalPlatform::Macos,
    )
    .is_err());
    assert!(build_resume_plan(
        Source::Codex,
        "ok",
        Some("/work\0evil"),
        &[],
        None,
        TerminalPlatform::Macos,
    )
    .is_err());

    // PowerShell escaping doubles single quotes and keeps metacharacters literal.
    let win_plan = build_resume_plan(
        Source::Codex,
        evil_id,
        Some(r#"C:\work\it's; $(calc) `id`"#),
        &[],
        None,
        TerminalPlatform::Windows,
    )
    .expect("win plan");
    assert_eq!(
        win_plan.display_command,
        format!(
            "Set-Location -LiteralPath {}; codex resume {}",
            quote_powershell(r#"C:\work\it's; $(calc) `id`"#),
            quote_powershell(evil_id)
        )
    );
    assert!(win_plan.display_command.contains("it''s"));

    // Copilot `--resume={id}` preserves flag attachment and safe quoting.
    let copilot = build_resume_plan(
        Source::Copilot,
        "my session; $(id)",
        None,
        &[],
        None,
        TerminalPlatform::Macos,
    )
    .expect("copilot plan");
    assert_eq!(copilot.argv, vec!["copilot", "--resume=my session; $(id)"]);
    assert_eq!(
        copilot.display_command,
        "copilot --resume='my session; $(id)'"
    );
}

#[test]
fn builds_macos_terminal_launch_specs_across_all_supported_emulators() {
    let evil_cwd = r#"/work/a b; $(id) `uname` 'q' "dq""#;
    let evil_id = r#"id; $(whoami) 'x'"#;
    let plan = build_resume_plan(
        Source::Codex,
        evil_id,
        Some(evil_cwd),
        &[],
        Some("my-relay"),
        TerminalPlatform::Macos,
    )
    .expect("mac plan");
    assert_eq!(
        plan.argv,
        vec!["codex", "-c", "model_provider=my-relay", "resume", evil_id]
    );
    assert!(plan
        .display_command
        .contains("codex -c model_provider=my-relay resume "));

    let probe = FakeProbe::empty()
        .with_bundle("Terminal", "/System/Applications/Utilities/Terminal.app")
        .with_bundle("iTerm", "/Applications/iTerm.app")
        .with_bundle("Ghostty", "/Applications/Ghostty.app")
        .with_bundle("Warp", "/Applications/Warp.app")
        .with_bundle("WezTerm", "/Applications/WezTerm.app")
        .with_bundle("kitty", "/Applications/kitty.app")
        .with_bundle("Alacritty", "/Applications/Alacritty.app");
    let executor = RecordingExecutor::new();

    for option in detect_terminals(TerminalPlatform::Macos, &probe) {
        let spec =
            build_launch_spec(&plan, TerminalPlatform::Macos, &option, &probe).expect(&option.id);
        executor.spawn(&spec).expect("record");
        match option.id.as_str() {
            "terminal" | "iterm2" => {
                assert_eq!(spec.program, "osascript");
                // Static AppleScript receives command solely as argv item after `--`.
                let sep = spec
                    .args
                    .iter()
                    .position(|a| a == "--")
                    .expect("-- separator");
                assert_eq!(spec.args[sep + 1], plan.display_command);
                for script_arg in &spec.args[..sep] {
                    assert!(!script_arg.contains(evil_id));
                    assert!(!script_arg.contains(evil_cwd));
                }
            }
            "ghostty" => {
                assert_eq!(spec.program, "open");
                assert!(spec
                    .args
                    .contains(&format!("--working-directory={evil_cwd}")));
                assert!(spec.args.contains(&"model_provider=my-relay".to_string()));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "warp" => {
                assert_eq!(spec.program, "open");
                assert!(spec.manual_paste_required);
                assert!(spec.args[0].starts_with("warp://action/new_tab?path="));
                assert!(!spec.args[0].contains(' '));
                assert!(!spec.args[0].contains(';'));
            }
            "wezterm" => {
                assert_eq!(spec.program, "open");
                assert!(spec.args.contains(&"start".to_string()));
                assert!(spec.args.contains(&format!("--cwd={evil_cwd}")));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "kitty" => {
                assert_eq!(spec.program, "open");
                assert!(spec.args.contains(&format!("--directory={evil_cwd}")));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "alacritty" => {
                assert_eq!(spec.program, "open");
                assert!(spec
                    .args
                    .contains(&format!("--working-directory={evil_cwd}")));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            other => panic!("unexpected macos terminal: {other}"),
        }
    }
    assert_eq!(executor.take().len(), 7);
}

#[test]
fn builds_windows_native_and_wsl_launch_specs() {
    // WSL UNC cwd detection
    assert_eq!(
        detect_wsl_target(
            TerminalPlatform::Windows,
            Some(r"\\wsl.localhost\Ubuntu-24.04\home\dev\my app"),
            &[],
        ),
        Some(WslTarget {
            distro: "Ubuntu-24.04".to_string(),
            linux_cwd: Some("/home/dev/my app".to_string()),
        })
    );
    // WSL rollout file + POSIX cwd detection
    assert_eq!(
        detect_wsl_target(
            TerminalPlatform::Windows,
            Some("/home/dev/repo"),
            &[r"\\wsl$\Debian\home\dev\.codex\sessions\rollout.jsonl".to_string()],
        ),
        Some(WslTarget {
            distro: "Debian".to_string(),
            linux_cwd: Some("/home/dev/repo".to_string()),
        })
    );

    let win_probe = FakeProbe::empty()
        .with_binary("wt.exe", r"C:\Apps\wt.exe")
        .with_binary("pwsh.exe", r"C:\Program Files\PowerShell\7\pwsh.exe")
        .with_binary("cmd.exe", r"C:\Windows\System32\cmd.exe");
    let win_options = detect_terminals(TerminalPlatform::Windows, &win_probe);

    // 1. Native Windows
    let native_cwd = r#"C:\work\a b; $(calc) 'it's'"#;
    let native_id = r#"id; `whoami` "q""#;
    let native_plan = build_resume_plan(
        Source::Codex,
        native_id,
        Some(native_cwd),
        &[],
        Some("openai"),
        TerminalPlatform::Windows,
    )
    .expect("native plan");
    assert!(native_plan.wsl.is_none());
    assert!(native_plan
        .display_command
        .contains("codex -c model_provider=openai resume "));

    let wt = win_options
        .iter()
        .find(|t| t.id == "windows_terminal")
        .unwrap();
    let wt_spec = build_launch_spec(&native_plan, TerminalPlatform::Windows, wt, &win_probe)
        .expect("wt native");
    assert_eq!(wt_spec.program, r"C:\Apps\wt.exe");
    let enc_idx = wt_spec
        .args
        .iter()
        .position(|a| a == "-EncodedCommand")
        .expect("wt uses -EncodedCommand");
    let wt_encoded = &wt_spec.args[enc_idx + 1];
    assert!(!wt_encoded.contains(';'));
    assert!(!wt_encoded.contains('='));
    assert_eq!(decode_ps_encoded(wt_encoded), native_plan.display_command);

    let ps = win_options.iter().find(|t| t.id == "powershell").unwrap();
    let ps_spec = build_launch_spec(&native_plan, TerminalPlatform::Windows, ps, &win_probe)
        .expect("ps native");
    assert_eq!(ps_spec.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
    assert_eq!(
        ps_spec.args,
        vec!["-NoExit", "-Command", &native_plan.display_command]
    );

    let cmd = win_options.iter().find(|t| t.id == "cmd").unwrap();
    let cmd_spec = build_launch_spec(&native_plan, TerminalPlatform::Windows, cmd, &win_probe)
        .expect("cmd native");
    assert_eq!(cmd_spec.program, r"C:\Windows\System32\cmd.exe");
    assert_eq!(cmd_spec.working_dir, Some(PathBuf::from(native_cwd)));
    let cmd_enc_idx = cmd_spec
        .args
        .iter()
        .position(|a| a == "-EncodedCommand")
        .expect("cmd uses -EncodedCommand");
    let cmd_encoded = &cmd_spec.args[cmd_enc_idx + 1];
    assert!(!cmd_encoded.contains('='), "cmd.exe treats = as delimiter");
    assert_eq!(decode_ps_encoded(cmd_encoded), native_plan.display_command);

    // 2. WSL session on Windows (with semicolon in path & session id)
    let wsl_cwd = r"\\wsl.localhost\Ubuntu\home\dev\a; $(evil)";
    let wsl_id = r#"s; `id` 'x'"#;
    let wsl_plan = build_resume_plan(
        Source::Codex,
        wsl_id,
        Some(wsl_cwd),
        &[],
        Some("relay-1"),
        TerminalPlatform::Windows,
    )
    .expect("wsl plan");
    assert_eq!(
        wsl_plan.wsl,
        Some(WslTarget {
            distro: "Ubuntu".to_string(),
            linux_cwd: Some("/home/dev/a; $(evil)".to_string()),
        })
    );
    assert!(wsl_plan
        .display_command
        .starts_with("wsl.exe -d Ubuntu --exec /bin/sh -lc "));
    assert!(wsl_plan.display_command.contains("model_provider=relay-1"));

    let wt_wsl =
        build_launch_spec(&wsl_plan, TerminalPlatform::Windows, wt, &win_probe).expect("wt wsl");
    assert!(wt_wsl.args.contains(&"wsl.exe".to_string()));
    assert!(wt_wsl.args.contains(&"Ubuntu".to_string()));
    // Semicolons in arguments passed directly to wt.exe are escaped as `\;`.
    assert!(wt_wsl.args.contains(&r"/home/dev/a\; $(evil)".to_string()));
    assert!(wt_wsl.args.contains(&r#"s\; `id` 'x'"#.to_string()));

    let ps_wsl =
        build_launch_spec(&wsl_plan, TerminalPlatform::Windows, ps, &win_probe).expect("ps wsl");
    assert_eq!(ps_wsl.args[0], "-NoExit");
    assert_eq!(ps_wsl.args[1], "-Command");
    assert!(ps_wsl.args[2].contains("wsl.exe"));
    assert!(ps_wsl.args[2].contains("model_provider=relay-1"));

    let cmd_wsl =
        build_launch_spec(&wsl_plan, TerminalPlatform::Windows, cmd, &win_probe).expect("cmd wsl");
    assert_eq!(cmd_wsl.working_dir, None);
    let idx = cmd_wsl
        .args
        .iter()
        .position(|a| a == "-EncodedCommand")
        .expect("cmd wsl encoded");
    assert_eq!(
        decode_ps_encoded(&cmd_wsl.args[idx + 1]),
        wsl_plan.display_command
    );
}

#[test]
fn builds_linux_launch_specs_without_shell_interpolation() {
    let evil_cwd = r#"/home/dev/a b; $(touch /tmp/nope) `id` 'q'"#;
    let evil_id = r#"id; $(whoami) `uname` 'x' "y""#;
    let plan = build_resume_plan(
        Source::Claude,
        evil_id,
        Some(evil_cwd),
        &[],
        None,
        TerminalPlatform::Linux,
    )
    .expect("linux plan");

    let probe = FakeProbe::empty()
        .with_binary("gnome-terminal", "/usr/bin/gnome-terminal")
        .with_binary("konsole", "/usr/bin/konsole")
        .with_binary("xfce4-terminal", "/usr/bin/xfce4-terminal")
        .with_binary("ghostty", "/usr/bin/ghostty")
        .with_binary("wezterm", "/usr/bin/wezterm")
        .with_binary("kitty", "/usr/bin/kitty")
        .with_binary("alacritty", "/usr/bin/alacritty")
        .with_binary("foot", "/usr/bin/foot")
        .with_binary("tilix", "/usr/bin/tilix")
        .with_binary("xterm", "/usr/bin/xterm");

    for option in detect_terminals(TerminalPlatform::Linux, &probe) {
        let spec =
            build_launch_spec(&plan, TerminalPlatform::Linux, &option, &probe).expect(&option.id);
        match option.id.as_str() {
            "gnome_terminal" => {
                assert!(spec
                    .args
                    .contains(&format!("--working-directory={evil_cwd}")));
                assert!(spec.args.contains(&"--".to_string()));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "konsole" => {
                assert!(spec.args.contains(&format!("--workdir={evil_cwd}")));
                assert!(spec.args.contains(&"-e".to_string()));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "xfce4_terminal" => {
                assert!(spec
                    .args
                    .contains(&format!("--working-directory={evil_cwd}")));
                assert!(spec.args.contains(&"-x".to_string()));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            "tilix" => {
                assert!(spec
                    .args
                    .contains(&format!("--working-directory={evil_cwd}")));
                let e_idx = spec.args.iter().position(|a| a == "-e").expect("-e");
                assert!(spec.args[e_idx + 1].starts_with("/bin/sh -lc '"));
            }
            "xterm" => {
                assert!(spec.args.contains(&evil_cwd.to_string()));
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
            _ => {
                assert_eq!(spec.args.last().map(String::as_str), Some(evil_id));
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn posix_quoted_resume_command_never_executes_injected_payloads_in_sh() {
    let dir = tempfile::tempdir().expect("tempdir");
    let canary = dir.path().join("pwned");
    let evil_dir = dir.path().join(format!(
        "dir; $(touch {}) `touch {}` 'q'",
        canary.display(),
        canary.display()
    ));
    std::fs::create_dir_all(&evil_dir).expect("create evil dir");
    let evil_id = format!(
        "id; $(touch {}); `touch {}` 'single' \"double\"",
        canary.display(),
        canary.display()
    );

    // Execute the exact POSIX quoting formula with harmless `pwd` + `printf` inside `/bin/sh -c`.
    let script = format!(
        "cd -- {} && printf '%s\\n' {}",
        quote_posix(&evil_dir.to_string_lossy()),
        quote_posix(&evil_id),
    );
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .output()
        .expect("run /bin/sh");
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!canary.exists(), "command injection created canary file!");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end_matches('\n'),
        evil_id
    );
}

#[test]
fn codex_provider_resolution_handles_matched_mismatched_builtin_unavailable_and_secrets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path();
    let sessions_dir = home.join(".codex/sessions/2026/08/25");
    std::fs::create_dir_all(&sessions_dir).expect("sessions dir");
    let config_path = home.join(".codex/config.toml");

    // Config contains sensitive fields that must never be leaked into errors or outputs.
    let secret_token = "sk-test-never-leak-this-secret-99999";
    std::fs::write(
        &config_path,
        format!(
            r#"
model_provider = "active-relay"

[model_providers.active-relay]
name = "Active Relay"
base_url = "https://active.example.invalid/v1"
api_key = "{secret_token}"

[model_providers.legacy-relay]
name = "Legacy Relay"
base_url = "https://legacy.example.invalid/v1"
http_headers = {{ Authorization = "Bearer {secret_token}" }}
"#
        ),
    )
    .expect("write config.toml");

    let summary = read_codex_config_summary(&config_path).expect("summary");
    assert_eq!(summary.current_provider, "active-relay");
    assert!(summary.configured_providers.contains("active-relay"));
    assert!(summary.configured_providers.contains("legacy-relay"));
    assert!(!format!("{summary:?}").contains(secret_token));

    // Malformed config.toml error must not leak secrets either.
    let broken_path = home.join(".codex/broken.toml");
    std::fs::write(
        &broken_path,
        format!("api_key = \"{secret_token}\"\n[broken"),
    )
    .expect("broken");
    let broken_err = read_codex_config_summary(&broken_path).expect_err("broken toml");
    assert!(!broken_err.contains(secret_token), "{broken_err}");

    let env = ScanEnv::new(home);
    let prefs_file = home.join("terminal_prefs.json");
    save_prefs(&prefs_file, TerminalPlatform::Macos, Some("iterm2")).expect("save prefs");
    let probe = FakeProbe::empty().with_bundle("iTerm", "/Applications/iTerm.app");

    // 1. Matched provider -> no extra `-c model_provider=...`.
    let matched_file = sessions_dir.join("matched.jsonl");
    std::fs::write(
        &matched_file,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"codex-match\",\"cwd\":\"/work/app\",\"model_provider\":\"active-relay\"}}\n",
    )
    .expect("write matched");
    assert_eq!(
        read_rollout_model_provider(&matched_file).as_deref(),
        Some("active-relay")
    );
    let matched_files = vec![matched_file.to_string_lossy().into_owned()];
    let matched_target = SessionResumeTarget {
        source: Source::Codex,
        session_id: "codex-match",
        cwd: Some("/work/app"),
        source_files: &matched_files,
    };
    let matched = resolve_session_resume_with_env(&env, matched_target, TerminalPlatform::Macos);
    assert_eq!(
        matched.dto.command.as_deref(),
        Some("cd /work/app && codex resume codex-match")
    );
    assert_eq!(
        matched.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Matched)
    );
    let exec_matched = RecordingExecutor::new();
    let launch_matched = open_session_in_terminal_with(
        &prefs_file,
        &env,
        matched_target,
        TerminalPlatform::Macos,
        &probe,
        &exec_matched,
    )
    .expect("launch matched");
    assert_eq!(launch_matched.command, matched.dto.command.unwrap());
    assert_eq!(
        exec_matched.take()[0].args.last().map(String::as_str),
        Some(launch_matched.command.as_str())
    );

    // 2. Mismatched + configured provider (also tested as compressed `.jsonl.zst`) -> appends `-c model_provider=legacy-relay` for BOTH copy and launch.
    let zst_file = sessions_dir.join("legacy.jsonl.zst");
    let raw_line = "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"codex-legacy\",\"cwd\":\"/work/app\",\"model_provider\":\"legacy-relay\"}}\n";
    let encoded = zstd::encode_all(raw_line.as_bytes(), 0).expect("zstd encode");
    std::fs::write(&zst_file, encoded).expect("write zst");
    let zst_files = vec![zst_file.to_string_lossy().into_owned()];
    let zst_target = SessionResumeTarget {
        source: Source::Codex,
        session_id: "codex-legacy",
        cwd: Some("/work/app"),
        source_files: &zst_files,
    };
    let overridden = resolve_session_resume_with_env(&env, zst_target, TerminalPlatform::Macos);
    assert_eq!(
        overridden.dto.command.as_deref(),
        Some("cd /work/app && codex -c model_provider=legacy-relay resume codex-legacy")
    );
    assert_eq!(
        overridden.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Overridden)
    );
    let exec_overridden = RecordingExecutor::new();
    let launch_overridden = open_session_in_terminal_with(
        &prefs_file,
        &env,
        zst_target,
        TerminalPlatform::Macos,
        &probe,
        &exec_overridden,
    )
    .expect("launch overridden");
    assert_eq!(launch_overridden.command, overridden.dto.command.unwrap());
    assert!(!format!("{launch_overridden:?}").contains(secret_token));

    // 3. Mismatched + built-in provider (`openai`) -> appends `-c model_provider=openai`.
    let builtin_file = sessions_dir.join("builtin.jsonl");
    std::fs::write(
        &builtin_file,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"codex-openai\",\"cwd\":\"/work/app\",\"model_provider\":\"openai\"}}\n",
    )
    .expect("write builtin");
    let builtin_files = vec![builtin_file.to_string_lossy().into_owned()];
    let builtin = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Codex,
            session_id: "codex-openai",
            cwd: Some("/work/app"),
            source_files: &builtin_files,
        },
        TerminalPlatform::Macos,
    );
    assert_eq!(
        builtin.dto.command.as_deref(),
        Some("cd /work/app && codex -c model_provider=openai resume codex-openai")
    );
    assert_eq!(
        builtin.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Overridden)
    );

    // 4. Mismatched + unavailable provider (removed from config and not built-in) -> does NOT append `-c`, reports `Unavailable`.
    let removed_file = sessions_dir.join("removed.jsonl");
    std::fs::write(
        &removed_file,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"codex-gone\",\"cwd\":\"/work/app\",\"model_provider\":\"deleted-relay\"}}\n",
    )
    .expect("write removed");
    let removed_files = vec![removed_file.to_string_lossy().into_owned()];
    let unavailable = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Codex,
            session_id: "codex-gone",
            cwd: Some("/work/app"),
            source_files: &removed_files,
        },
        TerminalPlatform::Macos,
    );
    assert_eq!(
        unavailable.dto.command.as_deref(),
        Some("cd /work/app && codex resume codex-gone")
    );
    assert_eq!(
        unavailable.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Unavailable)
    );

    // 5. Untrusted rollout path outside Codex scan roots is ignored (never read).
    let untrusted = home.join("outside.jsonl");
    std::fs::write(
        &untrusted,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"codex-untrusted\",\"cwd\":\"/work/app\",\"model_provider\":\"openai\"}}\n",
    )
    .expect("write untrusted");
    let untrusted_files = vec![untrusted.to_string_lossy().into_owned()];
    let untrusted_res = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Codex,
            session_id: "codex-untrusted",
            cwd: Some("/work/app"),
            source_files: &untrusted_files,
        },
        TerminalPlatform::Macos,
    );
    assert_eq!(untrusted_res.dto.codex_provider, None);
    assert_eq!(
        untrusted_res.dto.command.as_deref(),
        Some("cd /work/app && codex resume codex-untrusted")
    );
}

#[test]
fn codex_profile_override_and_missing_config_default_to_openai() {
    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path();
    let sessions_dir = home.join(".codex/sessions");
    std::fs::create_dir_all(&sessions_dir).expect("sessions");
    let rollout = sessions_dir.join("rollout.jsonl");
    std::fs::write(
        &rollout,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"s-prof\",\"cwd\":\"/work\",\"model_provider\":\"openai\"}}\n",
    )
    .expect("rollout");
    let files = vec![rollout.to_string_lossy().into_owned()];
    let env = ScanEnv::new(home);

    let target = SessionResumeTarget {
        source: Source::Codex,
        session_id: "s-prof",
        cwd: Some("/work"),
        source_files: &files,
    };

    // Without config.toml, default provider is `openai` -> matched, no `-c`.
    let no_cfg = resolve_session_resume_with_env(&env, target, TerminalPlatform::Linux);
    assert_eq!(
        no_cfg.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Matched)
    );
    assert_eq!(
        no_cfg.dto.command.as_deref(),
        Some("cd /work && codex resume s-prof")
    );

    // With active profile setting `model_provider = "corp"` -> overridden to `openai`.
    std::fs::write(
        home.join(".codex/config.toml"),
        r#"
profile = "work"

[profiles.work]
model_provider = "corp"

[model_providers.corp]
name = "Corp"
"#,
    )
    .expect("profile config");
    let with_profile = resolve_session_resume_with_env(&env, target, TerminalPlatform::Linux);
    assert_eq!(
        with_profile.dto.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Overridden)
    );
    assert_eq!(
        with_profile
            .dto
            .codex_provider
            .as_ref()
            .map(|p| p.current_provider.as_str()),
        Some("corp")
    );
    assert_eq!(
        with_profile.dto.command.as_deref(),
        Some("cd /work && codex -c model_provider=openai resume s-prof")
    );
}

#[test]
fn conversation_detail_resume_matches_terminal_launch_command_for_codex() {
    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path();
    let sessions_dir = home.join(".codex/sessions/2026/08/25");
    std::fs::create_dir_all(&sessions_dir).expect("sessions");
    let rollout = sessions_dir.join("rollout-2026-08-25T10-00-00-e2e-codex.jsonl");
    std::fs::write(
        &rollout,
        concat!(
            "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"e2e-codex\",\"cwd\":\"/work/my app\",\"model_provider\":\"openai\"}}\n",
            "{\"type\":\"response_item\",\"timestamp\":\"2026-08-25T10:00:01Z\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"hello\"}]}}\n",
            "{\"type\":\"response_item\",\"timestamp\":\"2026-08-25T10:00:02Z\",\"payload\":{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"hi\"}]}}\n",
        ),
    )
    .expect("write rollout");
    std::fs::write(
        home.join(".codex/config.toml"),
        "model_provider = \"relay-now\"\n\n[model_providers.relay-now]\nname = \"Relay\"\n",
    )
    .expect("write config");

    let conn = crate::store::open_memory().expect("memory db");
    crate::conversation::refresh(&conn, Source::Codex, &[home.join(".codex/sessions")])
        .expect("refresh conversations");
    let detail =
        crate::conversation::load_detail(&conn, home, "codex", "e2e-codex").expect("load detail");
    let detail_resume = detail.resume.expect("detail.resume must be populated");
    assert_eq!(
        detail_resume.codex_provider.as_ref().map(|p| p.status),
        Some(CodexProviderResolutionStatus::Overridden)
    );
    let expected_cmd = detail_resume.command.expect("command");
    assert!(
        expected_cmd.contains("codex -c model_provider=openai resume e2e-codex"),
        "{expected_cmd}"
    );

    let prefs_file = home.join("terminal_prefs.json");
    let platform = TerminalPlatform::current();
    let probe = FakeProbe::empty()
        .with_bundle("Terminal", "/System/Applications/Utilities/Terminal.app")
        .with_binary("wt.exe", r"C:\Apps\wt.exe")
        .with_binary("xterm", "/usr/bin/xterm");
    let executor = RecordingExecutor::new();
    let opened = open_session_in_terminal_with(
        &prefs_file,
        &ScanEnv::new(home),
        SessionResumeTarget {
            source: Source::Codex,
            session_id: "e2e-codex",
            cwd: Some(&detail.session.project),
            source_files: &detail.session.source_files,
        },
        platform,
        &probe,
        &executor,
    )
    .expect("open in terminal");

    assert_eq!(opened.command, expected_cmd);
    assert_eq!(executor.take().len(), 1);
}

#[test]
fn wsl_codex_session_reads_wsl_codex_config_instead_of_host_config() {
    let dir = tempfile::tempdir().expect("tempdir");
    let win_home = dir.path().join("win");
    let wsl_home = dir.path().join("wsl");
    let wsl_sessions = wsl_home.join(".codex/sessions/2026/08/25");
    std::fs::create_dir_all(win_home.join(".codex")).expect("win codex");
    std::fs::create_dir_all(&wsl_sessions).expect("wsl sessions");

    std::fs::write(
        win_home.join(".codex/config.toml"),
        "model_provider = \"win-relay\"\n\n[model_providers.win-relay]\nname = \"Win\"\n",
    )
    .expect("win config");
    std::fs::write(
        wsl_home.join(".codex/config.toml"),
        "model_provider = \"wsl-relay\"\n\n[model_providers.wsl-relay]\nname = \"WSL\"\n",
    )
    .expect("wsl config");
    let rollout = wsl_sessions.join("rollout.jsonl");
    std::fs::write(
        &rollout,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-08-25T10:00:00Z\",\"payload\":{\"id\":\"wsl-1\",\"cwd\":\"/home/dev/app\",\"model_provider\":\"openai\"}}\n",
    )
    .expect("wsl rollout");

    let env = ScanEnv::new(&win_home).with_wsl_homes([wsl_home]);
    let files = vec![rollout.to_string_lossy().into_owned()];
    let resolved =
        crate::terminal::resolve_codex_provider_for_session(&env, &files, true).expect("wsl codex");
    assert_eq!(resolved.status, CodexProviderResolutionStatus::Overridden);
    assert_eq!(resolved.rollout_provider, "openai");
    assert_eq!(resolved.current_provider, "wsl-relay");
}

#[test]
fn agy_resume_resolves_workspace_dir_from_trusted_db_and_sets_terminal_cwd() {
    use crate::test_support::{
        trajectory_workspace_hex, write_agy_conversation_db_with_trajectory, GEN_HIGH,
        STEP_SIX_TUPLE,
    };

    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path();
    let conv_dir = home.join(".gemini/antigravity-cli/conversations");
    let session_id = "agy-sess-1";

    // 双 workspace（模拟 --add-dir）：应优先取首个主工作区，并正确解码空格与中文路径、剥离尾部斜杠。
    let primary_hex = trajectory_workspace_hex(
        "file:///Users/dev/my%20app/%E9%A1%B9%E7%9B%AE/",
        Some("git@github.com:org/repo.git"),
    );
    let extra_hex = trajectory_workspace_hex("file:///Users/dev/secondary-dir", None);
    let combined_hex = format!("{primary_hex} {extra_hex}");
    let db = write_agy_conversation_db_with_trajectory(
        &conv_dir.join(format!("{session_id}.db")),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&combined_hex),
    );
    let files = vec![db.to_string_lossy().into_owned()];
    let env = ScanEnv::new(home);

    let resolved = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id,
            cwd: Some("项目"),
            source_files: &files,
        },
        TerminalPlatform::Macos,
    );
    let expected_dir = "/Users/dev/my app/项目";
    let expected_cmd = format!("cd '{expected_dir}' && agy --conversation {session_id}");
    assert_eq!(resolved.dto.command.as_deref(), Some(expected_cmd.as_str()));
    assert_eq!(
        resolved.plan.as_ref().and_then(|plan| plan.cwd.as_deref()),
        Some(expected_dir)
    );

    let prefs_file = home.join("terminal_prefs.json");
    save_prefs(&prefs_file, TerminalPlatform::Macos, Some("ghostty")).expect("save ghostty");
    let probe = FakeProbe::empty().with_bundle("Ghostty", "/Applications/Ghostty.app");
    let executor = RecordingExecutor::new();
    let opened = open_session_in_terminal_with(
        &prefs_file,
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id,
            cwd: Some("项目"),
            source_files: &files,
        },
        TerminalPlatform::Macos,
        &probe,
        &executor,
    )
    .expect("open agy in ghostty");
    assert_eq!(opened.command, expected_cmd);
    let launched = executor.take();
    assert_eq!(launched.len(), 1);
    assert!(
        launched[0]
            .args
            .contains(&format!("--working-directory={expected_dir}")),
        "Ghostty 必须切到 agy 工作区目录：{:?}",
        launched[0].args
    );

    // Windows 盘符 URI（含 %3A 与空格）以及 file://localhost 与 file://wsl.localhost UNC URI。
    let win_hex = trajectory_workspace_hex("file:///c%3A/Users/foo/my%20app/", None);
    let win_db = write_agy_conversation_db_with_trajectory(
        &conv_dir.join("agy-win.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&win_hex),
    );
    let win_files = vec![win_db.to_string_lossy().into_owned()];
    let win_resolved = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-win",
            cwd: Some("my app"),
            source_files: &win_files,
        },
        TerminalPlatform::Windows,
    );
    assert_eq!(
        win_resolved
            .plan
            .as_ref()
            .and_then(|plan| plan.cwd.as_deref()),
        Some(r"c:\Users\foo\my app")
    );
    assert_eq!(
        win_resolved.dto.command.as_deref(),
        Some("Set-Location -LiteralPath 'c:\\Users\\foo\\my app'; agy --conversation agy-win")
    );

    let localhost_hex = trajectory_workspace_hex("file://localhost/work/app/", None);
    let localhost_db = write_agy_conversation_db_with_trajectory(
        &conv_dir.join("agy-local.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&localhost_hex),
    );
    let localhost_files = vec![localhost_db.to_string_lossy().into_owned()];
    let linux_resolved = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-local",
            cwd: Some("app"),
            source_files: &localhost_files,
        },
        TerminalPlatform::Linux,
    );
    assert_eq!(
        linux_resolved.dto.command.as_deref(),
        Some("cd /work/app && agy --conversation agy-local")
    );

    let wsl_hex = trajectory_workspace_hex("file://wsl.localhost/Ubuntu/home/dev/app", None);
    let wsl_db = write_agy_conversation_db_with_trajectory(
        &conv_dir.join("agy-wsl.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&wsl_hex),
    );
    let wsl_files = vec![wsl_db.to_string_lossy().into_owned()];
    let wsl_resolved = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-wsl",
            cwd: Some("app"),
            source_files: &wsl_files,
        },
        TerminalPlatform::Windows,
    );
    assert_eq!(wsl_resolved.dto.wsl_distro.as_deref(), Some("Ubuntu"));
    assert_eq!(
        wsl_resolved.dto.command.as_deref(),
        Some(
            "wsl.exe -d Ubuntu --exec /bin/sh -lc 'cd /home/dev/app && agy --conversation agy-wsl'"
        )
    );
}

#[test]
fn agy_resume_enforces_trust_roots_and_handles_missing_or_malformed_workspace() {
    use crate::test_support::{
        trajectory_workspace_hex, write_agy_conversation_db_with_trajectory, GEN_HIGH,
        STEP_SIX_TUPLE, TRAJECTORY_EMPTY_URI, TRAJECTORY_MALFORMED,
    };

    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path();
    let env = ScanEnv::new(home);

    // 1. 不在信任根下的 .db 不得被打开，也不会误拼 `cd AI`。
    let untrusted_hex = trajectory_workspace_hex("file:///secret/dir", None);
    let untrusted_db = write_agy_conversation_db_with_trajectory(
        &home.join("outside/evil.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&untrusted_hex),
    );
    let untrusted_files = vec![untrusted_db.to_string_lossy().into_owned()];
    let untrusted = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-untrusted",
            cwd: Some("AI"),
            source_files: &untrusted_files,
        },
        TerminalPlatform::Macos,
    );
    assert_eq!(
        untrusted.dto.command.as_deref(),
        Some("agy --conversation agy-untrusted")
    );

    // 2. 信任根下的空 URI、畸形 blob 与含换行注入的 URI 均安全退化为不带 cd。
    let conv_dir = home.join(".gemini/antigravity-cli/conversations");
    let evil_uri_hex = trajectory_workspace_hex("file:///tmp/bad%0Aid", None);
    for (name, hex) in [
        ("empty", TRAJECTORY_EMPTY_URI),
        ("malformed", TRAJECTORY_MALFORMED),
        ("newline", evil_uri_hex.as_str()),
    ] {
        let db = write_agy_conversation_db_with_trajectory(
            &conv_dir.join(format!("{name}.db")),
            &[STEP_SIX_TUPLE],
            &[GEN_HIGH],
            Some(hex),
        );
        let files = vec![db.to_string_lossy().into_owned()];
        let resolved = resolve_session_resume_with_env(
            &env,
            SessionResumeTarget {
                source: Source::Agy,
                session_id: name,
                cwd: Some("AI"),
                source_files: &files,
            },
            TerminalPlatform::Macos,
        );
        assert_eq!(
            resolved.dto.command.as_deref(),
            Some(format!("agy --conversation {name}").as_str()),
            "case={name}"
        );
    }

    // 3. AGY_DATA_DIR 覆盖根同样受信任，可正常回读目录。
    let custom_root = home.join("custom-agy");
    let custom_hex = trajectory_workspace_hex("file:///work/custom-proj", None);
    let custom_db = write_agy_conversation_db_with_trajectory(
        &custom_root.join("conversations/agy-custom.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_HIGH],
        Some(&custom_hex),
    );
    let custom_env = ScanEnv::new(home).with_env_override("AGY_DATA_DIR", vec![custom_root]);
    let custom_files = vec![custom_db.to_string_lossy().into_owned()];
    let custom_resolved = resolve_session_resume_with_env(
        &custom_env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-custom",
            cwd: Some("custom-proj"),
            source_files: &custom_files,
        },
        TerminalPlatform::Linux,
    );
    assert_eq!(
        custom_resolved.dto.command.as_deref(),
        Some("cd /work/custom-proj && agy --conversation agy-custom")
    );

    // 4. 直接传入绝对 cwd 时无需回读文件即可前置 cd。
    let direct = resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source: Source::Agy,
            session_id: "agy-direct",
            cwd: Some("/work/direct"),
            source_files: &[],
        },
        TerminalPlatform::Macos,
    );
    assert_eq!(
        direct.dto.command.as_deref(),
        Some("cd /work/direct && agy --conversation agy-direct")
    );
}

use std::path::PathBuf;

use base64::Engine as _;

use crate::domain::{Source, TerminalOptionDto, TerminalPlatform};

use super::detect::{preferred_powershell_binary, TerminalProbe};

const POSIX_EXEC_SCRIPT: &str = r#"exec "$@""#;
const POSIX_CD_EXEC_SCRIPT: &str = r#"cd -- "$1" && shift && exec "$@""#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslTarget {
    pub distro: String,
    pub linux_cwd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePlan {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub wsl: Option<WslTarget>,
    pub posix_command: String,
    pub posix_full_command: String,
    pub display_command: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalLaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub manual_paste_required: bool,
}

pub fn is_safe_unquoted_arg(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            matches!(
                byte,
                b'A'..=b'Z'
                    | b'a'..=b'z'
                    | b'0'..=b'9'
                    | b'.'
                    | b'_'
                    | b':'
                    | b'/'
                    | b'='
                    | b'+'
                    | b'-'
            )
        })
}

/// 严格 POSIX 单引号转义：除白名单字符外一律包进 `'...'`，内部单引号写成 `'\''`。
pub fn quote_posix(value: &str) -> String {
    if is_safe_unquoted_arg(value) {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// 严格 PowerShell 单引号字面量：双写 ASCII 与 Unicode 单引号，杜绝 `$()`、反引号与分号注入。
pub fn quote_powershell(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(ch);
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

fn powershell_arg(value: &str) -> String {
    if is_safe_unquoted_arg(value) {
        value.to_string()
    } else {
        quote_powershell(value)
    }
}

/// 将 PowerShell 命令编码为无 `=` 填充的 UTF-16LE Base64，便于通过 `wt.exe` / `cmd.exe` 安全透传。
pub fn encode_powershell_command(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2 + 4);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    while bytes.len() % 3 != 0 {
        bytes.extend_from_slice(&(b' ' as u16).to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Windows Terminal (`wt.exe`) 会把参数中的 `;` 解析为子命令分隔符，需转义为 `\;`。
fn escape_wt_arg(value: &str) -> String {
    value.replace(';', r"\;")
}

fn ensure_no_control_chars(value: &str) -> Result<(), String> {
    if value.chars().any(|ch| matches!(ch, '\0' | '\r' | '\n')) {
        return Err("恢复参数包含不安全的控制字符".to_string());
    }
    Ok(())
}

/// 解析 `\\wsl.localhost\<distro>\...` 或 `\\wsl$\<distro>\...` UNC 路径为 `(distro, linux_path)`。
pub(crate) fn parse_wsl_unc_path(raw: &str) -> Option<(String, String)> {
    let normalized = raw.trim().replace('\\', "/");
    let rest = normalized.strip_prefix("//")?;
    let (host, after_host) = rest.split_once('/')?;
    if !host.eq_ignore_ascii_case("wsl.localhost") && !host.eq_ignore_ascii_case("wsl$") {
        return None;
    }
    let (distro, tail) = match after_host.split_once('/') {
        Some((distro, tail)) => (distro, tail),
        None => (after_host, ""),
    };
    let distro = distro.trim();
    if distro.is_empty() || distro.chars().any(|ch| matches!(ch, '\0' | '\r' | '\n')) {
        return None;
    }
    let tail = tail.trim_start_matches('/');
    let linux_path = if tail.is_empty() {
        "/".to_string()
    } else {
        format!("/{tail}")
    };
    Some((distro.to_string(), linux_path))
}

/// 在 Windows 平台上从会话 `cwd` 或原始文件路径识别 WSL 发行版与 Linux 工作目录。
pub fn detect_wsl_target(
    platform: TerminalPlatform,
    cwd: Option<&str>,
    source_files: &[String],
) -> Option<WslTarget> {
    if platform != TerminalPlatform::Windows {
        return None;
    }
    let trimmed_cwd = cwd.map(str::trim).filter(|value| !value.is_empty());
    if let Some(dir) = trimmed_cwd {
        if let Some((distro, linux_cwd)) = parse_wsl_unc_path(dir) {
            return Some(WslTarget {
                distro,
                linux_cwd: Some(linux_cwd),
            });
        }
    }
    let distro = source_files
        .iter()
        .find_map(|path| parse_wsl_unc_path(path).map(|(distro, _)| distro))?;
    match trimmed_cwd {
        None => Some(WslTarget {
            distro,
            linux_cwd: None,
        }),
        Some(dir) if dir.starts_with('/') => Some(WslTarget {
            distro,
            linux_cwd: Some(dir.to_string()),
        }),
        Some(_) => None,
    }
}

/// 复用 `Source::resume_template()` 构造统一恢复计划，确保复制命令与终端拉起参数完全一致。
pub fn build_resume_plan(
    source: Source,
    session_id: &str,
    cwd: Option<&str>,
    source_files: &[String],
    codex_model_provider: Option<&str>,
    platform: TerminalPlatform,
) -> Result<ResumePlan, String> {
    let id = session_id.trim();
    if id.is_empty() {
        return Err("缺少会话 ID，无法生成恢复命令".to_string());
    }
    ensure_no_control_chars(id)?;

    let template = source
        .resume_template()
        .ok_or_else(|| "该来源暂无公开的 CLI 恢复命令，可复制会话 ID".to_string())?;

    let clean_cwd = cwd.map(str::trim).filter(|value| !value.is_empty());
    if let Some(dir) = clean_cwd {
        ensure_no_control_chars(dir)?;
    }

    let provider_override = if source == Source::Codex {
        let provider = codex_model_provider
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(value) = provider {
            ensure_no_control_chars(value)?;
        }
        provider
    } else {
        None
    };

    let (argv, posix_command, powershell_command) =
        render_template_tokens(template, id, provider_override)?;

    let wsl = detect_wsl_target(platform, clean_cwd, source_files);
    let posix_cwd = wsl
        .as_ref()
        .and_then(|target| target.linux_cwd.as_deref())
        .or(clean_cwd);
    let posix_full_command = prefix_posix_cd(&posix_command, posix_cwd);

    let display_command = match (platform, &wsl) {
        (TerminalPlatform::Windows, Some(target)) => format!(
            "wsl.exe -d {} --exec /bin/sh -lc {}",
            powershell_arg(&target.distro),
            quote_powershell(&posix_full_command),
        ),
        (TerminalPlatform::Windows, None) => match clean_cwd {
            Some(dir) => format!(
                "Set-Location -LiteralPath {}; {powershell_command}",
                quote_powershell(dir)
            ),
            None => powershell_command,
        },
        _ => posix_full_command.clone(),
    };

    Ok(ResumePlan {
        argv,
        cwd: clean_cwd.map(str::to_string),
        wsl,
        posix_command,
        posix_full_command,
        display_command,
    })
}

fn render_template_tokens(
    template: &str,
    session_id: &str,
    codex_model_provider: Option<&str>,
) -> Result<(Vec<String>, String, String), String> {
    let mut tokens = template.split_whitespace();
    let program = tokens
        .next()
        .ok_or_else(|| "恢复命令模板为空".to_string())?;

    let mut argv = vec![program.to_string()];
    let mut posix_parts = vec![quote_posix(program)];
    let mut ps_parts = vec![powershell_arg(program)];

    if let Some(provider) = codex_model_provider {
        let config_pair = format!("model_provider={provider}");
        argv.push("-c".to_string());
        argv.push(config_pair.clone());
        posix_parts.push("-c".to_string());
        posix_parts.push(quote_posix(&config_pair));
        ps_parts.push("-c".to_string());
        ps_parts.push(powershell_arg(&config_pair));
    }

    for token in tokens {
        if token == "{id}" {
            argv.push(session_id.to_string());
            posix_parts.push(quote_posix(session_id));
            ps_parts.push(powershell_arg(session_id));
        } else if let Some((prefix, suffix)) = token.split_once("{id}") {
            argv.push(format!("{prefix}{session_id}{suffix}"));
            posix_parts.push(format!(
                "{}{}{}",
                prefix,
                quote_posix(session_id),
                if suffix.is_empty() {
                    String::new()
                } else {
                    quote_posix(suffix)
                }
            ));
            ps_parts.push(format!(
                "{}{}{}",
                prefix,
                powershell_arg(session_id),
                if suffix.is_empty() {
                    String::new()
                } else {
                    powershell_arg(suffix)
                }
            ));
        } else {
            argv.push(token.to_string());
            posix_parts.push(quote_posix(token));
            ps_parts.push(powershell_arg(token));
        }
    }

    Ok((argv, posix_parts.join(" "), ps_parts.join(" ")))
}

fn prefix_posix_cd(command: &str, cwd: Option<&str>) -> String {
    let Some(dir) = cwd.map(str::trim).filter(|value| !value.is_empty()) else {
        return command.to_string();
    };
    let quoted = quote_posix(dir);
    if dir.starts_with('-') {
        format!("cd -- {quoted} && {command}")
    } else {
        format!("cd {quoted} && {command}")
    }
}

fn posix_shell_exec_args(shell: &str, cwd: Option<&str>, argv: &[String]) -> Vec<String> {
    let mut args = vec![shell.to_string(), "-lc".to_string()];
    if let Some(dir) = cwd.map(str::trim).filter(|value| !value.is_empty()) {
        args.push(POSIX_CD_EXEC_SCRIPT.to_string());
        args.push("_".to_string());
        args.push(dir.to_string());
    } else {
        args.push(POSIX_EXEC_SCRIPT.to_string());
        args.push("_".to_string());
    }
    args.extend(argv.iter().cloned());
    args
}

pub fn build_launch_spec(
    plan: &ResumePlan,
    platform: TerminalPlatform,
    terminal: &TerminalOptionDto,
    probe: &dyn TerminalProbe,
) -> Result<TerminalLaunchSpec, String> {
    match platform {
        TerminalPlatform::Macos => build_macos_launch(plan, terminal),
        TerminalPlatform::Windows => build_windows_launch(plan, terminal, probe),
        TerminalPlatform::Linux => build_linux_launch(plan, terminal),
    }
}

fn macos_app_or_bin(
    terminal: &TerminalOptionDto,
    bundle_name: &str,
    app_args: Vec<String>,
) -> TerminalLaunchSpec {
    if let Some(path) = terminal
        .detected_path
        .as_deref()
        .filter(|path| !path.ends_with(".app"))
    {
        return TerminalLaunchSpec {
            program: path.to_string(),
            args: app_args,
            working_dir: None,
            manual_paste_required: false,
        };
    }
    let mut args = vec![
        "-na".to_string(),
        bundle_name.to_string(),
        "--args".to_string(),
    ];
    args.extend(app_args);
    TerminalLaunchSpec {
        program: "open".to_string(),
        args,
        working_dir: None,
        manual_paste_required: false,
    }
}

fn build_macos_launch(
    plan: &ResumePlan,
    terminal: &TerminalOptionDto,
) -> Result<TerminalLaunchSpec, String> {
    match terminal.id.as_str() {
        "terminal" => Ok(TerminalLaunchSpec {
            program: "osascript".to_string(),
            args: vec![
                "-e".to_string(),
                "on run argv".to_string(),
                "-e".to_string(),
                "tell application \"Terminal\"".to_string(),
                "-e".to_string(),
                "activate".to_string(),
                "-e".to_string(),
                "do script (item 1 of argv)".to_string(),
                "-e".to_string(),
                "end tell".to_string(),
                "-e".to_string(),
                "end run".to_string(),
                "--".to_string(),
                plan.display_command.clone(),
            ],
            working_dir: None,
            manual_paste_required: false,
        }),
        "iterm2" => Ok(TerminalLaunchSpec {
            program: "osascript".to_string(),
            args: vec![
                "-e".to_string(),
                "on run argv".to_string(),
                "-e".to_string(),
                "tell application \"iTerm\"".to_string(),
                "-e".to_string(),
                "activate".to_string(),
                "-e".to_string(),
                "set newWindow to (create window with default profile)".to_string(),
                "-e".to_string(),
                "tell current session of newWindow to write text (item 1 of argv)".to_string(),
                "-e".to_string(),
                "end tell".to_string(),
                "-e".to_string(),
                "end run".to_string(),
                "--".to_string(),
                plan.display_command.clone(),
            ],
            working_dir: None,
            manual_paste_required: false,
        }),
        "ghostty" => {
            let mut app_args = Vec::new();
            if let Some(dir) = plan.cwd.as_deref() {
                app_args.push(format!("--working-directory={dir}"));
            }
            app_args.push("-e".to_string());
            app_args.extend(posix_shell_exec_args("/bin/zsh", None, &plan.argv));
            Ok(macos_app_or_bin(terminal, "Ghostty.app", app_args))
        }
        "warp" => {
            let args = match plan.cwd.as_deref() {
                Some(dir) => vec![format!(
                    "warp://action/new_tab?path={}",
                    urlencoding::encode(dir)
                )],
                None => vec!["-a".to_string(), "Warp".to_string()],
            };
            Ok(TerminalLaunchSpec {
                program: "open".to_string(),
                args,
                working_dir: None,
                manual_paste_required: true,
            })
        }
        "wezterm" => {
            let mut app_args = vec!["start".to_string()];
            if let Some(dir) = plan.cwd.as_deref() {
                app_args.push(format!("--cwd={dir}"));
            }
            app_args.push("--".to_string());
            app_args.extend(posix_shell_exec_args("/bin/zsh", None, &plan.argv));
            Ok(macos_app_or_bin(terminal, "WezTerm.app", app_args))
        }
        "kitty" => {
            let mut app_args = Vec::new();
            if let Some(dir) = plan.cwd.as_deref() {
                app_args.push(format!("--directory={dir}"));
            }
            app_args.extend(posix_shell_exec_args("/bin/zsh", None, &plan.argv));
            Ok(macos_app_or_bin(terminal, "kitty.app", app_args))
        }
        "alacritty" => {
            let mut app_args = Vec::new();
            if let Some(dir) = plan.cwd.as_deref() {
                app_args.push(format!("--working-directory={dir}"));
            }
            app_args.push("-e".to_string());
            app_args.extend(posix_shell_exec_args("/bin/zsh", None, &plan.argv));
            Ok(macos_app_or_bin(terminal, "Alacritty.app", app_args))
        }
        other => Err(format!("macOS 不支持终端：{other}")),
    }
}

fn build_windows_launch(
    plan: &ResumePlan,
    terminal: &TerminalOptionDto,
    probe: &dyn TerminalProbe,
) -> Result<TerminalLaunchSpec, String> {
    match terminal.id.as_str() {
        "windows_terminal" => {
            let program = terminal
                .detected_path
                .clone()
                .unwrap_or_else(|| "wt.exe".to_string());
            if let Some(wsl) = &plan.wsl {
                let mut args = vec![
                    "new-tab".to_string(),
                    "--".to_string(),
                    "wsl.exe".to_string(),
                    "-d".to_string(),
                    escape_wt_arg(&wsl.distro),
                    "--exec".to_string(),
                ];
                let shell_args =
                    posix_shell_exec_args("/bin/sh", wsl.linux_cwd.as_deref(), &plan.argv);
                args.extend(shell_args.into_iter().map(|arg| escape_wt_arg(&arg)));
                return Ok(TerminalLaunchSpec {
                    program,
                    args,
                    working_dir: None,
                    manual_paste_required: false,
                });
            }
            let ps_bin = preferred_powershell_binary(probe);
            let encoded = encode_powershell_command(&plan.display_command);
            Ok(TerminalLaunchSpec {
                program,
                args: vec![
                    "new-tab".to_string(),
                    "--".to_string(),
                    ps_bin,
                    "-NoExit".to_string(),
                    "-EncodedCommand".to_string(),
                    encoded,
                ],
                working_dir: None,
                manual_paste_required: false,
            })
        }
        "powershell" => {
            let program = terminal
                .detected_path
                .clone()
                .unwrap_or_else(|| preferred_powershell_binary(probe));
            Ok(TerminalLaunchSpec {
                program,
                args: vec![
                    "-NoExit".to_string(),
                    "-Command".to_string(),
                    plan.display_command.clone(),
                ],
                working_dir: None,
                manual_paste_required: false,
            })
        }
        "cmd" => {
            let program = terminal
                .detected_path
                .clone()
                .unwrap_or_else(|| "cmd.exe".to_string());
            let working_dir = if plan.wsl.is_some() {
                None
            } else {
                plan.cwd.as_ref().map(PathBuf::from)
            };
            let encoded = encode_powershell_command(&plan.display_command);
            Ok(TerminalLaunchSpec {
                program,
                args: vec![
                    "/K".to_string(),
                    "powershell.exe".to_string(),
                    "-NoLogo".to_string(),
                    "-NoProfile".to_string(),
                    "-EncodedCommand".to_string(),
                    encoded,
                ],
                working_dir,
                manual_paste_required: false,
            })
        }
        other => Err(format!("Windows 不支持终端：{other}")),
    }
}

fn build_linux_launch(
    plan: &ResumePlan,
    terminal: &TerminalOptionDto,
) -> Result<TerminalLaunchSpec, String> {
    let bin = |default_bin: &str| {
        terminal
            .detected_path
            .clone()
            .unwrap_or_else(|| default_bin.to_string())
    };
    let mut args = Vec::new();
    let program = match terminal.id.as_str() {
        "gnome_terminal" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.push("--".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("gnome-terminal")
        }
        "konsole" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--workdir={dir}"));
            }
            args.push("-e".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("konsole")
        }
        "xfce4_terminal" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.push("-x".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("xfce4-terminal")
        }
        "ghostty" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.push("-e".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("ghostty")
        }
        "wezterm" => {
            args.push("start".to_string());
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--cwd={dir}"));
            }
            args.push("--".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("wezterm")
        }
        "kitty" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--directory={dir}"));
            }
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("kitty")
        }
        "alacritty" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.push("-e".to_string());
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("alacritty")
        }
        "foot" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.extend(posix_shell_exec_args("/bin/sh", None, &plan.argv));
            bin("foot")
        }
        "tilix" => {
            if let Some(dir) = plan.cwd.as_deref() {
                args.push(format!("--working-directory={dir}"));
            }
            args.push("-e".to_string());
            args.push(format!("/bin/sh -lc {}", quote_posix(&plan.posix_command)));
            bin("tilix")
        }
        "xterm" => {
            args.push("-e".to_string());
            args.extend(posix_shell_exec_args(
                "/bin/sh",
                plan.cwd.as_deref(),
                &plan.argv,
            ));
            bin("xterm")
        }
        other => return Err(format!("Linux 不支持终端：{other}")),
    };

    Ok(TerminalLaunchSpec {
        program,
        args,
        working_dir: None,
        manual_paste_required: false,
    })
}

use std::path::{Path, PathBuf};

use crate::domain::{TerminalOptionDto, TerminalPlatform, TerminalPrefs, TerminalPrefsView};

pub trait TerminalProbe {
    fn app_bundle_path(&self, bundle_names: &[&str]) -> Option<PathBuf>;
    fn find_binary(&self, candidates: &[&str]) -> Option<PathBuf>;
}

#[derive(Debug, Default)]
pub struct SystemTerminalProbe;

impl TerminalProbe for SystemTerminalProbe {
    fn app_bundle_path(&self, bundle_names: &[&str]) -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let mut roots = vec![
                PathBuf::from("/Applications"),
                PathBuf::from("/System/Applications"),
                PathBuf::from("/System/Applications/Utilities"),
                PathBuf::from("/Applications/Utilities"),
            ];
            if let Some(home) = dirs::home_dir() {
                roots.push(home.join("Applications"));
            }
            for root in roots {
                for name in bundle_names {
                    let bundle = root.join(format!("{name}.app"));
                    if bundle.is_dir() {
                        return Some(bundle);
                    }
                }
            }
            None
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = bundle_names;
            None
        }
    }

    fn find_binary(&self, candidates: &[&str]) -> Option<PathBuf> {
        let dirs = binary_search_dirs();
        for name in candidates {
            for dir in &dirs {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }
}

fn binary_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            push_unique(&mut dirs, dir);
        }
    }
    #[cfg(target_os = "macos")]
    {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            push_unique(&mut dirs, PathBuf::from(dir));
        }
        if let Some(home) = dirs::home_dir() {
            push_unique(&mut dirs, home.join(".local/bin"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        for dir in ["/usr/local/bin", "/usr/bin", "/bin"] {
            push_unique(&mut dirs, PathBuf::from(dir));
        }
        if let Some(home) = dirs::home_dir() {
            push_unique(&mut dirs, home.join(".local/bin"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            push_unique(
                &mut dirs,
                PathBuf::from(local).join("Microsoft/WindowsApps"),
            );
        }
        if let Some(root) = std::env::var_os("SystemRoot") {
            let root = PathBuf::from(root);
            push_unique(&mut dirs, root.join("System32"));
            push_unique(&mut dirs, root.join("System32/WindowsPowerShell/v1.0"));
        }
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            push_unique(&mut dirs, PathBuf::from(program_files).join("PowerShell/7"));
        }
    }
    dirs
}

fn push_unique(out: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.as_os_str().is_empty() && !out.contains(&path) {
        out.push(path);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub platform: TerminalPlatform,
    pub app_bundles: &'static [&'static str],
    pub binaries: &'static [&'static str],
    pub manual_paste_required: bool,
}

pub const MACOS_TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        id: "terminal",
        label: "Terminal",
        platform: TerminalPlatform::Macos,
        app_bundles: &["Terminal"],
        binaries: &[],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "iterm2",
        label: "iTerm2",
        platform: TerminalPlatform::Macos,
        app_bundles: &["iTerm", "iTerm2"],
        binaries: &[],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "ghostty",
        label: "Ghostty",
        platform: TerminalPlatform::Macos,
        app_bundles: &["Ghostty"],
        binaries: &["ghostty"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "warp",
        label: "Warp",
        platform: TerminalPlatform::Macos,
        app_bundles: &["Warp"],
        binaries: &[],
        manual_paste_required: true,
    },
    TerminalSpec {
        id: "wezterm",
        label: "WezTerm",
        platform: TerminalPlatform::Macos,
        app_bundles: &["WezTerm"],
        binaries: &["wezterm"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "kitty",
        label: "Kitty",
        platform: TerminalPlatform::Macos,
        app_bundles: &["kitty", "Kitty"],
        binaries: &["kitty"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "alacritty",
        label: "Alacritty",
        platform: TerminalPlatform::Macos,
        app_bundles: &["Alacritty"],
        binaries: &["alacritty"],
        manual_paste_required: false,
    },
];

pub const WINDOWS_TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        id: "windows_terminal",
        label: "Windows Terminal",
        platform: TerminalPlatform::Windows,
        app_bundles: &[],
        binaries: &["wt.exe", "wt"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "powershell",
        label: "PowerShell",
        platform: TerminalPlatform::Windows,
        app_bundles: &[],
        binaries: &["pwsh.exe", "powershell.exe", "pwsh", "powershell"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "cmd",
        label: "Command Prompt (cmd)",
        platform: TerminalPlatform::Windows,
        app_bundles: &[],
        binaries: &["cmd.exe", "cmd"],
        manual_paste_required: false,
    },
];

pub const LINUX_TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        id: "gnome_terminal",
        label: "GNOME Terminal",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["gnome-terminal"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "konsole",
        label: "Konsole",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["konsole"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "xfce4_terminal",
        label: "Xfce Terminal",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["xfce4-terminal"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "ghostty",
        label: "Ghostty",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["ghostty"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "wezterm",
        label: "WezTerm",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["wezterm"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "kitty",
        label: "Kitty",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["kitty"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "alacritty",
        label: "Alacritty",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["alacritty"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "foot",
        label: "Foot",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["foot"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "tilix",
        label: "Tilix",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["tilix"],
        manual_paste_required: false,
    },
    TerminalSpec {
        id: "xterm",
        label: "XTerm",
        platform: TerminalPlatform::Linux,
        app_bundles: &[],
        binaries: &["xterm"],
        manual_paste_required: false,
    },
];

pub fn specs_for_platform(platform: TerminalPlatform) -> &'static [TerminalSpec] {
    match platform {
        TerminalPlatform::Macos => MACOS_TERMINALS,
        TerminalPlatform::Windows => WINDOWS_TERMINALS,
        TerminalPlatform::Linux => LINUX_TERMINALS,
    }
}

pub fn find_spec(platform: TerminalPlatform, id: &str) -> Option<&'static TerminalSpec> {
    specs_for_platform(platform)
        .iter()
        .find(|spec| spec.id == id)
}

pub fn detect_terminals(
    platform: TerminalPlatform,
    probe: &dyn TerminalProbe,
) -> Vec<TerminalOptionDto> {
    specs_for_platform(platform)
        .iter()
        .map(|spec| {
            let detected = probe_spec(spec, probe);
            TerminalOptionDto {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                available: detected.is_some(),
                detected_path: detected.map(path_display),
                manual_paste_required: spec.manual_paste_required,
            }
        })
        .collect()
}

fn probe_spec(spec: &TerminalSpec, probe: &dyn TerminalProbe) -> Option<PathBuf> {
    if !spec.app_bundles.is_empty() {
        if let Some(bundle) = probe.app_bundle_path(spec.app_bundles) {
            return Some(bundle);
        }
    }
    if !spec.binaries.is_empty() {
        if let Some(bin) = probe.find_binary(spec.binaries) {
            return Some(bin);
        }
    }
    None
}

fn path_display(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

pub fn prefs_view(
    prefs: &TerminalPrefs,
    platform: TerminalPlatform,
    probe: &dyn TerminalProbe,
) -> TerminalPrefsView {
    let terminals = detect_terminals(platform, probe);
    let preferred_terminal = prefs
        .preferred_terminal
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty() && find_spec(platform, id).is_some())
        .map(str::to_string);
    let effective_terminal = match preferred_terminal.as_deref() {
        Some(id) => terminals
            .iter()
            .find(|item| item.id == id && item.available)
            .map(|item| item.id.clone()),
        None => terminals
            .iter()
            .find(|item| item.available)
            .map(|item| item.id.clone()),
    };
    TerminalPrefsView {
        platform,
        preferred_terminal,
        effective_terminal,
        terminals,
    }
}

pub fn resolve_terminal(
    prefs: &TerminalPrefs,
    platform: TerminalPlatform,
    probe: &dyn TerminalProbe,
) -> Result<TerminalOptionDto, String> {
    let terminals = detect_terminals(platform, probe);
    if let Some(id) = prefs
        .preferred_terminal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if let Some(option) = terminals.into_iter().find(|item| item.id == id) {
            if option.available {
                return Ok(option);
            }
            return Err(format!(
                "首选终端 {} 未在本机检测到，请在设置页更换终端或安装后重试",
                option.label
            ));
        }
        return Err(format!("当前平台不支持终端：{id}"));
    }

    terminals
        .into_iter()
        .find(|item| item.available)
        .ok_or_else(|| "未检测到可用的终端模拟器，请在设置页确认已安装终端".to_string())
}

/// Windows 上为 `wt.exe` 内部调用探测首选 PowerShell 可执行文件名。
pub(crate) fn preferred_powershell_binary(probe: &dyn TerminalProbe) -> String {
    probe
        .find_binary(&["pwsh.exe", "powershell.exe", "pwsh", "powershell"])
        .map(|path| path_to_string(&path))
        .unwrap_or_else(|| "powershell.exe".to_string())
}

fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

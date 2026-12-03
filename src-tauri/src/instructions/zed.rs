use std::path::Path;

use crate::domain::{
    GlobalInstructionSourceRow, InstructionEvidence, InstructionLoadStatus, Source,
};

use super::file;

/// Zed 个人指令是 `~/.config/zed/AGENTS.md`（Windows 为 `%APPDATA%\Zed\AGENTS.md`）。
/// 不读 `settings.json`，也不读已迁移的规则库数据库。
/// 依据：https://zed.dev/docs/ai/instructions （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let mut files = Vec::new();
    for (path, display) in candidates(home) {
        if path.is_file() {
            files.push(file::read_file(
                &path,
                display,
                InstructionLoadStatus::Loaded,
                InstructionEvidence::Verified,
                None,
            ));
        }
    }
    if files.is_empty() {
        let (path, display) = primary(home);
        files.push(file::not_created(
            &path,
            display,
            InstructionEvidence::Verified,
            Some("不读取 settings.json。".into()),
        ));
    }
    GlobalInstructionSourceRow {
        source: Source::Zed.as_str().into(),
        application: Source::Zed.application_name().into(),
        files,
    }
}

fn candidates(home: &Path) -> Vec<(std::path::PathBuf, &'static str)> {
    vec![
        (
            home.join(".config/zed/AGENTS.md"),
            "~/.config/zed/AGENTS.md",
        ),
        (
            home.join("AppData/Roaming/Zed/AGENTS.md"),
            "~/AppData/Roaming/Zed/AGENTS.md",
        ),
    ]
}

fn primary(home: &Path) -> (std::path::PathBuf, &'static str) {
    #[cfg(windows)]
    {
        (
            home.join("AppData/Roaming/Zed/AGENTS.md"),
            "~/AppData/Roaming/Zed/AGENTS.md",
        )
    }
    #[cfg(not(windows))]
    {
        (
            home.join(".config/zed/AGENTS.md"),
            "~/.config/zed/AGENTS.md",
        )
    }
}

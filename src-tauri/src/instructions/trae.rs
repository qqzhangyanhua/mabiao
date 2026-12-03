use std::path::Path;

use crate::domain::{
    GlobalInstructionSourceRow, InstructionEvidence, InstructionLoadStatus, Source,
};

use super::file;

/// Trae 全局规则目录是 `~/.trae/user_rules/` 下的 Markdown；旧文也见单文件
/// `~/.trae/user_rules.md`。不读 `~/.trae` 里的会话日志。
/// 依据：https://docs.trae.ai/ide/rules （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let mut files = Vec::new();
    let dir = home.join(".trae/user_rules");
    if dir.is_file() {
        files.push(file::read_file(
            &dir,
            "~/.trae/user_rules",
            InstructionLoadStatus::Loaded,
            InstructionEvidence::Verified,
            None,
        ));
    } else {
        files.extend(file::list_markdown(&dir, "~/.trae/user_rules/", None));
    }
    let single = home.join(".trae/user_rules.md");
    if single.is_file() {
        files.push(file::read_file(
            &single,
            "~/.trae/user_rules.md",
            InstructionLoadStatus::Loaded,
            InstructionEvidence::Verified,
            None,
        ));
    }
    if files.is_empty() {
        files.push(file::not_created(
            &dir,
            "~/.trae/user_rules/",
            InstructionEvidence::Verified,
            Some("目录内的 Markdown。不读取会话日志。".into()),
        ));
    }
    GlobalInstructionSourceRow {
        source: Source::Trae.as_str().into(),
        application: Source::Trae.application_name().into(),
        files,
    }
}

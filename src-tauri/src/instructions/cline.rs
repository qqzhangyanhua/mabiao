use std::path::Path;

use crate::domain::{GlobalInstructionSourceRow, InstructionEvidence, Source};

use super::file;

/// Cline 用户级规则是纯 Markdown：`~/.cline/rules/`，并兼容
/// `~/Documents/Cline/Rules` 与 `~/Cline/Rules`。
/// 不读 `~/.cline/data/settings`（含提供商密钥的 JSON）。
/// 依据：https://docs.cline.bot/customization/cline-rules （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let slots = [
        (home.join(".cline/rules"), "~/.cline/rules/"),
        (
            home.join("Documents/Cline/Rules"),
            "~/Documents/Cline/Rules/",
        ),
        (home.join("Cline/Rules"), "~/Cline/Rules/"),
    ];
    let mut files = Vec::new();
    for (dir, display) in slots {
        files.extend(file::list_markdown(&dir, display, None));
    }
    if files.is_empty() {
        files.push(file::not_created(
            &home.join(".cline/rules"),
            "~/.cline/rules/",
            InstructionEvidence::Verified,
            Some("也检查 ~/Documents/Cline/Rules 与 ~/Cline/Rules。不读取 ~/.cline/data。".into()),
        ));
    }
    GlobalInstructionSourceRow {
        source: Source::Cline.as_str().into(),
        application: Source::Cline.application_name().into(),
        files,
    }
}

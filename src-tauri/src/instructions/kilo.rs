use std::path::Path;

use crate::domain::{GlobalInstructionSourceRow, InstructionEvidence, Source};

use super::file;

/// Kilo Code 扩展仍从 `~/.kilocode/rules/*.md` 加载用户级规则。
/// `kilo.jsonc` 是配置，可能含密钥，不读取。
/// 依据：Kilo Code custom rules（全局目录 `~/.kilocode/rules/`，2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let dir = home.join(".kilocode/rules");
    let mut files = file::list_markdown(&dir, "~/.kilocode/rules/", None);
    if files.is_empty() {
        files.push(file::not_created(
            &dir,
            "~/.kilocode/rules/",
            InstructionEvidence::Verified,
            Some("不读取 kilo.jsonc。".into()),
        ));
    }
    GlobalInstructionSourceRow {
        source: Source::Kilo.as_str().into(),
        application: Source::Kilo.application_name().into(),
        files,
    }
}

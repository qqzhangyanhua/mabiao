use std::path::Path;

use crate::domain::{
    GlobalInstructionSourceRow, InstructionEvidence, InstructionLoadStatus, Source,
};

use super::file;

/// Windsurf 始终生效的全局规则是单个 Markdown：
/// `~/.codeium/windsurf/memories/global_rules.md`。
/// 不读同目录的 protobuf 记忆，也不读 `mcp_config.json`。
/// 依据：https://docs.windsurf.com/windsurf/cascade/memories （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let path = home.join(".codeium/windsurf/memories/global_rules.md");
    GlobalInstructionSourceRow {
        source: Source::Windsurf.as_str().into(),
        application: Source::Windsurf.application_name().into(),
        files: vec![file::read_file(
            &path,
            "~/.codeium/windsurf/memories/global_rules.md",
            InstructionLoadStatus::Loaded,
            InstructionEvidence::Verified,
            Some("始终生效。不读取 memories 里的 protobuf 和 mcp_config.json。".into()),
        )],
    }
}

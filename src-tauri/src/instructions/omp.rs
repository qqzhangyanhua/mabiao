use std::path::Path;

use crate::domain::{
    GlobalInstructionSourceRow, InstructionEvidence, InstructionLoadStatus, Source,
};

use super::file;

/// OMP 用户级上下文是 `~/.omp/agent/AGENTS.md`，主会话会加载。
/// 不读 `config.yml`、`.env` 与 `mcp.json`。
/// 依据：https://github.com/can1357/oh-my-pi/blob/main/docs/context-files.md （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let path = home.join(".omp/agent/AGENTS.md");
    GlobalInstructionSourceRow {
        source: Source::Omp.as_str().into(),
        application: Source::Omp.application_name().into(),
        files: vec![file::read_file(
            &path,
            "~/.omp/agent/AGENTS.md",
            InstructionLoadStatus::Loaded,
            InstructionEvidence::Verified,
            Some("不读取 config.yml。".into()),
        )],
    }
}

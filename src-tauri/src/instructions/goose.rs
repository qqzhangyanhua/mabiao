use std::path::Path;

use crate::domain::{
    GlobalInstructionSourceRow, InstructionEvidence, InstructionLoadStatus, Source,
};

use super::file;

/// Goose 全局提示是纯文本 `~/.config/goose/.goosehints`。
/// `config.yaml` 可能含 API 密钥，不读取也不写入。
/// 依据：https://goose-docs.ai/docs/guides/context-engineering/using-goosehints （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let path = home.join(".config/goose/.goosehints");
    GlobalInstructionSourceRow {
        source: Source::Goose.as_str().into(),
        application: Source::Goose.application_name().into(),
        files: vec![file::read_file(
            &path,
            "~/.config/goose/.goosehints",
            InstructionLoadStatus::Loaded,
            InstructionEvidence::Verified,
            Some("不读取 config.yaml。".into()),
        )],
    }
}

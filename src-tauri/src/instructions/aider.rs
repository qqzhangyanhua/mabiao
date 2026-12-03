use crate::domain::{GlobalInstructionSourceRow, Source};

use super::file;

/// Aider 没有会自动发现的用户级 Markdown。约定文件只在 `.aider.conf.yml`
/// 的 `read` 字段里显式列出，而该文件通常含 API 密钥。不读取、不写入、不打开它。
/// 依据：https://github.com/Aider-AI/aider/blob/main/aider/website/docs/usage/conventions.md
/// （2026-12 查阅）。
pub fn scan() -> GlobalInstructionSourceRow {
    GlobalInstructionSourceRow {
        source: Source::Aider.as_str().into(),
        application: Source::Aider.application_name().into(),
        files: vec![file::no_mechanism(
            "Aider 没有会自动加载的用户级 Markdown。约定文件要写进 .aider.conf.yml，该配置可能含 API 密钥，本应用不读取也不写入。",
        )],
    }
}

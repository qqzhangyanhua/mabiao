use std::fs;
use std::path::Path;

use crate::domain::{GlobalInstructionSourceRow, InstructionEvidence, Source};

use super::file;

/// Roo Code 全局规则：`~/.roo/rules/*.md` 对所有模式生效，
/// `~/.roo/rules-<mode>/*.md` 只在该模式生效。不读 VS Code 全局存储里的 JSON/YAML。
/// 依据：https://docs.roocode.com/features/custom-instructions （2026-12 查阅）。
pub fn scan(home: &Path) -> GlobalInstructionSourceRow {
    let root = home.join(".roo");
    let mut files = file::list_markdown(&root.join("rules"), "~/.roo/rules/", None);
    if let Ok(entries) = fs::read_dir(&root) {
        let mut modes: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .filter_map(|path| {
                let name = path.file_name()?.to_str()?.to_string();
                crate::user_files::is_roo_mode_rules_dir(&name).then_some((name, path))
            })
            .collect();
        modes.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in modes {
            files.extend(file::list_markdown(
                &path,
                &format!("~/.roo/{name}/"),
                Some("仅在对应模式生效。".into()),
            ));
        }
    }
    if files.is_empty() {
        files.push(file::not_created(
            &root.join("rules"),
            "~/.roo/rules/",
            InstructionEvidence::Verified,
            Some("模式规则在 ~/.roo/rules-<mode>/。不读取 JSON 配置。".into()),
        ));
    }
    GlobalInstructionSourceRow {
        source: Source::Roo.as_str().into(),
        application: Source::Roo.application_name().into(),
        files,
    }
}

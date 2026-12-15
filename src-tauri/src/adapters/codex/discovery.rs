use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::session_files;

/// 同目录明文 `.jsonl` 已在 `present` 中时，这个路径是被跳过的 `.jsonl.zst`。
pub(crate) fn skipped_compressed_twin(path: &Path, present: &BTreeSet<PathBuf>) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(plain_name) = name.strip_suffix(".zst") else {
        return false;
    };
    plain_name.ends_with(".jsonl") && present.contains(&path.with_file_name(plain_name))
}

pub(crate) fn discover(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for root in roots {
        let start = paths.len();
        let mut compressed = Vec::new();
        for path in session_files::walk_matching(root, is_session_file)? {
            if path.extension().is_some_and(|ext| ext == "zst") {
                compressed.push(path);
            } else {
                paths.push(path);
            }
        }
        // 保持明文在前的发现顺序。只有存在压缩件时才需要为这个根建立去重集合。
        if !compressed.is_empty() {
            let plain = paths[start..].iter().cloned().collect();
            paths.extend(
                compressed
                    .into_iter()
                    .filter(|path| !skipped_compressed_twin(path, &plain)),
            );
        }
    }
    Ok(paths)
}

fn is_session_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".jsonl.zst"))
}

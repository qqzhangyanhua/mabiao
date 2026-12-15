//! 受控会话文件原子新建原语（`no-replace`，ADR 0037 / 修订 ADR 0010）。
//!
//! 同时提供 `session_trash` 复用的无符号链接父目录创建与目标不存在断言，
//! 全文件零永久删除调用。

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path};

use crate::domain::{Source, WriteUserFileResult};
use crate::scan_paths::ScanEnv;

use super::mtime_rfc3339;
use super::session_trust::{
    check_single_component_not_symlink, split_existing_ancestor, validate_trusted_new_session_path,
    SQLITE_MAGIC,
};

/// 原子新建受控会话文件（`no-replace`）：
/// - 校验 `ScanEnv` 受信任纯文件根、非符号链接、非第三方数据库；
/// - 目标已存在时显式拒绝，绝不覆盖既有文件；
/// - 拒绝写入带 SQLite 魔数头的内容；
/// - 经同目录临时文件 `sync_all` + `persist_noclobber` 发布，失败不残留临时文件。
pub fn create_session_file(
    scan_env: &ScanEnv,
    source: Source,
    path: &Path,
    content: &[u8],
) -> Result<WriteUserFileResult, String> {
    if content.starts_with(SQLITE_MAGIC) {
        return Err("禁止通过受控会话入口写入 SQLite 数据库内容".to_string());
    }
    create_session_file_with(scan_env, source, path, |writer| {
        writer
            .write_all(content)
            .map_err(|error| format!("写入会话临时文件失败：{error}"))
    })
}

/// 流式原子新建受控会话文件（`no-replace`）。
pub fn create_session_file_with(
    scan_env: &ScanEnv,
    source: Source,
    path: &Path,
    write_contents: impl FnOnce(&mut dyn Write) -> Result<(), String>,
) -> Result<WriteUserFileResult, String> {
    let resolved = validate_trusted_new_session_path(scan_env, source, path)?;
    ensure_target_absent(&resolved)?;

    let parent = resolved
        .parent()
        .ok_or_else(|| format!("目标会话路径缺少父目录：{}", resolved.display()))?;
    ensure_dirs_no_symlink(parent)?;

    // 创建父目录后复验，封堵期间被替换为符号链接的竞态窗口。
    let resolved = validate_trusted_new_session_path(scan_env, source, &resolved)?;
    ensure_target_absent(&resolved)?;
    let parent = resolved
        .parent()
        .ok_or_else(|| format!("目标会话路径缺少父目录：{}", resolved.display()))?;

    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("创建会话临时文件失败：{error}"))?;
    write_contents(tmp.as_file_mut())?;
    tmp.as_file_mut()
        .flush()
        .map_err(|error| format!("刷新会话临时文件失败：{error}"))?;
    reject_sqlite_magic_in_file(tmp.as_file_mut())?;
    tmp.as_file()
        .sync_all()
        .map_err(|error| format!("同步会话临时文件失败：{error}"))?;

    let file = tmp.persist_noclobber(&resolved).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            format!("目标会话文件已存在，拒绝覆盖：{}", resolved.display())
        } else {
            format!("原子创建会话文件失败：{}", error.error)
        }
    })?;
    let meta = file
        .metadata()
        .map_err(|error| format!("读取已创建会话文件状态失败：{error}"))?;
    Ok(WriteUserFileResult {
        modified_at: mtime_rfc3339(&meta),
        byte_size: meta.len(),
    })
}

pub(crate) fn ensure_target_absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(format!("目标会话文件已存在，拒绝覆盖：{}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "检查目标会话路径状态失败（{}）：{error}",
            path.display()
        )),
    }
}

/// 逐级创建缺失目录；遇到已存在的符号链接或普通文件时立即拒绝。
pub(crate) fn ensure_dirs_no_symlink(dir: &Path) -> Result<(), String> {
    let (existing, missing) = split_existing_ancestor(dir);
    let existing_meta = fs::symlink_metadata(&existing)
        .map_err(|error| format!("读取父目录状态失败（{}）：{error}", existing.display()))?;
    if existing_meta.file_type().is_symlink() || !existing_meta.is_dir() {
        return Err(format!("父目录无效或为符号链接：{}", existing.display()));
    }
    let mut cur = existing;
    for segment in missing {
        if matches!(
            Path::new(&segment).components().next(),
            Some(Component::ParentDir)
        ) {
            return Err(format!("目录路径包含非法片段：{}", dir.display()));
        }
        cur.push(segment);
        match fs::create_dir(&cur) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                check_single_component_not_symlink(&cur)?;
                let meta = fs::symlink_metadata(&cur)
                    .map_err(|err| format!("读取目录状态失败（{}）：{err}", cur.display()))?;
                if !meta.is_dir() {
                    return Err(format!("父路径不是目录：{}", cur.display()));
                }
            }
            Err(error) => {
                return Err(format!("创建会话父目录失败（{}）：{error}", cur.display()));
            }
        }
    }
    Ok(())
}

fn reject_sqlite_magic_in_file(file: &mut fs::File) -> Result<(), String> {
    file.seek(SeekFrom::Start(0))
        .map_err(|error| format!("校验临时文件头失败：{error}"))?;
    let mut header = [0u8; 16];
    let mut read_total = 0;
    while read_total < header.len() {
        let n = file
            .read(&mut header[read_total..])
            .map_err(|error| format!("读取临时文件头失败：{error}"))?;
        if n == 0 {
            break;
        }
        read_total += n;
    }
    if read_total == SQLITE_MAGIC.len() && &header == SQLITE_MAGIC {
        return Err("禁止通过受控会话入口写入 SQLite 数据库内容".to_string());
    }
    Ok(())
}

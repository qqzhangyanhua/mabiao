//! 受控会话回收站的渐进式恢复清单（`session.json`）与目录存储原语（ADR 0037）。
//!
//! 仅管理 `<app_data>/session-trash/<source>/<ts>-<id>/` 下的清单校验、枚举与空条目收尾；
//! 严禁对任何用户会话文件执行永久删除。

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::Source;

use super::session_trust::{
    check_single_component_not_symlink, ensure_absolute_without_parent_dir,
};

/// 应用数据目录下的会话回收站根目录名（ADR 0037，排除出用户备份包与推送）。
pub const SESSION_TRASH_DIR: &str = "session-trash";
/// 每个回收站条目内的渐进式恢复清单文件名（ADR 0037）。
pub const SESSION_TRASH_MANIFEST_NAME: &str = "session.json";
/// 应用数据目录下的项目迁移原件备份根目录名（ADR 0037，排除出用户备份包与推送）。
pub const SESSION_RELOCATE_BACKUP_DIR: &str = "session-relocate-backups";

pub(crate) const SESSION_TRASH_FILES_DIR: &str = "files";
pub(crate) const SESSION_TRASH_MANIFEST_VERSION: u32 = 1;

pub fn session_trash_root(data_dir: &Path) -> PathBuf {
    data_dir.join(SESSION_TRASH_DIR)
}

pub fn session_relocate_backup_root(data_dir: &Path) -> PathBuf {
    data_dir.join(SESSION_RELOCATE_BACKUP_DIR)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionTrashStatus {
    Moving,
    Ready,
    Restoring,
    PartialRollback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashedItemKind {
    File,
    Directory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedSessionItem {
    pub original_path: String,
    pub trash_rel_path: String,
    pub kind: TrashedItemKind,
    pub byte_size: u64,
    pub original_mtime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTrashManifest {
    pub version: u32,
    pub id: String,
    pub source: String,
    pub session_id: String,
    pub trashed_at: String,
    pub status: SessionTrashStatus,
    pub planned_count: usize,
    pub items: Vec<TrashedSessionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedSessionEntry {
    pub entry_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub manifest: SessionTrashManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreSessionResult {
    pub source: Source,
    pub session_id: String,
    pub restored_paths: Vec<PathBuf>,
}

/// 读取并校验单个回收站条目的 `session.json` 恢复清单。
pub fn read_trash_manifest(
    data_dir: &Path,
    entry_dir: &Path,
) -> Result<TrashedSessionEntry, String> {
    let resolved_entry = validate_trash_entry_dir(data_dir, entry_dir)?;
    let manifest_path = resolved_entry.join(SESSION_TRASH_MANIFEST_NAME);
    let meta = fs::symlink_metadata(&manifest_path)
        .map_err(|error| format!("读取回收站清单失败（{}）：{error}", manifest_path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "回收站清单不是普通文件或包含符号链接：{}",
            manifest_path.display()
        ));
    }
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("读取回收站清单失败（{}）：{error}", manifest_path.display()))?;
    let manifest: SessionTrashManifest = serde_json::from_str(&raw)
        .map_err(|error| format!("解析回收站清单失败（{}）：{error}", manifest_path.display()))?;
    if manifest.version != SESSION_TRASH_MANIFEST_VERSION {
        return Err(format!(
            "不支持的回收站清单版本（{}）：{}",
            manifest.version,
            manifest_path.display()
        ));
    }
    Ok(TrashedSessionEntry {
        entry_dir: resolved_entry,
        manifest_path,
        manifest,
    })
}

/// 列出 `<app_data>/session-trash/` 下全部可恢复的会话回收站条目（按移入时间倒序）。
pub fn list_trashed_sessions(data_dir: &Path) -> Result<Vec<TrashedSessionEntry>, String> {
    let root = session_trash_root(data_dir);
    let root_meta = match fs::symlink_metadata(&root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!("读取回收站目录失败（{}）：{error}", root.display()));
        }
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(format!("回收站根目录无效或为符号链接：{}", root.display()));
    }

    let mut entries = Vec::new();
    let source_dirs = fs::read_dir(&root)
        .map_err(|error| format!("遍历回收站目录失败（{}）：{error}", root.display()))?;
    for source_entry in source_dirs {
        let source_entry = source_entry
            .map_err(|error| format!("遍历回收站目录失败（{}）：{error}", root.display()))?;
        let source_path = source_entry.path();
        let Ok(source_meta) = fs::symlink_metadata(&source_path) else {
            continue;
        };
        if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
            continue;
        }
        let item_dirs = fs::read_dir(&source_path).map_err(|error| {
            format!(
                "遍历回收站来源目录失败（{}）：{error}",
                source_path.display()
            )
        })?;
        for item_entry in item_dirs {
            let item_entry = item_entry.map_err(|error| {
                format!(
                    "遍历回收站来源目录失败（{}）：{error}",
                    source_path.display()
                )
            })?;
            let item_path = item_entry.path();
            let Ok(item_meta) = fs::symlink_metadata(&item_path) else {
                continue;
            };
            if item_meta.file_type().is_symlink() || !item_meta.is_dir() {
                continue;
            }
            if !item_path.join(SESSION_TRASH_MANIFEST_NAME).exists() {
                continue;
            }
            entries.push(read_trash_manifest(data_dir, &item_path)?);
        }
    }

    entries.sort_by(|left, right| {
        right
            .manifest
            .trashed_at
            .cmp(&left.manifest.trashed_at)
            .then_with(|| right.manifest.id.cmp(&left.manifest.id))
    });
    Ok(entries)
}

/// 仅当回收站条目 `files/` 已确认完全为空时，清理本应用创建的 `session.json` 清单与空包装目录。
/// 绝不触碰任何用户会话文件。
pub(crate) fn cleanup_empty_trash_entry(data_dir: &Path, entry_dir: &Path) -> Result<(), String> {
    let resolved_entry = validate_trash_entry_dir(data_dir, entry_dir)?;
    let files_dir = resolved_entry.join(SESSION_TRASH_FILES_DIR);
    if files_dir.exists() {
        let mut remaining = fs::read_dir(&files_dir).map_err(|error| {
            format!("检查回收站文件目录失败（{}）：{error}", files_dir.display())
        })?;
        if remaining.next().is_some() {
            return Err(format!(
                "回收站文件目录非空，拒绝清理（{}）",
                files_dir.display()
            ));
        }
    }
    let manifest_path = resolved_entry.join(SESSION_TRASH_MANIFEST_NAME);
    if manifest_path.exists() {
        check_single_component_not_symlink(&manifest_path)?;
        fs::remove_file(&manifest_path).map_err(|error| {
            format!(
                "清理已清空的回收站清单失败（{}）：{error}",
                manifest_path.display()
            )
        })?;
    }
    if files_dir.exists() {
        let _ = fs::remove_dir(&files_dir);
    }
    let _ = fs::remove_dir(&resolved_entry);
    Ok(())
}

pub(crate) fn validate_trash_entry_dir(
    data_dir: &Path,
    entry_dir: &Path,
) -> Result<PathBuf, String> {
    ensure_absolute_without_parent_dir(entry_dir)?;
    let trash_root = session_trash_root(data_dir);
    let root_meta = fs::symlink_metadata(&trash_root)
        .map_err(|error| format!("回收站根目录不可访问（{}）：{error}", trash_root.display()))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(format!(
            "回收站根目录无效或为符号链接：{}",
            trash_root.display()
        ));
    }
    let canon_root = dunce::canonicalize(&trash_root).map_err(|error| {
        format!(
            "规范化回收站根目录失败（{}）：{error}",
            trash_root.display()
        )
    })?;

    let rel = entry_dir
        .strip_prefix(&trash_root)
        .or_else(|_| entry_dir.strip_prefix(&canon_root))
        .map_err(|_| format!("路径不在回收站目录内：{}", entry_dir.display()))?;
    let mut parts = Vec::new();
    let mut cur = canon_root.clone();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => {
                cur.push(part);
                check_single_component_not_symlink(&cur)?;
                parts.push(part);
            }
            Component::CurDir => {}
            _ => {
                return Err(format!("回收站条目路径非法：{}", entry_dir.display()));
            }
        }
    }
    if parts.len() != 2 {
        return Err(format!(
            "回收站条目必须位于 <session-trash>/<source>/<entry>/：{}",
            entry_dir.display()
        ));
    }
    let canon_entry = dunce::canonicalize(&cur)
        .map_err(|error| format!("规范化回收站条目失败（{}）：{error}", entry_dir.display()))?;
    if !canon_entry.starts_with(&canon_root) || !canon_entry.is_dir() {
        return Err(format!("回收站条目无效：{}", entry_dir.display()));
    }
    Ok(canon_entry)
}

pub(crate) fn validate_trash_item_path(
    entry_dir: &Path,
    trash_rel_path: &str,
) -> Result<PathBuf, String> {
    let rel = Path::new(trash_rel_path);
    if rel.is_absolute() {
        return Err(format!("回收站清单中的相对路径非法：{trash_rel_path}"));
    }
    let mut components = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => components.push(part),
            _ => return Err(format!("回收站清单中的相对路径非法：{trash_rel_path}")),
        }
    }
    if components.len() != 2 || components[0] != SESSION_TRASH_FILES_DIR {
        return Err(format!("回收站清单中的文件定位非法：{trash_rel_path}"));
    }
    let mut cur = entry_dir.to_path_buf();
    for part in components {
        cur.push(part);
        if !check_single_component_not_symlink(&cur)? {
            return Err(format!("回收站中的会话文件缺失：{}", cur.display()));
        }
    }
    let canon_entry =
        dunce::canonicalize(entry_dir).map_err(|error| format!("规范化回收站条目失败：{error}"))?;
    let canon_item = dunce::canonicalize(&cur)
        .map_err(|error| format!("规范化回收站文件失败（{}）：{error}", cur.display()))?;
    if !canon_item.starts_with(canon_entry.join(SESSION_TRASH_FILES_DIR)) {
        return Err(format!("回收站文件路径越界：{trash_rel_path}"));
    }
    Ok(canon_item)
}

pub(crate) fn create_unique_trash_entry_dir(
    source_trash_dir: &Path,
    session_id: &str,
    now: SystemTime,
) -> Result<(String, PathBuf), String> {
    let ts = DateTime::<Utc>::from(now).format("%Y%m%dT%H%M%SZ");
    let safe_id = sanitize_path_segment(session_id, 48, "session");
    let base = format!("{ts}-{safe_id}");
    for attempt in 0..=999u32 {
        let candidate_id = if attempt == 0 {
            base.clone()
        } else {
            format!("{base}-{attempt:03}")
        };
        let candidate = source_trash_dir.join(&candidate_id);
        match fs::create_dir(&candidate) {
            Ok(()) => {
                let canonical = dunce::canonicalize(&candidate).map_err(|error| {
                    format!(
                        "规范化回收站条目目录失败（{}）：{error}",
                        candidate.display()
                    )
                })?;
                return Ok((candidate_id, canonical));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "创建回收站条目目录失败（{}）：{error}",
                    candidate.display()
                ));
            }
        }
    }
    Err(format!(
        "创建唯一回收站条目目录失败（冲突过多）：{}",
        source_trash_dir.display()
    ))
}

pub(crate) fn write_manifest_atomic(
    entry_dir: &Path,
    manifest_path: &Path,
    manifest: &SessionTrashManifest,
) -> Result<(), String> {
    let encoded = serde_json::to_string_pretty(manifest)
        .map_err(|error| format!("序列化回收站恢复清单失败：{error}"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(entry_dir)
        .map_err(|error| format!("创建恢复清单临时文件失败：{error}"))?;
    tmp.as_file_mut()
        .write_all(encoded.as_bytes())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|error| format!("写入恢复清单临时文件失败：{error}"))?;
    tmp.persist(manifest_path)
        .map_err(|error| format!("保存回收站恢复清单失败：{}", error.error))?;
    Ok(())
}

pub(crate) fn sanitize_path_segment(raw: &str, max_len: usize, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(max_len));
    let mut last_underscore = false;
    for ch in raw.chars() {
        if cleaned.len() >= max_len {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '.' {
            cleaned.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            cleaned.push('_');
            last_underscore = true;
        }
    }
    let trimmed = cleaned.trim_matches(|ch| ch == '_' || ch == '-' || ch == '.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

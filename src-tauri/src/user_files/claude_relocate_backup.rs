//! Claude Code 项目迁移字节级原件备份、停放、原子切换与回滚原语（#530 / ADR 0037）。
//!
//! 仅通过原子重命名或校验过的字节级复制留存原件，绝不永久删除用户源文件。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use super::claude_relocate::ClaudeRelocateSnapshot;
use super::claude_relocate_inspect::sha256_file;
use super::claude_relocate_rewrite::copy_file_byte_for_byte;
use super::session_create::ensure_target_absent;
use super::session_trash::is_cross_device_error;
use super::session_trash_manifest::sanitize_path_segment;

pub(super) const BACKUP_ORIGINAL_SUBDIR: &str = "original";
pub(super) const BACKUP_MANIFEST_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum BackupStatus {
    Staging,
    Publishing,
    Committed,
    RolledBack,
    PartialRollback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ClaudeRelocateBackupManifest {
    pub(super) version: u32,
    pub(super) id: String,
    pub(super) created_at: String,
    pub(super) status: BackupStatus,
    pub(super) source_project_path: String,
    pub(super) target_project_path: String,
    pub(super) source_storage_dir: String,
    pub(super) target_storage_dir: String,
    pub(super) confirm_token: String,
    pub(super) file_count: u32,
    pub(super) total_bytes: u64,
}

pub(super) struct ParkedSource {
    /// 供回滚恢复原目录的同文件系统路径。
    rollback_from: PathBuf,
    /// 若为跨设备兜底，此 `TempDir` 持有临时停放副本并在提交成功后释放；同文件系统移动时为 `None`。
    _cross_device_guard: Option<TempDir>,
}

pub(super) fn park_original_source_dir(
    snapshot: &ClaudeRelocateSnapshot,
    projects_root: &Path,
    backup_original_dir: &Path,
) -> Result<ParkedSource, String> {
    ensure_target_absent(backup_original_dir)?;
    match fs::rename(&snapshot.storage.canonical_source_dir, backup_original_dir) {
        Ok(()) => Ok(ParkedSource {
            rollback_from: backup_original_dir.to_path_buf(),
            _cross_device_guard: None,
        }),
        Err(error) if is_cross_device_error(&error) => {
            copy_directory_byte_for_byte_verified(snapshot, backup_original_dir)?;
            let guard = tempfile::Builder::new()
                .prefix(".mabiao-relocate-parked-")
                .tempdir_in(projects_root)
                .map_err(|err| format!("创建原目录停放区失败：{err}"))?;
            let parked_path = guard.path().join(BACKUP_ORIGINAL_SUBDIR);
            atomic_rename_no_replace(&snapshot.storage.canonical_source_dir, &parked_path)?;
            Ok(ParkedSource {
                rollback_from: parked_path,
                _cross_device_guard: Some(guard),
            })
        }
        Err(error) => Err(format!(
            "将原 Claude 会话目录移入备份区失败（{} -> {}）：{error}",
            snapshot.storage.canonical_source_dir.display(),
            backup_original_dir.display()
        )),
    }
}

fn copy_directory_byte_for_byte_verified(
    snapshot: &ClaudeRelocateSnapshot,
    backup_original_dir: &Path,
) -> Result<(), String> {
    fs::create_dir(backup_original_dir).map_err(|error| {
        format!(
            "创建原件备份目录失败（{}）：{error}",
            backup_original_dir.display()
        )
    })?;
    for entry in snapshot.entries.iter().filter(|item| item.is_dir) {
        fs::create_dir_all(backup_original_dir.join(&entry.rel_path))
            .map_err(|error| format!("创建备份子目录失败（{}）：{error}", entry.rel_path))?;
    }
    for entry in snapshot.entries.iter().filter(|item| !item.is_dir) {
        let src = snapshot.storage.canonical_source_dir.join(&entry.rel_path);
        let dst = backup_original_dir.join(&entry.rel_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建备份父目录失败（{}）：{error}", parent.display()))?;
        }
        copy_file_byte_for_byte(&src, &dst)?;
        let copied_sha = sha256_file(&dst)?;
        if copied_sha != entry.content_sha256 {
            return Err(format!(
                "字节级原件备份校验失败（{}）：摘要不一致",
                entry.rel_path
            ));
        }
    }
    Ok(())
}

pub(super) fn rollback_source_dir(
    parked: &ParkedSource,
    canonical_source_dir: &Path,
) -> Result<(), String> {
    atomic_rename_no_replace(&parked.rollback_from, canonical_source_dir)
}

pub(super) fn format_rollback_error(
    cause: &str,
    rollback_err: Option<&str>,
    backup_dir: &Path,
) -> String {
    match rollback_err {
        None => format!("Claude 项目会话迁移失败（已自动完整回滚恢复原目录）：{cause}"),
        Some(err) => format!(
            "Claude 项目会话迁移失败（{cause}），且自动回滚部分失败（{err}）；原件已保留在备份目录 {}，请手动核对",
            backup_dir.display()
        ),
    }
}

pub(super) fn atomic_rename_no_replace(src: &Path, dst: &Path) -> Result<(), String> {
    ensure_target_absent(dst)?;
    fs::rename(src, dst).map_err(|error| {
        format!(
            "原子切换目录失败（{} -> {}）：{error}",
            src.display(),
            dst.display()
        )
    })
}

pub(super) fn create_unique_backup_entry_dir(
    backup_parent: &Path,
    src_slug: &str,
    now: SystemTime,
) -> Result<(String, PathBuf), String> {
    let ts = DateTime::<Utc>::from(now).format("%Y%m%dT%H%M%SZ");
    let safe_slug = sanitize_path_segment(src_slug, 48, "project");
    let base = format!("{ts}-{safe_slug}");
    for attempt in 0..=999u32 {
        let candidate_id = if attempt == 0 {
            base.clone()
        } else {
            format!("{base}-{attempt:03}")
        };
        let candidate = backup_parent.join(&candidate_id);
        match fs::create_dir(&candidate) {
            Ok(()) => {
                let canonical = dunce::canonicalize(&candidate).map_err(|error| {
                    format!("规范化迁移备份目录失败（{}）：{error}", candidate.display())
                })?;
                return Ok((candidate_id, canonical));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "创建迁移备份目录失败（{}）：{error}",
                    candidate.display()
                ));
            }
        }
    }
    Err(format!(
        "创建唯一迁移备份目录失败（冲突过多）：{}",
        backup_parent.display()
    ))
}

pub(super) fn write_backup_manifest_atomic(
    entry_dir: &Path,
    manifest_path: &Path,
    manifest: &ClaudeRelocateBackupManifest,
) -> Result<(), String> {
    let encoded = serde_json::to_string_pretty(manifest)
        .map_err(|error| format!("序列化迁移备份清单失败：{error}"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(entry_dir)
        .map_err(|error| format!("创建迁移备份清单临时文件失败：{error}"))?;
    tmp.as_file_mut()
        .write_all(encoded.as_bytes())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|error| format!("写入迁移备份清单临时文件失败：{error}"))?;
    tmp.persist(manifest_path)
        .map_err(|error| format!("保存迁移备份清单失败：{}", error.error))?;
    Ok(())
}

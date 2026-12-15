//! 受控会话移入/移出回收站与自动回滚状态机（ADR 0037 / 修订 ADR 0010）。
//!
//! 强制红线：
//! - 全文件零删除调用；仅通过 `rename` 在受信任根与回收站之间移动
//! - 每完成一项即刷新渐进式恢复清单 `session.json`
//! - 中途失败逆序全量回滚；若回滚部分失败则保留准确恢复清单，绝不覆写原件

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};

use crate::domain::Source;
use crate::scan_paths::ScanEnv;

use super::mtime_rfc3339;
use super::session_create::{ensure_dirs_no_symlink, ensure_target_absent};
use super::session_locks::check_session_mutation_safety;
use super::session_trash_manifest::{
    cleanup_empty_trash_entry, create_unique_trash_entry_dir, read_trash_manifest,
    sanitize_path_segment, session_trash_root, validate_trash_item_path, write_manifest_atomic,
    RestoreSessionResult, SessionTrashManifest, SessionTrashStatus, TrashedItemKind,
    TrashedSessionEntry, TrashedSessionItem, SESSION_TRASH_FILES_DIR, SESSION_TRASH_MANIFEST_NAME,
    SESSION_TRASH_MANIFEST_VERSION,
};
use super::session_trust::{
    ensure_directory_tree_safe, ensure_not_third_party_database_path,
    ensure_pure_file_session_source, validate_trusted_new_session_path, MAX_DIR_WALK_DEPTH,
};

struct TrashEntryState {
    entry_dir: PathBuf,
    manifest_path: PathBuf,
    manifest: SessionTrashManifest,
}

struct MovedRecord {
    from: PathBuf,
    to: PathBuf,
    item: TrashedSessionItem,
}

struct PlannedRestore {
    trash_abs: PathBuf,
    original_resolved: PathBuf,
    item: TrashedSessionItem,
}

/// 将经安全门禁放行的纯文件会话移入 `<app_data>/session-trash/<source>/<ts>-<id>/`，
/// 每移动一项即原子刷新渐进式恢复清单 `session.json`；中途失败自动逆序全量回滚。
pub fn move_session_to_trash(
    scan_env: &ScanEnv,
    data_dir: &Path,
    source: Source,
    session_id: &str,
    paths: &[PathBuf],
    now: SystemTime,
) -> Result<TrashedSessionEntry, String> {
    move_session_to_trash_with_mover(
        scan_env,
        data_dir,
        source,
        session_id,
        paths,
        now,
        atomic_move_no_replace,
    )
}

/// 允许测试注入移动函数的回收站移入实现，用于确定性验证中途失败与回滚。
pub(crate) fn move_session_to_trash_with_mover<F>(
    scan_env: &ScanEnv,
    data_dir: &Path,
    source: Source,
    session_id: &str,
    paths: &[PathBuf],
    now: SystemTime,
    mut mover: F,
) -> Result<TrashedSessionEntry, String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let canonical_paths = check_session_mutation_safety(scan_env, source, paths, now)?;
    let source_trash_dir = session_trash_root(data_dir).join(source.as_str());
    ensure_dirs_no_symlink(&source_trash_dir)?;

    let (entry_id, entry_dir) = create_unique_trash_entry_dir(&source_trash_dir, session_id, now)?;
    let files_dir = entry_dir.join(SESSION_TRASH_FILES_DIR);
    if let Err(error) = fs::create_dir(&files_dir) {
        let _ = cleanup_empty_trash_entry(data_dir, &entry_dir);
        return Err(format!("创建回收站文件存储目录失败：{error}"));
    }

    let manifest_path = entry_dir.join(SESSION_TRASH_MANIFEST_NAME);
    let mut state = TrashEntryState {
        entry_dir,
        manifest_path,
        manifest: SessionTrashManifest {
            version: SESSION_TRASH_MANIFEST_VERSION,
            id: entry_id,
            source: source.as_str().to_string(),
            session_id: session_id.to_string(),
            trashed_at: DateTime::<Utc>::from(now).to_rfc3339_opts(SecondsFormat::Secs, true),
            status: SessionTrashStatus::Moving,
            planned_count: canonical_paths.len(),
            items: Vec::with_capacity(canonical_paths.len()),
        },
    };
    if let Err(error) =
        write_manifest_atomic(&state.entry_dir, &state.manifest_path, &state.manifest)
    {
        let _ = cleanup_empty_trash_entry(data_dir, &state.entry_dir);
        return Err(error);
    }

    let mut moved: Vec<MovedRecord> = Vec::with_capacity(canonical_paths.len());
    let total = canonical_paths.len();

    for (index, original_path) in canonical_paths.iter().enumerate() {
        let step_result = move_single_item_to_trash(
            &mut state,
            &mut moved,
            original_path,
            index,
            total,
            &mut mover,
        );
        if let Err(error) = step_result {
            return Err(rollback_trash_move(
                data_dir, &mut state, &moved, &mut mover, &error,
            ));
        }
    }

    Ok(TrashedSessionEntry {
        entry_dir: state.entry_dir,
        manifest_path: state.manifest_path,
        manifest: state.manifest,
    })
}

fn move_single_item_to_trash<F>(
    state: &mut TrashEntryState,
    moved: &mut Vec<MovedRecord>,
    original_path: &Path,
    index: usize,
    total: usize,
    mover: &mut F,
) -> Result<(), String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let (kind, byte_size, original_mtime) = inspect_source_item(original_path)?;
    let safe_name = sanitize_path_segment(
        original_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("item"),
        64,
        "item",
    );
    let trash_rel = format!("{SESSION_TRASH_FILES_DIR}/{index:04}__{safe_name}");
    let trash_abs = state.entry_dir.join(&trash_rel);
    ensure_target_absent(&trash_abs)?;
    mover(original_path, &trash_abs)?;

    let item = TrashedSessionItem {
        original_path: original_path.to_string_lossy().into_owned(),
        trash_rel_path: trash_rel,
        kind,
        byte_size,
        original_mtime,
    };
    moved.push(MovedRecord {
        from: original_path.to_path_buf(),
        to: trash_abs,
        item: item.clone(),
    });
    state.manifest.items.push(item);
    state.manifest.status = if index + 1 == total {
        SessionTrashStatus::Ready
    } else {
        SessionTrashStatus::Moving
    };
    write_manifest_atomic(&state.entry_dir, &state.manifest_path, &state.manifest)
}

/// 从回收站条目恢复会话文件至原路径（`no-replace` 拒绝覆盖既有原件；中途失败自动回滚回回收站）。
pub fn restore_session_from_trash(
    scan_env: &ScanEnv,
    data_dir: &Path,
    entry_dir: &Path,
) -> Result<RestoreSessionResult, String> {
    restore_session_from_trash_with_mover(scan_env, data_dir, entry_dir, atomic_move_no_replace)
}

/// 允许测试注入移动函数的回收站恢复实现，用于确定性验证中途失败与回滚。
pub(crate) fn restore_session_from_trash_with_mover<F>(
    scan_env: &ScanEnv,
    data_dir: &Path,
    entry_dir: &Path,
    mut mover: F,
) -> Result<RestoreSessionResult, String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let entry = read_trash_manifest(data_dir, entry_dir)?;
    let source = Source::parse(&entry.manifest.source)
        .ok_or_else(|| format!("回收站清单中的来源无效：{}", entry.manifest.source))?;
    ensure_pure_file_session_source(source)?;
    if entry.manifest.items.is_empty() {
        return Err(format!(
            "回收站清单没有可恢复的文件项：{}",
            entry.manifest_path.display()
        ));
    }

    // 阶段 0：全量前置校验（零磁盘修改）
    let mut planned: Vec<PlannedRestore> = Vec::with_capacity(entry.manifest.items.len());
    for item in &entry.manifest.items {
        let trash_abs = validate_trash_item_path(&entry.entry_dir, &item.trash_rel_path)?;
        ensure_not_third_party_database_path(&trash_abs)?;
        if fs::symlink_metadata(&trash_abs)
            .map(|meta| meta.is_dir())
            .unwrap_or(false)
        {
            ensure_directory_tree_safe(&trash_abs, 0)?;
        }
        let original_resolved =
            validate_trusted_new_session_path(scan_env, source, Path::new(&item.original_path))?;
        ensure_target_absent(&original_resolved)?;
        if planned.iter().any(|existing| {
            existing.original_resolved == original_resolved
                || existing.original_resolved.starts_with(&original_resolved)
                || original_resolved.starts_with(&existing.original_resolved)
        }) {
            return Err(format!(
                "回收站清单存在重复或重叠的恢复目标路径：{}",
                original_resolved.display()
            ));
        }
        planned.push(PlannedRestore {
            trash_abs,
            original_resolved,
            item: item.clone(),
        });
    }

    // 阶段 1：渐进恢复 + 失败回滚
    let session_id = entry.manifest.session_id.clone();
    let mut state = TrashEntryState {
        entry_dir: entry.entry_dir,
        manifest_path: entry.manifest_path,
        manifest: entry.manifest,
    };
    let mut restored: Vec<MovedRecord> = Vec::with_capacity(planned.len());
    let mut restored_paths = Vec::with_capacity(planned.len());

    for step in planned {
        let target_path = step.original_resolved.clone();
        let step_result = restore_single_item(
            scan_env,
            source,
            &mut state,
            &mut restored,
            step,
            &mut mover,
        );
        if let Err(error) = step_result {
            return Err(rollback_trash_restore(
                &mut state, &restored, &mut mover, &error,
            ));
        }
        restored_paths.push(target_path);
    }

    cleanup_empty_trash_entry(data_dir, &state.entry_dir)?;
    Ok(RestoreSessionResult {
        source,
        session_id,
        restored_paths,
    })
}

fn restore_single_item<F>(
    scan_env: &ScanEnv,
    source: Source,
    state: &mut TrashEntryState,
    restored: &mut Vec<MovedRecord>,
    step: PlannedRestore,
    mover: &mut F,
) -> Result<(), String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let parent = step
        .original_resolved
        .parent()
        .ok_or_else(|| format!("恢复目标缺少父目录：{}", step.original_resolved.display()))?;
    ensure_dirs_no_symlink(parent)?;
    let checked = validate_trusted_new_session_path(scan_env, source, &step.original_resolved)?;
    ensure_target_absent(&checked)?;
    mover(&step.trash_abs, &checked)?;

    let trash_rel = step.item.trash_rel_path.clone();
    restored.push(MovedRecord {
        from: step.trash_abs,
        to: checked,
        item: step.item,
    });
    state
        .manifest
        .items
        .retain(|candidate| candidate.trash_rel_path != trash_rel);

    if !state.manifest.items.is_empty() {
        state.manifest.status = SessionTrashStatus::Restoring;
        write_manifest_atomic(&state.entry_dir, &state.manifest_path, &state.manifest)?;
    }
    Ok(())
}

fn rollback_trash_move<F>(
    data_dir: &Path,
    state: &mut TrashEntryState,
    moved: &[MovedRecord],
    mover: &mut F,
    cause: &str,
) -> String
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let rollback_errors = reverse_moved_records(moved, mover, |record| {
        state
            .manifest
            .items
            .retain(|candidate| candidate.trash_rel_path != record.item.trash_rel_path);
    });

    if rollback_errors.is_empty() && state.manifest.items.is_empty() {
        let _ = cleanup_empty_trash_entry(data_dir, &state.entry_dir);
        return format!("移入回收站失败（已自动完整回滚所有已移动文件）：{cause}");
    }

    state.manifest.status = SessionTrashStatus::PartialRollback;
    let persist_suffix =
        write_manifest_atomic(&state.entry_dir, &state.manifest_path, &state.manifest)
            .err()
            .map(|error| format!("（更新恢复清单失败：{error}）"))
            .unwrap_or_default();
    format!(
        "移入回收站失败（{cause}），且自动回滚部分失败（{}）；未回滚文件已安全保留在回收站清单 {}，可稍后恢复{persist_suffix}",
        rollback_errors.join("；"),
        state.manifest_path.display()
    )
}

fn rollback_trash_restore<F>(
    state: &mut TrashEntryState,
    restored: &[MovedRecord],
    mover: &mut F,
    cause: &str,
) -> String
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let rollback_errors = reverse_moved_records(restored, mover, |record| {
        if !state
            .manifest
            .items
            .iter()
            .any(|existing| existing.trash_rel_path == record.item.trash_rel_path)
        {
            state.manifest.items.push(record.item.clone());
        }
    });

    state.manifest.status = if rollback_errors.is_empty() {
        SessionTrashStatus::Ready
    } else {
        SessionTrashStatus::PartialRollback
    };
    let persist_suffix =
        write_manifest_atomic(&state.entry_dir, &state.manifest_path, &state.manifest)
            .err()
            .map(|error| format!("（更新恢复清单失败：{error}）"))
            .unwrap_or_default();

    if rollback_errors.is_empty() {
        format!("从回收站恢复失败（已自动回滚回回收站，原条目完整保留）：{cause}{persist_suffix}")
    } else {
        format!(
            "从回收站恢复失败（{cause}），且部分回滚失败（{}）；剩余恢复清单保存在 {}{persist_suffix}",
            rollback_errors.join("；"),
            state.manifest_path.display()
        )
    }
}

fn reverse_moved_records<F, G>(
    records: &[MovedRecord],
    mover: &mut F,
    mut on_reverted: G,
) -> Vec<String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
    G: FnMut(&MovedRecord),
{
    let mut errors = Vec::new();
    for record in records.iter().rev() {
        let step_result =
            ensure_target_absent(&record.from).and_then(|()| mover(&record.to, &record.from));
        match step_result {
            Ok(()) => on_reverted(record),
            Err(error) => errors.push(format!(
                "{} -> {}：{error}",
                record.to.display(),
                record.from.display()
            )),
        }
    }
    errors
}

fn atomic_move_no_replace(src: &Path, dst: &Path) -> Result<(), String> {
    ensure_target_absent(dst)?;
    fs::rename(src, dst).map_err(|error| {
        if is_cross_device_error(&error) {
            format!(
                "源路径与目标不在同一文件系统，拒绝跨设备复制后删除原件（{} -> {}）：{error}",
                src.display(),
                dst.display()
            )
        } else {
            format!(
                "移动会话路径失败（{} -> {}）：{error}",
                src.display(),
                dst.display()
            )
        }
    })
}

pub(super) fn is_cross_device_error(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(unix)]
    if error.raw_os_error() == Some(18) {
        return true;
    }
    #[cfg(windows)]
    if error.raw_os_error() == Some(17) {
        return true;
    }
    false
}

fn inspect_source_item(path: &Path) -> Result<(TrashedItemKind, u64, Option<String>), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("读取会话路径元数据失败（{}）：{error}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("路径包含符号链接，拒绝操作：{}", path.display()));
    }
    let mtime = mtime_rfc3339(&meta);
    if meta.is_dir() {
        let size = dir_byte_size(path, 0)?;
        Ok((TrashedItemKind::Directory, size, mtime))
    } else if meta.is_file() {
        Ok((TrashedItemKind::File, meta.len(), mtime))
    } else {
        Err(format!(
            "目标路径既不是普通文件也不是目录：{}",
            path.display()
        ))
    }
}

fn dir_byte_size(dir: &Path, depth: usize) -> Result<u64, String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err(format!(
            "会话目录层级超过安全上限（{} 层）：{}",
            MAX_DIR_WALK_DEPTH,
            dir.display()
        ));
    }
    let mut total = 0u64;
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("读取目录体积失败（{}）：{error}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("遍历目录体积失败（{}）：{error}", dir.display()))?;
        let child = entry.path();
        let meta = fs::symlink_metadata(&child)
            .map_err(|error| format!("读取元数据失败（{}）：{error}", child.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "会话目录内包含符号链接，拒绝操作：{}",
                child.display()
            ));
        }
        if meta.is_dir() {
            total = total.saturating_add(dir_byte_size(&child, depth + 1)?);
        } else if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

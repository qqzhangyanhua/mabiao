//! 受控会话文件操作的活跃写入窗口与已知原生锁检查（ADR 0037）。
//!
//! 负责：
//! - 60 秒活跃写入窗口检查（`mtime`，覆盖单文件与目录树全部后代，未来时间 fail-closed）
//! - 已知原生锁检查（Antigravity `presence/*.lock`、Codex `thread-writer-locks` 与目标 `*.lock`）
//! - 组合安全校验入口 `check_session_mutation_safety`

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::domain::Source;
use crate::scan_paths::ScanEnv;

use super::session_trust::{validate_trusted_session_path, MAX_DIR_WALK_DEPTH};

/// 活跃写入保护窗口（秒）：最近 60 秒内有修改的会话文件/目录禁止清理或迁移（ADR 0037）。
pub const ACTIVE_WRITE_WINDOW_SECS: u64 = 60;

/// 校验所有目标路径（若为目录则递归校验其全部后代）均已超出 60 秒活跃写入窗口。
///
/// 未来修改时间（时钟偏移或并发写）按不安全处理并拒绝（fail-closed）。
pub fn check_active_write_window(paths: &[PathBuf], now: SystemTime) -> Result<(), String> {
    let window = Duration::from_secs(ACTIVE_WRITE_WINDOW_SECS);
    for path in paths {
        check_path_mtime_window(path, now, window, 0)?;
    }
    Ok(())
}

fn check_path_mtime_window(
    path: &Path,
    now: SystemTime,
    window: Duration,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err(format!(
            "会话目录层级超过安全上限（{} 层），拒绝操作：{}",
            MAX_DIR_WALK_DEPTH,
            path.display()
        ));
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("读取会话文件修改时间失败（{}）：{error}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("路径包含符号链接，拒绝操作：{}", path.display()));
    }
    let modified = meta
        .modified()
        .map_err(|error| format!("无法获取会话文件修改时间（{}）：{error}", path.display()))?;
    match now.duration_since(modified) {
        Ok(age) if age >= window => {}
        Ok(age) => {
            return Err(format!(
                "目标会话在最近 {} 秒内仍有活跃写入（距上次修改 {} 秒），已拒绝操作：{}",
                ACTIVE_WRITE_WINDOW_SECS,
                age.as_secs(),
                path.display()
            ));
        }
        Err(_) => {
            return Err(format!(
                "目标会话修改时间晚于当前时间（疑似活跃写入），已拒绝操作：{}",
                path.display()
            ));
        }
    }
    if meta.is_dir() {
        let entries = fs::read_dir(path)
            .map_err(|error| format!("读取会话目录失败（{}）：{error}", path.display()))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("遍历会话目录失败（{}）：{error}", path.display()))?;
            check_path_mtime_window(&entry.path(), now, window, depth + 1)?;
        }
    }
    Ok(())
}

/// 检查已知原生活跃锁与目标会话锁文件（ADR 0037）：
/// - Antigravity（`agy`）：`<root>/presence/*.lock`
/// - Codex：`<root>/thread-writer-locks`（锁文件或非空锁目录）
/// - 通用：目标路径同级 `<path>.lock` 或目录型会话内任何 `*.lock`
pub fn check_native_locks(
    scan_env: &ScanEnv,
    source: Source,
    paths: &[PathBuf],
) -> Result<(), String> {
    let relevant_roots = relevant_effective_roots(scan_env, source, paths);
    match source {
        Source::Agy => {
            for root in &relevant_roots {
                check_antigravity_presence_locks(root)?;
            }
        }
        Source::Codex => {
            for root in &relevant_roots {
                check_codex_writer_locks(root)?;
            }
        }
        _ => {}
    }
    for path in paths {
        check_target_lock_files(path, 0)?;
    }
    Ok(())
}

/// 对待清理或迁移的会话路径列表执行完整安全校验：
/// 1. 逐项校验受信任 `ScanEnv` 纯文件根、非符号链接、非第三方数据库；
/// 2. 拒绝空列表、重复路径或父子重叠路径；
/// 3. 60 秒活跃写入窗口检查；
/// 4. 已知原生锁（Antigravity / Codex / 目标 `.lock`）检查。
pub fn check_session_mutation_safety(
    scan_env: &ScanEnv,
    source: Source,
    paths: &[PathBuf],
    now: SystemTime,
) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Err("待操作的会话路径列表为空".to_string());
    }
    let mut canonical = Vec::with_capacity(paths.len());
    for path in paths {
        canonical.push(validate_trusted_session_path(scan_env, source, path)?);
    }
    ensure_no_duplicate_or_overlapping_paths(&canonical)?;
    check_active_write_window(&canonical, now)?;
    check_native_locks(scan_env, source, &canonical)?;
    Ok(canonical)
}

fn ensure_no_duplicate_or_overlapping_paths(paths: &[PathBuf]) -> Result<(), String> {
    for (index, left) in paths.iter().enumerate() {
        for right in &paths[index + 1..] {
            if left == right {
                return Err(format!("会话路径列表中存在重复路径：{}", left.display()));
            }
            if left.starts_with(right) || right.starts_with(left) {
                return Err(format!(
                    "会话路径列表中存在父子重叠路径：{} 与 {}",
                    left.display(),
                    right.display()
                ));
            }
        }
    }
    Ok(())
}

fn relevant_effective_roots(scan_env: &ScanEnv, source: Source, paths: &[PathBuf]) -> Vec<PathBuf> {
    let all = scan_env.effective_roots(source);
    if paths.is_empty() {
        return all;
    }
    let matched: Vec<PathBuf> = all
        .iter()
        .filter(|root| paths.iter().any(|path| path_belongs_to_root(path, root)))
        .cloned()
        .collect();
    if matched.is_empty() {
        all
    } else {
        matched
    }
}

fn path_belongs_to_root(path: &Path, root: &Path) -> bool {
    if path.starts_with(root) {
        return true;
    }
    let canon_root = dunce::canonicalize(root).ok();
    let canon_path = dunce::canonicalize(path).ok();
    match (canon_path, canon_root) {
        (Some(p), Some(r)) => p.starts_with(r),
        (None, Some(r)) => path.starts_with(r),
        _ => false,
    }
}

fn check_antigravity_presence_locks(root: &Path) -> Result<(), String> {
    let presence = root.join("presence");
    let meta = match fs::symlink_metadata(&presence) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "无法读取 Antigravity 锁目录（{}）：{error}",
                presence.display()
            ));
        }
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "检测到异常的 Antigravity 活跃锁路径（{}），已拒绝操作",
            presence.display()
        ));
    }
    let entries = fs::read_dir(&presence).map_err(|error| {
        format!(
            "无法读取 Antigravity 锁目录（{}）：{error}",
            presence.display()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "遍历 Antigravity 锁目录失败（{}）：{error}",
                presence.display()
            )
        })?;
        let entry_path = entry.path();
        if has_lock_extension(&entry_path) {
            return Err(format!(
                "检测到 Antigravity 活跃锁（{}），会话正在使用中，已拒绝操作",
                entry_path.display()
            ));
        }
    }
    Ok(())
}

fn check_codex_writer_locks(root: &Path) -> Result<(), String> {
    let locks = root.join("thread-writer-locks");
    let meta = match fs::symlink_metadata(&locks) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "无法读取 Codex 写锁路径（{}）：{error}",
                locks.display()
            ));
        }
    };
    if meta.file_type().is_symlink() {
        return Err(format!(
            "检测到异常的 Codex 写锁符号链接（{}），已拒绝操作",
            locks.display()
        ));
    }
    if meta.is_file() {
        return Err(format!(
            "检测到 Codex 写锁（{}），会话正在写入中，已拒绝操作",
            locks.display()
        ));
    }
    if meta.is_dir() {
        let entries = fs::read_dir(&locks)
            .map_err(|error| format!("无法读取 Codex 写锁目录（{}）：{error}", locks.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| {
                format!("遍历 Codex 写锁目录失败（{}）：{error}", locks.display())
            })?;
            let entry_path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !name_str.starts_with('.') || has_lock_extension(&entry_path) {
                return Err(format!(
                    "检测到 Codex 写锁（{}），会话正在写入中，已拒绝操作",
                    entry_path.display()
                ));
            }
        }
    }
    Ok(())
}

fn check_target_lock_files(path: &Path, depth: usize) -> Result<(), String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err(format!(
            "会话目录层级超过安全上限（{} 层），拒绝操作：{}",
            MAX_DIR_WALK_DEPTH,
            path.display()
        ));
    }
    if has_lock_extension(path) {
        return Err(format!(
            "检测到活跃锁文件（{}），已拒绝操作",
            path.display()
        ));
    }
    let mut sibling = OsString::from(path.as_os_str());
    sibling.push(".lock");
    let sibling_lock = PathBuf::from(sibling);
    match fs::symlink_metadata(&sibling_lock) {
        Ok(_) => {
            return Err(format!(
                "检测到会话锁文件（{}），会话正在使用中，已拒绝操作",
                sibling_lock.display()
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "检查会话锁文件失败（{}）：{error}",
                sibling_lock.display()
            ));
        }
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.file_type().is_symlink() && meta.is_dir() {
            let entries = fs::read_dir(path)
                .map_err(|error| format!("读取会话目录失败（{}）：{error}", path.display()))?;
            for entry in entries {
                let entry = entry
                    .map_err(|error| format!("遍历会话目录失败（{}）：{error}", path.display()))?;
                let child = entry.path();
                if has_lock_extension(&child) {
                    return Err(format!(
                        "检测到会话目录内存在活跃锁（{}），已拒绝操作",
                        child.display()
                    ));
                }
                if let Ok(child_meta) = fs::symlink_metadata(&child) {
                    if !child_meta.file_type().is_symlink() && child_meta.is_dir() {
                        check_target_lock_files(&child, depth + 1)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn has_lock_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lock"))
}

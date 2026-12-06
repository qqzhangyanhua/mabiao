//! 受控 Claude Code 项目会话目录迁移原语（#530 / ADR 0037 / 修订 ADR 0010）。
//!
//! 职责：
//! - 校验纯文件 Claude Code 项目存储目录在 `ScanEnv` 受信任根内（直接子目录）、无符号链接、
//!   无第三方数据库、无 60 秒内活跃写入、无原生锁、目标目录不存在；
//! - 只读遍历源目录并计算绑定源/目标路径及全部文件元数据与内容的 SHA-256 确认 Token；
//! - 第二阶段复验确认 Token 后，留存字节级原件备份（`<app_data>/session-relocate-backups/claude/`），
//!   在同文件系统暂存目录重写顶层 `cwd` 与 `sessions-index.json` 路径后原子切换目录；
//! - 发布失败或 SQLite 事务回调失败时自动完整回滚恢复原目录，绝不永久删除用户原件。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::conversation::trusted_path::modified_nanos;
use crate::domain::Source;
use crate::scan_paths::ScanEnv;

use super::claude_relocate_rewrite::{
    copy_file_byte_for_byte, encode_claude_project_dir, normalize_project_path,
    populate_staging_directory,
};
use super::is_plain_name;
use super::session_create::{ensure_dirs_no_symlink, ensure_target_absent};
use super::session_locks::check_session_mutation_safety;
use super::session_trash::is_cross_device_error;
use super::session_trash_manifest::{sanitize_path_segment, session_relocate_backup_root};
use super::session_trust::{
    ensure_not_third_party_database_path, trusted_pure_file_session_roots,
    validate_trusted_new_session_path, validate_trusted_session_path, MAX_DIR_WALK_DEPTH,
};

pub const CLAUDE_RELOCATE_BACKUP_MANIFEST_NAME: &str = "manifest.json";

const TOKEN_DOMAIN_TAG: &str = "mabiao-relocate-claude-v1\n";
const BACKUP_ORIGINAL_SUBDIR: &str = "original";
const BACKUP_MANIFEST_VERSION: u32 = 1;
const MAX_ENCODED_DIR_NAME_BYTES: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeProjectStoragePair {
    /// `ScanEnv` 逻辑路径（与 `ingest.rs` 扫盘路径口径一致，避免 macOS `/var` 与 `/private/var` 失配）。
    pub logical_source_dir: PathBuf,
    pub logical_target_dir: PathBuf,
    /// 经 `dunce::canonicalize` 确认后的规范物理路径。
    pub canonical_source_dir: PathBuf,
    pub canonical_target_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeRelocateFileEntry {
    /// 相对 `source_storage_dir` 的 `/` 分隔路径。
    pub rel_path: String,
    pub is_dir: bool,
    pub is_jsonl: bool,
    pub is_top_level_jsonl: bool,
    pub byte_size: u64,
    pub mtime_ns: i64,
    pub metadata_fingerprint: String,
    pub content_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeRelocateSnapshot {
    pub source_project_path: String,
    pub target_project_path: String,
    pub storage: ClaudeProjectStoragePair,
    pub entries: Vec<ClaudeRelocateFileEntry>,
    pub file_count: u32,
    pub jsonl_file_count: u32,
    pub total_bytes: u64,
    pub confirm_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeRelocateDiskOutcome<T> {
    pub snapshot: ClaudeRelocateSnapshot,
    pub backup_dir: PathBuf,
    pub backup_original_dir: PathBuf,
    pub backup_manifest_path: PathBuf,
    pub rewritten_jsonl_files: u32,
    pub rewritten_index_file: bool,
    pub tx_output: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BackupStatus {
    Staging,
    Publishing,
    Committed,
    RolledBack,
    PartialRollback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClaudeRelocateBackupManifest {
    version: u32,
    id: String,
    created_at: String,
    status: BackupStatus,
    source_project_path: String,
    target_project_path: String,
    source_storage_dir: String,
    target_storage_dir: String,
    confirm_token: String,
    file_count: u32,
    total_bytes: u64,
}

struct ParkedSource {
    /// 供回滚恢复原目录的同文件系统路径。
    rollback_from: PathBuf,
    /// 若为跨设备兜底，此 `TempDir` 持有临时停放副本并在提交成功后释放；同文件系统移动时为 `None`。
    _cross_device_guard: Option<TempDir>,
}

/// 严格只读预览：校验全部 ADR 0037 安全边界并计算绑定源/目标路径与全量文件元数据的 SHA-256 确认 Token。
pub fn inspect_claude_project_relocation(
    scan_env: &ScanEnv,
    source_project_path: &str,
    target_project_path: &str,
    source_storage_dir: &Path,
    now: SystemTime,
) -> Result<ClaudeRelocateSnapshot, String> {
    let source_project = normalize_project_path(source_project_path)?;
    let target_project = normalize_project_path(target_project_path)?;
    if source_project == target_project {
        return Err("源项目路径与目标项目路径相同，无需迁移".to_string());
    }

    let storage = resolve_and_validate_storage_pair(scan_env, source_storage_dir, &target_project)?;

    // 统一经 #523 受控底座校验：纯文件根、无符号链接、无第三方数据库、60 秒活跃写入、原生/目标锁。
    let _checked = check_session_mutation_safety(
        scan_env,
        Source::Claude,
        std::slice::from_ref(&storage.logical_source_dir),
        now,
    )?;

    ensure_target_absent(&storage.logical_target_dir)?;
    ensure_target_absent(&storage.canonical_target_dir)?;
    ensure_target_lock_absent(&storage.canonical_target_dir)?;

    let mut entries = Vec::new();
    collect_directory_snapshot(
        &storage.canonical_source_dir,
        &storage.canonical_source_dir,
        0,
        &mut entries,
    )?;
    entries.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));

    let mut file_count = 0u32;
    let mut jsonl_file_count = 0u32;
    let mut total_bytes = 0u64;
    for entry in &entries {
        if !entry.is_dir {
            file_count = file_count.saturating_add(1);
            total_bytes = total_bytes.saturating_add(entry.byte_size);
            if entry.is_jsonl {
                jsonl_file_count = jsonl_file_count.saturating_add(1);
            }
        }
    }
    if file_count == 0 {
        return Err(format!(
            "源 Claude 项目会话目录为空，没有可迁移的文件：{}",
            storage.logical_source_dir.display()
        ));
    }

    let confirm_token = compute_confirm_token(&source_project, &target_project, &storage, &entries);

    Ok(ClaudeRelocateSnapshot {
        source_project_path: source_project,
        target_project_path: target_project,
        storage,
        entries,
        file_count,
        jsonl_file_count,
        total_bytes,
        confirm_token,
    })
}

/// 第二阶段受控迁移：复验 SHA-256 确认 Token 与安全边界 → 暂存改写 → 字节级原件备份 →
/// 原子切换目录 → 执行 SQLite 事务回调；发布或回调失败自动完整回滚恢复原目录。
#[allow(clippy::too_many_arguments)]
pub fn relocate_claude_project_dir<T, F>(
    scan_env: &ScanEnv,
    data_dir: &Path,
    source_project_path: &str,
    target_project_path: &str,
    source_storage_dir: &Path,
    expected_confirm_token: &str,
    now: SystemTime,
    commit_db: F,
) -> Result<ClaudeRelocateDiskOutcome<T>, String>
where
    F: FnOnce(&ClaudeRelocateSnapshot) -> Result<T, String>,
{
    relocate_claude_project_dir_with_publisher(
        scan_env,
        data_dir,
        source_project_path,
        target_project_path,
        source_storage_dir,
        expected_confirm_token,
        now,
        atomic_rename_no_replace,
        commit_db,
    )
}

/// 允许测试注入发布函数的受控迁移实现，用于确定性验证发布失败与自动回滚。
#[allow(clippy::too_many_arguments)]
pub(crate) fn relocate_claude_project_dir_with_publisher<T, P, F>(
    scan_env: &ScanEnv,
    data_dir: &Path,
    source_project_path: &str,
    target_project_path: &str,
    source_storage_dir: &Path,
    expected_confirm_token: &str,
    now: SystemTime,
    mut publisher: P,
    commit_db: F,
) -> Result<ClaudeRelocateDiskOutcome<T>, String>
where
    P: FnMut(&Path, &Path) -> Result<(), String>,
    F: FnOnce(&ClaudeRelocateSnapshot) -> Result<T, String>,
{
    let expected_token = validate_confirm_token_format(expected_confirm_token)?;
    let snapshot = inspect_claude_project_relocation(
        scan_env,
        source_project_path,
        target_project_path,
        source_storage_dir,
        now,
    )?;
    if snapshot.confirm_token != expected_token {
        return Err(
            "确认 Token 已失效或源会话文件在预览后发生变更，请重新预览后再迁移".to_string(),
        );
    }

    let projects_root = snapshot
        .storage
        .canonical_source_dir
        .parent()
        .ok_or_else(|| "源 Claude 项目存储目录缺少父目录".to_string())?
        .to_path_buf();

    let staging = tempfile::Builder::new()
        .prefix(".mabiao-relocate-staging-")
        .tempdir_in(&projects_root)
        .map_err(|error| format!("创建迁移暂存目录失败：{error}"))?;
    let (rewritten_jsonl_files, rewritten_index_file) =
        populate_staging_directory(&snapshot, staging.path())?;

    // 暂存完成、准备切换前再次核验源文件快照与目标不存在，封堵暂存窗口内的外部并发写入。
    let rechecked = inspect_claude_project_relocation(
        scan_env,
        &snapshot.source_project_path,
        &snapshot.target_project_path,
        &snapshot.storage.logical_source_dir,
        now,
    )?;
    if rechecked.confirm_token != expected_token {
        return Err("源会话文件在迁移准备期间发生变更，已中止操作（原目录未改动）".to_string());
    }

    let backup_parent = session_relocate_backup_root(data_dir).join(Source::Claude.as_str());
    ensure_dirs_no_symlink(&backup_parent)?;
    let src_slug = snapshot
        .storage
        .canonical_source_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("project");
    let (backup_id, backup_dir) = create_unique_backup_entry_dir(&backup_parent, src_slug, now)?;
    let backup_original_dir = backup_dir.join(BACKUP_ORIGINAL_SUBDIR);
    let backup_manifest_path = backup_dir.join(CLAUDE_RELOCATE_BACKUP_MANIFEST_NAME);
    let mut manifest = ClaudeRelocateBackupManifest {
        version: BACKUP_MANIFEST_VERSION,
        id: backup_id,
        created_at: DateTime::<Utc>::from(now).to_rfc3339_opts(SecondsFormat::Secs, true),
        status: BackupStatus::Staging,
        source_project_path: snapshot.source_project_path.clone(),
        target_project_path: snapshot.target_project_path.clone(),
        source_storage_dir: snapshot
            .storage
            .logical_source_dir
            .to_string_lossy()
            .into_owned(),
        target_storage_dir: snapshot
            .storage
            .logical_target_dir
            .to_string_lossy()
            .into_owned(),
        confirm_token: snapshot.confirm_token.clone(),
        file_count: snapshot.file_count,
        total_bytes: snapshot.total_bytes,
    };
    write_backup_manifest_atomic(&backup_dir, &backup_manifest_path, &manifest)?;

    // 阶段 1：将原目录安全移入原件备份区（跨设备时先做校验过的字节级备份再同文件系统停放）。
    let parked = park_original_source_dir(&snapshot, &projects_root, &backup_original_dir)?;

    manifest.status = BackupStatus::Publishing;
    if let Err(error) = write_backup_manifest_atomic(&backup_dir, &backup_manifest_path, &manifest)
    {
        let rollback_err = rollback_source_dir(&parked, &snapshot.storage.canonical_source_dir);
        return Err(format_rollback_error(
            &format!("更新迁移备份清单失败：{error}"),
            rollback_err.err().as_deref(),
            &backup_dir,
        ));
    }

    // 阶段 2：原子发布暂存目录至目标存储目录；失败时立即回滚恢复原目录。
    if let Err(pub_error) = (|| -> Result<(), String> {
        ensure_target_absent(&snapshot.storage.canonical_target_dir)?;
        publisher(staging.path(), &snapshot.storage.canonical_target_dir)
    })() {
        let rollback_res = rollback_source_dir(&parked, &snapshot.storage.canonical_source_dir);
        manifest.status = if rollback_res.is_ok() {
            BackupStatus::RolledBack
        } else {
            BackupStatus::PartialRollback
        };
        let _ = write_backup_manifest_atomic(&backup_dir, &backup_manifest_path, &manifest);
        return Err(format_rollback_error(
            &format!("发布目标 Claude 会话目录失败：{pub_error}"),
            rollback_res.err().as_deref(),
            &backup_dir,
        ));
    }

    // 阶段 3：磁盘已切换，执行同一 SQLite 事务改键；若事务失败，完整回滚磁盘至原目录。
    let tx_output = match commit_db(&snapshot) {
        Ok(output) => output,
        Err(db_error) => {
            let revert_target =
                atomic_rename_no_replace(&snapshot.storage.canonical_target_dir, staging.path());
            let revert_source =
                rollback_source_dir(&parked, &snapshot.storage.canonical_source_dir);
            let combined_rollback_err = match (revert_target, revert_source) {
                (Ok(()), Ok(())) => None,
                (Err(e1), Ok(())) => Some(format!("撤回目标目录失败：{e1}")),
                (Ok(()), Err(e2)) => Some(format!("恢复原目录失败：{e2}")),
                (Err(e1), Err(e2)) => Some(format!("撤回目标目录失败：{e1}；恢复原目录失败：{e2}")),
            };
            manifest.status = if combined_rollback_err.is_none() {
                BackupStatus::RolledBack
            } else {
                BackupStatus::PartialRollback
            };
            let _ = write_backup_manifest_atomic(&backup_dir, &backup_manifest_path, &manifest);
            return Err(format_rollback_error(
                &format!("同步更新本地 SQLite 缓存失败：{db_error}"),
                combined_rollback_err.as_deref(),
                &backup_dir,
            ));
        }
    };

    let _ = staging.keep();
    manifest.status = BackupStatus::Committed;
    let _ = write_backup_manifest_atomic(&backup_dir, &backup_manifest_path, &manifest);

    Ok(ClaudeRelocateDiskOutcome {
        snapshot,
        backup_dir,
        backup_original_dir,
        backup_manifest_path,
        rewritten_jsonl_files,
        rewritten_index_file,
        tx_output,
    })
}

fn validate_confirm_token_format(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() != 64 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("确认 Token 格式无效，请先执行预览获取有效 SHA-256 确认 Token".to_string());
    }
    Ok(trimmed)
}

fn resolve_and_validate_storage_pair(
    scan_env: &ScanEnv,
    source_storage_dir: &Path,
    target_project_path: &str,
) -> Result<ClaudeProjectStoragePair, String> {
    let canonical_source_dir =
        validate_trusted_session_path(scan_env, Source::Claude, source_storage_dir)?;
    let source_meta = fs::symlink_metadata(&canonical_source_dir).map_err(|error| {
        format!(
            "读取源 Claude 会话目录状态失败（{}）：{error}",
            canonical_source_dir.display()
        )
    })?;
    if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
        return Err(format!(
            "源 Claude 项目会话路径必须是普通目录：{}",
            source_storage_dir.display()
        ));
    }

    let roots = trusted_pure_file_session_roots(scan_env, Source::Claude)?;
    let mut matched_root: Option<(PathBuf, PathBuf)> = None;
    for root in roots {
        let Ok(root_meta) = fs::symlink_metadata(&root) else {
            continue;
        };
        if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
            continue;
        }
        let Ok(canon_root) = dunce::canonicalize(&root) else {
            continue;
        };
        if canonical_source_dir.parent() == Some(canon_root.as_path()) {
            matched_root = Some((root, canon_root));
            break;
        }
    }
    let Some((logical_root, canon_root)) = matched_root else {
        return Err(format!(
            "源路径必须是受信任 Claude Code projects 根目录下的直接项目子目录：{}",
            source_storage_dir.display()
        ));
    };

    let source_dir_name = canonical_source_dir
        .file_name()
        .ok_or_else(|| "源 Claude 项目目录缺少目录名".to_string())?;
    let logical_source_dir = logical_root.join(source_dir_name);

    let target_dir_name = encode_claude_project_dir(target_project_path);
    if !is_plain_name(&target_dir_name) || target_dir_name.len() > MAX_ENCODED_DIR_NAME_BYTES {
        return Err(format!(
            "目标项目路径编码后的 Claude 存储目录名无效或过长：{target_project_path}"
        ));
    }

    let logical_target_dir = logical_root.join(&target_dir_name);
    let canonical_target_dir = canon_root.join(&target_dir_name);
    if canonical_target_dir == canonical_source_dir {
        return Err(format!(
            "目标路径编码后的 Claude 会话目录与源目录相同，已拒绝覆盖：{}",
            logical_target_dir.display()
        ));
    }

    let validated_target =
        validate_trusted_new_session_path(scan_env, Source::Claude, &logical_target_dir)?;
    if validated_target != canonical_target_dir
        || validated_target.parent() != Some(canon_root.as_path())
    {
        return Err(format!(
            "目标 Claude 会话目录未落在同一受信任项目根内：{}",
            logical_target_dir.display()
        ));
    }

    Ok(ClaudeProjectStoragePair {
        logical_source_dir,
        logical_target_dir,
        canonical_source_dir,
        canonical_target_dir,
    })
}

fn ensure_target_lock_absent(target_dir: &Path) -> Result<(), String> {
    let mut sibling = target_dir.as_os_str().to_os_string();
    sibling.push(".lock");
    let lock_path = PathBuf::from(sibling);
    match fs::symlink_metadata(&lock_path) {
        Ok(_) => Err(format!(
            "目标 Claude 会话目录存在活跃锁文件（{}），已拒绝操作",
            lock_path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "检查目标目录锁文件失败（{}）：{error}",
            lock_path.display()
        )),
    }
}

fn collect_directory_snapshot(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<ClaudeRelocateFileEntry>,
) -> Result<(), String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err(format!(
            "Claude 会话目录层级超过安全上限（{} 层），拒绝操作：{}",
            MAX_DIR_WALK_DEPTH,
            dir.display()
        ));
    }
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("读取 Claude 会话目录失败（{}）：{error}", dir.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|error| format!("遍历 Claude 会话目录失败（{}）：{error}", dir.display()))?;
        let child = entry.path();
        let meta = fs::symlink_metadata(&child)
            .map_err(|error| format!("读取文件元数据失败（{}）：{error}", child.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "会话目录内包含符号链接，拒绝操作：{}",
                child.display()
            ));
        }
        ensure_not_third_party_database_path(&child)?;
        let rel = child
            .strip_prefix(root)
            .map_err(|_| format!("文件路径越出源项目目录：{}", child.display()))?;
        let rel_path = rel_to_posix(rel)?;
        let mtime_ns = modified_nanos(&meta);
        if meta.is_dir() {
            out.push(ClaudeRelocateFileEntry {
                rel_path,
                is_dir: true,
                is_jsonl: false,
                is_top_level_jsonl: false,
                byte_size: 0,
                mtime_ns,
                metadata_fingerprint: String::new(),
                content_sha256: String::new(),
            });
            collect_directory_snapshot(root, &child, depth + 1, out)?;
        } else if meta.is_file() {
            let is_jsonl = child
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"));
            let is_top_level_jsonl = is_jsonl && depth == 0;
            let metadata_fingerprint = crate::session_files::metadata_fingerprint(&child);
            let content_sha256 = sha256_file(&child)?;
            out.push(ClaudeRelocateFileEntry {
                rel_path,
                is_dir: false,
                is_jsonl,
                is_top_level_jsonl,
                byte_size: meta.len(),
                mtime_ns,
                metadata_fingerprint,
                content_sha256,
            });
        } else {
            return Err(format!(
                "会话目录内包含不支持的特殊文件类型，拒绝操作：{}",
                child.display()
            ));
        }
    }
    Ok(())
}

fn compute_confirm_token(
    source_project_path: &str,
    target_project_path: &str,
    storage: &ClaudeProjectStoragePair,
    entries: &[ClaudeRelocateFileEntry],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(TOKEN_DOMAIN_TAG.as_bytes());
    hash_len_prefixed(&mut hasher, source_project_path.as_bytes());
    hash_len_prefixed(&mut hasher, target_project_path.as_bytes());
    hash_len_prefixed(
        &mut hasher,
        storage.canonical_source_dir.to_string_lossy().as_bytes(),
    );
    hash_len_prefixed(
        &mut hasher,
        storage.canonical_target_dir.to_string_lossy().as_bytes(),
    );
    for entry in entries {
        let kind = if entry.is_dir { b"D" } else { b"F" };
        hasher.update(kind);
        hash_len_prefixed(&mut hasher, entry.rel_path.as_bytes());
        hasher.update(entry.byte_size.to_le_bytes());
        hasher.update(entry.mtime_ns.to_le_bytes());
        hash_len_prefixed(&mut hasher, entry.metadata_fingerprint.as_bytes());
        hash_len_prefixed(&mut hasher, entry.content_sha256.as_bytes());
    }
    format_sha256_hex(&hasher.finalize())
}

fn hash_len_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|error| format!("读取会话文件失败（{}）：{error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buf)
            .map_err(|error| format!("读取会话文件失败（{}）：{error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(format_sha256_hex(&hasher.finalize()))
}

fn format_sha256_hex(digest: &[u8]) -> String {
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn park_original_source_dir(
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

fn rollback_source_dir(parked: &ParkedSource, canonical_source_dir: &Path) -> Result<(), String> {
    atomic_rename_no_replace(&parked.rollback_from, canonical_source_dir)
}

fn format_rollback_error(cause: &str, rollback_err: Option<&str>, backup_dir: &Path) -> String {
    match rollback_err {
        None => format!("Claude 项目会话迁移失败（已自动完整回滚恢复原目录）：{cause}"),
        Some(err) => format!(
            "Claude 项目会话迁移失败（{cause}），且自动回滚部分失败（{err}）；原件已保留在备份目录 {}，请手动核对",
            backup_dir.display()
        ),
    }
}

fn atomic_rename_no_replace(src: &Path, dst: &Path) -> Result<(), String> {
    ensure_target_absent(dst)?;
    fs::rename(src, dst).map_err(|error| {
        format!(
            "原子切换目录失败（{} -> {}）：{error}",
            src.display(),
            dst.display()
        )
    })
}

fn create_unique_backup_entry_dir(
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

fn write_backup_manifest_atomic(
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

fn rel_to_posix(rel: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            std::path::Component::Normal(part) => {
                let text = part
                    .to_str()
                    .ok_or_else(|| format!("文件路径不是有效 UTF-8：{}", rel.display()))?;
                parts.push(text);
            }
            _ => return Err(format!("相对路径包含非法片段：{}", rel.display())),
        }
    }
    Ok(parts.join("/"))
}

//! Claude Code 项目迁移只读安全校验与 SHA-256 确认 Token 计算（#530 / ADR 0037）。
//!
//! 负责受信任根直接子目录验证、目标锁校验、目录递归快照采集与绑定路径/文件状态的确定性 Token。

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::conversation::trusted_path::modified_nanos;
use crate::domain::Source;
use crate::scan_paths::ScanEnv;

use super::claude_relocate::{ClaudeProjectStoragePair, ClaudeRelocateFileEntry};
use super::claude_relocate_rewrite::encode_claude_project_dir;
use super::is_plain_name;
use super::session_trust::{
    ensure_not_third_party_database_path, trusted_pure_file_session_roots,
    validate_trusted_new_session_path, validate_trusted_session_path, MAX_DIR_WALK_DEPTH,
};

const TOKEN_DOMAIN_TAG: &str = "mabiao-relocate-claude-v1\n";
const MAX_ENCODED_DIR_NAME_BYTES: usize = 255;

pub(super) fn resolve_and_validate_storage_pair(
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

pub(super) fn ensure_target_lock_absent(target_dir: &Path) -> Result<(), String> {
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

pub(super) fn collect_directory_snapshot(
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

pub(super) fn compute_confirm_token(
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

pub(super) fn sha256_file(path: &Path) -> Result<String, String> {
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

fn hash_len_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn format_sha256_hex(digest: &[u8]) -> String {
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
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

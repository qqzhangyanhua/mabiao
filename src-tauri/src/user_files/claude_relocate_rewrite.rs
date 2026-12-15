//! Claude Code 项目路径编码、顶层 `cwd` 与 `sessions-index.json` 暂存改写（#530 / ADR 0037）。
//!
//! 仅向暂存目录原子写入新文件，绝不覆盖或永久删除用户原件。

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde_json::Value;

use super::claude_relocate::{ClaudeProjectStoragePair, ClaudeRelocateSnapshot};
use super::session_trust::{
    check_single_component_not_symlink, ensure_absolute_without_parent_dir, SQLITE_MAGIC,
};

const CLAUDE_SESSIONS_INDEX_NAME: &str = "sessions-index.json";

/// 将绝对项目路径编码为 Claude Code `projects/<encoded>/` 目录名（非 ASCII 字母数字统一映射为 `-`）。
pub fn encode_claude_project_dir(project_path: &str) -> String {
    project_path
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect()
}

/// 校验并归一化绝对项目路径（去空白、去多余尾部路径分隔符，拒绝相对路径、`..` 与空字符）。
pub fn normalize_project_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("项目路径不能为空".to_string());
    }
    if trimmed.contains('\0') {
        return Err("项目路径包含非法空字符".to_string());
    }
    let path = Path::new(trimmed);
    ensure_absolute_without_parent_dir(path)?;
    Ok(strip_trailing_seps(trimmed).to_string())
}

pub(crate) fn strip_trailing_seps(raw: &str) -> &str {
    let mut end = raw.len();
    while end > 1 && (raw.as_bytes()[end - 1] == b'/' || raw.as_bytes()[end - 1] == b'\\') {
        if end == 3 && raw.as_bytes()[1] == b':' {
            break;
        }
        end -= 1;
    }
    &raw[..end]
}

/// 路径前缀改写：精确匹配或子路径前缀匹配时将 `old_prefix` 替换为 `new_prefix`。
pub(crate) fn rewrite_path_prefix(raw: &str, old_prefix: &str, new_prefix: &str) -> String {
    let trimmed = raw.trim();
    let stripped = strip_trailing_seps(trimmed);
    let old_clean = strip_trailing_seps(old_prefix);
    let new_clean = strip_trailing_seps(new_prefix);
    if stripped == old_clean {
        return new_clean.to_string();
    }
    if let Some(rest) = trimmed.strip_prefix(old_clean) {
        if rest.starts_with('/') || rest.starts_with('\\') {
            return format!("{new_clean}{rest}");
        }
    }
    raw.to_string()
}

pub(super) fn populate_staging_directory(
    snapshot: &ClaudeRelocateSnapshot,
    staging_root: &Path,
) -> Result<(u32, bool), String> {
    for entry in snapshot.entries.iter().filter(|item| item.is_dir) {
        let dst = staging_root.join(&entry.rel_path);
        fs::create_dir_all(&dst)
            .map_err(|error| format!("创建暂存子目录失败（{}）：{error}", dst.display()))?;
    }

    let mut rewritten_jsonl_files = 0u32;
    let mut staged_jsonl_mtimes = BTreeMap::<String, i64>::new();
    let mut has_sessions_index = false;

    for entry in snapshot.entries.iter().filter(|item| !item.is_dir) {
        if entry.rel_path == CLAUDE_SESSIONS_INDEX_NAME {
            has_sessions_index = true;
            continue;
        }
        let src = snapshot.storage.canonical_source_dir.join(&entry.rel_path);
        let dst = staging_root.join(&entry.rel_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建暂存父目录失败（{}）：{error}", parent.display()))?;
        }
        if entry.is_jsonl {
            let raw = fs::read(&src)
                .map_err(|error| format!("读取会话文件失败（{}）：{error}", src.display()))?;
            let (rewritten, changed) = rewrite_jsonl_cwd(
                &raw,
                &snapshot.source_project_path,
                &snapshot.target_project_path,
            )
            .map_err(|error| format!("改写会话文件 {} 失败：{error}", entry.rel_path))?;
            write_synced_new_file(&dst, &rewritten)?;
            if changed {
                rewritten_jsonl_files = rewritten_jsonl_files.saturating_add(1);
            }
            if let Ok(meta) = fs::metadata(&dst) {
                staged_jsonl_mtimes.insert(
                    entry.rel_path.clone(),
                    crate::ingest::modified_millis(&meta),
                );
            }
        } else {
            copy_file_byte_for_byte(&src, &dst)?;
        }
    }

    let mut rewritten_index_file = false;
    if has_sessions_index {
        let src = snapshot
            .storage
            .canonical_source_dir
            .join(CLAUDE_SESSIONS_INDEX_NAME);
        let dst = staging_root.join(CLAUDE_SESSIONS_INDEX_NAME);
        let raw = fs::read(&src)
            .map_err(|error| format!("读取 {CLAUDE_SESSIONS_INDEX_NAME} 失败：{error}"))?;
        let rewritten = rewrite_sessions_index(
            &raw,
            &snapshot.source_project_path,
            &snapshot.target_project_path,
            &snapshot.storage,
            &staged_jsonl_mtimes,
        )?;
        write_synced_new_file(&dst, &rewritten)?;
        rewritten_index_file = true;
    }

    Ok((rewritten_jsonl_files, rewritten_index_file))
}

pub(super) fn copy_file_byte_for_byte(src: &Path, dst: &Path) -> Result<(), String> {
    check_single_component_not_symlink(src)?;
    let mut reader =
        File::open(src).map_err(|error| format!("打开源文件失败（{}）：{error}", src.display()))?;
    let mut writer = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|error| format!("创建目标文件失败（{}）：{error}", dst.display()))?;
    std::io::copy(&mut reader, &mut writer).map_err(|error| {
        format!(
            "复制文件失败（{} -> {}）：{error}",
            src.display(),
            dst.display()
        )
    })?;
    writer
        .sync_all()
        .map_err(|error| format!("同步文件失败（{}）：{error}", dst.display()))
}

fn write_synced_new_file(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.starts_with(SQLITE_MAGIC) {
        return Err("禁止通过受控会话入口写入 SQLite 数据库内容".to_string());
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|error| format!("创建暂存文件失败（{}）：{error}", dst.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("写入暂存文件失败（{}）：{error}", dst.display()))
}

fn rewrite_jsonl_cwd(
    raw: &[u8],
    source_project_path: &str,
    target_project_path: &str,
) -> Result<(Vec<u8>, bool), String> {
    if raw.starts_with(SQLITE_MAGIC) {
        return Err("检测到 SQLite 文件头，拒绝写入".to_string());
    }
    let text =
        std::str::from_utf8(raw).map_err(|error| format!("会话文件不是有效 UTF-8：{error}"))?;
    let mut out = String::with_capacity(text.len());
    let mut changed = false;

    for (line_idx, chunk) in text.split_inclusive('\n').enumerate() {
        let (body, eol) = if let Some(stripped) = chunk.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = chunk.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (chunk, "")
        };
        let trimmed = body.trim();
        if trimmed.is_empty() {
            out.push_str(chunk);
            continue;
        }
        let mut value: Value = serde_json::from_str(trimmed)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", line_idx + 1))?;
        let mut line_changed = false;
        if let Some(obj) = value.as_object_mut() {
            if let Some(Value::String(cwd)) = obj.get_mut("cwd") {
                let updated = rewrite_path_prefix(cwd, source_project_path, target_project_path);
                if updated != *cwd {
                    *cwd = updated;
                    line_changed = true;
                }
            }
        }
        if line_changed {
            let serialized = serde_json::to_string(&value)
                .map_err(|error| format!("第 {} 行序列化失败：{error}", line_idx + 1))?;
            out.push_str(&serialized);
            out.push_str(eol);
            changed = true;
        } else {
            out.push_str(chunk);
        }
    }

    Ok((out.into_bytes(), changed))
}

fn rewrite_sessions_index(
    raw: &[u8],
    source_project_path: &str,
    target_project_path: &str,
    storage: &ClaudeProjectStoragePair,
    staged_jsonl_mtimes: &BTreeMap<String, i64>,
) -> Result<Vec<u8>, String> {
    let mut value: Value = serde_json::from_slice(raw)
        .map_err(|error| format!("解析 {CLAUDE_SESSIONS_INDEX_NAME} 失败：{error}"))?;
    match &mut value {
        Value::Object(root) => {
            rewrite_index_project_fields(root, source_project_path, target_project_path);
            if let Some(Value::Array(entries)) = root.get_mut("entries") {
                for entry in entries {
                    if let Some(obj) = entry.as_object_mut() {
                        rewrite_index_entry(
                            obj,
                            source_project_path,
                            target_project_path,
                            storage,
                            staged_jsonl_mtimes,
                        );
                    }
                }
            }
        }
        Value::Array(entries) => {
            for entry in entries {
                if let Some(obj) = entry.as_object_mut() {
                    rewrite_index_entry(
                        obj,
                        source_project_path,
                        target_project_path,
                        storage,
                        staged_jsonl_mtimes,
                    );
                }
            }
        }
        _ => {
            return Err(format!(
                "{CLAUDE_SESSIONS_INDEX_NAME} 顶层必须是 JSON 对象或数组"
            ));
        }
    }
    let mut encoded = serde_json::to_vec_pretty(&value)
        .map_err(|error| format!("序列化 {CLAUDE_SESSIONS_INDEX_NAME} 失败：{error}"))?;
    encoded.push(b'\n');
    Ok(encoded)
}

fn rewrite_index_project_fields(
    obj: &mut serde_json::Map<String, Value>,
    source_project_path: &str,
    target_project_path: &str,
) {
    for key in ["originalPath", "projectPath", "cwd"] {
        if let Some(Value::String(path)) = obj.get_mut(key) {
            let updated = rewrite_path_prefix(path, source_project_path, target_project_path);
            if updated != *path {
                *path = updated;
            }
        }
    }
}

fn rewrite_index_entry(
    obj: &mut serde_json::Map<String, Value>,
    source_project_path: &str,
    target_project_path: &str,
    storage: &ClaudeProjectStoragePair,
    staged_jsonl_mtimes: &BTreeMap<String, i64>,
) {
    rewrite_index_project_fields(obj, source_project_path, target_project_path);
    let mut matched_rel: Option<String> = None;
    for key in ["fullPath", "path"] {
        if let Some(Value::String(path)) = obj.get_mut(key) {
            if let Some((rewritten, rel)) = rewrite_storage_dir_path(path, storage) {
                *path = rewritten;
                if matched_rel.is_none() {
                    matched_rel = Some(rel);
                }
            }
        }
    }
    if let Some(rel) = matched_rel {
        if let Some(&new_mtime_ms) = staged_jsonl_mtimes.get(&rel) {
            if obj.get("fileMtime").is_some_and(Value::is_number) {
                obj.insert("fileMtime".to_string(), Value::from(new_mtime_ms));
            }
        }
    }
}

fn rewrite_storage_dir_path(
    raw: &str,
    storage: &ClaudeProjectStoragePair,
) -> Option<(String, String)> {
    let logical_src = storage.logical_source_dir.to_string_lossy();
    let logical_dst = storage.logical_target_dir.to_string_lossy();
    if let Some((rewritten, rel)) = replace_dir_prefix(raw, &logical_src, &logical_dst) {
        return Some((rewritten, rel));
    }
    let canon_src = storage.canonical_source_dir.to_string_lossy();
    let canon_dst = storage.canonical_target_dir.to_string_lossy();
    replace_dir_prefix(raw, &canon_src, &canon_dst)
}

fn replace_dir_prefix(raw: &str, old_dir: &str, new_dir: &str) -> Option<(String, String)> {
    let old_clean = strip_trailing_seps(old_dir);
    let new_clean = strip_trailing_seps(new_dir);
    let rest = raw.strip_prefix(old_clean)?;
    if !rest.starts_with('/') && !rest.starts_with('\\') {
        return None;
    }
    let rel = rest[1..].replace('\\', "/");
    Some((format!("{new_clean}{rest}"), rel))
}

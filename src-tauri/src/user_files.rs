mod claude_relocate;
mod claude_relocate_backup;
mod claude_relocate_inspect;
mod claude_relocate_rewrite;
mod session_create;
mod session_locks;
mod session_trash;
mod session_trash_manifest;
mod session_trust;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};

use crate::domain::{InstructionBackupEntry, WriteUserFileResult};

#[cfg(test)]
pub(crate) use claude_relocate::relocate_claude_project_dir_with_publisher;
pub use claude_relocate::{
    inspect_claude_project_relocation, relocate_claude_project_dir, ClaudeProjectStoragePair,
    ClaudeRelocateDiskOutcome, ClaudeRelocateFileEntry, ClaudeRelocateSnapshot,
    CLAUDE_RELOCATE_BACKUP_MANIFEST_NAME,
};
pub use claude_relocate_rewrite::{encode_claude_project_dir, normalize_project_path};
pub(crate) use claude_relocate_rewrite::{rewrite_path_prefix, strip_trailing_seps};
pub use session_create::{create_session_file, create_session_file_with};
pub use session_locks::{
    check_active_write_window, check_native_locks, check_session_mutation_safety,
    ACTIVE_WRITE_WINDOW_SECS,
};
pub use session_trash::{move_session_to_trash, restore_session_from_trash};
#[cfg(test)]
pub(crate) use session_trash::{
    move_session_to_trash_with_mover, restore_session_from_trash_with_mover,
};
pub use session_trash_manifest::{
    list_trashed_sessions, read_trash_manifest, session_relocate_backup_root, session_trash_root,
    RestoreSessionResult, SessionTrashManifest, SessionTrashStatus, TrashedItemKind,
    TrashedSessionEntry, TrashedSessionItem, SESSION_RELOCATE_BACKUP_DIR, SESSION_TRASH_DIR,
    SESSION_TRASH_MANIFEST_NAME,
};
pub use session_trust::{
    is_pure_file_session_source, is_third_party_database_path, trusted_pure_file_session_roots,
    validate_trusted_new_session_path, validate_trusted_session_path,
};

const BACKUP_KEEP: usize = 5;
const INSTRUCTION_BACKUP_DIR: &str = "instruction-backups";
pub const QUOTA_AUTH_BACKUP_DIR: &str = "quota-auth-backups";

pub fn write(
    home: &Path,
    data_dir: &Path,
    path: &Path,
    content: &str,
    expected_mtime: Option<&str>,
) -> Result<WriteUserFileResult, String> {
    if !is_allowed(home, path) {
        return Err("该路径不在可写名单中".into());
    }
    write_protected(
        home,
        data_dir,
        path,
        content.as_bytes(),
        expected_mtime,
        INSTRUCTION_BACKUP_DIR,
        false,
    )
}

/// 额度账号切换专用的受保护写入入口（ADR 0010）：
/// 只允许写入显式白名单的纯 JSON CLI 凭证文件（`auth.json` / `.credentials.json`），
/// 严格禁止第三方数据库（`state.vscdb` / sqlite 等）；写前做 mtime 校验与 0600 备份，
/// 并以 0600 临时文件原子替换。
pub fn write_quota_auth_file(
    home: &Path,
    data_dir: &Path,
    allowed_target: &Path,
    path: &Path,
    content: &[u8],
    expected_mtime: Option<&str>,
) -> Result<WriteUserFileResult, String> {
    if path != allowed_target || !is_allowed_quota_auth_path(path) {
        return Err("该凭证路径不在可写名单中（禁止写入第三方数据库或未知路径）".into());
    }
    write_protected(
        home,
        data_dir,
        path,
        content,
        expected_mtime,
        QUOTA_AUTH_BACKUP_DIR,
        true,
    )
}

pub(crate) fn write_claude_hook(
    scan_env: &crate::scan_paths::ScanEnv,
    data_dir: &Path,
    path: &Path,
    content: &[u8],
    expected_mtime: Option<&str>,
) -> Result<WriteUserFileResult, String> {
    if !path.is_absolute()
        || path != scan_env.claude_hook_settings_path()
        || path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    {
        return Err("该路径不在 Claude 钩子可写名单中".into());
    }
    write_protected(
        scan_env.home(),
        data_dir,
        path,
        content,
        expected_mtime,
        "claude-hook-backups",
        true,
    )
}

pub fn observe_mtime(path: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => mtime_rfc3339(&metadata)
            .map(Some)
            .ok_or_else(|| "无法读取目标文件修改时间".to_string()),
        Ok(_) => Err("目标路径必须是普通文件".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取目标文件状态失败：{error}")),
    }
}

/// 原生目录对话框授权的全新备份目录。备份文件只在这个新目录中构建。
pub(crate) fn write_backup_directory(
    parent: &Path,
    prefix: &str,
    write_contents: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if !parent.is_absolute() || !parent.is_dir() || !is_plain_name(prefix) {
        return Err("备份目标必须是绝对目录路径".into());
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let directory = builder
        .tempdir_in(parent)
        .map_err(|error| format!("创建备份目录失败：{error}"))?;
    write_contents(directory.path())?;
    let _ = directory.keep();
    Ok(())
}

/// 原生目录对话框授权的全新报告批量 PNG 导出目录（ADR 0010、0039）。
/// 在绝对父目录下原子新建不覆盖子目录，逐文件校验纯文件名与 `.png` 后缀后原子落盘。
pub fn write_export_png_directory(
    parent: &Path,
    dir_prefix: &str,
    files: &[(&str, &[u8])],
) -> Result<PathBuf, String> {
    if !parent.is_absolute()
        || parent
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        || !parent.is_dir()
        || !is_plain_name(dir_prefix)
    {
        return Err("导出目标必须是绝对目录路径".into());
    }
    if files.is_empty() {
        return Err("没有可导出的卡片文件".into());
    }
    let mut seen = std::collections::HashSet::with_capacity(files.len());
    for (name, _) in files {
        if !is_allowed_batch_png_name(name) {
            return Err(format!("非法导出文件名：{name}"));
        }
        if !seen.insert(*name) {
            return Err(format!("导出文件名重复：{name}"));
        }
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix(dir_prefix);
    let directory = builder
        .tempdir_in(parent)
        .map_err(|error| format!("创建导出目录失败：{error}"))?;
    for (name, bytes) in files {
        let target = directory.path().join(name);
        if target.parent() != Some(directory.path()) {
            return Err(format!("非法导出文件名：{name}"));
        }
        write_export(&target, bytes, None)?;
    }
    Ok(directory.keep())
}

pub fn write_export(
    path: &Path,
    content: &[u8],
    expected_mtime: Option<&str>,
) -> Result<WriteUserFileResult, String> {
    write_export_with(path, expected_mtime, |writer| {
        writer
            .write_all(content)
            .map_err(|error| format!("写入临时文件失败：{error}"))
    })
}

pub fn write_export_with(
    path: &Path,
    expected_mtime: Option<&str>,
    write_contents: impl FnOnce(&mut dyn Write) -> Result<(), String>,
) -> Result<WriteUserFileResult, String> {
    if !is_allowed_export(path) {
        return Err("导出路径不在可写名单中".into());
    }
    if expected_mtime.is_some() {
        return Err("导出目标已存在，请选择新文件名".into());
    }
    let parent = path.parent().ok_or("导出目标缺少父目录")?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("创建临时导出文件失败：{error}"))?;
    write_contents(tmp.as_file_mut())?;
    tmp.as_file()
        .sync_all()
        .map_err(|error| format!("写入临时文件失败：{error}"))?;
    let file = tmp.persist_noclobber(path).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            "导出目标已存在，请选择新文件名".to_string()
        } else {
            format!("创建导出文件失败：{}", error.error)
        }
    })?;
    let meta = file
        .metadata()
        .map_err(|e| format!("写入后读取失败：{e}"))?;
    Ok(WriteUserFileResult {
        modified_at: mtime_rfc3339(&meta),
        byte_size: meta.len(),
    })
}

fn write_protected(
    home: &Path,
    data_dir: &Path,
    path: &Path,
    content: &[u8],
    expected_mtime: Option<&str>,
    backup_dir: &str,
    private: bool,
) -> Result<WriteUserFileResult, String> {
    let current_mtime = observe_mtime(path)?;
    let exists = current_mtime.is_some();
    if current_mtime.as_deref() != expected_mtime {
        return Err("该文件在外部被修改过".into());
    }
    if exists {
        backup_original(data_dir, home, path, backup_dir, private)?;
    }
    atomic_write(path, content, private, expected_mtime)?;
    let meta = fs::metadata(path).map_err(|e| format!("写入后读取失败：{e}"))?;
    Ok(WriteUserFileResult {
        modified_at: mtime_rfc3339(&meta),
        byte_size: meta.len(),
    })
}

pub fn is_allowed_quota_auth_path(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return false;
    }
    match path.file_name().and_then(|name| name.to_str()) {
        Some("auth.json" | ".credentials.json") => true,
        // Antigravity / AGY 本地回退凭据文件（仅限 ~/.gemini/ 下确切路径）。
        Some("jetski-standalone-oauth-token") => {
            path.parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                == Some(".gemini")
        }
        Some("antigravity-oauth-token" | "antigravity-oauth-token-unified") => {
            let parent = path.parent();
            let grandparent = parent.and_then(Path::parent);
            parent
                .and_then(|dir| dir.file_name())
                .and_then(|name| name.to_str())
                == Some("antigravity-cli")
                && grandparent
                    .and_then(|dir| dir.file_name())
                    .and_then(|name| name.to_str())
                    == Some(".gemini")
        }
        _ => false,
    }
}

pub fn is_allowed(home: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    let parts: Vec<_> = rel.iter().filter_map(|p| p.to_str()).collect();
    match parts.as_slice() {
        [".claude", "CLAUDE.md"] => true,
        [".claude", "rules", name] if is_plain_name(name) => true,
        [".codex", "AGENTS.md"] => true,
        [".codex", "AGENTS.override.md"] => true,
        [".gemini", "GEMINI.md"] => true,
        [".grok", name] if is_grok_home_instruction(name) => true,
        [".grok", "rules", name] if is_plain_name(name) && name.ends_with(".md") => true,
        [".pi", "agent", "AGENTS.md"] | [".pi", "agent", "AGENTS.override.md"] => true,
        [".config", "opencode", "AGENTS.md"] => true,
        [".dsh", "AGENTS.md"] | [".qwen", "QWEN.md"] | [".factory", "AGENTS.md"] => true,
        [".copilot", "copilot-instructions.md"] => true,
        [".copilot", "instructions", name]
            if is_plain_name(name) && name.ends_with(".instructions.md") =>
        {
            true
        }
        [".cline", "rules", name]
        | ["Documents", "Cline", "Rules", name]
        | ["Cline", "Rules", name]
        | [".roo", "rules", name]
        | [".kilocode", "rules", name]
        | [".trae", "user_rules", name]
            if is_markdown_instruction_name(name) =>
        {
            true
        }
        [".roo", dir, name] if is_roo_mode_rules_dir(dir) && is_markdown_instruction_name(name) => {
            true
        }
        [".trae", "user_rules"] | [".trae", "user_rules.md"] => true,
        [".config", "zed", "AGENTS.md"] | ["AppData", "Roaming", "Zed", "AGENTS.md"] => true,
        [".codeium", "windsurf", "memories", "global_rules.md"] => true,
        [".omp", "agent", "AGENTS.md"] | [".config", "goose", ".goosehints"] => true,
        _ => false,
    }
}

pub(crate) fn is_markdown_instruction_name(name: &str) -> bool {
    is_plain_name(name)
        && !name.starts_with('.')
        && (name.ends_with(".md") || name.ends_with(".markdown"))
}

pub(crate) fn is_roo_mode_rules_dir(name: &str) -> bool {
    let Some(slug) = name.strip_prefix("rules-") else {
        return false;
    };
    !slug.is_empty()
        && slug.len() <= 40
        && slug
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

pub fn list_instruction_backups(
    home: &Path,
    data_dir: &Path,
    path: &Path,
) -> Result<Vec<InstructionBackupEntry>, String> {
    if !is_allowed(home, path) {
        return Err("该路径不在可写名单中".into());
    }
    let dir = backup_dir_for(data_dir, home, path, INSTRUCTION_BACKUP_DIR);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = fs::read_dir(&dir)
        .map_err(|error| format!("读取备份目录失败：{error}"))?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            if !is_backup_id(&name) {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            Some(InstructionBackupEntry {
                id: name,
                byte_size: meta.len(),
                created_at: mtime_rfc3339(&meta),
            })
        })
        .collect::<Vec<_>>();
    files.sort_by(|a, b| b.id.cmp(&a.id));
    files.truncate(BACKUP_KEEP);
    Ok(files)
}

pub fn read_instruction_backup(
    home: &Path,
    data_dir: &Path,
    path: &Path,
    backup_id: &str,
) -> Result<String, String> {
    let file = instruction_backup_file(home, data_dir, path, backup_id)?;
    let bytes = fs::read(&file).map_err(|error| format!("读取备份失败：{error}"))?;
    String::from_utf8(bytes).map_err(|_| "备份不是文本".to_string())
}

pub fn rollback_instruction(
    home: &Path,
    data_dir: &Path,
    path: &Path,
    backup_id: &str,
    expected_mtime: Option<&str>,
) -> Result<WriteUserFileResult, String> {
    let content = read_instruction_backup(home, data_dir, path, backup_id)?;
    write(home, data_dir, path, &content, expected_mtime)
}

fn instruction_backup_file(
    home: &Path,
    data_dir: &Path,
    path: &Path,
    backup_id: &str,
) -> Result<PathBuf, String> {
    if !is_allowed(home, path) {
        return Err("该路径不在可写名单中".into());
    }
    if !is_backup_id(backup_id) {
        return Err("备份不存在".into());
    }
    let dir = backup_dir_for(data_dir, home, path, INSTRUCTION_BACKUP_DIR);
    let file = dir.join(backup_id);
    if file.parent() != Some(dir.as_path()) || !file.is_file() {
        return Err("备份不存在".into());
    }
    Ok(file)
}

fn is_backup_id(id: &str) -> bool {
    let Some(stem) = id.strip_suffix(".bak") else {
        return false;
    };
    is_plain_name(id)
        && !stem.is_empty()
        && stem.len() <= 64
        && stem
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

fn is_allowed_export(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        && matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("md" | "json" | "jsonl" | "ndjson" | "csv" | "png" | "svg")
        )
}

fn is_allowed_batch_png_name(name: &str) -> bool {
    if !is_plain_name(name) || name.starts_with('.') {
        return false;
    }
    let path = Path::new(name);
    matches!(path.extension().and_then(|ext| ext.to_str()), Some("png"))
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| !stem.is_empty())
}

pub(crate) fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\')
}

fn is_grok_home_instruction(name: &str) -> bool {
    crate::instructions::grok::HOME_INSTRUCTION_NAMES.contains(&name)
}

fn backup_original(
    data_dir: &Path,
    home: &Path,
    path: &Path,
    backup_dir: &str,
    private: bool,
) -> Result<(), String> {
    let original = fs::read(path).map_err(|e| format!("备份前读取失败：{e}"))?;
    let dir = backup_dir_for(data_dir, home, path, backup_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{e}"))?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    let stamp = Utc::now().format("%Y%m%dT%H%M%S%.9fZ").to_string();
    let dest = unique_backup_path(&dir, &stamp);
    write_new_file(&dest, &original, private).map_err(|e| format!("写入备份失败：{e}"))?;
    prune_backups(&dir)?;
    Ok(())
}

fn unique_backup_path(dir: &Path, stamp: &str) -> PathBuf {
    let primary = dir.join(format!("{stamp}.bak"));
    if !primary.exists() {
        return primary;
    }
    for index in 1..=999 {
        let candidate = dir.join(format!("{stamp}-{index:03}.bak"));
        if !candidate.exists() {
            return candidate;
        }
    }
    primary
}

fn backup_dir_for(data_dir: &Path, home: &Path, path: &Path, backup_dir: &str) -> PathBuf {
    let rel = path
        .strip_prefix(home)
        .unwrap_or(path)
        .to_string_lossy()
        .replace(['/', '\\', ':'], "__");
    data_dir.join(backup_dir).join(rel)
}

fn prune_backups(dir: &Path) -> Result<(), String> {
    let mut files = fs::read_dir(dir)
        .map_err(|e| format!("读取备份目录失败：{e}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    files.sort();
    if files.len() <= BACKUP_KEEP {
        return Ok(());
    }
    for stale in files.iter().take(files.len() - BACKUP_KEEP) {
        let _ = fs::remove_file(stale);
    }
    Ok(())
}

fn atomic_write(
    path: &Path,
    content: &[u8],
    private: bool,
    expected_mtime: Option<&str>,
) -> Result<(), String> {
    let tmp = temporary_path(path)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options
        .open(&tmp)
        .map_err(|e| format!("创建临时文件失败：{e}"))?;
    let result = (|| {
        file.write_all(content)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("写入临时文件失败：{e}"))?;
        drop(file);
        if observe_mtime(path)?.as_deref() != expected_mtime {
            return Err("该文件在外部被修改过".to_string());
        }
        if expected_mtime.is_some() {
            fs::rename(&tmp, path)
        } else {
            fs::hard_link(&tmp, path)
        }
        .map_err(|e| format!("保存目标文件失败：{e}"))
    })();
    let _ = fs::remove_file(&tmp);
    result
}

fn write_new_file(path: &Path, content: &[u8], private: bool) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options.open(path)?;
    file.write_all(content)?;
    file.sync_all()
}

fn temporary_path(path: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    Ok(path.with_file_name(format!(
        ".{}.tmp-{nonce}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file")
    )))
}

fn mtime_rfc3339(meta: &fs::Metadata) -> Option<String> {
    let modified = meta.modified().ok()?;
    Some(DateTime::<Utc>::from(modified).to_rfc3339())
}

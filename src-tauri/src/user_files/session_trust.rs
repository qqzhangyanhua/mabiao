//! 受控会话文件操作的路径与数据库信任门禁（ADR 0037 / 修订 ADR 0010）。
//!
//! 负责：
//! - 纯文件会话来源分类（穷举 `Source`，严格排除所有第三方数据库与只读来源）
//! - 经 `ScanEnv` 确认的受信任纯文件会话根投影与防符号链接逃逸校验
//! - 第三方运行中数据库（SQLite / `state.vscdb` / WAL-SHM / LevelDB / 魔数伪装）拒绝

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::domain::Source;
use crate::scan_paths::ScanEnv;

pub(crate) const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
pub(crate) const MAX_DIR_WALK_DEPTH: usize = 32;

const FORBIDDEN_DB_EXACT_NAMES: &[&str] = &[
    "state.vscdb",
    "state.vscdb.backup",
    "opencode.db",
    "state.db",
    "threads.db",
    "chat_threads.db",
    "sessions.db",
    "crush.db",
    "cherrystudio.sqlite",
    "warp.sqlite",
    "db.sqlite",
    "store.db",
    "ai-code-tracking.db",
    "data.sqlite3",
    "usage.sqlite",
];

const FORBIDDEN_DB_SUFFIXES: &[&str] = &[
    ".vscdb",
    ".vscdb-wal",
    ".vscdb-shm",
    ".vscdb-journal",
    ".vscdb.backup",
    ".db",
    ".db-wal",
    ".db-shm",
    ".db-journal",
    ".sqlite",
    ".sqlite-wal",
    ".sqlite-shm",
    ".sqlite-journal",
    ".sqlite3",
    ".sqlite3-wal",
    ".sqlite3-shm",
    ".sqlite3-journal",
    ".ldb",
    ".sst",
];

/// 判断某 `Source` 是否属于 ADR 0037 允许受控操作的纯文件会话源。
///
/// 穷举匹配 `Source` 全部变体（不使用通配分支），确保新增来源必须显式评估存储形态。
/// 第三方数据库来源（Cursor / OpenCode / Hermes / Zed / Alma / Crush / Goose / ZCode /
/// Cherry / Warp / Antigravity）与无独立会话文件的来源（Aider / Windsurf）一律返回 `false`。
pub fn is_pure_file_session_source(source: Source) -> bool {
    match source {
        Source::Claude
        | Source::Codex
        | Source::Pi
        | Source::Omp
        | Source::Grok
        | Source::Dsh
        | Source::Kimi
        | Source::Gemini
        | Source::Qwen
        | Source::Factory
        | Source::Copilot
        | Source::Qoder
        | Source::QoderCn
        | Source::Cline
        | Source::WorkBuddy
        | Source::CodeBuddy
        | Source::CodeBuddyIde
        | Source::Trae
        | Source::Roo
        | Source::Kilo
        | Source::Amp
        | Source::OpenClaw
        | Source::ClineIde
        | Source::ContinueDev
        | Source::CopilotChat
        | Source::Kiro => true,
        Source::CursorAgent
        | Source::Opencode
        | Source::Hermes
        | Source::Zed
        | Source::Alma
        | Source::Crush
        | Source::Goose
        | Source::Zcode
        | Source::Cherry
        | Source::Warp
        | Source::Agy
        | Source::Aider
        | Source::Windsurf => false,
    }
}

pub(crate) fn ensure_pure_file_session_source(source: Source) -> Result<(), String> {
    if is_pure_file_session_source(source) {
        return Ok(());
    }
    Err(format!(
        "来源 {} 属于第三方数据库或只读来源，禁止受控会话文件写入或移入回收站",
        source.application_name()
    ))
}

/// 返回某纯文件会话来源在当前 `ScanEnv` 下受信任的会话根目录列表。
///
/// 对扫描根与配置根共目录的来源（如 Kimi 根下有 `kimi.json`、Qwen 根下有 `QWEN.md`），
/// 进一步收窄至其真实会话子目录，防止误操作非会话配置文件。
pub fn trusted_pure_file_session_roots(
    scan_env: &ScanEnv,
    source: Source,
) -> Result<Vec<PathBuf>, String> {
    ensure_pure_file_session_source(source)?;
    let raw = scan_env.conversation_catalog_roots(source);
    let mut roots = Vec::with_capacity(raw.len());
    for dir in raw {
        match source {
            Source::Kimi => push_unique(&mut roots, dir.join("sessions")),
            Source::Qwen => {
                push_unique(&mut roots, dir.join("projects"));
                push_unique(&mut roots, dir.join("tmp"));
            }
            _ => push_unique(&mut roots, dir),
        }
    }
    Ok(roots)
}

/// 判断路径是否指向第三方运行中数据库（SQLite / `state.vscdb` / WAL-SHM / LevelDB）或其内部文件。
///
/// 对磁盘上已存在的非符号链接普通文件，还会检查前 16 字节是否命中 SQLite 文件头魔数。
pub fn is_third_party_database_path(path: &Path) -> bool {
    if has_database_path_component(path) {
        return true;
    }
    if let Some(parent) = path.parent() {
        if is_leveldb_directory(parent) {
            return true;
        }
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return false;
    }
    if meta.is_file() {
        return file_has_sqlite_magic(path);
    }
    if meta.is_dir() {
        return is_leveldb_directory(path) || dir_contains_database_artifact(path, 0);
    }
    false
}

pub(crate) fn ensure_not_third_party_database_path(path: &Path) -> Result<(), String> {
    if is_third_party_database_path(path) {
        return Err(format!(
            "禁止操作第三方数据库路径（SQLite / state.vscdb / LevelDB 严格只读）：{}",
            path.display()
        ));
    }
    Ok(())
}

/// 校验一个已存在的会话文件或会话目录路径：
/// 1. 来源必须是纯文件会话源，路径必须是绝对路径且无 `..`；
/// 2. 不得指向第三方数据库（含目录内嵌套数据库文件）；
/// 3. 必须位于 `ScanEnv` 确认的受信任纯文件根内（不能是根目录自身）；
/// 4. 从受信任根到目标路径及目录后代均不得包含任何符号链接。
pub fn validate_trusted_session_path(
    scan_env: &ScanEnv,
    source: Source,
    path: &Path,
) -> Result<PathBuf, String> {
    validate_session_path(scan_env, source, path, true)
}

/// 校验一个待新建会话文件的目标路径（允许末端父目录尚未创建）：
/// 拒绝非纯文件源、第三方数据库路径、相对路径、`..` 穿越、越界路径以及任意已存在组件上的符号链接。
pub fn validate_trusted_new_session_path(
    scan_env: &ScanEnv,
    source: Source,
    path: &Path,
) -> Result<PathBuf, String> {
    validate_session_path(scan_env, source, path, false)
}

fn validate_session_path(
    scan_env: &ScanEnv,
    source: Source,
    path: &Path,
    require_existing: bool,
) -> Result<PathBuf, String> {
    ensure_absolute_without_parent_dir(path)?;
    ensure_pure_file_session_source(source)?;
    ensure_not_third_party_database_path(path)?;

    let roots = trusted_pure_file_session_roots(scan_env, source)?;
    let effective_roots = scan_env.effective_roots(source);
    let mut matched = None;
    for root in &roots {
        let anchor = root_symlink_anchor(root, scan_env.home(), &effective_roots);
        if let Some(prefix_match) = match_path_against_root(path, root, &anchor)? {
            matched = Some((root.clone(), anchor, prefix_match));
            break;
        }
    }

    let Some((root, anchor, (base_root, rel))) = matched else {
        return Err(format!(
            "目标路径不在 {} 受信任的纯文件会话根目录内：{}",
            source.application_name(),
            path.display()
        ));
    };

    ensure_no_symlink_from_anchor_to_root(&anchor, &root)?;

    if rel.as_os_str().is_empty() {
        return Err(format!(
            "禁止直接操作受信任会话根目录本身：{}",
            root.display()
        ));
    }

    let (deepest_existing, missing_tail) =
        walk_relative_rejecting_symlinks(&base_root, &rel, require_existing)?;

    if require_existing {
        let root_meta = fs::symlink_metadata(&root)
            .map_err(|error| format!("受信任会话根目录不可访问（{}）：{error}", root.display()))?;
        if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
            return Err(format!(
                "受信任会话根目录无效或包含符号链接：{}",
                root.display()
            ));
        }
        let canon_root = dunce::canonicalize(&root)
            .map_err(|error| format!("无法规范化受信任根目录（{}）：{error}", root.display()))?;
        let canon_target = dunce::canonicalize(&deepest_existing)
            .map_err(|error| format!("无法规范化目标路径（{}）：{error}", path.display()))?;
        if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
            return Err(format!(
                "目标路径规范化后逃逸出受信任会话根目录：{}",
                path.display()
            ));
        }
        let target_meta = fs::symlink_metadata(&canon_target)
            .map_err(|error| format!("无法读取目标路径元数据（{}）：{error}", path.display()))?;
        if target_meta.file_type().is_symlink() {
            return Err(format!("路径包含符号链接，拒绝操作：{}", path.display()));
        }
        if target_meta.is_dir() {
            ensure_directory_tree_safe(&canon_target, 0)?;
        }
        Ok(canon_target)
    } else {
        let canon_bound = canonical_root_bound(&root)?;
        let canon_existing = dunce::canonicalize(&deepest_existing).map_err(|error| {
            format!(
                "无法规范化已存在父目录（{}）：{error}",
                deepest_existing.display()
            )
        })?;
        if !canon_existing.starts_with(&canon_bound) {
            return Err(format!(
                "目标路径父目录规范化后逃逸出受信任会话根目录：{}",
                path.display()
            ));
        }
        let mut resolved = canon_existing;
        for part in missing_tail {
            resolved.push(part);
        }
        Ok(resolved)
    }
}

pub(crate) fn ensure_absolute_without_parent_dir(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("目标路径必须是绝对路径：{}", path.display()));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(format!(
            "目标路径禁止包含 .. 路径穿越片段：{}",
            path.display()
        ));
    }
    Ok(())
}

/// 将任意路径拆分为「最深已存在祖先」与「按正序排列的尚未创建子段」。
pub(crate) fn split_existing_ancestor(path: &Path) -> (PathBuf, Vec<OsString>) {
    let mut existing = path.to_path_buf();
    let mut missing_rev = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        missing_rev.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            break;
        };
        existing = parent.to_path_buf();
    }
    missing_rev.reverse();
    (existing, missing_rev)
}

/// 检查单个路径节点：若存在且为符号链接则拒绝；返回该节点是否存在。
pub(crate) fn check_single_component_not_symlink(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("路径包含符号链接，拒绝操作：{}", path.display()));
            }
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("读取路径元数据失败（{}）：{error}", path.display())),
    }
}

/// 递归校验目录树内不存在任何符号链接或第三方数据库文件（含 LevelDB / SQLite 魔数）。
pub(crate) fn ensure_directory_tree_safe(dir: &Path, depth: usize) -> Result<(), String> {
    if depth > MAX_DIR_WALK_DEPTH {
        return Err(format!(
            "会话目录层级超过安全上限（{} 层），拒绝操作：{}",
            MAX_DIR_WALK_DEPTH,
            dir.display()
        ));
    }
    if is_leveldb_directory(dir) {
        return Err(format!(
            "禁止操作第三方数据库路径（LevelDB 目录严格只读）：{}",
            dir.display()
        ));
    }
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("读取会话目录失败（{}）：{error}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("遍历会话目录失败（{}）：{error}", dir.display()))?;
        let child = entry.path();
        let meta = fs::symlink_metadata(&child)
            .map_err(|error| format!("读取元数据失败（{}）：{error}", child.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "会话目录内包含符号链接，拒绝操作：{}",
                child.display()
            ));
        }
        ensure_not_third_party_database_path(&child)?;
        if meta.is_dir() {
            ensure_directory_tree_safe(&child, depth + 1)?;
        }
    }
    Ok(())
}

fn root_symlink_anchor(root: &Path, home: &Path, effective_roots: &[PathBuf]) -> PathBuf {
    if root.starts_with(home) {
        return home.to_path_buf();
    }
    if let Some(eff) = effective_roots.iter().find(|eff| root.starts_with(eff)) {
        return eff.clone();
    }
    root.to_path_buf()
}

fn match_path_against_root(
    path: &Path,
    root: &Path,
    anchor: &Path,
) -> Result<Option<(PathBuf, PathBuf)>, String> {
    if let Ok(rel) = path.strip_prefix(root) {
        return Ok(Some((root.to_path_buf(), rel.to_path_buf())));
    }
    if let Ok(projected_canon_root) = projected_canonical_root(root, anchor) {
        if let Ok(rel) = path.strip_prefix(&projected_canon_root) {
            return Ok(Some((projected_canon_root, rel.to_path_buf())));
        }
    }
    Ok(None)
}

fn projected_canonical_root(root: &Path, anchor: &Path) -> Result<PathBuf, String> {
    ensure_no_symlink_from_anchor_to_root(anchor, root)?;
    if root.exists() {
        return dunce::canonicalize(root)
            .map_err(|error| format!("无法规范化受信任根目录（{}）：{error}", root.display()));
    }
    let (existing, tail) = split_existing_ancestor(root);
    if !existing.exists() {
        return Ok(root.to_path_buf());
    }
    let mut canon = dunce::canonicalize(&existing)
        .map_err(|error| format!("无法规范化根祖先目录（{}）：{error}", existing.display()))?;
    for segment in tail {
        canon.push(segment);
    }
    Ok(canon)
}

fn canonical_root_bound(root: &Path) -> Result<PathBuf, String> {
    let (existing, _) = split_existing_ancestor(root);
    dunce::canonicalize(&existing)
        .map_err(|error| format!("无法规范化根祖先目录（{}）：{error}", existing.display()))
}

fn ensure_no_symlink_from_anchor_to_root(anchor: &Path, root: &Path) -> Result<(), String> {
    if anchor == root {
        check_single_component_not_symlink(root)?;
        return Ok(());
    }
    let Ok(rel) = root.strip_prefix(anchor) else {
        check_single_component_not_symlink(root)?;
        return Ok(());
    };
    let mut cur = anchor.to_path_buf();
    check_single_component_not_symlink(&cur)?;
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => {
                cur.push(part);
                if !check_single_component_not_symlink(&cur)? {
                    break;
                }
            }
            Component::CurDir => {}
            _ => {
                return Err(format!("受信任会话根路径不合法：{}", root.display()));
            }
        }
    }
    Ok(())
}

fn walk_relative_rejecting_symlinks(
    base_root: &Path,
    rel: &Path,
    require_existing: bool,
) -> Result<(PathBuf, Vec<OsString>), String> {
    let (mut deepest_existing, mut missing_tail) = split_existing_ancestor(base_root);
    let mut cur = base_root.to_path_buf();
    let mut still_existing = missing_tail.is_empty();
    if still_existing {
        check_single_component_not_symlink(base_root)?;
    }

    for comp in rel.components() {
        match comp {
            Component::Normal(part) => {
                cur.push(part);
                if still_existing {
                    match fs::symlink_metadata(&cur) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() {
                                return Err(format!(
                                    "路径包含符号链接，拒绝操作：{}",
                                    cur.display()
                                ));
                            }
                            deepest_existing = cur.clone();
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                            if require_existing {
                                return Err(format!("目标会话路径不存在：{}", cur.display()));
                            }
                            still_existing = false;
                            missing_tail.push(part.to_os_string());
                        }
                        Err(error) => {
                            return Err(format!(
                                "读取路径元数据失败（{}）：{error}",
                                cur.display()
                            ));
                        }
                    }
                } else {
                    if require_existing {
                        return Err(format!("目标会话路径不存在：{}", cur.display()));
                    }
                    missing_tail.push(part.to_os_string());
                }
            }
            Component::CurDir => {}
            _ => {
                return Err(format!("目标路径包含非法相对片段：{}", rel.display()));
            }
        }
    }

    Ok((deepest_existing, missing_tail))
}

fn has_database_path_component(path: &Path) -> bool {
    let components: Vec<&str> = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(os_name) => os_name.to_str(),
            _ => None,
        })
        .collect();
    for (index, name) in components.iter().enumerate() {
        let is_leaf = index + 1 == components.len();
        if is_database_component_name(name, is_leaf) {
            return true;
        }
    }
    false
}

fn is_database_component_name(name: &str, is_leaf: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    if FORBIDDEN_DB_EXACT_NAMES.contains(&lower.as_str()) {
        return true;
    }
    if FORBIDDEN_DB_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
    {
        return true;
    }
    if lower == "leveldb" || lower.ends_with(".leveldb") || lower.ends_with(".indexeddb.leveldb") {
        return true;
    }
    // LevelDB 的 CURRENT 指针文件恒为全大写文件名，不误伤普通小写的 current/ 项目目录。
    if is_leaf && name == "CURRENT" {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("manifest-") {
        if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return true;
        }
    }
    false
}

fn is_leveldb_directory(dir: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    if !dir.join("CURRENT").is_file() {
        return false;
    }
    if dir.join("LOCK").is_file() {
        return true;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_ascii_lowercase) else {
            continue;
        };
        if name.starts_with("manifest-") || name.ends_with(".ldb") || name.ends_with(".sst") {
            return true;
        }
    }
    false
}

fn dir_contains_database_artifact(dir: &Path, depth: usize) -> bool {
    if depth > MAX_DIR_WALK_DEPTH {
        return true;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let child = entry.path();
        let Ok(meta) = fs::symlink_metadata(&child) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if has_database_path_component(&child) {
            return true;
        }
        if meta.is_file() && file_has_sqlite_magic(&child) {
            return true;
        }
        if meta.is_dir()
            && (is_leveldb_directory(&child) || dir_contains_database_artifact(&child, depth + 1))
        {
            return true;
        }
    }
    false
}

fn file_has_sqlite_magic(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    match file.read_exact(&mut header) {
        Ok(()) => &header == SQLITE_MAGIC,
        Err(_) => false,
    }
}

fn push_unique(out: &mut Vec<PathBuf>, path: PathBuf) {
    if !out.contains(&path) {
        out.push(path);
    }
}

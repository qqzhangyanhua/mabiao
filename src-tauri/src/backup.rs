//! 本机缓存与用户配置的备份/恢复。不含 Cursor 钥匙串 token。

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use rusqlite::{backup::Backup, Connection};
use serde::{Deserialize, Serialize};

use crate::official_quota::accounts::CONFIG_NAME as QUOTA_ACCOUNTS_NAME;
use crate::official_quota::custom::store::CONFIG_NAME as CUSTOM_QUOTA_NAME;
use crate::scan_paths::CONFIG_NAME as SCAN_PATHS_NAME;

pub const MANIFEST_NAME: &str = "manifest.json";
pub const DB_NAME: &str = "usage.sqlite";
pub const PRICES_NAME: &str = "prices.json";
pub const SNAPSHOT_NAME: &str = "litellm_prices.json";
pub const BUDGET_NAME: &str = "budget.json";
pub const BUDGET_NOTIFY_NAME: &str = "budget_notify_state.json";
pub const OFFICIAL_QUOTA_NAME: &str = "official_quota.json";
pub const OFFICIAL_QUOTA_NOTIFY_NAME: &str = "official_quota_notify_state.json";

/// 应用数据目录下必须显式排除出用户备份包（亦不随推送上传）的受控会话操作目录（ADR 0037）。
pub const EXCLUDED_SESSION_DIRS: &[&str] = &[
    crate::user_files::SESSION_TRASH_DIR,
    crate::user_files::SESSION_RELOCATE_BACKUP_DIR,
];

/// 判断某应用数据条目名或相对路径是否命中 ADR 0037 排除的会话回收站或项目迁移原件备份目录。
pub fn is_excluded_session_dir(name: &str) -> bool {
    Path::new(name).components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|segment| EXCLUDED_SESSION_DIRS.contains(&segment))
    })
}

const STAGING_DIR: &str = ".restore-staging";
const BAK_SUFFIX: &str = ".restore-bak";

#[derive(Debug, Clone)]
pub struct AppDataPaths {
    pub db_path: PathBuf,
    pub prices_path: PathBuf,
    pub snapshot_path: PathBuf,
    pub budget_path: PathBuf,
    pub budget_notify_path: PathBuf,
    pub official_quota_path: PathBuf,
    pub official_quota_notify_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub created_at: String,
    pub files: Vec<String>,
    pub note: String,
}

fn default_note() -> String {
    "不含 Cursor 钥匙串中的 WorkosCursorSessionToken，也不含对话事件正文、上下文清单度量、自定义提供商密钥、会话回收站与项目迁移原件备份；额度账号配置会备份，密钥不进备份。恢复会覆盖当前缓存、单价/预算/扫描路径配置、自定义提供商配置与额度账号配置（不含密钥，亦不改动本机会话回收站与项目迁移原件备份）。"
        .to_string()
}

fn copy_if_exists(
    src: &Path,
    dest: &Path,
    files: &mut Vec<String>,
    name: &str,
) -> Result<(), String> {
    if is_excluded_session_dir(name) {
        return Err(format!("禁止将受控会话目录纳入备份：{name}"));
    }
    if !src.exists() {
        return Ok(());
    }
    fs::copy(src, dest).map_err(|e| format!("复制 {name} 失败：{e}"))?;
    files.push(name.to_string());
    Ok(())
}

pub fn backup_sqlite(conn: &Connection, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(dest)
        .map_err(|error| format!("创建备份数据库失败：{error}"))?;
    let mut target = Connection::open(dest).map_err(|e| e.to_string())?;
    {
        let backup = Backup::new(conn, &mut target).map_err(|e| e.to_string())?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(0), None)
            .map_err(|e| e.to_string())?;
    }
    strip_conversation_event_index(&target)
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        rusqlite::params![name],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

fn conversation_sessions_columns(conn: &Connection) -> Result<Vec<String>, String> {
    let mut statement = conn
        .prepare("PRAGMA table_info(conversation_sessions)")
        .map_err(|e| e.to_string())?;
    let names = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(names)
}

/// 事件索引与上下文清单度量都是派生缓存。备份只留目录元数据，恢复后走回退路径再渐进补建。
fn strip_conversation_event_index(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        DROP TRIGGER IF EXISTS conversation_events_ai;
        DROP TRIGGER IF EXISTS conversation_events_ad;
        DROP TRIGGER IF EXISTS conversation_events_au;
        "#,
    )
    .map_err(|e| e.to_string())?;
    if table_exists(conn, "conversation_events_fts")? {
        conn.execute("DROP TABLE conversation_events_fts", [])
            .map_err(|e| e.to_string())?;
    }
    // 路径字典与工具汇总都是事件表的派生物，事件表不进备份，它们跟着一起走。
    // 上下文清单度量同样不进备份：条目名来自家目录路径，且快照正文绝不能被复制走。
    // 倒排维护表也是派生缓存，恢复后按「无记录」处理（ADR 0024）。
    // 报告对话语义与可选叙事增强派生缓存表同样来自本机对话，不进备份、恢复后按需重建（ADR 0039）。
    for table in [
        "conversation_events",
        "conversation_session_tools",
        "conversation_session_stats",
        "conversation_session_skills",
        "conversation_files",
        "conversation_context_metrics",
        "conversation_fts_maintenance",
        "report_semantic_cache",
        "report_narrative_cache",
    ] {
        if table_exists(conn, table)? {
            conn.execute(&format!("DROP TABLE {table}"), [])
                .map_err(|e| e.to_string())?;
        }
    }
    if table_exists(conn, "conversation_sessions")? {
        // 没有事件可补的代次，「待补建」标记也就无从谈起；恢复后统一按未索引进补建。
        let columns = conversation_sessions_columns(conn)?;
        for (column, value) in [
            ("event_index_generation", "NULL"),
            ("event_index_dirty", "0"),
        ] {
            if columns.iter().any(|name| name == column) {
                conn.execute(
                    &format!("UPDATE conversation_sessions SET {column} = {value}"),
                    [],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    conn.execute("VACUUM", []).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn backup_to(
    conn: &Connection,
    dest_dir: &Path,
    paths: &AppDataPaths,
) -> Result<BackupManifest, String> {
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();

    backup_sqlite(conn, &dest_dir.join(DB_NAME))?;
    files.push(DB_NAME.to_string());

    copy_if_exists(
        &paths.prices_path,
        &dest_dir.join(PRICES_NAME),
        &mut files,
        PRICES_NAME,
    )?;
    copy_if_exists(
        &paths.snapshot_path,
        &dest_dir.join(SNAPSHOT_NAME),
        &mut files,
        SNAPSHOT_NAME,
    )?;
    copy_if_exists(
        &paths.budget_path,
        &dest_dir.join(BUDGET_NAME),
        &mut files,
        BUDGET_NAME,
    )?;
    copy_if_exists(
        &paths.budget_notify_path,
        &dest_dir.join(BUDGET_NOTIFY_NAME),
        &mut files,
        BUDGET_NOTIFY_NAME,
    )?;
    copy_if_exists(
        &paths.official_quota_path,
        &dest_dir.join(OFFICIAL_QUOTA_NAME),
        &mut files,
        OFFICIAL_QUOTA_NAME,
    )?;
    copy_if_exists(
        &paths.official_quota_notify_path,
        &dest_dir.join(OFFICIAL_QUOTA_NOTIFY_NAME),
        &mut files,
        OFFICIAL_QUOTA_NOTIFY_NAME,
    )?;
    // 配置可以进备份，凭证不行。路径跟官方额度配置同目录，不单独挂到
    // AppDataPaths 上——那会让恢复函数手里握着凭证路径，容易误覆盖。
    copy_if_exists(
        &sibling(&paths.official_quota_path, CUSTOM_QUOTA_NAME),
        &dest_dir.join(CUSTOM_QUOTA_NAME),
        &mut files,
        CUSTOM_QUOTA_NAME,
    )?;
    // 额度账号同样只拷配置。凭证文件即使就在旁边，也不进备份目录。
    // 放在扫描路径之前：后面的文件写失败时，已经换上的这份配置要能回滚。
    copy_if_exists(
        &sibling(&paths.official_quota_path, QUOTA_ACCOUNTS_NAME),
        &dest_dir.join(QUOTA_ACCOUNTS_NAME),
        &mut files,
        QUOTA_ACCOUNTS_NAME,
    )?;
    copy_if_exists(
        &sibling(&paths.budget_path, SCAN_PATHS_NAME),
        &dest_dir.join(SCAN_PATHS_NAME),
        &mut files,
        SCAN_PATHS_NAME,
    )?;

    let manifest = BackupManifest {
        created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        files,
        note: default_note(),
    };
    fs::write(
        dest_dir.join(MANIFEST_NAME),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(manifest)
}

pub fn load_manifest(src_dir: &Path) -> Result<BackupManifest, String> {
    let text = fs::read_to_string(src_dir.join(MANIFEST_NAME))
        .map_err(|_| "不是有效的备份目录：缺少 manifest.json".to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("备份清单无效：{e}"))
}

/// 只读校验，不改目标文件，也不要求释放 sqlite 连接。
///
/// 不要求 `conversation_events` 存在：既有备份（索引落地之前）和本次起排除事件表的备份都能恢复。
pub fn validate_restore(src_dir: &Path) -> Result<BackupManifest, String> {
    let manifest = load_manifest(src_dir)?;
    if !src_dir.join(DB_NAME).exists() {
        return Err("备份目录缺少 usage.sqlite".to_string());
    }
    Ok(manifest)
}

/// 调用方必须先释放目标 sqlite 连接，否则 WAL 模式下无法安全覆盖。
/// 先把全部文件拷到 staging，再逐个 rename 进位；失败时从 `.restore-bak` 回滚。
pub fn restore_from(src_dir: &Path, paths: &AppDataPaths) -> Result<BackupManifest, String> {
    let manifest = validate_restore(src_dir)?;
    let dest_root = paths
        .db_path
        .parent()
        .ok_or_else(|| "数据库路径没有父目录".to_string())?
        .to_path_buf();
    let staging = dest_root.join(STAGING_DIR);
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("创建恢复暂存目录失败：{e}"))?;

    let planned = match stage_restore(src_dir, paths, &staging) {
        Ok(planned) => planned,
        Err(error) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
    };

    match apply_replacements(&planned, &paths.db_path) {
        Ok(()) => {
            for (dest, _) in &planned {
                let _ = fs::remove_file(bak_path(dest));
            }
            let _ = fs::remove_dir_all(&staging);
            Ok(manifest)
        }
        Err(error) => {
            rollback_replacements(&planned);
            let _ = fs::remove_dir_all(&staging);
            Err(error)
        }
    }
}

fn stage_restore(
    src_dir: &Path,
    paths: &AppDataPaths,
    staging: &Path,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut planned = Vec::new();
    stage_required(src_dir, DB_NAME, &paths.db_path, staging, &mut planned)?;
    stage_optional(
        src_dir,
        PRICES_NAME,
        &paths.prices_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        SNAPSHOT_NAME,
        &paths.snapshot_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        BUDGET_NAME,
        &paths.budget_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        BUDGET_NOTIFY_NAME,
        &paths.budget_notify_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        OFFICIAL_QUOTA_NAME,
        &paths.official_quota_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        OFFICIAL_QUOTA_NOTIFY_NAME,
        &paths.official_quota_notify_path,
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        CUSTOM_QUOTA_NAME,
        &sibling(&paths.official_quota_path, CUSTOM_QUOTA_NAME),
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        QUOTA_ACCOUNTS_NAME,
        &sibling(&paths.official_quota_path, QUOTA_ACCOUNTS_NAME),
        staging,
        &mut planned,
    )?;
    stage_optional(
        src_dir,
        SCAN_PATHS_NAME,
        &sibling(&paths.budget_path, SCAN_PATHS_NAME),
        staging,
        &mut planned,
    )?;
    Ok(planned)
}

fn sibling(path: &Path, name: &str) -> PathBuf {
    path.with_file_name(name)
}

fn stage_required(
    src_dir: &Path,
    name: &str,
    dest: &Path,
    staging: &Path,
    planned: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    if is_excluded_session_dir(name) {
        return Err(format!("禁止从备份恢复受控会话目录：{name}"));
    }
    let staged = staging.join(name);
    fs::copy(src_dir.join(name), &staged).map_err(|e| format!("暂存 {name} 失败：{e}"))?;
    planned.push((dest.to_path_buf(), staged));
    Ok(())
}

fn stage_optional(
    src_dir: &Path,
    name: &str,
    dest: &Path,
    staging: &Path,
    planned: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    if !src_dir.join(name).exists() {
        return Ok(());
    }
    stage_required(src_dir, name, dest, staging, planned)
}

fn apply_replacements(planned: &[(PathBuf, PathBuf)], db_path: &Path) -> Result<(), String> {
    for (dest, staged) in planned {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bak = bak_path(dest);
        if dest.exists() {
            if dest.is_dir() {
                return Err(format!("写入 {} 失败：目标是目录", dest.display()));
            }
            replace_file(dest, &bak)
                .map_err(|e| format!("备份当前 {} 失败：{e}", dest.display()))?;
        }
        replace_file(staged, dest).map_err(|e| format!("写入 {} 失败：{e}", dest.display()))?;
    }
    remove_sidecar(db_path, "-wal");
    remove_sidecar(db_path, "-shm");
    Ok(())
}

fn rollback_replacements(planned: &[(PathBuf, PathBuf)]) {
    for (dest, _) in planned.iter().rev() {
        let bak = bak_path(dest);
        if bak.exists() {
            let _ = fs::remove_file(dest);
            let _ = replace_file(&bak, dest);
            let _ = fs::remove_file(&bak);
        }
    }
}

fn bak_path(dest: &Path) -> PathBuf {
    let mut name = dest
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    name.push_str(BAK_SUFFIX);
    dest.with_file_name(name)
}

fn replace_file(from: &Path, to: &Path) -> Result<(), String> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(from, to).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(from);
            Ok(())
        }
    }
}

fn remove_sidecar(db_path: &Path, suffix: &str) {
    let sidecar = PathBuf::from(format!("{}{suffix}", db_path.to_string_lossy()));
    let _ = fs::remove_file(sidecar);
}

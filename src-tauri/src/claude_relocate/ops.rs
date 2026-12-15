//! Claude Code 项目会话目录迁移两阶段编排（#530 / ADR 0037 / ADR 0026）。
//!
//! - 第一阶段 `preview_with_env`：严格只读，解析源存储目录、统计受影响会话/文件/用量、
//!   委托 `user_files` 计算绑定全部文件状态与路径的 SHA-256 确认 Token，并在用户已配置远程服务时
//!   显式返回 ADR 0026 推送指纹变动提示；
//! - 第二阶段 `relocate_with_env`：委托 `user_files::relocate_claude_project_dir` 复验 Token、
//!   留存字节级原件备份并原子切换目录，随后在同一 SQLite 事务中改键 5 张表并重建 `usage_rollup`。

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::domain::{
    ClaudeRelocateConfirmRequest, ClaudeRelocatePreviewDto, ClaudeRelocatePreviewRequest,
    ClaudeRelocateResultDto, Source,
};
use crate::remote_server::store as remote_store;
use crate::scan_paths::ScanEnv;
use crate::user_files::{self, ClaudeProjectStoragePair, ClaudeRelocateSnapshot};

use super::db_rekey::{map_relocated_file_path, rekey_sqlite_in_single_tx};

const REMOTE_FINGERPRINT_WARNING: &str =
    "已配置远程服务：因推送指纹包含源文件路径，历史区间后续重推可能因路径变化产生新指纹（ADR 0026）。";

/// 第一阶段：严格只读预览 Claude Code 项目会话目录迁移。
pub fn preview_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    data_dir: &Path,
    request: &ClaudeRelocatePreviewRequest,
    now: SystemTime,
) -> Result<ClaudeRelocatePreviewDto, String> {
    let source_project = user_files::normalize_project_path(&request.source_project_path)?;
    let source_storage_dir = resolve_source_storage_dir(
        conn,
        scan_env,
        &source_project,
        request.source_storage_dir.as_deref(),
    )?;
    let snapshot = user_files::inspect_claude_project_relocation(
        scan_env,
        &source_project,
        &request.target_project_path,
        &source_storage_dir,
        now,
    )?;

    let affected_sessions = count_affected_sessions(conn, &snapshot)?;
    let (usage_record_count, archived_usage_record_count) =
        count_usage_records(conn, &snapshot.storage)?;
    let (remote_server_configured, remote_fingerprint_warning) =
        remote_server_fingerprint_notice(data_dir);

    Ok(ClaudeRelocatePreviewDto {
        source_project_path: snapshot.source_project_path,
        target_project_path: snapshot.target_project_path,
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
        affected_sessions,
        file_count: snapshot.file_count,
        jsonl_file_count: snapshot.jsonl_file_count,
        total_bytes: snapshot.total_bytes,
        usage_record_count,
        archived_usage_record_count,
        confirm_token: snapshot.confirm_token,
        remote_server_configured,
        remote_fingerprint_warning,
    })
}

/// 第二阶段：复验确认 Token、留存字节级原件备份、重写顶层 `cwd` 与 `sessions-index.json`、
/// 原子切换目录并在同一 SQLite 事务内改键 5 张表及重建 `usage_rollup`。
pub fn relocate_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    data_dir: &Path,
    request: &ClaudeRelocateConfirmRequest,
    now: SystemTime,
) -> Result<ClaudeRelocateResultDto, String> {
    let source_project = user_files::normalize_project_path(&request.source_project_path)?;
    let source_storage_dir = resolve_source_storage_dir(
        conn,
        scan_env,
        &source_project,
        request.source_storage_dir.as_deref(),
    )?;

    // 在修改磁盘前统计受影响会话数，与预览口径一致。
    let preflight = user_files::inspect_claude_project_relocation(
        scan_env,
        &source_project,
        &request.target_project_path,
        &source_storage_dir,
        now,
    )?;
    let affected_sessions = count_affected_sessions(conn, &preflight)?;

    let outcome = user_files::relocate_claude_project_dir(
        scan_env,
        data_dir,
        &source_project,
        &request.target_project_path,
        &source_storage_dir,
        &request.confirm_token,
        now,
        |snapshot| rekey_sqlite_in_single_tx(conn, snapshot),
    )?;

    Ok(ClaudeRelocateResultDto {
        source_project_path: outcome.snapshot.source_project_path,
        target_project_path: outcome.snapshot.target_project_path,
        source_storage_dir: outcome
            .snapshot
            .storage
            .logical_source_dir
            .to_string_lossy()
            .into_owned(),
        target_storage_dir: outcome
            .snapshot
            .storage
            .logical_target_dir
            .to_string_lossy()
            .into_owned(),
        backup_dir: outcome.backup_dir.to_string_lossy().into_owned(),
        affected_sessions,
        file_count: outcome.snapshot.file_count,
        total_bytes: outcome.snapshot.total_bytes,
        rewritten_jsonl_files: outcome.rewritten_jsonl_files,
        rewritten_index_file: outcome.rewritten_index_file,
        table_counts: outcome.tx_output,
    })
}

fn remote_server_fingerprint_notice(data_dir: &Path) -> (bool, Option<String>) {
    let paths = remote_store::RemoteServerPaths::in_dir(data_dir);
    let config = remote_store::load_config(&paths.config);
    if config.base_url.trim().is_empty() {
        (false, None)
    } else {
        (true, Some(REMOTE_FINGERPRINT_WARNING.to_string()))
    }
}

fn resolve_source_storage_dir(
    conn: &Connection,
    scan_env: &ScanEnv,
    source_project: &str,
    explicit_storage_dir: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(explicit) = explicit_storage_dir
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        return Ok(PathBuf::from(explicit));
    }

    let roots = user_files::trusted_pure_file_session_roots(scan_env, Source::Claude)?;
    let mut candidates = Vec::<(PathBuf, PathBuf)>::new();
    let mut seen_canon = BTreeSet::<PathBuf>::new();

    // 1. 优先从本地 SQLite 索引（对话目录 + 活跃消耗记录）定位该项目的 Claude 存储目录。
    let db_files = load_project_claude_source_files(conn, source_project)?;
    for file in db_files {
        if let Some(dir) = direct_child_under_trusted_roots(&file, &roots) {
            record_candidate_dir(&dir, &mut seen_canon, &mut candidates);
        }
    }

    // 2. 补充检查受信任 Claude 根下按编码规则命名的目录（兼容尚未摄取或仅部分索引的目录）。
    let encoded_name = user_files::encode_claude_project_dir(source_project);
    for root in &roots {
        let candidate = root.join(&encoded_name);
        if candidate.exists() {
            record_candidate_dir(&candidate, &mut seen_canon, &mut candidates);
        }
    }

    match candidates.len() {
        0 => Err(format!(
            "未在受信任的 Claude Code 会话目录中找到项目 {source_project} 对应的纯文件会话目录"
        )),
        1 => Ok(candidates.remove(0).0),
        _ => Err(
            "在多个 Claude Code 配置根中发现同名项目会话目录，请指定要迁移的源存储目录".to_string(),
        ),
    }
}

fn record_candidate_dir(
    logical_dir: &Path,
    seen_canon: &mut BTreeSet<PathBuf>,
    out: &mut Vec<(PathBuf, PathBuf)>,
) {
    let Ok(meta) = fs::symlink_metadata(logical_dir) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return;
    }
    let key = dunce::canonicalize(logical_dir).unwrap_or_else(|_| logical_dir.to_path_buf());
    if seen_canon.insert(key.clone()) {
        out.push((logical_dir.to_path_buf(), key));
    }
}

fn load_project_claude_source_files(
    conn: &Connection,
    source_project: &str,
) -> Result<Vec<PathBuf>, String> {
    let mut files = BTreeSet::<PathBuf>::new();
    let project_slash = format!("{source_project}/");

    let mut stmt = conn
        .prepare(
            "SELECT source_file FROM conversation_sessions
             WHERE source = 'claude'
               AND file_available = 1
               AND (project = ?1 OR project = ?2)",
        )
        .map_err(|error| error.to_string())?;
    for row in stmt
        .query_map(params![source_project, project_slash], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|error| error.to_string())?
    {
        let path = row.map_err(|error| error.to_string())?;
        if !path.is_empty() {
            files.insert(PathBuf::from(path));
        }
    }
    drop(stmt);

    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT source_file FROM usage_records
             WHERE source = 'claude'
               AND archived_at IS NULL
               AND (project = ?1 OR project = ?2)",
        )
        .map_err(|error| error.to_string())?;
    for row in stmt
        .query_map(params![source_project, project_slash], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|error| error.to_string())?
    {
        let path = row.map_err(|error| error.to_string())?;
        if !path.is_empty() {
            files.insert(PathBuf::from(path));
        }
    }
    Ok(files.into_iter().collect())
}

fn direct_child_under_trusted_roots(file: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    for root in roots {
        if let Ok(rel) = file.strip_prefix(root) {
            if let Some(std::path::Component::Normal(first)) = rel.components().next() {
                return Some(root.join(first));
            }
        }
        if let Ok(canon_root) = dunce::canonicalize(root) {
            if let Ok(rel) = file.strip_prefix(&canon_root) {
                if let Some(std::path::Component::Normal(first)) = rel.components().next() {
                    return Some(root.join(first));
                }
            }
        }
    }
    None
}

fn count_affected_sessions(
    conn: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
) -> Result<u32, String> {
    let mut session_ids = BTreeSet::<String>::new();
    let mut indexed_files = BTreeSet::<String>::new();

    let mut stmt = conn
        .prepare(
            "SELECT s.session_id, f.source_file
             FROM conversation_sessions s
             JOIN conversation_session_files f
               ON f.source = s.source AND f.session_id = s.session_id
             WHERE s.source = 'claude'
               AND s.is_top_level = 1
               AND s.file_available = 1",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    for (session_id, file) in rows {
        if let Some(mapped) = map_relocated_file_path(&file, &snapshot.storage) {
            session_ids.insert(session_id);
            indexed_files.insert(mapped);
        }
    }

    // 对磁盘上存在但尚未进入对话目录的顶层 `.jsonl`，从首条 `sessionId` 或文件名兜底计数。
    for entry in snapshot
        .entries
        .iter()
        .filter(|item| item.is_top_level_jsonl)
    {
        let mapped = snapshot
            .storage
            .logical_target_dir
            .join(&entry.rel_path)
            .to_string_lossy()
            .into_owned();
        if indexed_files.contains(&mapped) {
            continue;
        }
        let disk_path = snapshot.storage.canonical_source_dir.join(&entry.rel_path);
        let sid = read_jsonl_session_id(&disk_path).unwrap_or_else(|| {
            Path::new(&entry.rel_path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(&entry.rel_path)
                .to_string()
        });
        session_ids.insert(sid);
    }

    if session_ids.is_empty() {
        Ok(snapshot.jsonl_file_count)
    } else {
        Ok(session_ids.len() as u32)
    }
}

fn read_jsonl_session_id(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    for line in BufReader::new(file).lines().take(64).map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        for key in ["sessionId", "session_id"] {
            if let Some(sid) = value
                .get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                return Some(sid.to_string());
            }
        }
    }
    None
}

fn count_usage_records(
    conn: &Connection,
    storage: &ClaudeProjectStoragePair,
) -> Result<(u64, u64), String> {
    let mut stmt = conn
        .prepare("SELECT source_file, archived_at FROM usage_records WHERE source = 'claude'")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    let mut total = 0u64;
    let mut archived = 0u64;
    for (file, archived_at) in rows {
        if map_relocated_file_path(&file, storage).is_some() {
            total += 1;
            if archived_at.is_some() {
                archived += 1;
            }
        }
    }
    Ok((total, archived))
}

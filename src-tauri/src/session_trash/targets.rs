//! 受控会话回收站的目标解析与资格判定（ADR 0037 / 修订 ADR 0010）。
//!
//! 纯只读模块：从 SQLite 与磁盘解析某场会话对应的可移入纯文件路径、
//! 处理目录型来源与侧车文件、拦截多会话共享文件，并委托 `user_files`
//! 校验 `ScanEnv` 受信任根、60 秒活跃写入窗口与已知原生锁。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::{
    ConversationSessionRow, SessionTrashSkipReason, SessionTrashSkippedSummary, Source,
};
use crate::scan_paths::ScanEnv;
use crate::user_files;

const MAX_DIR_SIZE_DEPTH: usize = 32;

#[derive(Debug, Clone)]
pub(crate) struct TargetSkip {
    pub(crate) reason: SessionTrashSkipReason,
    pub(crate) text: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedSessionTarget {
    pub(crate) source: Source,
    pub(crate) session_id: String,
    pub(crate) title: String,
    pub(crate) project: String,
    pub(crate) total_tokens: i64,
    pub(crate) move_paths: Vec<PathBuf>,
    pub(crate) total_bytes: u64,
    pub(crate) catalog_session_ids: Vec<String>,
    pub(crate) usage_source_files: Vec<String>,
}

/// 返回 ADR 0037 允许移入回收站的全部纯文件来源 slug（直接投影 `user_files::is_pure_file_session_source`）。
pub fn pure_file_source_slugs() -> Vec<String> {
    Source::ALL
        .into_iter()
        .filter(|source| user_files::is_pure_file_session_source(*source))
        .map(|source| source.as_str().to_string())
        .collect()
}

/// 返回全部不可移入回收站来源的清晰中文禁用说明（单一权威来源，供前端展示）。
pub fn disabled_source_reasons() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for source in Source::ALL {
        if let Some((_, text)) = source_disabled_reason(source) {
            map.insert(source.as_str().to_string(), text);
        }
    }
    map
}

/// 判断来源级禁用原因；纯文件来源返回 `None`。
pub(crate) fn source_disabled_reason(source: Source) -> Option<(SessionTrashSkipReason, String)> {
    if user_files::is_pure_file_session_source(source) {
        return None;
    }
    match source {
        Source::Aider | Source::Windsurf => Some((
            SessionTrashSkipReason::NoStandaloneFiles,
            format!(
                "{} 无独立会话文件（只读来源），不支持移入回收站",
                source.application_name()
            ),
        )),
        _ => Some((
            SessionTrashSkipReason::ReadonlyDatabase,
            format!(
                "{} 属于只读数据库型来源，不支持移入回收站",
                source.application_name()
            ),
        )),
    }
}

pub(crate) fn record_skip_summary(
    summary: &mut SessionTrashSkippedSummary,
    reason: SessionTrashSkipReason,
) {
    match reason {
        SessionTrashSkipReason::ReadonlyDatabase => summary.readonly_database += 1,
        SessionTrashSkipReason::NoStandaloneFiles => summary.no_standalone_files += 1,
        SessionTrashSkipReason::ActiveWrite => summary.active_write += 1,
        SessionTrashSkipReason::Locked => summary.locked += 1,
        SessionTrashSkipReason::FileUnavailable => summary.file_unavailable += 1,
        SessionTrashSkipReason::SharedFile => summary.shared_file += 1,
        SessionTrashSkipReason::UnsupportedSource
        | SessionTrashSkipReason::UntrustedPath
        | SessionTrashSkipReason::Other => summary.other += 1,
    }
}

/// 解析单场会话对应的可移入路径并完成完整安全校验（纯只读）。
pub(crate) fn resolve_session_target(
    conn: &Connection,
    scan_env: &ScanEnv,
    source_str: &str,
    session_id: &str,
    row_hint: Option<&ConversationSessionRow>,
    now: SystemTime,
) -> Result<ResolvedSessionTarget, TargetSkip> {
    let Some(source) = Source::parse(source_str) else {
        return Err(TargetSkip {
            reason: SessionTrashSkipReason::UnsupportedSource,
            text: format!("未知来源：{source_str}"),
        });
    };
    if let Some((reason, text)) = source_disabled_reason(source) {
        return Err(TargetSkip { reason, text });
    }

    let session = match row_hint {
        Some(row) => row.clone(),
        None => load_session_with_tokens(conn, source, session_id).map_err(|text| TargetSkip {
            reason: SessionTrashSkipReason::Other,
            text,
        })?,
    };
    if !session.file_available {
        return Err(TargetSkip {
            reason: SessionTrashSkipReason::FileUnavailable,
            text: "原始会话文件已不存在，无法移入回收站".to_string(),
        });
    }

    let mut catalog_ids = BTreeSet::new();
    catalog_ids.insert(session_id.to_string());

    let mut raw_paths = BTreeSet::<PathBuf>::new();
    for file in &session.source_files {
        if !file.is_empty() {
            raw_paths.insert(PathBuf::from(file));
        }
    }
    if raw_paths.is_empty() && !session.source_file.is_empty() {
        raw_paths.insert(PathBuf::from(&session.source_file));
    }
    for usage_path in
        load_active_usage_files(conn, source, session_id).map_err(|text| TargetSkip {
            reason: SessionTrashSkipReason::Other,
            text,
        })?
    {
        if Path::new(&usage_path).exists() {
            raw_paths.insert(PathBuf::from(usage_path));
        }
    }

    collect_companion_subagent_files(conn, source, session_id, &mut catalog_ids, &mut raw_paths)
        .map_err(|text| TargetSkip {
            reason: SessionTrashSkipReason::Other,
            text,
        })?;
    expand_paired_sidecars(source, &mut raw_paths);

    if raw_paths.is_empty() {
        return Err(TargetSkip {
            reason: SessionTrashSkipReason::FileUnavailable,
            text: "未找到该会话对应的本地源文件".to_string(),
        });
    }

    let promoted = promote_session_directories(conn, scan_env, source, &catalog_ids, &raw_paths)
        .map_err(|text| TargetSkip {
            reason: SessionTrashSkipReason::Other,
            text,
        })?;
    let pruned = prune_nested_paths(promoted);

    // 校验无其它会话共用这些文件或目录。
    if has_other_session_sharing(conn, source, &catalog_ids, &pruned).map_err(|text| {
        TargetSkip {
            reason: SessionTrashSkipReason::Other,
            text,
        }
    })? {
        return Err(TargetSkip {
            reason: SessionTrashSkipReason::SharedFile,
            text: "该会话与其他会话共用同一个源文件，不支持单独移入回收站".to_string(),
        });
    }

    // 统一经 #523 受控底座校验：纯文件根、无符号链接、无数据库、60 秒活跃写入、原生锁。
    let canonical_paths = user_files::check_session_mutation_safety(scan_env, source, &pruned, now)
        .map_err(classify_safety_error)?;

    let total_bytes = sum_paths_bytes(&canonical_paths).map_err(classify_safety_error)?;
    let usage_source_files =
        collect_matching_usage_db_paths(conn, source, &catalog_ids, &pruned, &canonical_paths)
            .map_err(|text| TargetSkip {
                reason: SessionTrashSkipReason::Other,
                text,
            })?;

    Ok(ResolvedSessionTarget {
        source,
        session_id: session.session_id,
        title: session.title,
        project: if session.canonical_project.is_empty() {
            session.project
        } else {
            session.canonical_project
        },
        total_tokens: session.total_tokens,
        move_paths: canonical_paths,
        total_bytes,
        catalog_session_ids: catalog_ids.into_iter().collect(),
        usage_source_files,
    })
}

fn load_session_with_tokens(
    conn: &Connection,
    source: Source,
    session_id: &str,
) -> Result<ConversationSessionRow, String> {
    let mut row = crate::conversation::load_session(conn, source.as_str(), session_id)?
        .ok_or_else(|| "未找到该对话记录".to_string())?;
    let total_tokens: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_tokens), 0) FROM usage_records WHERE source = ?1 AND session_id = ?2",
            params![source.as_str(), session_id],
            |r| r.get(0),
        )
        .map_err(|error| error.to_string())?;
    row.total_tokens = total_tokens;
    Ok(row)
}

fn load_active_usage_files(
    conn: &Connection,
    source: Source,
    session_id: &str,
) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT source_file FROM usage_records WHERE source = ?1 AND session_id = ?2 AND archived_at IS NULL",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![source.as_str(), session_id], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// 收集归属当前顶层会话的子代理（`is_top_level = 0`）文件，避免移入父会话后遗留孤儿子代理。
fn collect_companion_subagent_files(
    conn: &Connection,
    source: Source,
    parent_session_id: &str,
    catalog_ids: &mut BTreeSet<String>,
    raw_paths: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    if !matches!(
        source,
        Source::Claude | Source::Qoder | Source::QoderCn | Source::Omp | Source::Factory
    ) {
        return Ok(());
    }
    let mut stmt = conn
        .prepare(
            "SELECT session_id, source_file, agent_metadata_json FROM conversation_sessions WHERE source = ?1 AND is_top_level = 0 AND file_available = 1",
        )
        .map_err(|error| error.to_string())?;
    let candidates = stmt
        .query_map(params![source.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    let existing_paths: BTreeSet<PathBuf> = raw_paths.clone();
    for (child_id, child_file, meta_json) in candidates {
        let child_path = PathBuf::from(&child_file);
        let linked_by_path = existing_paths.contains(&child_path);
        let linked_by_meta = meta_references_parent(&meta_json, parent_session_id);
        if linked_by_path || linked_by_meta {
            catalog_ids.insert(child_id.clone());
            if child_path.exists() {
                raw_paths.insert(child_path);
            }
            let mut file_stmt = conn
                .prepare(
                    "SELECT source_file FROM conversation_session_files WHERE source = ?1 AND session_id = ?2",
                )
                .map_err(|error| error.to_string())?;
            let extra = file_stmt
                .query_map(params![source.as_str(), child_id], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(|error| error.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.to_string())?;
            for path_str in extra {
                let path = PathBuf::from(path_str);
                if path.exists() {
                    raw_paths.insert(path);
                }
            }
        }
    }
    Ok(())
}

fn meta_references_parent(meta_json: &str, parent_session_id: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(meta_json) else {
        return false;
    };
    value
        .get("parent_session_ids")
        .and_then(|v| v.as_array())
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item.as_str() == Some(parent_session_id))
        })
}

fn expand_paired_sidecars(source: Source, raw_paths: &mut BTreeSet<PathBuf>) {
    let snapshot: Vec<PathBuf> = raw_paths.iter().cloned().collect();
    for path in snapshot {
        match source {
            Source::Factory => {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if let Some(stem) = name.strip_suffix(".jsonl") {
                        let settings = path.with_file_name(format!("{stem}.settings.json"));
                        if settings.is_file() {
                            raw_paths.insert(settings);
                        }
                    } else if let Some(stem) = name.strip_suffix(".settings.json") {
                        let jsonl = path.with_file_name(format!("{stem}.jsonl"));
                        if jsonl.is_file() {
                            raw_paths.insert(jsonl);
                        }
                    }
                }
            }
            Source::Kiro => {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if let Some(stem) = name.strip_suffix(".jsonl") {
                        let json = path.with_file_name(format!("{stem}.json"));
                        if json.is_file() {
                            raw_paths.insert(json);
                        }
                    } else if let Some(stem) = name.strip_suffix(".json") {
                        let jsonl = path.with_file_name(format!("{stem}.jsonl"));
                        if jsonl.is_file() {
                            raw_paths.insert(jsonl);
                        }
                    }
                }
            }
            Source::Codex | Source::Trae => {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with(".jsonl") {
                        let twin = path.with_file_name(format!("{name}.zst"));
                        if twin.is_file() {
                            raw_paths.insert(twin);
                        }
                    } else if let Some(plain) = name.strip_suffix(".zst") {
                        let twin = path.with_file_name(plain);
                        if twin.is_file() {
                            raw_paths.insert(twin);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// 对目录型纯文件会话来源（Grok / Kimi / Copilot / Cline / Roo / Kilo / ClineIde / Dsh），
/// 在确认父目录属于受信任根且不被其它会话共享时，整目录移入回收站以保持侧车文件完整。
fn promote_session_directories(
    conn: &Connection,
    scan_env: &ScanEnv,
    source: Source,
    catalog_ids: &BTreeSet<String>,
    raw_paths: &BTreeSet<PathBuf>,
) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::with_capacity(raw_paths.len());
    for path in raw_paths {
        if let Some(dir) = session_directory_candidate(source, path) {
            if user_files::validate_trusted_session_path(scan_env, source, &dir).is_ok()
                && !has_other_session_sharing(
                    conn,
                    source,
                    catalog_ids,
                    std::slice::from_ref(&dir),
                )?
            {
                out.push(dir);
                continue;
            }
        }
        out.push(path.clone());
    }
    Ok(out)
}

fn session_directory_candidate(source: Source, path: &Path) -> Option<PathBuf> {
    let file_name = path.file_name()?.to_str()?;
    let parent = path.parent()?;
    match source {
        Source::Grok if file_name == "updates.jsonl" || file_name == "events.jsonl" => {
            Some(parent.to_path_buf())
        }
        Source::Kimi if file_name == "wire.jsonl" => Some(parent.to_path_buf()),
        Source::Copilot if file_name == "events.jsonl" => Some(parent.to_path_buf()),
        Source::Cline if file_name.ends_with(".messages.json") => Some(parent.to_path_buf()),
        Source::Roo | Source::Kilo | Source::ClineIde
            if file_name == "api_conversation_history.json" || file_name == "ui_messages.json" =>
        {
            Some(parent.to_path_buf())
        }
        Source::Dsh
            if file_name == "session.jsonl.zstd" || file_name == "session.v4.jsonl.zstd" =>
        {
            Some(parent.to_path_buf())
        }
        _ => None,
    }
}

fn prune_nested_paths(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort();
    paths.dedup();
    let mut kept: Vec<PathBuf> = Vec::with_capacity(paths.len());
    for path in paths {
        if kept.iter().any(|parent| path.starts_with(parent)) {
            continue;
        }
        kept.push(path);
    }
    kept
}

fn has_other_session_sharing(
    conn: &Connection,
    source: Source,
    owned_session_ids: &BTreeSet<String>,
    candidate_paths: &[PathBuf],
) -> Result<bool, String> {
    let mut normalized = Vec::with_capacity(candidate_paths.len());
    for path in candidate_paths {
        let canon = dunce::canonicalize(path).ok();
        normalized.push((path.clone(), canon));
    }

    // 1. 检查 conversation_session_files（仅限仍有效的会话）
    let mut stmt = conn
        .prepare(
            r#"
            SELECT files.session_id, files.source_file
            FROM conversation_session_files AS files
            JOIN conversation_sessions AS sessions
              ON sessions.source = files.source AND sessions.session_id = files.session_id
            WHERE files.source = ?1 AND sessions.file_available = 1
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    for row in rows {
        let (other_id, other_file) = row.map_err(|error| error.to_string())?;
        if owned_session_ids.contains(&other_id) {
            continue;
        }
        if path_overlaps_any(Path::new(&other_file), &normalized) {
            return Ok(true);
        }
    }

    // 2. 检查 usage_records（未归档行）
    let mut usage_stmt = conn
        .prepare(
            "SELECT DISTINCT session_id, source_file FROM usage_records WHERE source = ?1 AND archived_at IS NULL",
        )
        .map_err(|error| error.to_string())?;
    let usage_rows = usage_stmt
        .query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    for row in usage_rows {
        let (other_id, other_file) = row.map_err(|error| error.to_string())?;
        if owned_session_ids.contains(&other_id) {
            continue;
        }
        if path_overlaps_any(Path::new(&other_file), &normalized) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn path_overlaps_any(other: &Path, candidates: &[(PathBuf, Option<PathBuf>)]) -> bool {
    let other_canon = dunce::canonicalize(other).ok();
    for (raw, canon) in candidates {
        if other == raw || other.starts_with(raw) || raw.starts_with(other) {
            return true;
        }
        if let (Some(oc), Some(cc)) = (&other_canon, canon) {
            if oc == cc || oc.starts_with(cc) || cc.starts_with(oc) {
                return true;
            }
        }
    }
    false
}

fn collect_matching_usage_db_paths(
    conn: &Connection,
    source: Source,
    catalog_ids: &BTreeSet<String>,
    raw_targets: &[PathBuf],
    canonical_targets: &[PathBuf],
) -> Result<Vec<String>, String> {
    let mut targets = Vec::with_capacity(raw_targets.len());
    for (index, raw) in raw_targets.iter().enumerate() {
        let canon = canonical_targets.get(index).cloned();
        targets.push((raw.clone(), canon));
    }

    let mut matched = BTreeSet::new();
    for session_id in catalog_ids {
        for path in load_active_usage_files(conn, source, session_id)? {
            if path_overlaps_any(Path::new(&path), &targets) {
                matched.insert(path);
            }
        }
    }

    let mut stmt = conn
        .prepare("SELECT path FROM ingested_files WHERE source = ?1")
        .map_err(|error| error.to_string())?;
    let cached = stmt
        .query_map(params![source.as_str()], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    for row in cached {
        let path = row.map_err(|error| error.to_string())?;
        if path_overlaps_any(Path::new(&path), &targets) {
            matched.insert(path);
        }
    }
    Ok(matched.into_iter().collect())
}

pub(crate) fn classify_safety_error(message: String) -> TargetSkip {
    let reason = if message.contains("活跃写入") {
        SessionTrashSkipReason::ActiveWrite
    } else if message.contains("锁") {
        SessionTrashSkipReason::Locked
    } else if message.contains("数据库") || message.contains("只读来源") {
        SessionTrashSkipReason::ReadonlyDatabase
    } else if message.contains("不存在") {
        SessionTrashSkipReason::FileUnavailable
    } else if message.contains("受信任")
        || message.contains("符号链接")
        || message.contains("越界")
        || message.contains("..")
        || message.contains("根目录")
    {
        SessionTrashSkipReason::UntrustedPath
    } else {
        SessionTrashSkipReason::Other
    };
    TargetSkip {
        reason,
        text: message,
    }
}

pub(crate) fn sum_paths_bytes(paths: &[PathBuf]) -> Result<u64, String> {
    let mut total = 0u64;
    for path in paths {
        total = total.saturating_add(path_byte_size(path, 0)?);
    }
    Ok(total)
}

fn path_byte_size(path: &Path, depth: usize) -> Result<u64, String> {
    if depth > MAX_DIR_SIZE_DEPTH {
        return Err(format!(
            "会话目录层级超过安全上限（{} 层）：{}",
            MAX_DIR_SIZE_DEPTH,
            path.display()
        ));
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("读取文件大小失败（{}）：{error}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("路径包含符号链接，拒绝操作：{}", path.display()));
    }
    if meta.is_file() {
        return Ok(meta.len());
    }
    if meta.is_dir() {
        let mut total = 0u64;
        let entries = fs::read_dir(path)
            .map_err(|error| format!("读取目录体积失败（{}）：{error}", path.display()))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("遍历目录体积失败（{}）：{error}", path.display()))?;
            total = total.saturating_add(path_byte_size(&entry.path(), depth + 1)?);
        }
        return Ok(total);
    }
    Ok(0)
}

pub(crate) fn lookup_usage_summary(
    conn: &Connection,
    source: &str,
    session_id: &str,
) -> Result<(i64, String), String> {
    let row: Option<(i64, Option<String>)> = conn
        .query_row(
            r#"
            SELECT COALESCE(SUM(total_tokens), 0),
                   MAX(COALESCE(NULLIF(canonical_project, ''), project))
            FROM usage_records
            WHERE source = ?1 AND session_id = ?2
            "#,
            params![source, session_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some((tokens, project)) => (tokens, project.unwrap_or_default()),
        None => (0, String::new()),
    })
}

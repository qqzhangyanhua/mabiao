//! 会话回收站编排：低 Token 快选、资格检查、预览确认、受控移入与一键恢复（ADR 0037 / ADR 0004）。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use rusqlite::{params, Connection};

use crate::domain::{
    ConversationQuery, MoveSessionsToTrashResult, PriceTable, RestoreTrashedSessionResult,
    SessionTrashCandidate, SessionTrashEligibility, SessionTrashListDto, SessionTrashPreviewDto,
    SessionTrashQuickSelectResult, SessionTrashSkipReason, SessionTrashSkippedItem,
    SessionTrashSkippedSummary, SessionTrashSourceCount, SessionTrashTargetRef, Source,
    TrashedSessionDto, TrashedSessionItemDto,
};
use crate::scan_paths::ScanEnv;
use crate::user_files::{self, TrashedSessionEntry};
use crate::{conversation, ingest, store};

use super::targets::{
    disabled_source_reasons, lookup_usage_summary, pure_file_source_slugs, record_skip_summary,
    resolve_session_target, ResolvedSessionTarget,
};

const QUICK_SELECT_PAGE_SIZE: u32 = 200;
const MAX_QUICK_SELECT_SCAN: u32 = 2_000;

/// 逐条检查指定会话的回收站移入资格（用于对话目录多选模式的实时行级状态）。
pub fn inspect_sessions_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    targets: &[SessionTrashTargetRef],
    now: SystemTime,
) -> Result<Vec<SessionTrashEligibility>, String> {
    let mut results = Vec::with_capacity(targets.len());
    for target in targets {
        match resolve_session_target(
            conn,
            scan_env,
            &target.source,
            &target.session_id,
            None,
            now,
        ) {
            Ok(_) => results.push(SessionTrashEligibility {
                source: target.source.clone(),
                session_id: target.session_id.clone(),
                eligible: true,
                skip_reason: None,
                reason_text: None,
            }),
            Err(skip) => results.push(SessionTrashEligibility {
                source: target.source.clone(),
                session_id: target.session_id.clone(),
                eligible: false,
                skip_reason: Some(skip.reason),
                reason_text: Some(skip.text),
            }),
        }
    }
    Ok(results)
}

/// 按当前目录筛选条件 + Token 上限（`<10k / <20k / <50k / <100k`）快选可移入回收站的纯文件会话，
/// 自动跳过 60 秒内活跃写入、持锁会话与只读数据库型来源。
pub fn select_low_token_sessions_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    query: &ConversationQuery,
    max_tokens: i64,
    now: SystemTime,
) -> Result<SessionTrashQuickSelectResult, String> {
    if max_tokens <= 0 {
        return Err("Token 阈值必须为正整数".to_string());
    }

    let prices = PriceTable::default();
    let mut scanned = 0u32;
    let mut page_num = 1u32;
    let mut truncated = false;
    let mut seen_keys = BTreeSet::<(String, String)>::new();
    let mut eligible = Vec::new();
    let mut skipped = SessionTrashSkippedSummary::default();

    loop {
        let page_query = ConversationQuery {
            page: Some(page_num),
            page_size: Some(QUICK_SELECT_PAGE_SIZE),
            ..query.clone()
        };
        let page = conversation::sessions_page_with_prices(conn, &page_query, &prices)?;
        if page.total > MAX_QUICK_SELECT_SCAN {
            truncated = true;
        }
        if page.rows.is_empty() {
            break;
        }
        let batch_len = page.rows.len() as u32;
        for row in page.rows {
            if row.total_tokens >= max_tokens {
                continue;
            }
            let key = (row.source.clone(), row.session_id.clone());
            if !seen_keys.insert(key) {
                continue;
            }
            match resolve_session_target(
                conn,
                scan_env,
                &row.source,
                &row.session_id,
                Some(&row),
                now,
            ) {
                Ok(resolved) => eligible.push(candidate_from_resolved(resolved)),
                Err(skip) => record_skip_summary(&mut skipped, skip.reason),
            }
        }
        scanned = scanned.saturating_add(batch_len);
        if scanned >= page.total || scanned >= MAX_QUICK_SELECT_SCAN {
            break;
        }
        page_num += 1;
    }

    Ok(SessionTrashQuickSelectResult {
        max_tokens,
        eligible,
        skipped,
        truncated,
    })
}

/// 预览批量移入回收站（严格只读，零磁盘与数据库写入）：重新核验每条会话资格、来源分布与磁盘体积。
pub fn preview_move_to_trash_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    targets: &[SessionTrashTargetRef],
    now: SystemTime,
) -> Result<SessionTrashPreviewDto, String> {
    let mut seen = BTreeSet::<(String, String)>::new();
    let mut claimed_paths: Vec<PathBuf> = Vec::new();
    let mut eligible = Vec::new();
    let mut skipped = Vec::new();
    let mut by_source_map = BTreeMap::<String, (u32, u64)>::new();
    let mut total_files = 0u32;
    let mut total_bytes = 0u64;
    let mut total_tokens = 0i64;

    for target in targets {
        let key = (target.source.clone(), target.session_id.clone());
        if !seen.insert(key) {
            continue;
        }
        match resolve_session_target(
            conn,
            scan_env,
            &target.source,
            &target.session_id,
            None,
            now,
        ) {
            Ok(resolved) => {
                if paths_overlap_existing(&resolved.move_paths, &claimed_paths) {
                    skipped.push(SessionTrashSkippedItem {
                        source: resolved.source.as_str().to_string(),
                        session_id: resolved.session_id,
                        title: resolved.title,
                        reason: SessionTrashSkipReason::SharedFile,
                        reason_text: "与批次内其它会话存在路径重叠，已自动跳过".to_string(),
                    });
                    continue;
                }
                claimed_paths.extend(resolved.move_paths.iter().cloned());
                let entry = by_source_map
                    .entry(resolved.source.as_str().to_string())
                    .or_insert((0, 0));
                entry.0 += 1;
                entry.1 = entry.1.saturating_add(resolved.total_bytes);
                total_files = total_files.saturating_add(resolved.move_paths.len() as u32);
                total_bytes = total_bytes.saturating_add(resolved.total_bytes);
                total_tokens = total_tokens.saturating_add(resolved.total_tokens);
                eligible.push(candidate_from_resolved(resolved));
            }
            Err(skip) => {
                let title = lookup_session_title(conn, &target.source, &target.session_id)
                    .unwrap_or_else(|| target.session_id.clone());
                skipped.push(SessionTrashSkippedItem {
                    source: target.source.clone(),
                    session_id: target.session_id.clone(),
                    title,
                    reason: skip.reason,
                    reason_text: skip.text,
                });
            }
        }
    }

    let by_source = by_source_map
        .into_iter()
        .map(|(source, (count, bytes))| SessionTrashSourceCount {
            source,
            count,
            total_bytes: bytes,
        })
        .collect();

    Ok(SessionTrashPreviewDto {
        eligible,
        skipped,
        by_source,
        total_files,
        total_bytes,
        total_tokens,
    })
}

/// 确认执行移入回收站：执行前全量重新校验目标、60 秒活跃写入与原生锁；
/// 经 `#523` `user_files::move_session_to_trash` 移入并写渐进清单；
/// 中途失败整批逆序全量回滚，成功后按 ADR 0004 归档历史消耗记录并移出对话目录。
pub fn move_to_trash_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    data_dir: &Path,
    targets: &[SessionTrashTargetRef],
    now: SystemTime,
) -> Result<MoveSessionsToTrashResult, String> {
    move_to_trash_core(
        conn,
        scan_env,
        targets,
        now,
        |source, session_id, paths| {
            user_files::move_session_to_trash(scan_env, data_dir, source, session_id, paths, now)
        },
        |entry_dir| user_files::restore_session_from_trash(scan_env, data_dir, entry_dir),
    )
}

#[cfg(test)]
pub(crate) fn move_to_trash_with_mover<F>(
    conn: &Connection,
    scan_env: &ScanEnv,
    data_dir: &Path,
    targets: &[SessionTrashTargetRef],
    now: SystemTime,
    mover: F,
) -> Result<MoveSessionsToTrashResult, String>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let mover_cell = std::cell::RefCell::new(mover);
    move_to_trash_core(
        conn,
        scan_env,
        targets,
        now,
        |source, session_id, paths| {
            let mut m = mover_cell.borrow_mut();
            user_files::move_session_to_trash_with_mover(
                scan_env, data_dir, source, session_id, paths, now, &mut *m,
            )
        },
        |entry_dir| {
            let mut m = mover_cell.borrow_mut();
            user_files::restore_session_from_trash_with_mover(
                scan_env, data_dir, entry_dir, &mut *m,
            )
        },
    )
}

fn move_to_trash_core<FM, FR>(
    conn: &Connection,
    scan_env: &ScanEnv,
    targets: &[SessionTrashTargetRef],
    now: SystemTime,
    mut move_one: FM,
    mut restore_one: FR,
) -> Result<MoveSessionsToTrashResult, String>
where
    FM: FnMut(Source, &str, &[PathBuf]) -> Result<TrashedSessionEntry, String>,
    FR: FnMut(&Path) -> Result<user_files::RestoreSessionResult, String>,
{
    if targets.is_empty() {
        return Err("请至少选择一场要移入回收站的会话".to_string());
    }

    // 阶段 0：全量重新校验目标、受信任根、60 秒活跃写入与原生锁（零磁盘/库写入）。
    let mut seen = BTreeSet::<(String, String)>::new();
    let mut planned: Vec<ResolvedSessionTarget> = Vec::with_capacity(targets.len());
    let mut claimed_paths: Vec<PathBuf> = Vec::new();
    for target in targets {
        let key = (target.source.clone(), target.session_id.clone());
        if !seen.insert(key) {
            continue;
        }
        let resolved = resolve_session_target(
            conn,
            scan_env,
            &target.source,
            &target.session_id,
            None,
            now,
        )
        .map_err(|skip| format!("{} / {}：{}", target.source, target.session_id, skip.text))?;
        if paths_overlap_existing(&resolved.move_paths, &claimed_paths) {
            return Err(format!(
                "待移入批次内存在重叠文件路径（{} / {}），已拒绝操作",
                resolved.source.as_str(),
                resolved.session_id
            ));
        }
        claimed_paths.extend(resolved.move_paths.iter().cloned());
        planned.push(resolved);
    }

    if planned.is_empty() {
        return Err("请至少选择一场要移入回收站的会话".to_string());
    }

    // 阶段 1：逐场移入回收站；任何一步失败即对之前所有已移入会话逆序全量回滚。
    let mut moved_entries: Vec<(ResolvedSessionTarget, TrashedSessionEntry)> =
        Vec::with_capacity(planned.len());
    for target in planned {
        match move_one(target.source, &target.session_id, &target.move_paths) {
            Ok(entry) => moved_entries.push((target, entry)),
            Err(error) => {
                return Err(rollback_moved_batch(
                    &moved_entries,
                    &mut restore_one,
                    &error,
                ));
            }
        }
    }

    // 阶段 2：单事务更新 SQLite（ADR 0004 归档历史用量 + 移出对话目录）；若 DB 失败也回滚磁盘。
    let archived_usage_records = match apply_trash_db_changes(conn, &moved_entries) {
        Ok(archived) => archived,
        Err(db_error) => {
            return Err(rollback_moved_batch(
                &moved_entries,
                &mut restore_one,
                &format!("更新本地缓存状态失败：{db_error}"),
            ));
        }
    };

    let mut moved_files = 0u32;
    let mut moved_bytes = 0u64;
    let mut entries = Vec::with_capacity(moved_entries.len());
    for (target, entry) in moved_entries {
        moved_files = moved_files.saturating_add(entry.manifest.items.len() as u32);
        let entry_bytes: u64 = entry.manifest.items.iter().map(|item| item.byte_size).sum();
        moved_bytes = moved_bytes.saturating_add(entry_bytes);
        entries.push(entry_to_dto(entry, target.total_tokens, target.project));
    }

    Ok(MoveSessionsToTrashResult {
        moved_count: entries.len() as u32,
        moved_files,
        moved_bytes,
        archived_usage_records,
        entries,
    })
}

fn apply_trash_db_changes(
    conn: &Connection,
    moved_entries: &[(ResolvedSessionTarget, TrashedSessionEntry)],
) -> Result<u64, String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut archived = 0u64;
    let mut archived_paths = BTreeSet::<String>::new();
    for (target, _) in moved_entries {
        for db_path in &target.usage_source_files {
            if archived_paths.insert(db_path.clone()) {
                archived = archived.saturating_add(store::archive_records_for_file(&tx, db_path)?);
                tx.execute(
                    "DELETE FROM ingested_files WHERE path = ?1",
                    params![db_path],
                )
                .map_err(|error| error.to_string())?;
            }
        }
        for cat_id in &target.catalog_session_ids {
            conversation::remove_trashed_session_from_catalog(&tx, target.source, cat_id)?;
        }
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(archived)
}

fn rollback_moved_batch<FR>(
    moved_entries: &[(ResolvedSessionTarget, TrashedSessionEntry)],
    restore_one: &mut FR,
    cause: &str,
) -> String
where
    FR: FnMut(&Path) -> Result<user_files::RestoreSessionResult, String>,
{
    if moved_entries.is_empty() {
        return cause.to_string();
    }
    let mut rollback_errors = Vec::new();
    for (target, entry) in moved_entries.iter().rev() {
        if let Err(err) = restore_one(&entry.entry_dir) {
            rollback_errors.push(format!(
                "{} / {}：{err}",
                target.source.as_str(),
                target.session_id
            ));
        }
    }
    if rollback_errors.is_empty() {
        format!("批量移入回收站失败（已自动完整回滚所有已移动会话）：{cause}")
    } else {
        format!(
            "批量移入回收站失败（{cause}），且部分会话回滚失败（{}）；未回滚条目已安全保留在回收站中，可稍后一键恢复",
            rollback_errors.join("；")
        )
    }
}

fn paths_overlap_existing(incoming: &[PathBuf], claimed: &[PathBuf]) -> bool {
    for left in incoming {
        for right in claimed {
            if left == right || left.starts_with(right) || right.starts_with(left) {
                return true;
            }
        }
    }
    false
}

fn lookup_session_title(conn: &Connection, source: &str, session_id: &str) -> Option<String> {
    conn.query_row(
        "SELECT title FROM conversation_sessions WHERE source = ?1 AND session_id = ?2",
        params![source, session_id],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .filter(|title| !title.is_empty())
}

pub(crate) fn entry_to_dto(
    entry: TrashedSessionEntry,
    total_tokens: i64,
    project: String,
) -> TrashedSessionDto {
    let manifest = entry.manifest;
    let total_bytes: u64 = manifest.items.iter().map(|item| item.byte_size).sum();
    let original_paths: Vec<String> = manifest
        .items
        .iter()
        .map(|item| item.original_path.clone())
        .collect();
    let items: Vec<TrashedSessionItemDto> = manifest
        .items
        .into_iter()
        .map(|item| TrashedSessionItemDto {
            original_path: item.original_path,
            kind: item.kind,
            byte_size: item.byte_size,
            original_mtime: item.original_mtime,
        })
        .collect();
    TrashedSessionDto {
        entry_id: manifest.id,
        source: manifest.source,
        session_id: manifest.session_id,
        trashed_at: manifest.trashed_at,
        status: manifest.status,
        planned_count: manifest.planned_count as u32,
        total_bytes,
        total_tokens,
        project,
        original_paths,
        items,
    }
}

pub(crate) fn entry_to_dto_with_db(
    conn: &Connection,
    entry: TrashedSessionEntry,
) -> Result<TrashedSessionDto, String> {
    let (tokens, project) =
        lookup_usage_summary(conn, &entry.manifest.source, &entry.manifest.session_id)?;
    Ok(entry_to_dto(entry, tokens, project))
}

pub(crate) fn candidate_from_resolved(resolved: ResolvedSessionTarget) -> SessionTrashCandidate {
    let file_count = resolved.move_paths.len() as u32;
    let target_paths = resolved
        .move_paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    SessionTrashCandidate {
        source: resolved.source.as_str().to_string(),
        session_id: resolved.session_id,
        title: resolved.title,
        project: resolved.project,
        total_tokens: resolved.total_tokens,
        file_count,
        total_bytes: resolved.total_bytes,
        target_paths,
    }
}

/// 列出 `<app_data>/session-trash/` 下全部可恢复的会话回收站条目，并附带纯文件来源名单与禁用说明。
pub fn list_trashed(conn: &Connection, data_dir: &Path) -> Result<SessionTrashListDto, String> {
    let raw_entries = user_files::list_trashed_sessions(data_dir)?;
    let mut entries = Vec::with_capacity(raw_entries.len());
    for entry in raw_entries {
        entries.push(entry_to_dto_with_db(conn, entry)?);
    }
    Ok(SessionTrashListDto {
        entries,
        trash_root: user_files::session_trash_root(data_dir)
            .to_string_lossy()
            .into_owned(),
        pure_file_sources: pure_file_source_slugs(),
        disabled_source_reasons: disabled_source_reasons(),
    })
}

/// 从回收站一键恢复指定条目回原路径，并立刻对账该来源消耗记录与对话目录（零双计）。
pub fn restore_from_trash_with_env(
    conn: &Connection,
    scan_env: &ScanEnv,
    data_dir: &Path,
    source: &str,
    entry_id: &str,
) -> Result<RestoreTrashedSessionResult, String> {
    let parsed_source = Source::parse(source)
        .filter(|item| user_files::is_pure_file_session_source(*item))
        .ok_or_else(|| format!("回收站来源不受支持或为只读数据库来源：{source}"))?;
    if !user_files::is_plain_name(entry_id) {
        return Err(format!("回收站条目标识无效：{entry_id}"));
    }

    let entry_dir = user_files::session_trash_root(data_dir)
        .join(parsed_source.as_str())
        .join(entry_id);
    let restored = user_files::restore_session_from_trash(scan_env, data_dir, &entry_dir)?;
    let report = ingest::reconcile_restored_source_with_env(conn, scan_env, restored.source)?;

    Ok(RestoreTrashedSessionResult {
        source: restored.source.as_str().to_string(),
        session_id: restored.session_id,
        restored_paths: restored
            .restored_paths
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        records_written: report.records_written,
    })
}

/// 校验并确保 `<app_data>/session-trash` 真实存在且不含符号链接，返回可供系统文件管理器打开的目录路径。
pub fn ensure_trash_dir_for_open(data_dir: &Path) -> Result<PathBuf, String> {
    let root = user_files::session_trash_root(data_dir);
    if let Ok(meta) = fs::symlink_metadata(data_dir) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "应用数据目录无效或为符号链接：{}",
                data_dir.display()
            ));
        }
    }
    match fs::symlink_metadata(&root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!("回收站目录无效或为符号链接：{}", root.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(&root)
                .map_err(|err| format!("创建回收站目录失败（{}）：{err}", root.display()))?;
        }
        Err(error) => {
            return Err(format!("读取回收站目录失败（{}）：{error}", root.display()));
        }
    }
    dunce::canonicalize(&root)
        .map_err(|error| format!("规范化回收站目录失败（{}）：{error}", root.display()))
}

/// 在系统文件管理器中打开 `<app_data>/session-trash` 目录（唯一外部清理出口，应用内严禁永久删除）。
pub fn open_trash_dir(data_dir: &Path) -> Result<(), String> {
    let target = ensure_trash_dir_for_open(data_dir)?;
    if !crate::instructions::windows_start_path_is_safe(&target) {
        return Err("回收站目录路径含有不安全字符".to_string());
    }
    let status = open_dir_command(&target)?
        .status()
        .map_err(|error| format!("无法在文件管理器中打开回收站目录：{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("无法在文件管理器中打开回收站目录".to_string())
    }
}

fn open_dir_command(target: &Path) -> Result<Command, String> {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        cmd.arg(target);
        Ok(cmd)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(target);
        Ok(cmd)
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if !crate::instructions::windows_start_path_is_safe(target) {
            return Err("回收站目录路径含有不安全字符".to_string());
        }
        let display = target.display().to_string();
        let mut cmd = Command::new("cmd");
        cmd.arg("/C");
        // raw_arg 避免 Windows cmd 重新解释 `&` / `|`，且不会像 explorer.exe 成功时也返回退出码 1。
        cmd.raw_arg("start \"\"");
        cmd.raw_arg(format!("\"{display}\""));
        Ok(cmd)
    }
}

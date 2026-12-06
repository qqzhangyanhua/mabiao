//! Claude Code 项目迁移的 5 张 SQLite 缓存表 + `usage_rollup` 单事务原子改键（#530 / ADR 0037）。
//!
//! 磁盘目录原子切换成功后调用；在同一个 SQLite 事务内原地改键：
//! 1. `ingested_files`（同步新路径与改写后的 `mtime_ms`/`size`/`fingerprint`，避免下次摄取误触发归档与重扫）
//! 2. `usage_records`（含 `source_file`/`project`/`canonical_project`，覆盖活跃与 ADR 0004 已归档行）
//! 3. `conversation_sessions`（含 `source_file`/`project`/`canonical_project` 与磁盘修订号）
//! 4. `conversation_session_files`（含 `source_file`、修订号与增量游标）
//! 5. `conversation_files`（含 UNIQUE 碰撞时的 `conversation_events.file_id` 重指）
//! 6. `usage_rollup`（同事务全量重建，确保聚合查询与明细表零偏差）

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::adapters::project::decode_dashed_dir;
use crate::canonical_project::canonical_project;
use crate::domain::{ClaudeRelocateTableCounts, Source};
use crate::user_files::{self, ClaudeProjectStoragePair, ClaudeRelocateSnapshot};

/// 在单事务内原地改键全部 5 张缓存表并重建 `usage_rollup`。
pub(crate) fn rekey_sqlite_in_single_tx(
    conn: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
) -> Result<ClaudeRelocateTableCounts, String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut counts = ClaudeRelocateTableCounts::default();
    let mut canonical_cache = HashMap::<String, String>::new();
    let decoded_source_dir = snapshot
        .storage
        .canonical_source_dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(decode_dashed_dir);

    counts.ingested_files = rekey_ingested_files(&tx, snapshot)?;
    let (usage_total, usage_archived) = rekey_usage_records(
        &tx,
        snapshot,
        decoded_source_dir.as_deref(),
        &mut canonical_cache,
    )?;
    counts.usage_records = usage_total;
    counts.archived_usage_records = usage_archived;
    counts.conversation_sessions = rekey_conversation_sessions(
        &tx,
        snapshot,
        decoded_source_dir.as_deref(),
        &mut canonical_cache,
    )?;
    counts.conversation_session_files = rekey_conversation_session_files(&tx, snapshot)?;
    counts.conversation_files = rekey_conversation_files(&tx, snapshot)?;
    counts.usage_rollup_rows = crate::store::rebuild_rollup(&tx)?;

    tx.commit().map_err(|error| error.to_string())?;
    Ok(counts)
}

/// 将归属源存储目录的文件路径映射为目标存储目录的逻辑路径（与 `ScanEnv` 扫盘口径一致）。
pub(crate) fn map_relocated_file_path(
    old_path: &str,
    storage: &ClaudeProjectStoragePair,
) -> Option<String> {
    let logical_src =
        user_files::strip_trailing_seps(&storage.logical_source_dir.to_string_lossy()).to_string();
    let logical_dst =
        user_files::strip_trailing_seps(&storage.logical_target_dir.to_string_lossy()).to_string();
    if let Some(rest) = strip_dir_prefix(old_path, &logical_src) {
        return Some(format!("{logical_dst}{rest}"));
    }
    let canon_src =
        user_files::strip_trailing_seps(&storage.canonical_source_dir.to_string_lossy())
            .to_string();
    if let Some(rest) = strip_dir_prefix(old_path, &canon_src) {
        return Some(format!("{logical_dst}{rest}"));
    }
    None
}

fn strip_dir_prefix<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(dir)?;
    if rest.starts_with('/') || rest.starts_with('\\') {
        Some(rest)
    } else {
        None
    }
}

fn rewrite_record_project(
    old_project: &str,
    source_project: &str,
    target_project: &str,
    decoded_source_dir: Option<&str>,
) -> String {
    let rewritten = user_files::rewrite_path_prefix(old_project, source_project, target_project);
    if rewritten != old_project {
        return rewritten;
    }
    let trimmed = old_project.trim();
    if trimmed.is_empty() || decoded_source_dir.is_some_and(|decoded| decoded == trimmed) {
        return target_project.to_string();
    }
    old_project.to_string()
}

fn cached_canonical(cache: &mut HashMap<String, String>, project: &str) -> String {
    cache
        .entry(project.to_string())
        .or_insert_with_key(|key| canonical_project(key))
        .clone()
}

fn rekey_ingested_files(tx: &Connection, snapshot: &ClaudeRelocateSnapshot) -> Result<u64, String> {
    let mut stmt = tx
        .prepare(
            "SELECT path, mtime_ms, size, fingerprint FROM ingested_files WHERE source = 'claude'",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    let mut updated = 0u64;
    for (old_path, old_mtime_ms, old_size, old_fp) in rows {
        let Some(new_path) = map_relocated_file_path(&old_path, &snapshot.storage) else {
            continue;
        };
        let new_file = Path::new(&new_path);
        let (mtime_ms, size, fingerprint) = match fs::metadata(new_file) {
            Ok(meta) => (
                crate::ingest::modified_millis(&meta),
                meta.len() as i64,
                crate::ingest::cache_key(new_file, ""),
            ),
            Err(_) => (old_mtime_ms, old_size, old_fp),
        };
        if new_path != old_path {
            tx.execute(
                "DELETE FROM ingested_files WHERE path = ?1 AND source = 'claude'",
                params![new_path],
            )
            .map_err(|error| error.to_string())?;
        }
        tx.execute(
            "UPDATE ingested_files
             SET path = ?1, mtime_ms = ?2, size = ?3, fingerprint = ?4
             WHERE path = ?5",
            params![new_path, mtime_ms, size, fingerprint, old_path],
        )
        .map_err(|error| error.to_string())?;
        updated += 1;
    }
    Ok(updated)
}

fn rekey_usage_records(
    tx: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
    decoded_source_dir: Option<&str>,
    canonical_cache: &mut HashMap<String, String>,
) -> Result<(u64, u64), String> {
    let mut stmt = tx
        .prepare(
            "SELECT id, source_file, project, archived_at
             FROM usage_records
             WHERE source = 'claude'",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    let mut update_stmt = tx
        .prepare(
            "UPDATE usage_records
             SET source_file = ?1, project = ?2, canonical_project = ?3
             WHERE id = ?4",
        )
        .map_err(|error| error.to_string())?;

    let mut total = 0u64;
    let mut archived = 0u64;
    for (id, old_file, old_project, archived_at) in rows {
        let Some(new_file) = map_relocated_file_path(&old_file, &snapshot.storage) else {
            continue;
        };
        let new_project = rewrite_record_project(
            &old_project,
            &snapshot.source_project_path,
            &snapshot.target_project_path,
            decoded_source_dir,
        );
        let new_canonical = cached_canonical(canonical_cache, &new_project);
        update_stmt
            .execute(params![new_file, new_project, new_canonical, id])
            .map_err(|error| error.to_string())?;
        total += 1;
        if archived_at.is_some() {
            archived += 1;
        }
    }
    Ok((total, archived))
}

fn rekey_conversation_sessions(
    tx: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
    decoded_source_dir: Option<&str>,
    canonical_cache: &mut HashMap<String, String>,
) -> Result<u64, String> {
    let mut stmt = tx
        .prepare(
            "SELECT session_id, source_file, project
             FROM conversation_sessions
             WHERE source = 'claude'",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    let mut updated = 0u64;
    for (session_id, old_file, old_project) in rows {
        let Some(new_file) = map_relocated_file_path(&old_file, &snapshot.storage) else {
            continue;
        };
        let new_project = rewrite_record_project(
            &old_project,
            &snapshot.source_project_path,
            &snapshot.target_project_path,
            decoded_source_dir,
        );
        let new_canonical = cached_canonical(canonical_cache, &new_project);
        let new_path = Path::new(&new_file);
        if let Ok(meta) = fs::metadata(new_path) {
            let mtime_ms = crate::ingest::modified_millis(&meta);
            let mtime_ns = crate::conversation::trusted_path::modified_nanos(&meta);
            let size = meta.len() as i64;
            let revision = crate::conversation::source_revision_for(Source::Claude, new_path)?;
            tx.execute(
                "UPDATE conversation_sessions
                 SET source_file = ?1,
                     project = ?2,
                     canonical_project = ?3,
                     source_file_mtime_ms = ?4,
                     source_file_mtime_ns = ?5,
                     source_file_size = ?6,
                     source_revision = ?7
                 WHERE source = 'claude' AND session_id = ?8",
                params![
                    new_file,
                    new_project,
                    new_canonical,
                    mtime_ms,
                    mtime_ns,
                    size,
                    revision,
                    session_id,
                ],
            )
            .map_err(|error| error.to_string())?;
        } else {
            tx.execute(
                "UPDATE conversation_sessions
                 SET source_file = ?1, project = ?2, canonical_project = ?3
                 WHERE source = 'claude' AND session_id = ?4",
                params![new_file, new_project, new_canonical, session_id],
            )
            .map_err(|error| error.to_string())?;
        }
        updated += 1;
    }
    Ok(updated)
}

fn rekey_conversation_session_files(
    tx: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
) -> Result<u64, String> {
    let mut stmt = tx
        .prepare(
            "SELECT session_id, source_file, source_file_size, indexed_byte_offset, indexed_line
             FROM conversation_session_files
             WHERE source = 'claude'",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    let mut updated = 0u64;
    for (session_id, old_file, old_size, old_offset, old_line) in rows {
        let Some(new_file) = map_relocated_file_path(&old_file, &snapshot.storage) else {
            continue;
        };
        if new_file != old_file {
            tx.execute(
                "DELETE FROM conversation_session_files
                 WHERE source = 'claude' AND session_id = ?1 AND source_file = ?2",
                params![session_id, new_file],
            )
            .map_err(|error| error.to_string())?;
        }
        let new_path = Path::new(&new_file);
        if let Ok(meta) = fs::metadata(new_path) {
            let mtime_ns = crate::conversation::trusted_path::modified_nanos(&meta);
            let size = meta.len() as i64;
            let revision = crate::conversation::source_revision_for(Source::Claude, new_path)?;
            let (new_offset, new_line, mark_dirty) = if old_offset <= 0 {
                (0, old_line, false)
            } else if old_offset >= old_size {
                (size, old_line, false)
            } else {
                (0, 0, true)
            };
            tx.execute(
                "UPDATE conversation_session_files
                 SET source_file = ?1,
                     source_file_mtime_ns = ?2,
                     source_file_size = ?3,
                     source_revision = ?4,
                     indexed_byte_offset = ?5,
                     indexed_line = ?6
                 WHERE source = 'claude' AND session_id = ?7 AND source_file = ?8",
                params![
                    new_file, mtime_ns, size, revision, new_offset, new_line, session_id, old_file,
                ],
            )
            .map_err(|error| error.to_string())?;
            if mark_dirty {
                tx.execute(
                    "UPDATE conversation_sessions
                     SET event_index_dirty = 1
                     WHERE source = 'claude' AND session_id = ?1",
                    params![session_id],
                )
                .map_err(|error| error.to_string())?;
            }
        } else {
            tx.execute(
                "UPDATE conversation_session_files
                 SET source_file = ?1
                 WHERE source = 'claude' AND session_id = ?2 AND source_file = ?3",
                params![new_file, session_id, old_file],
            )
            .map_err(|error| error.to_string())?;
        }
        updated += 1;
    }
    Ok(updated)
}

fn rekey_conversation_files(
    tx: &Connection,
    snapshot: &ClaudeRelocateSnapshot,
) -> Result<u64, String> {
    let mut stmt = tx
        .prepare("SELECT file_id, path FROM conversation_files")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);

    let mut updated = 0u64;
    for (old_file_id, old_path) in rows {
        let Some(new_path) = map_relocated_file_path(&old_path, &snapshot.storage) else {
            continue;
        };
        let existing_target_id: Option<i64> = tx
            .query_row(
                "SELECT file_id FROM conversation_files WHERE path = ?1",
                params![new_path],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(target_file_id) = existing_target_id.filter(|id| *id != old_file_id) {
            tx.execute(
                "UPDATE conversation_events SET file_id = ?1 WHERE file_id = ?2",
                params![target_file_id, old_file_id],
            )
            .map_err(|error| error.to_string())?;
            tx.execute(
                "DELETE FROM conversation_files WHERE file_id = ?1",
                params![old_file_id],
            )
            .map_err(|error| error.to_string())?;
        } else {
            tx.execute(
                "UPDATE conversation_files SET path = ?1 WHERE file_id = ?2",
                params![new_path, old_file_id],
            )
            .map_err(|error| error.to_string())?;
        }
        updated += 1;
    }
    Ok(updated)
}

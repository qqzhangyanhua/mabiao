use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};

use rusqlite::{params, Connection, OptionalExtension};

use crate::canonical_project::canonical_project;
use crate::domain::{Source, UsageRecord};

use super::{usage_adapter_version_is_current, ADAPTER_VERSION};

pub fn insert_records(conn: &Connection, records: &[UsageRecord]) -> Result<u64, String> {
    let mut canonical_by_project = HashMap::<String, String>::new();
    insert_records_with_cache(conn, records, &mut canonical_by_project)
}

pub fn insert_records_with_cache(
    conn: &Connection,
    records: &[UsageRecord],
    canonical_by_project: &mut HashMap<String, String>,
) -> Result<u64, String> {
    if records.is_empty() {
        return Ok(0);
    }
    let mut stmt = conn
        .prepare_cached(
            r#"
            INSERT INTO usage_records (
                occurred_at, source, model, provider, project, canonical_project, session_id, source_file,
                input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost,
                ttft_ms, decode_ms, service_tier
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
            "#,
        )
        .map_err(|e| e.to_string())?;
    let mut written = 0u64;
    for record in records {
        let canonical: &str = if let Some(existing) = canonical_by_project.get(&record.project) {
            existing.as_str()
        } else {
            let computed = canonical_project(&record.project);
            canonical_by_project
                .entry(record.project.clone())
                .or_insert(computed)
                .as_str()
        };
        let model_lower: Cow<'_, str> = if record.model.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(record.model.to_ascii_lowercase())
        } else {
            Cow::Borrowed(record.model.as_str())
        };
        stmt.execute(params![
            record.occurred_at,
            record.source.as_str(),
            model_lower.as_ref(),
            record.provider,
            record.project,
            canonical,
            record.session_id,
            record.source_file,
            record.input_tokens,
            record.output_tokens,
            record.cache_read_tokens,
            record.cache_creation_tokens,
            record.cache_creation_1h_tokens,
            record.reasoning_tokens,
            record.total_tokens,
            record.native_cost,
            record.ttft_ms,
            record.decode_ms,
            record.service_tier,
        ])
        .map_err(|e| e.to_string())?;
        written += 1;
    }
    Ok(written)
}

pub fn record_count_for_file(conn: &Connection, source_file: &str) -> Result<u64, String> {
    conn.prepare_cached("SELECT COUNT(*) FROM usage_records WHERE source_file = ?1")
        .map_err(|e| e.to_string())?
        .query_row(params![source_file], |row| row.get::<_, i64>(0))
        .map(|count| count as u64)
        .map_err(|e| e.to_string())
}

pub fn cached_adapter_version(conn: &Connection, path: &str) -> Result<Option<i64>, String> {
    conn.prepare_cached("SELECT adapter_version FROM ingested_files WHERE path = ?1")
        .map_err(|e| e.to_string())?
        .query_row(params![path], |row| row.get(0))
        .optional()
        .map_err(|e| e.to_string())
}

pub fn delete_records_for_file(conn: &Connection, source_file: &str) -> Result<u64, String> {
    conn.prepare_cached("DELETE FROM usage_records WHERE source_file = ?1")
        .map_err(|e| e.to_string())?
        .execute(params![source_file])
        .map(|count| count as u64)
        .map_err(|e| e.to_string())
}

pub fn file_unchanged(
    conn: &Connection,
    path: &str,
    mtime_ms: i64,
    size: i64,
    source: Source,
    fingerprint: &str,
) -> Result<bool, String> {
    let version = conn
        .prepare_cached(
            "SELECT adapter_version FROM ingested_files
             WHERE path = ?1 AND mtime_ms = ?2 AND size = ?3 AND source = ?4 AND fingerprint = ?5",
        )
        .map_err(|e| e.to_string())?
        .query_row(
            params![path, mtime_ms, size, source.as_str(), fingerprint],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(version.is_some_and(|v| usage_adapter_version_is_current(source, v)))
}

/// 托盘心跳用的轻量对账：一次取出比对所需字段，避免扫盘时再逐条查库。
#[derive(Debug, Clone)]
pub struct IngestedFileCacheRow {
    pub path: String,
    pub mtime_ms: i64,
    pub size: i64,
    pub source: String,
    pub fingerprint: String,
    pub adapter_version: i64,
}

pub fn cached_ingested_files(conn: &Connection) -> Result<Vec<IngestedFileCacheRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT path, mtime_ms, size, source, fingerprint, adapter_version FROM ingested_files",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(IngestedFileCacheRow {
                path: row.get(0)?,
                mtime_ms: row.get(1)?,
                size: row.get(2)?,
                source: row.get(3)?,
                fingerprint: row.get(4)?,
                adapter_version: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub fn cached_ingested_files_for_source(
    conn: &Connection,
    source: Source,
) -> Result<HashMap<String, IngestedFileCacheRow>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT path, mtime_ms, size, source, fingerprint, adapter_version
             FROM ingested_files
             WHERE source = ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![source.as_str()], |row| {
            let path: String = row.get(0)?;
            Ok((
                path.clone(),
                IngestedFileCacheRow {
                    path,
                    mtime_ms: row.get(1)?,
                    size: row.get(2)?,
                    source: row.get(3)?,
                    fingerprint: row.get(4)?,
                    adapter_version: row.get(5)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<HashMap<_, _>, _>>()
        .map_err(|e| e.to_string())
}

pub fn mark_file(
    conn: &Connection,
    path: &str,
    mtime_ms: i64,
    size: i64,
    source: Source,
    fingerprint: &str,
) -> Result<(), String> {
    conn.prepare_cached(
        r#"
        INSERT INTO ingested_files(path, mtime_ms, size, source, fingerprint, adapter_version)
        VALUES(?1,?2,?3,?4,?5,?6)
        ON CONFLICT(path) DO UPDATE SET
            mtime_ms = excluded.mtime_ms,
            size = excluded.size,
            source = excluded.source,
            fingerprint = excluded.fingerprint,
            adapter_version = excluded.adapter_version
        "#,
    )
    .map_err(|e| e.to_string())?
    .execute(params![
        path,
        mtime_ms,
        size,
        source.as_str(),
        fingerprint,
        ADAPTER_VERSION
    ])
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 本轮扫描已看不到的文件不再物理删除其历史记录：工具自身的日志清理/轮转不应抹掉
/// 本地已经统计过的用量。改为给对应记录打归档时间戳，记录仍计入所有统计查询；
/// 只清理 `ingested_files` 的缓存指纹（文件既已消失，也没有 mtime/大小可再对比）。
/// 见 `docs/adr/0004-archive-missing-source-files.md`。
pub fn reconcile_source(
    conn: &Connection,
    source: Source,
    seen_paths: &BTreeSet<String>,
) -> Result<u64, String> {
    let mut stmt = conn
        .prepare("SELECT path FROM ingested_files WHERE source = ?1")
        .map_err(|e| e.to_string())?;
    let cached = stmt
        .query_map(params![source.as_str()], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);

    let mut archived = 0;
    for path in cached {
        if !seen_paths.contains(&path) {
            archived += archive_records_for_file(conn, &path)?;
            conn.execute("DELETE FROM ingested_files WHERE path = ?1", params![path])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(archived)
}

/// 把某源文件名下尚未归档的记录标记为已归档（幂等：重复调用不会改写已有的归档时间）。
/// 返回本次新归档的记录数。
pub fn archive_records_for_file(conn: &Connection, source_file: &str) -> Result<u64, String> {
    conn.execute(
        "UPDATE usage_records SET archived_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE source_file = ?1 AND archived_at IS NULL",
        params![source_file],
    )
    .map(|count| count as u64)
    .map_err(|e| e.to_string())
}

/// 永久删除某个来源（或全部来源）已归档的记录。用户在设置页显式触发，不参与常规摄取流程。
pub fn purge_archived(conn: &Connection, source: Option<Source>) -> Result<u64, String> {
    let removed = match source {
        Some(source) => conn.execute(
            "DELETE FROM usage_records WHERE archived_at IS NOT NULL AND source = ?1",
            params![source.as_str()],
        ),
        None => conn.execute(
            "DELETE FROM usage_records WHERE archived_at IS NOT NULL",
            [],
        ),
    }
    .map_err(|e| e.to_string())?;
    Ok(removed as u64)
}

pub fn invalidate_source(conn: &Connection, source: Source) -> Result<(), String> {
    conn.execute(
        "UPDATE ingested_files SET adapter_version = 0 WHERE source = ?1",
        params![source.as_str()],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE conversation_sessions SET adapter_version = 0 WHERE source = ?1",
        params![source.as_str()],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE conversation_session_files SET adapter_version = 0 WHERE source = ?1",
        params![source.as_str()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_unknown_sources(conn: &Connection) -> Result<u64, String> {
    let known = Source::ALL
        .iter()
        .map(|source| format!("'{}'", source.as_str()))
        .collect::<Vec<_>>()
        .join(",");
    // 直接 DELETE ... NOT IN 会在每次同步时扫描全部历史。沿 source 索引
    // 跳到下一个不同的值，仅对未知来源按等值删除。两张表可能各有孤立数据。
    let remove = |table: &str| {
        let sql = format!(
            "WITH RECURSIVE sources(name) AS (
                SELECT MIN(source) FROM {table}
                UNION ALL
                SELECT (SELECT MIN(source) FROM {table} WHERE source > sources.name)
                FROM sources WHERE name IS NOT NULL
             )
             DELETE FROM {table}
             WHERE source IN (SELECT name FROM sources WHERE name NOT IN ({known}))"
        );
        conn.execute(&sql, []).map_err(|e| e.to_string())
    };
    let removed = remove("usage_records")?;
    remove("ingested_files")?;
    Ok(removed as u64)
}

pub type SourceCacheStats = (u64, u64, i64, u64);

/// 批量返回全部来源的 (缓存文件数, 记录总数（含已归档）, Token 总数（含已归档）, 已归档记录数)。
/// 将原本 39×2=78 次逐源扫描合并为 2~3 次按来源分组查询（就绪时复用 `usage_rollup` + 归档部分索引）。
pub fn all_source_cache_stats(
    conn: &Connection,
) -> Result<HashMap<String, SourceCacheStats>, String> {
    let mut stats: HashMap<String, SourceCacheStats> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT source, COUNT(*) FROM ingested_files GROUP BY source")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (source, count) = row.map_err(|e| e.to_string())?;
            stats.entry(source).or_default().0 = count.max(0) as u64;
        }
    }
    if super::rollup::rollup_is_ready(conn) {
        {
            let mut stmt = conn
                .prepare(
                    "SELECT source, COALESCE(SUM(record_count), 0), COALESCE(SUM(total_tokens), 0)
                     FROM usage_rollup GROUP BY source",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                let (source, records, tokens) = row.map_err(|e| e.to_string())?;
                let entry = stats.entry(source).or_default();
                entry.1 = records.max(0) as u64;
                entry.2 = tokens;
            }
        }
        {
            let mut stmt = conn
                .prepare(
                    "SELECT source, COUNT(*) FROM usage_records
                     WHERE archived_at IS NOT NULL GROUP BY source",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                let (source, archived) = row.map_err(|e| e.to_string())?;
                stats.entry(source).or_default().3 = archived.max(0) as u64;
            }
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT source, COUNT(*), COALESCE(SUM(total_tokens), 0),
                        COUNT(*) FILTER (WHERE archived_at IS NOT NULL)
                 FROM usage_records GROUP BY source",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (source, records, tokens, archived) = row.map_err(|e| e.to_string())?;
            let entry = stats.entry(source).or_default();
            entry.1 = records.max(0) as u64;
            entry.2 = tokens;
            entry.3 = archived.max(0) as u64;
        }
    }
    Ok(stats)
}

/// 返回 (缓存文件数, 记录总数（含已归档）, Token 总数（含已归档）, 已归档记录数)。
pub fn source_cache_stats(
    conn: &Connection,
    source: Source,
) -> Result<(u64, u64, i64, u64), String> {
    let cached_files = conn
        .query_row(
            "SELECT COUNT(*) FROM ingested_files WHERE source = ?1",
            params![source.as_str()],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())? as u64;
    let (record_count, total_tokens, archived_record_count) = conn
        .query_row(
            r#"
            SELECT COUNT(*), COALESCE(SUM(total_tokens), 0),
                   COUNT(*) FILTER (WHERE archived_at IS NOT NULL)
            FROM usage_records WHERE source = ?1
            "#,
            params![source.as_str()],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?;
    Ok((
        cached_files,
        record_count as u64,
        total_tokens,
        archived_record_count as u64,
    ))
}

pub fn load_all(conn: &Connection) -> Result<Vec<UsageRecord>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT occurred_at, source, model, provider, project, session_id, source_file,
                   input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                   cache_creation_1h_tokens, reasoning_tokens, total_tokens, native_cost,
                   ttft_ms, decode_ms, service_tier
            FROM usage_records
            "#,
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let source_value: String = row.get(1)?;
            let source = Source::parse(&source_value).ok_or_else(|| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    format!("未知来源：{source_value}").into(),
                )
            })?;
            Ok(UsageRecord {
                occurred_at: row.get(0)?,
                source,
                model: row.get(2)?,
                provider: row.get(3)?,
                project: row.get(4)?,
                session_id: row.get(5)?,
                source_file: row.get(6)?,
                input_tokens: row.get(7)?,
                output_tokens: row.get(8)?,
                cache_read_tokens: row.get(9)?,
                cache_creation_tokens: row.get(10)?,
                cache_creation_1h_tokens: row.get(11)?,
                reasoning_tokens: row.get(12)?,
                total_tokens: row.get(13)?,
                native_cost: row.get(14)?,
                ttft_ms: row.get(15)?,
                decode_ms: row.get(16)?,
                service_tier: row.get(17)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

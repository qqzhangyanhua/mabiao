use rusqlite::{params, Connection};

use super::CANONICAL_PROJECT_VERSION;
use crate::canonical_project::canonical_project;

const TABLES: [&str; 3] = ["usage_records", "conversation_sessions", "cursor_sessions"];

/// 回填规范项目并给预聚合换上含该列的主键。只在 `user_version` 升到 3 之前做一次。
///
/// 调用方必须先跑完小写模型和倒排维护迁移。这里把 `user_version` 写成 3；
/// 写早了，版本 0 的库会跳过那两步。回填只看已入库的 `project`，不重读源文件，
/// 归档行（ADR 0004）一样更新。完成后把 `rollup_state.ready` 清成 0，让后台按新键重算。
pub(super) fn migrate_canonical_project(conn: &Connection) -> Result<(), String> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if version < CANONICAL_PROJECT_VERSION {
        let tx = conn
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        rebuild_rollup_primary_key(&tx)?;
        backfill_canonical_project(&tx)?;
        tx.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
            .map_err(|error| error.to_string())?;
        tx.execute_batch(&format!(
            "PRAGMA user_version = {CANONICAL_PROJECT_VERSION};"
        ))
        .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
    }
    ensure_canonical_indexes(conn)
}

fn rebuild_rollup_primary_key(conn: &Connection) -> Result<(), String> {
    if rollup_primary_key_has_canonical(conn)? {
        return Ok(());
    }
    let has_column = table_has_column(conn, "usage_rollup", "canonical_project")?;
    let canonical_expr = if has_column {
        "COALESCE(NULLIF(canonical_project, ''), project)"
    } else {
        "project"
    };
    conn.execute_batch(&format!(
        r#"
        DROP TABLE IF EXISTS usage_rollup_new;
        CREATE TABLE usage_rollup_new (
            day TEXT NOT NULL,
            source TEXT NOT NULL,
            model TEXT NOT NULL,
            provider TEXT NOT NULL,
            project TEXT NOT NULL,
            canonical_project TEXT NOT NULL DEFAULT '',
            session_id TEXT NOT NULL,
            has_native INTEGER NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            cache_read_tokens INTEGER NOT NULL,
            cache_creation_tokens INTEGER NOT NULL,
            cache_creation_1h_tokens INTEGER NOT NULL DEFAULT 0,
            input_tokens_above_200k INTEGER NOT NULL DEFAULT 0,
            output_tokens_above_200k INTEGER NOT NULL DEFAULT 0,
            cache_read_tokens_above_200k INTEGER NOT NULL DEFAULT 0,
            cache_creation_tokens_above_200k INTEGER NOT NULL DEFAULT 0,
            cache_creation_1h_tokens_above_200k INTEGER NOT NULL DEFAULT 0,
            reasoning_tokens INTEGER NOT NULL,
            total_tokens INTEGER NOT NULL,
            native_cost REAL NOT NULL DEFAULT 0,
            record_count INTEGER NOT NULL,
            first_at TEXT NOT NULL,
            last_at TEXT NOT NULL,
            file_key TEXT,
            PRIMARY KEY (
                day, source, session_id, model, provider, project, canonical_project, has_native
            )
        );
        INSERT INTO usage_rollup_new (
            day, source, model, provider, project, canonical_project, session_id, has_native,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens,
            input_tokens_above_200k, output_tokens_above_200k,
            cache_read_tokens_above_200k, cache_creation_tokens_above_200k,
            cache_creation_1h_tokens_above_200k,
            reasoning_tokens, total_tokens, native_cost, record_count,
            first_at, last_at, file_key
        )
        SELECT
            day, source, model, provider, project, {canonical_expr}, session_id, has_native,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens,
            input_tokens_above_200k, output_tokens_above_200k,
            cache_read_tokens_above_200k, cache_creation_tokens_above_200k,
            cache_creation_1h_tokens_above_200k,
            reasoning_tokens, total_tokens, native_cost, record_count,
            first_at, last_at, file_key
        FROM usage_rollup;
        DROP TABLE usage_rollup;
        ALTER TABLE usage_rollup_new RENAME TO usage_rollup;
        CREATE INDEX idx_usage_rollup_day ON usage_rollup(day);
        CREATE INDEX idx_usage_rollup_model ON usage_rollup(model);
        CREATE INDEX idx_usage_rollup_project ON usage_rollup(project);
        CREATE INDEX idx_usage_rollup_session ON usage_rollup(source, session_id);
        "#
    ))
    .map_err(|error| error.to_string())
}

fn backfill_canonical_project(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT project FROM usage_records
             UNION SELECT project FROM conversation_sessions
             UNION SELECT project FROM cursor_sessions",
        )
        .map_err(|error| error.to_string())?;
    let projects = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(stmt);
    let mapped: Vec<(String, String)> = projects
        .into_iter()
        .map(|project| {
            let canonical = canonical_project(&project);
            (project, canonical)
        })
        .collect();
    for table in TABLES {
        let mut update = conn
            .prepare(&format!(
                "UPDATE {table} SET canonical_project = ?1
                 WHERE project = ?2 AND canonical_project != ?1"
            ))
            .map_err(|error| error.to_string())?;
        for (project, canonical) in &mapped {
            update
                .execute(params![canonical, project])
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn ensure_canonical_indexes(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_usage_records_canonical_project
             ON usage_records(canonical_project);
         CREATE INDEX IF NOT EXISTS idx_usage_rollup_canonical_project
             ON usage_rollup(canonical_project);
         CREATE INDEX IF NOT EXISTS idx_conversation_sessions_canonical_project
             ON conversation_sessions(canonical_project);
         CREATE INDEX IF NOT EXISTS idx_cursor_sessions_canonical_project
             ON cursor_sessions(canonical_project);",
    )
    .map_err(|error| error.to_string())
}

fn rollup_primary_key_has_canonical(conn: &Connection) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(usage_rollup)")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows
        .into_iter()
        .any(|(name, pk)| name == "canonical_project" && pk > 0))
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|error| error.to_string())?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(names.iter().any(|name| name == column))
}

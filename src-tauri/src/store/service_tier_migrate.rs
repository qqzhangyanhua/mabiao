use rusqlite::Connection;

use super::SERVICE_TIER_VERSION;

/// 给消耗记录补上加速档位，并把该列纳入 `usage_rollup` 主键。只在 `user_version` 升到 4 之前做一次。
///
/// 调用方必须先跑完规范项目迁移。这里把 `user_version` 写成 4；写早了，版本 0 的库会跳过
/// 那一步（它只在 version < 3 时回填）。历史行回填成标准档 `""`。完成后把
/// `rollup_state.ready` 清成 0，让后台按新键重算。
pub(super) fn migrate_service_tier(conn: &Connection) -> Result<(), String> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if version < SERVICE_TIER_VERSION {
        let tx = conn
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        rebuild_rollup_primary_key(&tx)?;
        tx.execute(
            "UPDATE usage_records SET service_tier = '' WHERE service_tier IS NULL",
            [],
        )
        .map_err(|error| error.to_string())?;
        tx.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
            .map_err(|error| error.to_string())?;
        tx.execute_batch(&format!("PRAGMA user_version = {SERVICE_TIER_VERSION};"))
            .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn rebuild_rollup_primary_key(conn: &Connection) -> Result<(), String> {
    if rollup_primary_key_has_service_tier(conn)? {
        return Ok(());
    }
    conn.execute_batch(
        r#"
        DROP TABLE IF EXISTS usage_rollup_new;
        CREATE TABLE usage_rollup_new (
            day TEXT NOT NULL,
            source TEXT NOT NULL,
            model TEXT NOT NULL,
            provider TEXT NOT NULL,
            project TEXT NOT NULL,
            canonical_project TEXT NOT NULL DEFAULT '',
            service_tier TEXT NOT NULL DEFAULT '',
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
                day, source, session_id, model, provider, project, canonical_project, service_tier, has_native
            )
        );
        INSERT INTO usage_rollup_new (
            day, source, model, provider, project, canonical_project, service_tier, session_id, has_native,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            cache_creation_1h_tokens,
            input_tokens_above_200k, output_tokens_above_200k,
            cache_read_tokens_above_200k, cache_creation_tokens_above_200k,
            cache_creation_1h_tokens_above_200k,
            reasoning_tokens, total_tokens, native_cost, record_count,
            first_at, last_at, file_key
        )
        SELECT
            day, source, model, provider, project, canonical_project, '', session_id, has_native,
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
        CREATE INDEX idx_usage_rollup_canonical_project ON usage_rollup(canonical_project);
        "#,
    )
    .map_err(|error| error.to_string())
}

fn rollup_primary_key_has_service_tier(conn: &Connection) -> Result<bool, String> {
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
        .any(|(name, pk)| name == "service_tier" && pk > 0))
}

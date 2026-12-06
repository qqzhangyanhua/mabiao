//! 正文倒排（FTS5）的形态、触发器与持续维护（ADR 0014、0024、0025、0038）。

use rusqlite::{params, Connection, OptionalExtension, Statement};

use super::fts_tokenizer::preprocess_for_fts_index;
use super::FTS_REBUILD_VERSION;

/// `detail=none` 只记「哪一行含这个词元」，不记位置表；`content=''` + `contentless_delete=1`
/// 不存原文以兼容 ADR 0025 外置正文；分词器采用 `unicode61 remove_diacritics 2`（ADR 0038），
/// 写入与查询两侧经 Rust 统一预处理器补齐 CJK 2-gram、camelCase 词段与 URL 解码词元。
pub(super) const CONVERSATION_FTS_DEFINITION: &str = r#"
    text,
    name,
    content='',
    contentless_delete=1,
    tokenize='unicode61 remove_diacritics 2',
    detail='none'
"#;

/// 只有删除触发器：插入由写入方显式做，`text` / `name` 写入后不再改。删除计数供
/// `conversation_fts_needs_optimize` 判断该不该整份合并。
pub(super) const CONVERSATION_FTS_TRIGGERS: &str = r#"
CREATE TRIGGER IF NOT EXISTS conversation_events_ad AFTER DELETE ON conversation_events BEGIN
    DELETE FROM conversation_events_fts WHERE rowid = old.rowid;
    UPDATE conversation_fts_maintenance
    SET deleted_since_optimize = deleted_since_optimize + 1;
END;
"#;

/// 迁移或缺失重建时，经 Rust 分批读取内联正文并预处理写入的批大小。
const FTS_POPULATE_BATCH_ROWS: i64 = 5_000;

/// 会话索引仍可读，但要由补建按当前存储表示重写一遍。不能用 0：0 是「重建缓存」的强制重解析。
pub(crate) const STORAGE_STALE_ADAPTER_VERSION: i64 = -1;

/// 实表（`sqlite_master` 中 `conversation_events_fts`）当前使用的分词器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationFtsTokenizer {
    Trigram,
    Unicode61,
}

/// 写入侧按实表形态与分词器动态分派的模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationFtsWriteMode {
    /// 历史外置 content 表：由触发器回表维护（原样 trigram）。
    ExternalTriggers,
    /// ADR 0025 存量 `content=''` + `trigram` 表（后台迁移完成前）：显式写原文。
    ContentlessTrigram,
    /// ADR 0038 目标 `content=''` + `unicode61` 表：显式写 Rust 预处理后的词元串。
    ContentlessUnicode61,
}

/// 批量写倒排的预编译写入器：一次检查实表模式、一次预编译 INSERT，避免逐行查 `sqlite_master`。
pub(crate) struct ConversationFtsWriter<'conn> {
    mode: ConversationFtsWriteMode,
    statement: Option<Statement<'conn>>,
}

impl<'conn> ConversationFtsWriter<'conn> {
    pub(crate) fn prepare(
        conn: &'conn Connection,
        mode: ConversationFtsWriteMode,
    ) -> Result<Self, String> {
        let statement = match mode {
            ConversationFtsWriteMode::ExternalTriggers => None,
            ConversationFtsWriteMode::ContentlessTrigram
            | ConversationFtsWriteMode::ContentlessUnicode61 => Some(
                conn.prepare(
                    "INSERT INTO conversation_events_fts(rowid, text, name) VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| e.to_string())?,
            ),
        };
        Ok(Self { mode, statement })
    }

    pub(crate) fn insert(&mut self, rowid: i64, text: &str, name: &str) -> Result<(), String> {
        let Some(statement) = self.statement.as_mut() else {
            return Ok(());
        };
        match self.mode {
            ConversationFtsWriteMode::ExternalTriggers => Ok(()),
            ConversationFtsWriteMode::ContentlessTrigram => statement
                .execute(params![rowid, text, name])
                .map(|_| ())
                .map_err(|e| e.to_string()),
            ConversationFtsWriteMode::ContentlessUnicode61 => {
                if text.is_empty() && name.is_empty() {
                    return Ok(());
                }
                let indexed_text = preprocess_for_fts_index(text);
                let indexed_name = preprocess_for_fts_index(name);
                if indexed_text.is_empty() && indexed_name.is_empty() {
                    return Ok(());
                }
                statement
                    .execute(params![rowid, indexed_text, indexed_name])
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        }
    }
}

/// 外置行的正文只在源文件里，倒排重建灌不进去；让补建回源文件把这些会话重写一遍。
fn mark_referenced_sessions_stale(conn: &Connection) -> Result<(), String> {
    let has_text_hash = conn
        .prepare("SELECT 1 FROM pragma_table_info('conversation_events') WHERE name = 'text_hash'")
        .and_then(|mut statement| statement.exists([]))
        .map_err(|e| e.to_string())?;
    if !has_text_hash {
        return Ok(());
    }
    conn.execute(
        r#"
        UPDATE conversation_sessions
        SET adapter_version = ?1
        WHERE (source, session_id) IN (
            SELECT DISTINCT source, session_id
            FROM conversation_events
            WHERE text_hash IS NOT NULL
        )
        "#,
        params![STORAGE_STALE_ADAPTER_VERSION],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 经 Rust 统一词元预处理器分批把库内内联正文灌入 `unicode61` 倒排表（ADR 0038）。
/// 严禁改回纯 SQL `INSERT ... SELECT`，否则会丢失 CJK 2-gram、camelCase 与 URL 解码词元。
pub(super) fn populate_conversation_fts_batched(conn: &Connection) -> Result<(), String> {
    let mut select = conn
        .prepare(
            "SELECT rowid, text, name FROM conversation_events
             WHERE rowid > ?1
             ORDER BY rowid
             LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let mut writer =
        ConversationFtsWriter::prepare(conn, ConversationFtsWriteMode::ContentlessUnicode61)?;
    let mut after = i64::MIN;
    loop {
        let batch = select
            .query_map(params![after, FTS_POPULATE_BATCH_ROWS], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let Some(&(last_rowid, ..)) = batch.last() else {
            return Ok(());
        };
        for (rowid, text, name) in batch {
            writer.insert(
                rowid,
                text.as_deref().unwrap_or(""),
                name.as_deref().unwrap_or(""),
            )?;
        }
        after = last_rowid;
    }
}

/// 换形态之前的外置 content 倒排靠触发器回表维护，后台迁移完成前老库仍按它写。
const LEGACY_CONVERSATION_FTS_TRIGGERS: &str = r#"
CREATE TRIGGER IF NOT EXISTS conversation_events_ai AFTER INSERT ON conversation_events BEGIN
    INSERT INTO conversation_events_fts(rowid, text, name)
    VALUES (new.rowid, COALESCE(new.text, ''), COALESCE(new.name, ''));
END;
CREATE TRIGGER IF NOT EXISTS conversation_events_ad AFTER DELETE ON conversation_events BEGIN
    INSERT INTO conversation_events_fts(conversation_events_fts, rowid, text, name)
    VALUES ('delete', old.rowid, COALESCE(old.text, ''), COALESCE(old.name, ''));
    UPDATE conversation_fts_maintenance
    SET deleted_since_optimize = deleted_since_optimize + 1;
END;
CREATE TRIGGER IF NOT EXISTS conversation_events_au
AFTER UPDATE OF text, name ON conversation_events BEGIN
    INSERT INTO conversation_events_fts(conversation_events_fts, rowid, text, name)
    VALUES ('delete', old.rowid, COALESCE(old.text, ''), COALESCE(old.name, ''));
    INSERT INTO conversation_events_fts(rowid, text, name)
    VALUES (new.rowid, COALESCE(new.text, ''), COALESCE(new.name, ''));
    UPDATE conversation_fts_maintenance
    SET deleted_since_optimize = deleted_since_optimize + 1;
END;
"#;

/// 每轮摄取后小步合并的工作量上限（FTS5 `merge` 的页数）。
pub(crate) const FTS_MERGE_PAGES: i64 = 500;

/// 全量合并的兜底门槛：自上次合并以来删掉的事件数达到上次行数的一半，且不少于这么多。
const OPTIMIZE_MIN_DELETED: i64 = 100_000;

/// 重灌倒排在真实库上腾出约 500MB、占整库两成多；门槛再高这些页就一直挂在 freelist 里。
const VACUUM_MIN_FREE_BYTES: i64 = 256 * 1024 * 1024;

fn conversation_fts_sql(conn: &Connection) -> Result<Option<String>, String> {
    sqlite_master_sql(conn, "table", "conversation_events_fts")
}

fn sqlite_master_sql(conn: &Connection, kind: &str, name: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = ?1 AND name = ?2",
        params![kind, name],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn is_contentless(sql: &str) -> bool {
    sql.contains("content=''")
}

fn is_unicode61_tokenizer(sql: &str) -> bool {
    let lower = sql.to_ascii_lowercase();
    lower.contains("tokenize='unicode61 remove_diacritics 2'")
        || lower.contains("tokenize=\"unicode61 remove_diacritics 2\"")
}

fn is_current_fts_schema(sql: &str) -> bool {
    is_contentless(sql) && is_unicode61_tokenizer(sql)
}

/// 迁移判据直接检查 `sqlite_master` 建表语句是否同时满足 `content=''` 与
/// `tokenize='unicode61 remove_diacritics 2'`（不依赖已落后于当前库版本的 `FTS_REBUILD_VERSION`）。
pub(crate) fn conversation_fts_needs_migration(conn: &Connection) -> Result<bool, String> {
    Ok(conversation_fts_sql(conn)?.is_some_and(|sql| !is_current_fts_schema(&sql)))
}

/// 写入方据此决定能不能外置正文：老形态的外置 content 表仍靠触发器回表取正文。
pub(crate) fn conversation_fts_is_contentless(conn: &Connection) -> Result<bool, String> {
    Ok(conversation_fts_sql(conn)?.is_some_and(|sql| is_contentless(&sql)))
}

/// 查询侧按实表实际分词器动态分派（后台迁移完成前旧 `trigram` 实表继续无缝服务）。
pub(crate) fn conversation_fts_tokenizer(
    conn: &Connection,
) -> Result<Option<ConversationFtsTokenizer>, String> {
    Ok(conversation_fts_sql(conn)?.map(|sql| {
        if is_unicode61_tokenizer(&sql) {
            ConversationFtsTokenizer::Unicode61
        } else {
            ConversationFtsTokenizer::Trigram
        }
    }))
}

/// 写入侧按实表形态与分词器动态分派。
pub(crate) fn conversation_fts_write_mode(
    conn: &Connection,
) -> Result<ConversationFtsWriteMode, String> {
    let Some(sql) = conversation_fts_sql(conn)? else {
        return Ok(ConversationFtsWriteMode::ExternalTriggers);
    };
    if !is_contentless(&sql) {
        Ok(ConversationFtsWriteMode::ExternalTriggers)
    } else if is_unicode61_tokenizer(&sql) {
        Ok(ConversationFtsWriteMode::ContentlessUnicode61)
    } else {
        Ok(ConversationFtsWriteMode::ContentlessTrigram)
    }
}

/// 换成 `content=''` + `unicode61 remove_diacritics 2` 倒排表：内联正文事件经 Rust 分批
/// 预处理灌入新表，并调用 `mark_referenced_sessions_stale` 让后台补建线程从源文件重灌
/// ADR 0025 外置正文会话。百万行量级要数十秒，调用方必须放到后台线程
/// （见 `lib.rs::spawn_conversation_cache_migration`）。
pub(crate) fn migrate_conversation_events_fts(conn: &Connection) -> Result<(), String> {
    if !conversation_fts_needs_migration(conn)? {
        return Ok(());
    }
    let migration = (|| -> Result<(), String> {
        conn.execute_batch(&format!(
            r#"
            SAVEPOINT migrate_conversation_events_fts;
            DROP TRIGGER IF EXISTS conversation_events_ai;
            DROP TRIGGER IF EXISTS conversation_events_ad;
            DROP TRIGGER IF EXISTS conversation_events_au;
            DROP TABLE conversation_events_fts;
            CREATE VIRTUAL TABLE conversation_events_fts USING fts5({CONVERSATION_FTS_DEFINITION});
            {CONVERSATION_FTS_TRIGGERS}
            "#
        ))
        .map_err(|e| e.to_string())?;
        populate_conversation_fts_batched(conn)?;
        mark_referenced_sessions_stale(conn)?;
        conn.execute_batch(
            r#"
            UPDATE conversation_fts_maintenance
            SET deleted_since_optimize = 0,
                rows_at_optimize = (SELECT COUNT(*) FROM conversation_events)
            WHERE id = 1;
            RELEASE migrate_conversation_events_fts;
            "#,
        )
        .map_err(|e| e.to_string())
    })();
    if let Err(error) = migration {
        let _ = conn.execute_batch(
            "ROLLBACK TO migrate_conversation_events_fts; RELEASE migrate_conversation_events_fts;",
        );
        return Err(error);
    }
    Ok(())
}

/// `rows_at_optimize` 为空表示从没整份合并过：老库升级、从备份恢复的库都落在这里，
/// 由维护线程补做一次，不另写一次性迁移。
fn ensure_maintenance_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS conversation_fts_maintenance (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            deleted_since_optimize INTEGER NOT NULL DEFAULT 0,
            rows_at_optimize INTEGER,
            index_bytes INTEGER
        );
        INSERT OR IGNORE INTO conversation_fts_maintenance (id) VALUES (1);
        "#,
    )
    .map_err(|e| e.to_string())
}

/// 老形态库的触发器是改任何列都重写倒排、也不计删除数的版本。`CREATE TRIGGER IF NOT EXISTS`
/// 对同名触发器是空操作，只能先删再建。
fn legacy_triggers_are_current(conn: &Connection) -> Result<bool, String> {
    let update = sqlite_master_sql(conn, "trigger", "conversation_events_au")?;
    let delete = sqlite_master_sql(conn, "trigger", "conversation_events_ad")?;
    Ok(update.is_some_and(|sql| sql.contains("UPDATE OF"))
        && delete.is_some_and(|sql| sql.contains("conversation_fts_maintenance")))
}

/// 不存原文的倒排表上若还留着老形态的触发器，删除事件时会执行 `'delete'` 命令，
/// FTS5 对 `contentless_delete=1` 的表直接报错，整个会话的索引补建因此一直失败。
/// `CREATE TRIGGER IF NOT EXISTS` 不会覆盖同名老触发器，所以要先清掉。
fn drop_legacy_triggers_on_contentless(conn: &Connection) -> Result<(), String> {
    let delete = sqlite_master_sql(conn, "trigger", "conversation_events_ad")?;
    if delete.is_some_and(|sql| sql.contains("'delete'")) {
        conn.execute_batch("DROP TRIGGER conversation_events_ad;")
            .map_err(|e| e.to_string())?;
    }
    conn.execute_batch(
        r#"
        DROP TRIGGER IF EXISTS conversation_events_ai;
        DROP TRIGGER IF EXISTS conversation_events_au;
        "#,
    )
    .map_err(|e| e.to_string())
}

/// 正文全文索引是 `conversation_events` 的派生缓存：源文件仍是权威，重建事件表后可再灌。
///
/// 这里只负责「没有就建」和维护触发器。已存在的老形态/旧分词器表不在这条路径上换——那要
/// 几十秒，不能挡启动；后台迁移完成前继续按实表形态与分词器读写。
pub(super) fn ensure_conversation_events_fts(conn: &Connection) -> Result<(), String> {
    ensure_maintenance_table(conn)?;
    let Some(sql) = conversation_fts_sql(conn)? else {
        let rebuild = (|| -> Result<(), String> {
            conn.execute_batch(&format!(
                r#"
                SAVEPOINT ensure_conversation_events_fts;
                CREATE VIRTUAL TABLE conversation_events_fts USING fts5({CONVERSATION_FTS_DEFINITION});
                {CONVERSATION_FTS_TRIGGERS}
                "#
            ))
            .map_err(|e| e.to_string())?;
            populate_conversation_fts_batched(conn)?;
            mark_referenced_sessions_stale(conn)?;
            conn.execute_batch("RELEASE ensure_conversation_events_fts;")
                .map_err(|e| e.to_string())
        })();
        if let Err(error) = rebuild {
            let _ = conn.execute_batch(
                "ROLLBACK TO ensure_conversation_events_fts; RELEASE ensure_conversation_events_fts;",
            );
            return Err(error);
        }
        return Ok(());
    };
    if is_contentless(&sql) {
        drop_legacy_triggers_on_contentless(conn)?;
        return conn
            .execute_batch(CONVERSATION_FTS_TRIGGERS)
            .map_err(|e| e.to_string());
    }
    if !legacy_triggers_are_current(conn)? {
        conn.execute_batch(
            r#"
            DROP TRIGGER IF EXISTS conversation_events_ad;
            DROP TRIGGER IF EXISTS conversation_events_au;
            "#,
        )
        .map_err(|e| e.to_string())?;
    }
    conn.execute_batch(LEGACY_CONVERSATION_FTS_TRIGGERS)
        .map_err(|e| e.to_string())
}

/// 有上限的增量合并，耗时与库大小无关，可以挂在每轮摄取之后。
pub(crate) fn merge_conversation_fts_step(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "INSERT INTO conversation_events_fts(conversation_events_fts, rank) VALUES('merge', ?1)",
        params![FTS_MERGE_PAGES],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 只读一行维护记录，每轮摄取后都可以问。待迁移的旧形态/旧分词器倒排交给后台迁移整份重建，
/// 这里不插手。
pub(crate) fn conversation_fts_needs_optimize(conn: &Connection) -> Result<bool, String> {
    if conversation_fts_needs_migration(conn)? {
        return Ok(false);
    }
    let row = conn
        .query_row(
            "SELECT deleted_since_optimize, rows_at_optimize FROM conversation_fts_maintenance WHERE id = 1",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(match row {
        None | Some((_, None)) => true,
        Some((deleted, Some(rows))) => deleted >= (rows / 2).max(OPTIMIZE_MIN_DELETED),
    })
}

/// 全量整理倒排。老形态从事件表整份重灌：真实库上 `optimize` 合并完仍有 737MB，重灌只要
/// 308MB。不存原文的倒排无从重灌（ADR 0025），只能 `optimize`。调用方必须在后台线程里拿
/// 写锁做。
pub(crate) fn compact_conversation_fts(conn: &Connection) -> Result<(), String> {
    let command = if conversation_fts_is_contentless(conn)? {
        "optimize"
    } else {
        "rebuild"
    };
    conn.execute(
        "INSERT INTO conversation_events_fts(conversation_events_fts) VALUES(?1)",
        params![command],
    )
    .map_err(|e| e.to_string())?;
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM conversation_events", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    conn.execute(
        r#"
        UPDATE conversation_fts_maintenance
        SET deleted_since_optimize = 0, rows_at_optimize = ?1
        WHERE id = 1
        "#,
        params![rows],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 维护方式从 `optimize` 换成整份重灌之前，老库已经记过基准行数，删除量要很久才到门槛。
/// 清掉基准，让维护线程尽快重灌一次；`user_version` 记账，只做一次。
pub(super) fn migrate_fts_maintenance_to_rebuild(conn: &Connection) -> Result<(), String> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if version >= FTS_REBUILD_VERSION {
        return Ok(());
    }
    conn.execute_batch(&format!(
        "UPDATE conversation_fts_maintenance SET rows_at_optimize = NULL WHERE id = 1;
         PRAGMA user_version = {FTS_REBUILD_VERSION};"
    ))
    .map_err(|e| e.to_string())
}

pub(crate) fn vacuum_is_due(page_size: i64, page_count: i64, freelist_count: i64) -> bool {
    freelist_count.saturating_mul(page_size) >= VACUUM_MIN_FREE_BYTES
        && freelist_count.saturating_mul(10) >= page_count.saturating_mul(2)
}

/// `auto_vacuum` 是关的，合并腾出的页只进 freelist；攒够了才值得整库重写一次。
pub(crate) fn database_vacuum_is_due(conn: &Connection) -> Result<bool, String> {
    let pragma = |name: &str| -> Result<i64, String> {
        conn.pragma_query_value(None, name, |row| row.get(0))
            .map_err(|e| e.to_string())
    };
    Ok(vacuum_is_due(
        pragma("page_size")?,
        pragma("page_count")?,
        pragma("freelist_count")?,
    ))
}

/// 实测对话索引在磁盘上的占用。`dbstat` 要把相关页全读一遍，大库冷缓存下要几十秒，
/// 只能在后台线程里量，量完用 `store_conversation_index_bytes` 记下来给界面读。
pub(crate) fn measure_conversation_index_bytes(conn: &Connection) -> u64 {
    if let Ok(bytes) = conn.query_row(
        "SELECT COALESCE(SUM(pgsize), 0) FROM dbstat
         WHERE name GLOB 'conversation_events*'
            OR name IN (
                'conversation_files',
                'conversation_session_tools',
                'conversation_session_stats',
                'conversation_session_skills'
            )",
        [],
        |row| row.get::<_, i64>(0),
    ) {
        return bytes.max(0) as u64;
    }
    conn.query_row(
        "SELECT COALESCE(SUM(LENGTH(COALESCE(text, '')) + LENGTH(COALESCE(name, ''))), 0)
         FROM conversation_events",
        [],
        |row| row.get::<_, i64>(0),
    )
    .unwrap_or(0)
    .max(0) as u64
}

pub(crate) fn store_conversation_index_bytes(conn: &Connection, bytes: u64) -> Result<(), String> {
    conn.execute(
        "UPDATE conversation_fts_maintenance SET index_bytes = ?1 WHERE id = 1",
        params![bytes as i64],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// 上次实测的占用；还没量过时为 0，界面据此不显示这一项。
pub(crate) fn stored_conversation_index_bytes(conn: &Connection) -> u64 {
    conn.query_row(
        "SELECT index_bytes FROM conversation_fts_maintenance WHERE id = 1",
        [],
        |row| row.get::<_, Option<i64>>(0),
    )
    .ok()
    .flatten()
    .unwrap_or(0)
    .max(0) as u64
}

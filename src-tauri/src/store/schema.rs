use rusqlite::Connection;

use super::conversation_fts::{
    ensure_conversation_events_fts, migrate_fts_maintenance_to_rebuild,
    populate_conversation_fts_batched, CONVERSATION_FTS_DEFINITION, CONVERSATION_FTS_TRIGGERS,
};
use super::conversation_summaries::{
    backfill_conversation_session_summaries, conversation_session_tools_sql,
};
use super::LOWERCASE_MODEL_VERSION;

pub(crate) fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS usage_records (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            occurred_at TEXT NOT NULL,
            source TEXT NOT NULL,
            model TEXT NOT NULL,
            provider TEXT NOT NULL,
            project TEXT NOT NULL,
            canonical_project TEXT NOT NULL DEFAULT '',
            session_id TEXT NOT NULL,
            source_file TEXT NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            cache_read_tokens INTEGER NOT NULL,
            cache_creation_tokens INTEGER NOT NULL,
            cache_creation_1h_tokens INTEGER NOT NULL DEFAULT 0,
            reasoning_tokens INTEGER NOT NULL,
            total_tokens INTEGER NOT NULL,
            native_cost REAL,
            ttft_ms INTEGER,
            decode_ms INTEGER,
            service_tier TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_usage_occurred ON usage_records(occurred_at);
        CREATE INDEX IF NOT EXISTS idx_usage_source ON usage_records(source);
        CREATE INDEX IF NOT EXISTS idx_usage_model ON usage_records(model);
        CREATE INDEX IF NOT EXISTS idx_usage_project ON usage_records(project);
        CREATE INDEX IF NOT EXISTS idx_usage_session ON usage_records(session_id);
        -- filter_options 每次首屏都要 SELECT DISTINCT provider；没有这个索引就是全表扫描
        -- 加临时 B 树排序（实测 17 万行要 450ms，只为取回 26 个值）。
        CREATE INDEX IF NOT EXISTS idx_usage_provider ON usage_records(provider);
        -- Ingestion replaces records by file; without this index every changed file scans the full cache.
        CREATE INDEX IF NOT EXISTS idx_usage_source_file ON usage_records(source_file);
        -- Almost every aggregate query in query.rs filters by source and/or occurred_at together
        -- (overview/trend/billing_windows); a composite index lets those use one index instead of
        -- a full scan + occurred_at index-only scan.
        CREATE INDEX IF NOT EXISTS idx_usage_source_occurred ON usage_records(source, occurred_at);
        CREATE INDEX IF NOT EXISTS idx_usage_provider_occurred ON usage_records(provider, occurred_at);

        -- 按 UTC 天预聚合。时间窗切成中间完整 UTC 天 + 两端 partial：整天走这张表，
        -- 两端补差走明细。无时间窗时整段走这张表；小时粒度无法从日级还原，仍走明细。
        --
        -- 键里带 session_id 看着反直觉，实测却几乎不涨行数：一个会话通常落在同一天、
        -- 用同一个模型和项目。17 万行原始记录聚成 943 行（不含 session）或 3031 行
        -- （含 session），57:1 的压缩换来 COUNT(DISTINCT session) 和 top_sessions
        -- 也能走这张表，不必再为会话维度单开一张。
        --
        -- has_native 进主键，是为了让「native_cost 优先，否则按 token 计价」这条规则
        -- 在聚合后依然成立：两类行分开存，各自的 token 和不会混。实测只多出 4 行。
        CREATE TABLE IF NOT EXISTS usage_rollup (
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
            -- 「最晚非空」排序键，与 query.rs 的 latest_nonempty_key_sql 同构，
            -- 这样上层还能继续用 MAX() 跨行归并出会话级的展示标签。
            file_key TEXT,
            PRIMARY KEY (
                day, source, session_id, model, provider, project, canonical_project, service_tier, has_native
            )
        );
        CREATE INDEX IF NOT EXISTS idx_usage_rollup_day ON usage_rollup(day);
        CREATE INDEX IF NOT EXISTS idx_usage_rollup_model ON usage_rollup(model);
        CREATE INDEX IF NOT EXISTS idx_usage_rollup_project ON usage_rollup(project);
        CREATE INDEX IF NOT EXISTS idx_usage_rollup_session ON usage_rollup(source, session_id);

        -- 预聚合表是否已建全。补建要十几秒，期间「表非空」并不代表内容完整，
        -- 所以就绪与否得显式记着，不能从行数推断。
        CREATE TABLE IF NOT EXISTS rollup_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            ready INTEGER NOT NULL DEFAULT 0
        );
        INSERT OR IGNORE INTO rollup_state (id, ready) VALUES (1, 0);

        CREATE TABLE IF NOT EXISTS ingested_files (
            path TEXT PRIMARY KEY,
            mtime_ms INTEGER NOT NULL,
            size INTEGER NOT NULL,
            source TEXT NOT NULL DEFAULT '',
            fingerprint TEXT NOT NULL DEFAULT '',
            adapter_version INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS cursor_account_usage (
            fingerprint TEXT PRIMARY KEY,
            occurred_at TEXT NOT NULL,
            model TEXT NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            cache_read_tokens INTEGER NOT NULL,
            cache_creation_tokens INTEGER NOT NULL,
            is_headless INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cursor_account_occurred
            ON cursor_account_usage(occurred_at);

        CREATE TABLE IF NOT EXISTS cursor_account_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS cursor_sessions (
            source_file TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            project TEXT NOT NULL,
            canonical_project TEXT NOT NULL DEFAULT '',
            turn_count INTEGER NOT NULL,
            success_count INTEGER NOT NULL,
            error_count INTEGER NOT NULL,
            aborted_count INTEGER NOT NULL,
            user_prompt_count INTEGER NOT NULL DEFAULT 0,
            subagent_count INTEGER NOT NULL DEFAULT 0,
            tool_calls_json TEXT NOT NULL,
            models_json TEXT NOT NULL DEFAULT '[]',
            sources_json TEXT NOT NULL DEFAULT '[]',
            extensions_json TEXT NOT NULL DEFAULT '{}',
            first_seen_at TEXT,
            last_seen_at TEXT,
            files_touched INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_cursor_sessions_project ON cursor_sessions(project);
        CREATE INDEX IF NOT EXISTS idx_cursor_sessions_last_seen ON cursor_sessions(last_seen_at);

        CREATE TABLE IF NOT EXISTS cursor_session_files (
            path TEXT PRIMARY KEY,
            mtime_ms INTEGER NOT NULL,
            size INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS cursor_session_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS conversation_sessions (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            title TEXT NOT NULL,
            project TEXT NOT NULL,
            canonical_project TEXT NOT NULL DEFAULT '',
            model TEXT NOT NULL,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            source_file TEXT NOT NULL,
            capabilities_json TEXT NOT NULL DEFAULT '[]',
            support_status TEXT NOT NULL DEFAULT 'experimental',
            file_available INTEGER NOT NULL DEFAULT 1,
            source_file_mtime_ms INTEGER NOT NULL DEFAULT 0,
            source_file_mtime_ns INTEGER NOT NULL DEFAULT 0,
            source_file_size INTEGER NOT NULL DEFAULT 0,
            adapter_version INTEGER NOT NULL DEFAULT 0,
            source_revision TEXT NOT NULL DEFAULT '',
            is_top_level INTEGER NOT NULL DEFAULT 1,
            -- Reconstructable relationship IDs only; event bodies live in conversation_events (ADR 0011).
            agent_metadata_json TEXT NOT NULL DEFAULT '{}',
            event_index_generation INTEGER,
            -- 目录已更新、事件仍是旧一代：未就绪，等补建重写（ADR 0011）。
            event_index_dirty INTEGER NOT NULL DEFAULT 0,
            -- 会话去重后的事件总数，供工作纪要预览不读正文判定零星会话。老库未刷新行为 NULL。
            event_count INTEGER,
            -- 会话族谱（Claude Code）：消息链 UUID 指纹、链首，以及按全来源重算的折叠/分支指向。
            lineage_root TEXT NOT NULL DEFAULT '',
            lineage_json TEXT NOT NULL DEFAULT '',
            folded_into TEXT NOT NULL DEFAULT '',
            branch_parent TEXT NOT NULL DEFAULT '',
            PRIMARY KEY(source, session_id)
        );
        CREATE INDEX IF NOT EXISTS idx_conversation_sessions_ended
            ON conversation_sessions(ended_at DESC);
        CREATE INDEX IF NOT EXISTS idx_conversation_sessions_source_file
            ON conversation_sessions(source, source_file);

        CREATE TABLE IF NOT EXISTS conversation_session_files (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            source_file TEXT NOT NULL,
            source_file_mtime_ns INTEGER NOT NULL DEFAULT 0,
            source_file_size INTEGER NOT NULL DEFAULT 0,
            adapter_version INTEGER NOT NULL DEFAULT 0,
            source_revision TEXT NOT NULL DEFAULT '',
            indexed_byte_offset INTEGER NOT NULL DEFAULT 0,
            indexed_line INTEGER NOT NULL DEFAULT 0,
            max_sequence INTEGER,
            PRIMARY KEY(source, session_id, source_file)
        );
        CREATE INDEX IF NOT EXISTS idx_conversation_session_files_session
            ON conversation_session_files(source, session_id);

        CREATE TABLE IF NOT EXISTS official_quota (
            provider TEXT PRIMARY KEY,
            windows_json TEXT NOT NULL,
            captured_at TEXT NOT NULL,
            error TEXT,
            plan TEXT,
            prev_windows_json TEXT,
            prev_captured_at TEXT,
            local_estimates_json TEXT
        );

        CREATE TABLE IF NOT EXISTS work_notes_generated_sessions (
            engine TEXT NOT NULL,
            session_id TEXT NOT NULL DEFAULT '',
            work_dir TEXT NOT NULL DEFAULT '',
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL
        );
        "#,
    )
    .map_err(|e| e.to_string())?;
    ensure_column(conn, "official_quota", "plan", "TEXT")?;
    ensure_column(conn, "official_quota", "prev_windows_json", "TEXT")?;
    ensure_column(conn, "official_quota", "prev_captured_at", "TEXT")?;
    ensure_column(conn, "official_quota", "local_estimates_json", "TEXT")?;
    ensure_column(conn, "ingested_files", "source", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(
        conn,
        "ingested_files",
        "fingerprint",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "ingested_files",
        "adapter_version",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    // 源文件被工具自身清理后不再物理删除历史记录，只打时间戳归档（ADR 0004）。
    ensure_column(conn, "usage_records", "archived_at", "TEXT")?;
    ensure_column(
        conn,
        "usage_records",
        "canonical_project",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "usage_records",
        "service_tier",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "usage_records",
        "cache_creation_1h_tokens",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(conn, "usage_records", "ttft_ms", "INTEGER")?;
    ensure_column(conn, "usage_records", "decode_ms", "INTEGER")?;
    ensure_rollup_pricing_columns(conn)?;
    ensure_column(
        conn,
        "conversation_sessions",
        "file_available",
        "INTEGER NOT NULL DEFAULT 1",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "source_file_mtime_ms",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "source_file_mtime_ns",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "source_file_size",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "adapter_version",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "source_revision",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "is_top_level",
        "INTEGER NOT NULL DEFAULT 1",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "agent_metadata_json",
        "TEXT NOT NULL DEFAULT '{}'",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "event_index_generation",
        "INTEGER",
    )?;
    ensure_column(
        conn,
        "conversation_sessions",
        "event_index_dirty",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(conn, "conversation_sessions", "event_count", "INTEGER")?;
    ensure_column(
        conn,
        "conversation_sessions",
        "canonical_project",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    for column in [
        "lineage_root",
        "lineage_json",
        "folded_into",
        "branch_parent",
    ] {
        ensure_column(
            conn,
            "conversation_sessions",
            column,
            "TEXT NOT NULL DEFAULT ''",
        )?;
    }
    // 族谱重算按链首分组、目录按父会话数分支；绝大多数行两列都为空，只给非空行建索引。
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_conversation_sessions_lineage_root
             ON conversation_sessions(source, lineage_root) WHERE lineage_root != '';
         CREATE INDEX IF NOT EXISTS idx_conversation_sessions_branch_parent
             ON conversation_sessions(source, branch_parent) WHERE branch_parent != '';",
    )
    .map_err(|error| error.to_string())?;
    ensure_column(
        conn,
        "conversation_session_files",
        "source_file_mtime_ns",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "source_file_size",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "adapter_version",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "source_revision",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "indexed_byte_offset",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "indexed_line",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_files",
        "max_sequence",
        "INTEGER",
    )?;
    migrate_conversation_session_files_key(conn)?;
    // 目录刷新逐个源文件查已见指纹；没有它就是按来源整段扫描，文件多了是平方级。
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_conversation_session_files_file
             ON conversation_session_files(source, source_file);",
    )
    .map_err(|error| error.to_string())?;
    ensure_column(
        conn,
        "cursor_sessions",
        "user_prompt_count",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "cursor_sessions",
        "subagent_count",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "cursor_sessions",
        "sources_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(
        conn,
        "cursor_sessions",
        "extensions_json",
        "TEXT NOT NULL DEFAULT '{}'",
    )?;
    ensure_column(
        conn,
        "cursor_sessions",
        "canonical_project",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    // 必须放在上面的 ensure_column 之后：老版本缓存库的 ingested_files 表可能还没有
    // source 列，若把这条建索引语句挪进最上面的初始 CREATE TABLE batch，会在旧库上先于
    // ALTER TABLE 执行而报错。
    // reconcile_source 每个来源每轮 ingest 都要 "SELECT path FROM ingested_files WHERE
    // source = ?"，没有这个索引就是全表扫描。
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_ingested_files_source ON ingested_files(source);",
    )
    .map_err(|e| e.to_string())?;
    conn.execute_batch(
        r#"
        UPDATE ingested_files
        SET source = COALESCE(
            (SELECT source FROM usage_records WHERE source_file = ingested_files.path LIMIT 1),
            ''
        )
        WHERE source = '';
        "#,
    )
    .map_err(|e| e.to_string())?;
    ensure_conversation_event_tables(conn)?;
    ensure_conversation_events_fts(conn)?;
    ensure_work_notes_tables(conn)?;
    ensure_conversation_context_metrics(conn)?;
    ensure_report_semantic_tables(conn)?;
    migrate_lowercase_model(conn)?;
    migrate_fts_maintenance_to_rebuild(conn)?;
    // 必须晚于上面两次 user_version 记账。本迁移把版本写成 3；若提前执行，
    // 版本 0 的库会跳过小写模型和倒排维护基准清理。
    super::canonical_migrate::migrate_canonical_project(conn)?;
    // 必须晚于规范项目迁移。本迁移把版本写成 4；若提前执行，
    // 版本 0 的库会跳过规范项目回填（那一步只在 version < 3 时运行）。
    super::service_tier_migrate::migrate_service_tier(conn)
}

fn ensure_work_notes_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS summary_session_cache (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            engine TEXT NOT NULL,
            model TEXT NOT NULL,
            language TEXT NOT NULL DEFAULT 'zh-CN',
            summary TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (source, session_id, fingerprint, engine, model, language)
        );

        CREATE TABLE IF NOT EXISTS summary_reports (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TEXT NOT NULL,
            range_key TEXT NOT NULL,
            range_kind TEXT NOT NULL,
            start_date TEXT NOT NULL,
            end_date TEXT NOT NULL,
            engine TEXT NOT NULL,
            model TEXT NOT NULL,
            extra_instructions TEXT NOT NULL,
            session_set_hash TEXT NOT NULL,
            language TEXT NOT NULL DEFAULT 'zh-CN',
            skipped_sparse INTEGER NOT NULL,
            session_count INTEGER NOT NULL,
            project_count INTEGER NOT NULL,
            active_days INTEGER NOT NULL,
            total_tokens INTEGER NOT NULL,
            headline TEXT NOT NULL,
            entries_json TEXT NOT NULL,
            closing TEXT NOT NULL,
            failed_count INTEGER NOT NULL DEFAULT 0,
            failures_json TEXT NOT NULL DEFAULT '[]',
            actual_input_tokens INTEGER NOT NULL DEFAULT 0,
            actual_output_tokens INTEGER NOT NULL DEFAULT 0,
            actual_cost REAL,
            actual_unpriced INTEGER NOT NULL DEFAULT 1,
            UNIQUE (range_key, engine, model, extra_instructions, session_set_hash, language)
        );
        "#,
    )
    .map_err(|e| e.to_string())?;
    // 这几列是在 summary_reports 已经上线后补的：老库的表是在这批列加入前建的，
    // 上面的 CREATE TABLE IF NOT EXISTS 对已存在的表是空操作，得靠 ensure_column 补齐。
    ensure_column(
        conn,
        "summary_reports",
        "failed_count",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "summary_reports",
        "failures_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(
        conn,
        "summary_reports",
        "actual_input_tokens",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "summary_reports",
        "actual_output_tokens",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(conn, "summary_reports", "actual_cost", "REAL")?;
    ensure_column(
        conn,
        "summary_reports",
        "actual_unpriced",
        "INTEGER NOT NULL DEFAULT 1",
    )?;
    migrate_work_notes_language(conn)?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_summary_reports_latest
            ON summary_reports(range_key, engine, model, created_at);",
    )
    .map_err(|e| e.to_string())?;
    // 连续快照历史图已撤下。当天建过这张表的库在启动时丢掉。
    conn.execute_batch("DROP TABLE IF EXISTS official_quota_history;")
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 输出语言进入两张缓存的复合键。SQLite 改不了已有主键和 UNIQUE，旧表整表重建。
fn migrate_work_notes_language(conn: &Connection) -> Result<(), String> {
    if !table_columns(conn, "summary_session_cache")?
        .iter()
        .any(|column| column == "language")
    {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(
            r#"
            DROP TABLE IF EXISTS summary_session_cache_v2;
            CREATE TABLE summary_session_cache_v2 (
                source TEXT NOT NULL,
                session_id TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                engine TEXT NOT NULL,
                model TEXT NOT NULL,
                language TEXT NOT NULL DEFAULT 'zh-CN',
                summary TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (source, session_id, fingerprint, engine, model, language)
            );
            INSERT INTO summary_session_cache_v2(
                source, session_id, fingerprint, engine, model, language, summary, created_at
            )
            SELECT source, session_id, fingerprint, engine, model, 'zh-CN', summary, created_at
            FROM summary_session_cache;
            DROP TABLE summary_session_cache;
            ALTER TABLE summary_session_cache_v2 RENAME TO summary_session_cache;
            "#,
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    if !table_columns(conn, "summary_reports")?
        .iter()
        .any(|column| column == "language")
    {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(
            r#"
            DROP TABLE IF EXISTS summary_reports_v2;
            CREATE TABLE summary_reports_v2 (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL,
                range_key TEXT NOT NULL,
                range_kind TEXT NOT NULL,
                start_date TEXT NOT NULL,
                end_date TEXT NOT NULL,
                engine TEXT NOT NULL,
                model TEXT NOT NULL,
                extra_instructions TEXT NOT NULL,
                session_set_hash TEXT NOT NULL,
                language TEXT NOT NULL DEFAULT 'zh-CN',
                skipped_sparse INTEGER NOT NULL,
                session_count INTEGER NOT NULL,
                project_count INTEGER NOT NULL,
                active_days INTEGER NOT NULL,
                total_tokens INTEGER NOT NULL,
                headline TEXT NOT NULL,
                entries_json TEXT NOT NULL,
                closing TEXT NOT NULL,
                failed_count INTEGER NOT NULL DEFAULT 0,
                failures_json TEXT NOT NULL DEFAULT '[]',
                actual_input_tokens INTEGER NOT NULL DEFAULT 0,
                actual_output_tokens INTEGER NOT NULL DEFAULT 0,
                actual_cost REAL,
                actual_unpriced INTEGER NOT NULL DEFAULT 1,
                UNIQUE (range_key, engine, model, extra_instructions, session_set_hash, language)
            );
            INSERT INTO summary_reports_v2(
                id, created_at, range_key, range_kind, start_date, end_date, engine, model,
                extra_instructions, session_set_hash, language, skipped_sparse, session_count,
                project_count, active_days, total_tokens, headline, entries_json, closing,
                failed_count, failures_json, actual_input_tokens, actual_output_tokens,
                actual_cost, actual_unpriced
            )
            SELECT
                id, created_at, range_key, range_kind, start_date, end_date, engine, model,
                extra_instructions, session_set_hash, 'zh-CN', skipped_sparse, session_count,
                project_count, active_days, total_tokens, headline, entries_json, closing,
                failed_count, failures_json, actual_input_tokens, actual_output_tokens,
                actual_cost, actual_unpriced
            FROM summary_reports;
            DROP TABLE summary_reports;
            ALTER TABLE summary_reports_v2 RENAME TO summary_reports;
            "#,
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn ensure_conversation_context_metrics(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS conversation_context_metrics (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            items_json TEXT NOT NULL,
            mcp_init_summary TEXT,
            incomplete_keys_json TEXT,
            PRIMARY KEY (source, session_id)
        );
        "#,
    )
    .map_err(|error| error.to_string())
}

/// 报告 Stage 2 对话语义与 Stage 3 叙事增强派生缓存表：纯派生、可删除重建，备份时由 `backup.rs` 剔除（ADR 0039）。
fn ensure_report_semantic_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS report_semantic_cache (
            period_key TEXT NOT NULL,
            session_set_fingerprint TEXT NOT NULL,
            analyzer_version INTEGER NOT NULL,
            payload_json TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (period_key, session_set_fingerprint, analyzer_version)
        );
        CREATE INDEX IF NOT EXISTS idx_report_semantic_cache_period
            ON report_semantic_cache(period_key);

        CREATE TABLE IF NOT EXISTS report_narrative_cache (
            period_key TEXT NOT NULL,
            distilled_fingerprint TEXT NOT NULL,
            engine TEXT NOT NULL,
            model TEXT NOT NULL,
            language TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (period_key, distilled_fingerprint, engine, model, language)
        );
        CREATE INDEX IF NOT EXISTS idx_report_narrative_cache_period
            ON report_narrative_cache(period_key);
        "#,
    )
    .map_err(|error| error.to_string())
}

/// 事件表、路径字典与工具汇总表建在一起：三者是同一份派生缓存的三个部分，列定义要被
/// `migrate_conversation_events_layout` 复用，所以拿出来单独建，不混在上面的大 batch 里。
const CONVERSATION_EVENTS_COLUMNS: &str = r#"
    source TEXT NOT NULL,
    session_id TEXT NOT NULL,
    event_id TEXT NOT NULL,
    sequence INTEGER,
    file_id INTEGER NOT NULL,
    source_sequence INTEGER NOT NULL,
    kind TEXT NOT NULL,
    actor TEXT,
    name TEXT,
    occurred_at TEXT,
    occurred_at_sort TEXT,
    text TEXT,
    attachments_json TEXT NOT NULL DEFAULT '[]',
    capability_status TEXT NOT NULL,
    content_status TEXT NOT NULL,
    identity_hash TEXT NOT NULL,
    identity_occurrence INTEGER NOT NULL,
    index_generation INTEGER NOT NULL,
    line_offset INTEGER,
    text_hash INTEGER,
    prompt_origin TEXT
"#;

pub(crate) const CONVERSATION_EVENT_COLUMN_LIST: &str = "source, session_id, event_id, sequence, \
    file_id, source_sequence, kind, actor, name, occurred_at, occurred_at_sort, text, \
    attachments_json, capability_status, content_status, identity_hash, identity_occurrence, \
    index_generation, line_offset, text_hash, prompt_origin";

/// 形态迁移从老表复制过来的列；`line_offset` / `text_hash` / `prompt_origin` 是之后才有的，老行一律为空。
const CONVERSATION_EVENT_LEGACY_COLUMN_LIST: &str = "source, session_id, event_id, sequence, \
    file_id, source_sequence, kind, actor, name, occurred_at, occurred_at_sort, text, \
    attachments_json, capability_status, content_status, identity_hash, identity_occurrence, \
    index_generation";

fn ensure_conversation_event_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(&format!(
        r#"
        -- 事件表原先每行都带一条会话源文件的绝对路径，而路径的去重基数只有几千条：
        -- 实测 106 万行里 source_file 一列就占 123MB。这里只存 file_id，路径留一份。
        CREATE TABLE IF NOT EXISTS conversation_files (
            file_id INTEGER PRIMARY KEY,
            path TEXT NOT NULL UNIQUE
        );

        CREATE TABLE IF NOT EXISTS conversation_events ({CONVERSATION_EVENTS_COLUMNS});
        CREATE INDEX IF NOT EXISTS idx_conversation_events_session_gen
            ON conversation_events(source, session_id, index_generation, sequence);

        -- 目录按工具名筛选问的是「这个会话用过哪个工具」，本质是每会话每工具一行的事实。
        -- 原先靠事件表上一条 (source, session_id, generation, kind, actor, name) 的宽索引
        -- 回答，等于为几万条事实在百万行上养了 83MB 索引。
        -- 顺带维护每会话每工具的调用次数与失败次数，行为画像聚合直接读小表而不扫百万事件行。
        CREATE TABLE IF NOT EXISTS conversation_session_tools (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            index_generation INTEGER NOT NULL,
            -- 失败的 tool_result 可能没有工具名，用空串占位，别让它掉出汇总。
            name TEXT NOT NULL,
            is_tool_event INTEGER NOT NULL,
            is_call INTEGER NOT NULL,
            is_failure INTEGER NOT NULL,
            call_count INTEGER NOT NULL DEFAULT 0,
            failure_count INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(source, session_id, index_generation, name)
        ) WITHOUT ROWID;

        -- 每场已发布事件代次的会话级行为汇总（消息数、人类提问数、压缩次数、工具调用/失败数）。
        -- 与事件表同生命周期，不进备份；即使会话零工具也留一行，区分「已就绪空数据」与「未索引」。
        CREATE TABLE IF NOT EXISTS conversation_session_stats (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            index_generation INTEGER NOT NULL,
            message_count INTEGER NOT NULL DEFAULT 0,
            human_prompt_count INTEGER NOT NULL DEFAULT 0,
            compaction_count INTEGER NOT NULL DEFAULT 0,
            tool_call_count INTEGER NOT NULL DEFAULT 0,
            tool_failure_count INTEGER NOT NULL DEFAULT 0,
            error_count INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(source, session_id, index_generation)
        ) WITHOUT ROWID;

        -- 每场已发布事件代次观测到的 Skill 调用计次。不存正文、不进备份。
        CREATE TABLE IF NOT EXISTS conversation_session_skills (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            index_generation INTEGER NOT NULL,
            skill TEXT NOT NULL,
            call_count INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(source, session_id, index_generation, skill)
        ) WITHOUT ROWID;
        "#
    ))
    .map_err(|e| e.to_string())?;
    ensure_column(
        conn,
        "conversation_session_tools",
        "call_count",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        conn,
        "conversation_session_tools",
        "failure_count",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    if conversation_events_needs_layout_migration(conn)? {
        return Ok(());
    }
    ensure_column(conn, "conversation_events", "line_offset", "INTEGER")?;
    ensure_column(conn, "conversation_events", "text_hash", "INTEGER")?;
    ensure_column(conn, "conversation_events", "prompt_origin", "TEXT")
}

/// 老库的事件表是每行存整条 `source_file`、并且没有工具汇总表。判据就看那一列还在不在。
pub(crate) fn conversation_events_needs_layout_migration(
    conn: &Connection,
) -> Result<bool, String> {
    table_columns(conn, "conversation_events")
        .map(|columns| columns.iter().any(|c| c == "source_file"))
}

/// 把事件表换成 file_id 形态，顺带把工具汇总表灌起来。1.1GB 表要整份复制、倒排要重灌，
/// 百万行量级要几分钟，所以和正文索引迁移一样由后台线程调用。
///
/// 倒排按 `rowid` 指向事件行，`rowid` 在复制过程中全部重排，必须在同一个事务里连带重建，
/// 否则中途的查询会读到对不上号的行。
pub(crate) fn migrate_conversation_events_layout(conn: &Connection) -> Result<(), String> {
    if !conversation_events_needs_layout_migration(conn)? {
        return Ok(());
    }
    let migration = (|| -> Result<(), String> {
        conn.execute_batch(&format!(
            r#"
            SAVEPOINT migrate_conversation_events_layout;
            DROP TABLE IF EXISTS conversation_events_fts;
            DROP TRIGGER IF EXISTS conversation_events_ai;
            DROP TRIGGER IF EXISTS conversation_events_ad;
            DROP TRIGGER IF EXISTS conversation_events_au;
            DROP TABLE IF EXISTS conversation_events_v2;
            INSERT OR IGNORE INTO conversation_files(path)
                SELECT DISTINCT source_file FROM conversation_events;
            CREATE TABLE conversation_events_v2 ({CONVERSATION_EVENTS_COLUMNS});
            INSERT INTO conversation_events_v2({CONVERSATION_EVENT_LEGACY_COLUMN_LIST})
            SELECT e.source, e.session_id, e.event_id, e.sequence, f.file_id, e.source_sequence,
                   e.kind, e.actor, e.name, e.occurred_at, e.occurred_at_sort, e.text,
                   e.attachments_json, e.capability_status, e.content_status, e.identity_hash,
                   e.identity_occurrence, e.index_generation
            FROM conversation_events e
            JOIN conversation_files f ON f.path = e.source_file;
            DROP TABLE conversation_events;
            ALTER TABLE conversation_events_v2 RENAME TO conversation_events;
            DROP INDEX IF EXISTS idx_conversation_events_session_kind_name;
            CREATE INDEX IF NOT EXISTS idx_conversation_events_session_gen
                ON conversation_events(source, session_id, index_generation, sequence);
            DELETE FROM conversation_session_tools;
            DELETE FROM conversation_session_stats;
            DELETE FROM conversation_session_skills;
            {tools};
            CREATE VIRTUAL TABLE conversation_events_fts USING fts5({CONVERSATION_FTS_DEFINITION});
            {triggers}
            "#,
            tools = conversation_session_tools_sql("1 = 1"),
            triggers = CONVERSATION_FTS_TRIGGERS,
        ))
        .map_err(|e| e.to_string())?;
        populate_conversation_fts_batched(conn)?;
        conn.execute_batch(
            r#"
            UPDATE conversation_fts_maintenance
            SET deleted_since_optimize = 0,
                rows_at_optimize = (SELECT COUNT(*) FROM conversation_events)
            WHERE id = 1;
            RELEASE migrate_conversation_events_layout;
            "#,
        )
        .map_err(|e| e.to_string())
    })();
    if let Err(error) = migration {
        let _ = conn.execute_batch(
            "ROLLBACK TO migrate_conversation_events_layout; RELEASE migrate_conversation_events_layout;",
        );
        return Err(error);
    }
    backfill_conversation_session_summaries(conn)
}

/// `insert_records` 从此保证写入的 `model` 是小写，价格 JOIN 才能直接比较列值。
/// 老库里可能残留大写值，归一化一次让不变量对历史数据同样成立。
///
/// 用 `user_version` 记账而不是每次启动扫全表：`model <> lower(model)` 用不上索引，
/// 库大了以后那是每次开机都要付的全表扫描。
fn migrate_lowercase_model(conn: &Connection) -> Result<(), String> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if version >= LOWERCASE_MODEL_VERSION {
        return Ok(());
    }
    conn.execute_batch(&format!(
        "UPDATE usage_records SET model = lower(model) WHERE model <> lower(model);
         PRAGMA user_version = {LOWERCASE_MODEL_VERSION};"
    ))
    .map_err(|e| e.to_string())
}

fn migrate_conversation_session_files_key(conn: &Connection) -> Result<(), String> {
    let session_id_pk = conn
        .prepare("PRAGMA table_info(conversation_session_files)")
        .map_err(|error| error.to_string())?
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find_map(|(name, pk)| (name == "session_id").then_some(pk))
        .unwrap_or(0);
    if session_id_pk > 0 {
        return Ok(());
    }

    let migration = conn.execute_batch(
        r#"
        SAVEPOINT migrate_conversation_session_files_key;
        DROP INDEX IF EXISTS idx_conversation_session_files_session;
        DROP TABLE IF EXISTS conversation_session_files_v2;
        CREATE TABLE conversation_session_files_v2 (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            source_file TEXT NOT NULL,
            source_file_mtime_ns INTEGER NOT NULL DEFAULT 0,
            source_file_size INTEGER NOT NULL DEFAULT 0,
            adapter_version INTEGER NOT NULL DEFAULT 0,
            source_revision TEXT NOT NULL DEFAULT '',
            indexed_byte_offset INTEGER NOT NULL DEFAULT 0,
            indexed_line INTEGER NOT NULL DEFAULT 0,
            max_sequence INTEGER,
            PRIMARY KEY(source, session_id, source_file)
        );
        INSERT OR IGNORE INTO conversation_session_files_v2(
            source, session_id, source_file, source_file_mtime_ns, source_file_size,
            adapter_version, source_revision
        )
        SELECT source, session_id, source_file, source_file_mtime_ns, source_file_size,
               adapter_version, source_revision
        FROM conversation_session_files;
        DROP TABLE conversation_session_files;
        ALTER TABLE conversation_session_files_v2 RENAME TO conversation_session_files;
        CREATE INDEX idx_conversation_session_files_session
            ON conversation_session_files(source, session_id);
        RELEASE migrate_conversation_session_files_key;
        "#,
    );
    if let Err(error) = migration {
        let _ = conn.execute_batch(
            "ROLLBACK TO migrate_conversation_session_files_key; RELEASE migrate_conversation_session_files_key;",
        );
        return Err(error.to_string());
    }
    Ok(())
}

/// 老库的 `usage_rollup` 在这些列加入前就建好了；补列后默认全 0，分层计价会对不上，
/// 所以只要新加了任何一列就把预聚合标成未就绪，下次查询走明细、后台再补建。
fn ensure_rollup_pricing_columns(conn: &Connection) -> Result<(), String> {
    let mut added = false;
    for column in [
        "cache_creation_1h_tokens",
        "input_tokens_above_200k",
        "output_tokens_above_200k",
        "cache_read_tokens_above_200k",
        "cache_creation_tokens_above_200k",
        "cache_creation_1h_tokens_above_200k",
    ] {
        if ensure_column_added(conn, "usage_rollup", column, "INTEGER NOT NULL DEFAULT 0")? {
            added = true;
        }
    }
    if added {
        conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(columns)
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    ensure_column_added(conn, table, column, definition).map(|_| ())
}

fn ensure_column_added(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<bool, String> {
    let columns = table_columns(conn, table)?;
    if columns.iter().any(|name| name == column) {
        return Ok(false);
    }
    conn.execute_batch(&format!(
        "ALTER TABLE {table} ADD COLUMN {column} {definition}"
    ))
    .map_err(|e| e.to_string())?;
    Ok(true)
}

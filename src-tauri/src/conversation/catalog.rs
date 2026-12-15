use std::path::PathBuf;

use rusqlite::{params_from_iter, Connection};

use crate::domain::{
    ConversationCatalogExportRow, ConversationPage, ConversationQuery, ConversationUsagePage,
    ConversationUsageRow, PriceTable, Source,
};

use super::catalog_search;
use super::catalog_sort::{self, displayed_ended_expr};
use super::conversation_adapter;
use super::event_store::event_index_ready_sql;
use super::hydrate;
use super::session_store::{load_usage_records, row_from_sql};
use super::{CONVERSATION_ADAPTERS, CONVERSATION_SOURCES};
use super::{DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE};

pub(crate) const CATALOG_EXPORT_LIMIT: u32 = 10_000;

pub(crate) fn source_has_conversation_body(source: Source) -> bool {
    CONVERSATION_ADAPTERS
        .iter()
        .find(|adapter| adapter.source == source)
        .is_some_and(|adapter| adapter.has_conversation_body)
}

pub(crate) fn conversation_source_paths(
    source: Source,
    roots: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    (conversation_adapter(source)?.discover)(roots)
}

pub(crate) fn sql_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn catalog_session_start_sql() -> &'static str {
    "COALESCE(NULLIF(sessions.started_at, ''), (SELECT cs.first_seen_at FROM cursor_sessions cs WHERE sessions.source = 'cursor_agent' AND cs.session_id = sessions.session_id LIMIT 1), '')"
}

pub(crate) fn catalog_session_end_sql() -> &'static str {
    "COALESCE(NULLIF(sessions.ended_at, ''), (SELECT COALESCE(NULLIF(cs.last_seen_at, ''), cs.first_seen_at) FROM cursor_sessions cs WHERE sessions.source = 'cursor_agent' AND cs.session_id = sessions.session_id LIMIT 1), '')"
}

/// `datetime()` 会把 `Z` 和 `+08:00` 都折成 UTC 再比。解析不了的时间当作不在窗内。
fn catalog_instant_predicate(column_sql: &str, op: &str) -> String {
    format!("datetime({column_sql}) IS NOT NULL AND datetime({column_sql}) {op} datetime(?)")
}

pub(crate) fn push_in_filter(
    clauses: &mut Vec<String>,
    params: &mut Vec<rusqlite::types::Value>,
    column_sql: &str,
    values: &[String],
) {
    if values.is_empty() {
        return;
    }
    clauses.push(format!(
        "{column_sql} IN ({})",
        sql_placeholders(values.len())
    ));
    for value in values {
        params.push(rusqlite::types::Value::Text(value.clone()));
    }
}

pub(crate) fn catalog_filter_sql(
    query: &ConversationQuery,
) -> (String, Vec<rusqlite::types::Value>) {
    // 纯前缀副本的内容整份在它折进去的那场会话里，目录只留一条（见 `lineage`）。
    let mut clauses = vec![
        "sessions.is_top_level = 1".to_string(),
        "sessions.folded_into = ''".to_string(),
    ];
    let mut params = Vec::new();
    push_in_filter(&mut clauses, &mut params, "sessions.source", &query.sources);
    push_in_filter(
        &mut clauses,
        &mut params,
        &crate::canonical_project::sql_expr("sessions"),
        &query.projects,
    );
    if !query.models.is_empty() {
        let placeholders = sql_placeholders(query.models.len());
        clauses.push(format!(
            "(sessions.model IN ({placeholders}) OR EXISTS (\
                SELECT 1 FROM cursor_sessions cs, json_each(cs.models_json) AS je \
                WHERE sessions.source = 'cursor_agent' \
                  AND cs.session_id = sessions.session_id \
                  AND je.value IN ({placeholders})\
            ))"
        ));
        for _ in 0..2 {
            for model in &query.models {
                params.push(rusqlite::types::Value::Text(model.clone()));
            }
        }
    }
    if !query.providers.is_empty() {
        clauses.push(format!(
            "EXISTS (\
                SELECT 1 FROM usage_records r \
                WHERE r.source = sessions.source \
                  AND r.session_id = sessions.session_id \
                  AND r.provider IN ({})\
            )",
            sql_placeholders(query.providers.len())
        ));
        for provider in &query.providers {
            params.push(rusqlite::types::Value::Text(provider.clone()));
        }
    }
    // 按时刻比较，不用字符串。Cursor transcript 存的是带偏移的本地时间
    // （`2026-10-13T21:57:00+08:00`），筛选上界来自前端 `toISOString()`（`...Z`）。
    // 同一天里本地钟点的文本会大于 UTC 文本，字符串比较会把仍在窗内的会话丢掉。
    if let Some(from) = query.from.as_deref().filter(|value| !value.is_empty()) {
        let end_at = catalog_session_end_sql();
        clauses.push(catalog_instant_predicate(end_at, ">="));
        params.push(rusqlite::types::Value::Text(from.to_string()));
    }
    if let Some(to) = query.to.as_deref().filter(|value| !value.is_empty()) {
        let start_at = catalog_session_start_sql();
        clauses.push(catalog_instant_predicate(start_at, "<="));
        params.push(rusqlite::types::Value::Text(to.to_string()));
    }
    if let Some(event_predicate) = catalog_tool_event_predicate(query) {
        clauses.push(catalog_tool_exists_sql(&event_predicate));
        for name in query.tool_names.iter().filter(|name| !name.is_empty()) {
            params.push(rusqlite::types::Value::Text(name.clone()));
        }
    }
    (clauses.join(" AND "), params)
}

/// 「这个会话用过哪个工具」由 `conversation_session_tools` 直接回答：每会话每工具一行，
/// 不必再去百万行的事件表上 EXISTS。三个标志位的含义见 `store::conversation_session_tools_sql`。
pub(crate) fn catalog_tool_exists_sql(extra: &str) -> String {
    format!(
        "EXISTS (\
            SELECT 1 FROM conversation_session_tools t \
            WHERE t.source = sessions.source \
              AND t.session_id = sessions.session_id \
              AND t.index_generation = sessions.event_index_generation \
              AND ({extra})\
        )"
    )
}

pub(crate) fn catalog_tool_event_predicate(query: &ConversationQuery) -> Option<String> {
    let names = query
        .tool_names
        .iter()
        .filter(|name| !name.is_empty())
        .count();
    if names == 0 && !query.tool_failed {
        return None;
    }
    let mut parts = Vec::new();
    if query.tool_failed {
        // 失败的 tool_result 在 ingest 时记成 kind=error / actor=tool；
        // 事件表没有 is_error 列，目录不能靠 kind=tool_result 判断失败。
        parts.push("t.is_failure = 1".to_string());
    } else {
        parts.push("(t.is_tool_event = 1 OR t.is_failure = 1)".to_string());
    }
    if names > 0 {
        parts.push(format!("t.name IN ({})", sql_placeholders(names)));
    }
    Some(parts.join(" AND "))
}

pub fn catalog_tool_names(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<Vec<String>, String> {
    let options_query = ConversationQuery {
        search: None,
        page: None,
        page_size: None,
        tool_names: Vec::new(),
        tool_failed: false,
        ..query.clone()
    };
    let (predicate, params) = catalog_filter_sql(&options_query);
    let sql = format!(
        r#"
        SELECT DISTINCT t.name
        FROM conversation_session_tools t
        JOIN conversation_sessions AS sessions
          ON sessions.source = t.source
         AND sessions.session_id = t.session_id
         AND sessions.event_index_generation = t.index_generation
        WHERE {predicate}
          AND t.is_call = 1
          AND t.name != ''
        ORDER BY t.name COLLATE NOCASE
        "#
    );
    let mut statement = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let names = statement
        .query_map(params_from_iter(params.iter()), |row| {
            row.get::<_, String>(0)
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(names)
}

pub fn sessions_page(
    conn: &Connection,
    query: &ConversationQuery,
) -> Result<ConversationPage, String> {
    sessions_page_with_prices(conn, query, &PriceTable::default())
}

pub fn usage_records_page(
    conn: &Connection,
    source: &str,
    session_id: &str,
    page: u32,
    page_size: u32,
) -> Result<ConversationUsagePage, String> {
    usage_records_page_with_prices(
        conn,
        source,
        session_id,
        page,
        page_size,
        &PriceTable::default(),
    )
}

pub fn usage_records_page_with_prices(
    conn: &Connection,
    source: &str,
    session_id: &str,
    page: u32,
    page_size: u32,
    prices: &PriceTable,
) -> Result<ConversationUsagePage, String> {
    let source = Source::parse(source).filter(|source| CONVERSATION_SOURCES.contains(source));
    let Some(source) = source else {
        return Err("该来源尚未支持对话详情".to_string());
    };
    let records = load_usage_records(conn, source, session_id)?;
    let total = records.len() as u32;
    let page = page.max(1);
    let page_size = page_size.clamp(1, MAX_PAGE_SIZE);
    let start = ((page - 1) * page_size) as usize;
    let rows = if start >= records.len() {
        Vec::new()
    } else {
        let end = (start + page_size as usize).min(records.len());
        records
            .into_iter()
            .skip(start)
            .take(end - start)
            .map(|record| priced_usage_row(record, prices))
            .collect()
    };
    Ok(ConversationUsagePage { rows, total })
}

fn priced_usage_row(
    record: crate::domain::UsageRecord,
    prices: &PriceTable,
) -> ConversationUsageRow {
    let derived = crate::cost::derive_cost(&record, prices);
    let mut row = ConversationUsageRow::from(record);
    row.cost = derived.amount;
    row.unpriced = derived.unpriced;
    row.cost_source = derived.cost_source;
    row.speed_tier_unmet = derived.speed_tier_unmet;
    row
}

pub fn sessions_page_with_prices(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
) -> Result<ConversationPage, String> {
    sessions_page_limited(conn, query, prices, MAX_PAGE_SIZE)
}

pub fn catalog_export_rows(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
) -> Result<Vec<ConversationCatalogExportRow>, String> {
    let mut export_query = query.clone();
    export_query.page = Some(1);
    export_query.page_size = Some(CATALOG_EXPORT_LIMIT);
    let page = sessions_page_limited(conn, &export_query, prices, CATALOG_EXPORT_LIMIT)?;
    if page.total > CATALOG_EXPORT_LIMIT {
        return Err(format!(
            "筛选结果有 {} 条，超过 {} 条上限，请缩小范围后再导出",
            page.total, CATALOG_EXPORT_LIMIT
        ));
    }
    Ok(page
        .rows
        .into_iter()
        .map(ConversationCatalogExportRow::from)
        .collect())
}

fn sessions_page_limited(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    cap: u32,
) -> Result<ConversationPage, String> {
    let (predicate, params) = catalog_filter_sql(query);
    if !query.search.as_deref().unwrap_or("").trim().is_empty() {
        return catalog_search::sessions_page_with_search(
            conn, query, prices, &predicate, params, cap,
        );
    }
    if catalog_sort::needs_metric_sort(query) {
        return catalog_sort::metric_sorted_page(conn, query, prices, &predicate, params, cap);
    }

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, cap);
    let offset = i64::from((page - 1) * page_size);
    let mut params = params;

    let total = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM conversation_sessions AS sessions WHERE {predicate}"),
            params_from_iter(params.iter()),
            |row| row.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())? as u32;

    params.push(rusqlite::types::Value::Integer(i64::from(page_size)));
    params.push(rusqlite::types::Value::Integer(offset));
    let order_by = if catalog_sort::is_default_catalog_order(query) {
        "COALESCE(NULLIF(sessions.ended_at, ''), NULLIF(sessions.started_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') DESC, sessions.source ASC, sessions.session_id ASC".to_string()
    } else {
        let order = catalog_sort::catalog_order(query);
        catalog_sort::ended_order_sql(
            displayed_ended_expr(),
            "sessions.source",
            "sessions.session_id",
            order.dir,
        )
    };
    let ready_sql = event_index_ready_sql("sessions");
    let sql = format!(
        r#"
        SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
               COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
               COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
               sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
               {ready_sql},
               -1,
               sessions.canonical_project
        FROM conversation_sessions AS sessions
        LEFT JOIN cursor_sessions AS cursor_times
          ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
        WHERE {predicate}
        ORDER BY {order_by}
        LIMIT ? OFFSET ?
        "#
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;

    Ok(ConversationPage { rows, total })
}

const LATEST_OPENABLE_BATCH_SIZE: i64 = 32;

/// 可打开对话详情的最小会话键，避免向调用方暴露无价目表注水的半成品 `ConversationSessionRow`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenableConversationRef {
    pub source: String,
    pub session_id: String,
}

/// 选出最新一条可打开对话详情的会话：来源具备对话正文能力、源文件可用、顶层会话、
/// 且经统一注水管线（含工作纪要落痕判定）不属于「码表生成」。按结束时间（缺则取开始时间）倒序扫描。
pub fn latest_openable_session(
    conn: &Connection,
) -> Result<Option<OpenableConversationRef>, String> {
    let body_sources: Vec<String> = CONVERSATION_ADAPTERS
        .iter()
        .filter(|adapter| adapter.has_conversation_body)
        .map(|adapter| adapter.source.as_str().to_string())
        .collect();
    if body_sources.is_empty() {
        return Ok(None);
    }

    let placeholders = sql_placeholders(body_sources.len());
    let ready_sql = event_index_ready_sql("sessions");
    let sql = format!(
        r#"
        SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
               COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
               COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
               sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
               {ready_sql},
               -1,
               sessions.canonical_project
        FROM conversation_sessions AS sessions
        LEFT JOIN cursor_sessions AS cursor_times
          ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
        WHERE sessions.is_top_level = 1
          AND sessions.folded_into = ''
          AND sessions.file_available = 1
          AND sessions.source IN ({placeholders})
        ORDER BY COALESCE(
            NULLIF(sessions.ended_at, ''),
            NULLIF(sessions.started_at, ''),
            cursor_times.last_seen_at,
            cursor_times.first_seen_at,
            ''
        ) DESC, sessions.source ASC, sessions.session_id ASC
        LIMIT ? OFFSET ?
        "#
    );

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut offset: i64 = 0;
    loop {
        let mut params: Vec<rusqlite::types::Value> = body_sources
            .iter()
            .cloned()
            .map(rusqlite::types::Value::Text)
            .collect();
        params.push(rusqlite::types::Value::Integer(LATEST_OPENABLE_BATCH_SIZE));
        params.push(rusqlite::types::Value::Integer(offset));

        let mut batch = stmt
            .query_map(params_from_iter(params.iter()), row_from_sql)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if batch.is_empty() {
            return Ok(None);
        }
        let batch_len = batch.len();
        hydrate::sessions(conn, None, &mut batch)?;
        if let Some(session) = batch.into_iter().find(|row| !row.generated_by_work_notes) {
            return Ok(Some(OpenableConversationRef {
                source: session.source,
                session_id: session.session_id,
            }));
        }
        if batch_len < LATEST_OPENABLE_BATCH_SIZE as usize {
            return Ok(None);
        }
        offset += LATEST_OPENABLE_BATCH_SIZE;
    }
}

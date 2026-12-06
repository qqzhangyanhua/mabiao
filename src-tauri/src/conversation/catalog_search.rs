use std::path::Path;

use rusqlite::{params, params_from_iter, Connection};

use crate::domain::{
    ConversationMatchField, ConversationPage, ConversationQuery, ConversationSessionRow,
    PriceTable, Source,
};

use super::catalog_sort;
use super::event_store::{
    event_index_ready_sql, excerpt_span, referenced_text, restore_event_id, ReferencedLine, TextRef,
};
use super::hydrate;
use super::session_store::row_from_sql;
use super::DEFAULT_PAGE_SIZE;
use crate::query::sql::install_prices;

const TITLE_LIKE_FIELDS: usize = 8;
const SNIPPET_RADIUS: usize = 48;
const FTS_MIN_CHARS: usize = 3;
const MAX_TRIGRAM_TERMS: usize = 16;
/// 每个会话最多回源文件复核这么多条三元组候选；再往后仍找不到真命中就不给片段。
const MAX_REFERENCED_CANDIDATES: usize = 32;

pub(super) fn sessions_page_with_search(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    predicate: &str,
    filter_params: Vec<rusqlite::types::Value>,
    cap: u32,
) -> Result<ConversationPage, String> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, cap);
    let offset = i64::from((page - 1) * page_size);
    let search = query.search.as_deref().unwrap_or("").trim();
    let include_body = search.chars().count() >= FTS_MIN_CHARS;
    let with_sql = ranked_with_sql(predicate, include_body);
    let mut params = filter_params;
    push_search_params(&mut params, search, include_body);

    if catalog_sort::needs_metric_sort(query) {
        return metric_search_page(
            conn,
            query,
            prices,
            MetricSearch {
                with_sql: &with_sql,
                params,
                search,
                include_body,
                cap,
            },
        );
    }

    let total = conn
        .query_row(
            &format!("{with_sql} SELECT COUNT(*) FROM ranked"),
            params_from_iter(params.iter()),
            |row| row.get::<_, i64>(0),
        )
        .map_err(|error| error.to_string())? as u32;

    params.push(rusqlite::types::Value::Integer(i64::from(page_size)));
    params.push(rusqlite::types::Value::Integer(offset));
    let order_by = if catalog_sort::is_default_catalog_order(query) {
        "ranked.match_rank ASC, filtered.ended_at DESC, filtered.source ASC, filtered.session_id ASC"
            .to_string()
    } else {
        catalog_sort::ended_order_sql(
            "filtered.ended_at",
            "filtered.source",
            "filtered.session_id",
            catalog_sort::catalog_order(query).dir,
        )
    };
    let sql = format!(
        r#"
        {with_sql}
        SELECT filtered.source, filtered.session_id, filtered.title, filtered.project, filtered.model,
               filtered.started_at, filtered.ended_at, filtered.source_file, filtered.capabilities_json,
               filtered.support_status, filtered.file_available, filtered.event_index_ready,
               ranked.match_rank, filtered.canonical_project
        FROM ranked
        JOIN filtered
          ON filtered.source = ranked.source AND filtered.session_id = ranked.session_id
        ORDER BY {order_by}
        LIMIT ? OFFSET ?
        "#
    );
    let mut statement = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let mut rows = statement
        .query_map(params_from_iter(params.iter()), row_from_sql)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    hydrate_body_matches(conn, search, include_body, &mut rows)?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;
    Ok(ConversationPage { rows, total })
}

struct MetricSearch<'a> {
    with_sql: &'a str,
    params: Vec<rusqlite::types::Value>,
    search: &'a str,
    include_body: bool,
    cap: u32,
}

fn metric_search_page(
    conn: &Connection,
    query: &ConversationQuery,
    prices: &PriceTable,
    ranked: MetricSearch<'_>,
) -> Result<ConversationPage, String> {
    install_prices(conn, prices)?;
    let sql = format!(
        r#"
        {with_sql}
        SELECT ranked.source, ranked.session_id, ranked.match_rank, filtered.ended_at,
               usage_metrics.total_tokens, usage_metrics.cost,
               timing_metrics.ttft_ms, timing_metrics.tokens_per_second,
               usage_metrics.non_cache_tokens
        FROM ranked
        JOIN filtered
          ON filtered.source = ranked.source AND filtered.session_id = ranked.session_id
        {joins}
        "#,
        with_sql = ranked.with_sql,
        joins = catalog_sort::metric_joins_on("ranked"),
    );
    let mut keys = catalog_sort::query_sort_rows(conn, &sql, &ranked.params)?;
    let order = catalog_sort::catalog_order(query);
    let basis = crate::domain::TokenDisplayBasis::parse(query.token_basis.as_deref());
    keys.sort_by(|left, right| catalog_sort::cmp_catalog_rows(left, right, order, basis));
    let (mut rows, total) = catalog_sort::rows_for_sorted_keys(conn, keys, query, ranked.cap)?;
    hydrate_body_matches(conn, ranked.search, ranked.include_body, &mut rows)?;
    hydrate::sessions(conn, Some(prices), &mut rows)?;
    Ok(ConversationPage { rows, total })
}

fn ranked_with_sql(predicate: &str, include_body: bool) -> String {
    let ready_sql = event_index_ready_sql("sessions");
    let body_hits = if include_body {
        r#"
        body_hits AS (
            SELECT e.source, e.session_id, 1 AS match_rank
            FROM conversation_events_fts
            JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid
            JOIN filtered AS s
              ON s.source = e.source
             AND s.session_id = e.session_id
             AND e.index_generation = s.event_index_generation
            WHERE conversation_events_fts MATCH ?
              AND (e.text_hash IS NOT NULL
                   OR e.text LIKE ? ESCAPE '\' OR e.name LIKE ? ESCAPE '\')
            GROUP BY e.source, e.session_id
        )
        "#
        .to_string()
    } else {
        "body_hits AS (SELECT NULL AS source, NULL AS session_id, 1 AS match_rank WHERE 0)"
            .to_string()
    };
    format!(
        r#"
        WITH filtered AS (
            SELECT sessions.source, sessions.session_id, sessions.title, sessions.project, sessions.model,
                   COALESCE(NULLIF(sessions.started_at, ''), cursor_times.first_seen_at, '') AS started_at,
                   COALESCE(NULLIF(sessions.ended_at, ''), cursor_times.last_seen_at, cursor_times.first_seen_at, '') AS ended_at,
                   sessions.source_file, sessions.capabilities_json, sessions.support_status, sessions.file_available,
                   sessions.event_index_generation,
                   {ready_sql} AS event_index_ready,
                   sessions.canonical_project
            FROM conversation_sessions AS sessions
            LEFT JOIN cursor_sessions AS cursor_times
              ON sessions.source = 'cursor_agent' AND sessions.session_id = cursor_times.session_id
            WHERE {predicate}
        ),
        title_hits AS (
            SELECT source, session_id, 0 AS match_rank
            FROM filtered
            WHERE title LIKE ? ESCAPE '\' OR source LIKE ? ESCAPE '\'
               OR project LIKE ? ESCAPE '\' OR canonical_project LIKE ? ESCAPE '\'
               OR model LIKE ? ESCAPE '\'
               OR session_id LIKE ? ESCAPE '\' OR started_at LIKE ? ESCAPE '\'
               OR ended_at LIKE ? ESCAPE '\'
        ),
        {body_hits},
        ranked AS (
            SELECT source, session_id, MIN(match_rank) AS match_rank
            FROM (
                SELECT source, session_id, match_rank FROM title_hits
                UNION ALL
                SELECT source, session_id, match_rank FROM body_hits
            )
            GROUP BY source, session_id
        )
        "#
    )
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn push_search_params(params: &mut Vec<rusqlite::types::Value>, search: &str, include_body: bool) {
    let pattern = like_pattern(search);
    for _ in 0..TITLE_LIKE_FIELDS {
        params.push(rusqlite::types::Value::Text(pattern.clone()));
    }
    if include_body {
        params.push(rusqlite::types::Value::Text(fts_candidate_query(search)));
        params.push(rusqlite::types::Value::Text(pattern.clone()));
        params.push(rusqlite::types::Value::Text(pattern));
    }
}

fn like_pattern(search: &str) -> String {
    format!("%{}%", escape_like(search))
}

/// 目录搜索命中的会话。时间列用和目录相同的 Cursor 回退，正文走同一套 FTS 加 LIKE 复核。
pub(super) fn session_search_clause(
    search: Option<&str>,
) -> Option<(String, Vec<rusqlite::types::Value>)> {
    let search = search.unwrap_or("").trim();
    if search.is_empty() {
        return None;
    }
    let include_body = search.chars().count() >= FTS_MIN_CHARS;
    let pattern = like_pattern(search);
    let started = super::catalog::catalog_session_start_sql();
    let ended = super::catalog::catalog_session_end_sql();
    let mut sql = format!(
        "(sessions.title LIKE ? ESCAPE '\\' OR sessions.source LIKE ? ESCAPE '\\' \
         OR sessions.project LIKE ? ESCAPE '\\' OR sessions.canonical_project LIKE ? ESCAPE '\\' \
         OR sessions.model LIKE ? ESCAPE '\\' \
         OR sessions.session_id LIKE ? ESCAPE '\\' OR {started} LIKE ? ESCAPE '\\' \
         OR {ended} LIKE ? ESCAPE '\\'"
    );
    let mut params = vec![rusqlite::types::Value::Text(pattern.clone()); TITLE_LIKE_FIELDS];
    if include_body {
        sql.push_str(
            " OR EXISTS (\
                SELECT 1 FROM conversation_events_fts \
                JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid \
                WHERE e.source = sessions.source AND e.session_id = sessions.session_id \
                  AND e.index_generation = sessions.event_index_generation \
                  AND conversation_events_fts MATCH ? \
                  AND (e.text_hash IS NOT NULL OR e.text LIKE ? ESCAPE '\\' OR e.name LIKE ? ESCAPE '\\')\
            )",
        );
        params.push(rusqlite::types::Value::Text(fts_candidate_query(search)));
        params.push(rusqlite::types::Value::Text(pattern.clone()));
        params.push(rusqlite::types::Value::Text(pattern));
    }
    sql.push(')');
    Some((sql, params))
}

/// `detail=none` 的倒排里没有位置信息，FTS5 会直接拒绝短语查询。所以不再把整个关键词交给
/// FTS5，而是自己按字符切成 3 字窗口、每个窗口单独加引号用 AND 连起来：每个窗口被 FTS5
/// tokenize 出的恰好是一个三元组，大小写折叠这些规则仍由 FTS5 自己决定，不必在 Rust 里
/// 复刻一份。
///
/// 召回是原语义的超集——窗口都出现但不相邻的行也会进来——所以调用方必须再回表用 LIKE 复核。
/// 这个查询形态在旧的 `detail=full` 表上同样成立，迁移期间不需要维护两套。
fn fts_candidate_query(search: &str) -> String {
    let chars: Vec<char> = search.chars().take(200).collect();
    let mut terms = Vec::<String>::new();
    for window in chars.windows(FTS_MIN_CHARS) {
        // 少一项只是少一个交集约束，多召回的部分由回表 LIKE 兜住；不设上限的话，
        // 粘贴一整段话就会变成上百项的 AND。
        if terms.len() == MAX_TRIGRAM_TERMS {
            break;
        }
        let term = window.iter().collect::<String>().replace('"', "\"\"");
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    terms
        .iter()
        .map(|term| format!("\"{term}\""))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn hydrate_body_matches(
    conn: &Connection,
    search: &str,
    include_body: bool,
    rows: &mut [ConversationSessionRow],
) -> Result<(), String> {
    if !include_body {
        return Ok(());
    }
    let match_query = fts_candidate_query(search);
    let pattern = like_pattern(search);
    for row in rows.iter_mut() {
        if row.match_field != Some(ConversationMatchField::Body) {
            continue;
        }
        let Some((event_id, sequence, snippet)) = first_body_hit(
            conn,
            &row.source,
            &row.session_id,
            &match_query,
            &pattern,
            search,
        )?
        else {
            continue;
        };
        row.match_event_id = Some(event_id);
        row.match_sequence = Some(sequence);
        row.match_snippet = Some(snippet);
    }
    Ok(())
}

/// 外置正文的候选只有三元组召回、没回表复核过，要回源文件读出来按 `LIKE` 同口径
/// （ASCII 大小写不敏感的子串）复核。按序号顺次找，找到第一条真命中为止。
fn first_body_hit(
    conn: &Connection,
    source: &str,
    session_id: &str,
    match_query: &str,
    pattern: &str,
    search: &str,
) -> Result<Option<(String, u32, String)>, String> {
    let mut statement = conn
        .prepare(&format!(
            r#"
            SELECT e.event_id, f.path, e.source_sequence, e.sequence, e.text, e.name,
                   e.line_offset, e.text_hash
            FROM conversation_events_fts
            JOIN conversation_events AS e ON e.rowid = conversation_events_fts.rowid
            JOIN conversation_files AS f ON f.file_id = e.file_id
            JOIN conversation_sessions AS s
              ON s.source = e.source
             AND s.session_id = e.session_id
             AND e.index_generation = s.event_index_generation
            WHERE e.source = ?1 AND e.session_id = ?2
              AND conversation_events_fts MATCH ?3
              AND (e.text_hash IS NOT NULL
                   OR e.text LIKE ?4 ESCAPE '\' OR e.name LIKE ?4 ESCAPE '\')
            ORDER BY e.sequence ASC
            LIMIT {MAX_REFERENCED_CANDIDATES}
            "#
        ))
        .map_err(|error| error.to_string())?;
    let candidates = statement
        .query_map(params![source, session_id, match_query, pattern], |row| {
            Ok(BodyCandidate {
                stored_event_id: row.get(0)?,
                source_file: row.get(1)?,
                source_sequence: row.get(2)?,
                sequence: row.get(3)?,
                text: row.get(4)?,
                name: row.get(5)?,
                text_ref: match (row.get(6)?, row.get(7)?) {
                    (Some(line_offset), Some(text_hash)) => Some(TextRef {
                        line_offset,
                        text_hash,
                    }),
                    _ => None,
                },
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let parsed_source = Source::parse(source);
    for candidate in candidates {
        let event_id = restore_event_id(
            candidate.stored_event_id,
            &candidate.source_file,
            candidate.source_sequence,
        );
        let text = match (candidate.text_ref, parsed_source) {
            (None, _) => candidate.text,
            (Some(text_ref), Some(parsed_source)) => referenced_text(
                &ReferencedLine {
                    source: parsed_source,
                    session_id,
                    path: Path::new(&candidate.source_file),
                    event_id: &event_id,
                    source_sequence: candidate.source_sequence,
                },
                text_ref,
            ),
            (Some(_), None) => None,
        };
        let verified = text
            .as_deref()
            .is_some_and(|text| contains_ignore_ascii_case(text, search))
            || candidate
                .name
                .as_deref()
                .is_some_and(|name| contains_ignore_ascii_case(name, search));
        if verified {
            return Ok(Some((
                event_id,
                candidate.sequence,
                snippet_for(search, text.as_deref(), candidate.name.as_deref()),
            )));
        }
    }
    Ok(None)
}

struct BodyCandidate {
    stored_event_id: String,
    source_file: String,
    source_sequence: u32,
    sequence: u32,
    text: Option<String>,
    name: Option<String>,
    text_ref: Option<TextRef>,
}

fn snippet_for(search: &str, text: Option<&str>, name: Option<&str>) -> String {
    if let Some(text) = text.filter(|value| contains_ignore_ascii_case(value, search)) {
        return excerpt(text, search, SNIPPET_RADIUS);
    }
    if let Some(name) = name.filter(|value| contains_ignore_ascii_case(value, search)) {
        return excerpt(name, search, SNIPPET_RADIUS);
    }
    if let Some(text) = text.filter(|value| !value.is_empty()) {
        return excerpt(text, search, SNIPPET_RADIUS);
    }
    name.unwrap_or("").to_string()
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn excerpt(text: &str, query: &str, radius: usize) -> String {
    let haystack = text.to_ascii_lowercase();
    let needle = query.to_ascii_lowercase();
    let Some(byte_at) = haystack.find(&needle) else {
        return ellipsize(text, radius * 2);
    };
    let match_end = (byte_at + query.len()).min(text.len());
    excerpt_span(text, byte_at, match_end, radius)
}

fn ellipsize(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}
